//! What is read out of something that was handed over: a mail, an audit export, a table. Each reader takes
//! bytes and gives bytes. It opens no address, follows no link and starts nothing.
//!
//! A reader of an export is no connection to the service. It reads what somebody exported, and what the export
//! leaves out it cannot know.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use chrono::{DateTime, SecondsFormat, Utc};
use mail_parser::{MessageParser, MimeHeaders};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::document::documents;
use crate::item::moment;
use crate::outcome::Outcome;

/// The most events or rows that are read out of one artifact.
pub const MOST: usize = 100_000;
/// The most parts of one mail, those of the mails inside it included.
const MOST_PARTS: usize = 200;

/// Where an export keeps what.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    pub id: String,
    pub title: String,
    /// Where the form is described.
    pub source: String,
    #[serde(default)]
    pub list: String,
    #[serde(default)]
    each: String,
    key: Vec<String>,
    at: Vec<String>,
    #[serde(default)]
    utc: bool,
    actor: Vec<String>,
    does: Vec<String>,
    #[serde(default)]
    otherwise: String,
    object: Vec<String>,
}

pub static EXPORTS: LazyLock<Vec<Export>> = LazyLock::new(|| {
    #[derive(Deserialize)]
    struct All {
        export: Vec<Export>,
    }
    let all: All = toml::from_str(include_str!("../exports.toml")).expect("read by a test");
    all.export
});

/// Something that a reader made.
#[derive(Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub media: String,
    pub bytes: Vec<u8>,
}

/// One event of an export, and the line of the made artifact it stands on.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Event {
    pub line: usize,
    pub at: String,
    pub id: String,
    pub actor: String,
    pub does: String,
    pub object: String,
}

#[derive(Debug)]
pub struct Read {
    pub outcome: Outcome,
    /// What the answer leaves out, for the run.
    pub limits: String,
    pub parts: Vec<Part>,
    pub events: Vec<Event>,
}

/// The names of the readers: `mail`, `table`, those of the exports and the programs of [`crate::document`].
pub fn readers() -> Vec<&'static str> {
    let own = ["mail", "table"].into_iter();
    let programs = documents().iter().filter(|d| d.reads());
    let programs = programs.map(|d| d.id.as_str());
    own.chain(EXPORTS.iter().map(|e| e.id.as_str()))
        .chain(programs)
        .collect()
}

pub fn read(reader: &str, bytes: &[u8]) -> Result<Read, String> {
    match reader {
        "mail" => Ok(mail(bytes)),
        "table" => Ok(table(bytes)),
        name => {
            let known = EXPORTS.iter().find(|e| e.id == name);
            let export = known
                .ok_or_else(|| format!("no reader `{name}`; there are {}", readers().join(", ")))?;
            Ok(export.read(bytes))
        }
    }
}

fn unreadable(why: String) -> Read {
    Read {
        outcome: Outcome::Unreadable,
        limits: why,
        parts: Vec::new(),
        events: Vec::new(),
    }
}

fn lines(name: &str, all: &[Value]) -> Part {
    let bytes = all
        .iter()
        .flat_map(|v| format!("{v}\n").into_bytes())
        .collect();
    Part {
        name: name.into(),
        media: "application/x-ndjson".into(),
        bytes,
    }
}

impl Export {
    /// The records: a list, a list under a key, or one JSON object per line.
    fn records(&self, bytes: &[u8]) -> Result<(Vec<Value>, usize), String> {
        let whole = serde_json::from_slice::<Value>(bytes);
        let value = match whole {
            Ok(value) => value,
            Err(why) => {
                let text = std::str::from_utf8(bytes).map_err(|_| "it is no text".to_string())?;
                let given: Vec<_> = text.lines().filter(|l| !l.trim().is_empty()).collect();
                let read: Vec<Value> = given
                    .iter()
                    .filter_map(|l| serde_json::from_str(l).ok())
                    .collect();
                return match read.is_empty() {
                    true => Err(format!("it is no JSON: {why}")),
                    false => Ok((read.clone(), given.len() - read.len())),
                };
            }
        };
        let list = value.pointer(&self.list).unwrap_or(&value);
        match list {
            Value::Array(all) => Ok((all.clone(), 0)),
            Value::Object(_) => Ok((vec![list.clone()], 0)),
            _ => Err("it holds no list of events".into()),
        }
    }

    fn found(places: &[String], record: &Value, inner: &Value) -> Option<Value> {
        let at = |place: &String| match place.strip_prefix('~') {
            Some(place) => inner.pointer(place).cloned(),
            None => record.pointer(place).cloned(),
        };
        places
            .iter()
            .filter_map(at)
            .find(|v| v.is_number() || v.as_str().is_some_and(|t| !t.is_empty()))
    }

    /// The time as RFC 3339, if it can be told. A number is one of milliseconds since 1970.
    fn time(&self, told: &Value) -> Option<String> {
        if let Some(ms) = told.as_i64() {
            let at = DateTime::<Utc>::from_timestamp_millis(ms)?;
            return Some(at.to_rfc3339_opts(SecondsFormat::Millis, true));
        }
        let text = told.as_str()?;
        let text = match self.utc && moment(text).is_none() {
            true => format!("{text}Z"),
            false => text.into(),
        };
        moment(&text).map(|_| text)
    }

    fn read(&self, bytes: &[u8]) -> Read {
        let (records, mut lost) = match self.records(bytes) {
            Ok(read) => read,
            Err(why) => return unreadable(why),
        };
        let (mut seen, mut again) = (BTreeSet::new(), 0);
        let mut events = Vec::new();
        for record in &records {
            let inner = record
                .pointer(&self.each)
                .and_then(Value::as_array)
                .filter(|_| !self.each.is_empty());
            let inner = inner.cloned().unwrap_or_else(|| vec![Value::Null]);
            for (nth, one) in inner.iter().enumerate() {
                let text = |places| match Self::found(places, record, one) {
                    Some(Value::String(text)) => text,
                    Some(other) => other.to_string(),
                    None => String::new(),
                };
                let at = Self::found(&self.at, record, one).and_then(|at| self.time(&at));
                let does = Some(text(&self.does))
                    .filter(|d| !d.is_empty())
                    .unwrap_or(self.otherwise.clone());
                let (Some(at), false) = (at, does.is_empty()) else {
                    lost += 1;
                    continue;
                };
                let id = text(&self.key);
                // An export that was taken twice holds the same event twice.
                if !id.is_empty() && !seen.insert((id.clone(), nth)) {
                    again += 1;
                    continue;
                }
                events.push(Event {
                    line: 0,
                    at,
                    id,
                    actor: text(&self.actor),
                    does,
                    object: text(&self.object),
                });
            }
        }
        events.sort_by_key(|e| moment(&e.at));
        let cut = events.len().saturating_sub(MOST);
        events.truncate(MOST);
        events
            .iter_mut()
            .enumerate()
            .for_each(|(n, e)| e.line = n + 1);
        let mut limits = match (events.first(), events.last()) {
            (Some(first), Some(last)) => {
                format!("{} events from {} to {}. ", events.len(), first.at, last.at)
            }
            _ => "No event. ".into(),
        };
        for (count, what) in [
            (lost, "records could not be read and are missing here"),
            (again, "stood in the export twice and are kept once"),
            (cut, "events are over the limit and are missing here"),
        ] {
            if count > 0 {
                limits.push_str(&format!("{count} {what}. "));
            }
        }
        limits.push_str("What the service did not export, such as another period or kind of event, is not known.");
        let outcome = match (lost + cut, events.is_empty()) {
            (0, true) => Outcome::Nothing,
            (0, false) => Outcome::Found,
            (_, true) => Outcome::Unreadable,
            (_, false) => Outcome::Partial,
        };
        let told: Vec<_> = events.iter().map(|e| json!(e)).collect();
        let parts = if events.is_empty() {
            Vec::new()
        } else {
            vec![lines("events.jsonl", &told)]
        };
        Read {
            outcome,
            limits,
            parts,
            events,
        }
    }
}

/// A table with a line of names becomes one JSON object per line. The first of `,`, `;` and tab that the
/// line of names holds most often separates.
fn table(bytes: &[u8]) -> Read {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let names = bytes.split(|b| *b == b'\n').next().unwrap_or_default();
    let many = |by: &u8| names.iter().filter(|b| *b == by).count();
    let by = [b'\t', b';', b',']
        .into_iter()
        .max_by_key(many)
        .unwrap_or(b',');
    let mut reader = csv::ReaderBuilder::new().delimiter(by).from_reader(bytes);
    let names = match reader.headers() {
        Ok(names) if !names.is_empty() => names.clone(),
        Ok(_) => return unreadable("the table is empty".into()),
        Err(why) => return unreadable(format!("the line of names: {why}")),
    };
    let distinct: BTreeSet<_> = names.iter().collect();
    if distinct.len() != names.len() {
        return unreadable("two columns have the same name".into());
    }
    let (mut rows, mut lost, mut all) = (Vec::new(), 0, 0);
    for record in reader.records() {
        all += 1;
        match record {
            Ok(record) if rows.len() < MOST => {
                let cells = names
                    .iter()
                    .zip(record.iter())
                    .map(|(n, c)| (n.to_string(), json!(c)));
                rows.push(Value::Object(cells.collect::<Map<_, _>>()));
            }
            _ => lost += 1,
        }
    }
    let limits = match lost {
        0 => format!("{all} rows."),
        _ => format!(
            "{lost} of {all} rows could not be read, or are over the limit, and are missing here."
        ),
    };
    let outcome = match (lost, rows.is_empty()) {
        (0, true) => Outcome::Nothing,
        (0, false) => Outcome::Found,
        _ => Outcome::Partial,
    };
    let parts = if rows.is_empty() {
        Vec::new()
    } else {
        vec![lines("rows.jsonl", &rows)]
    };
    Read {
        outcome,
        limits,
        parts,
        events: Vec::new(),
    }
}

/// The headers in their order, the text, and every attachment as it was. The order of the `Received` lines is
/// kept: the last one was written first, and all but those of the client's own servers can be forged.
fn mail(bytes: &[u8]) -> Read {
    let message = MessageParser::default()
        .parse(bytes)
        .filter(|m| !m.headers().is_empty());
    let Some(message) = message else {
        return unreadable("it is no mail".into());
    };
    let mut headers = String::new();
    for (name, value) in message.headers_raw() {
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        headers.push_str(&format!("{name}: {value}\n"));
    }
    let text = |name: &str, bytes: Vec<u8>| Part {
        name: name.into(),
        media: "text/plain".into(),
        bytes,
    };
    let mut parts = vec![text("headers.txt", headers.into_bytes())];
    let body: Vec<_> = (0..message.text_body_count())
        .filter_map(|n| message.body_text(n))
        .collect();
    if !body.is_empty() {
        parts.push(text("body.txt", body.join("\n").into_bytes()));
    }
    let mut empty = 0;
    for (n, one) in message.attachments().enumerate() {
        let name = one
            .attachment_name()
            .map_or_else(|| format!("attachment-{}", n + 1), named);
        let kind = one
            .content_type()
            .map(|c| (c.ctype(), c.subtype().unwrap_or("octet-stream")));
        let media = kind.map_or("application/octet-stream".into(), |(a, b)| {
            format!("{a}/{b}")
        });
        match one.contents() {
            [] => empty += 1,
            bytes => parts.push(Part {
                name,
                media,
                bytes: bytes.to_vec(),
            }),
        }
    }
    let over = parts.len().saturating_sub(MOST_PARTS);
    parts.truncate(MOST_PARTS);
    let missing = over + empty;
    let (outcome, more) = match missing {
        0 => (Outcome::Found, String::new()),
        _ => (
            Outcome::Partial,
            format!(" {missing} attachments are empty or over the limit and are missing here."),
        ),
    };
    let limits =
        format!("The sender and all headers are as they were received; they can be forged.{more}");
    Read {
        outcome,
        limits,
        parts,
        events: Vec::new(),
    }
}

/// The name of an attachment, which its sender chose, without a path and without control characters.
fn named(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let safe: String = last.chars().filter(|c| !c.is_control()).take(120).collect();
    if safe.trim().is_empty() {
        "attachment".into()
    } else {
        safe
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export(id: &str, value: Value) -> Read {
        read(id, value.to_string().as_bytes()).unwrap()
    }

    /// The records follow the documented form of each service and hold constructed names only.
    #[test]
    fn every_export_gives_the_same_five_facts() {
        let at = "2026-05-01T08:00:00Z";
        let all = [
            (
                "entra",
                json!({ "value": [{ "id": "1", "activityDateTime": at, "activityDisplayName": "Add member",
                "initiatedBy": { "user": { "userPrincipalName": "ann@example.com" } },
                "targetResources": [{ "displayName": "Finance" }] }] }),
                "Add member",
                "Finance",
            ),
            (
                "m365",
                json!([{ "Id": "1", "CreationTime": "2026-05-01T08:00:00", "UserId": "ann@example.com",
                "Operation": "FileDownloaded", "ObjectId": "list.xlsx" }]),
                "FileDownloaded",
                "list.xlsx",
            ),
            (
                "google-workspace",
                json!({ "items": [{ "id": { "uniqueQualifier": "1", "time": at, "applicationName": "drive" },
                "actor": { "email": "ann@example.com" }, "events": [{ "name": "download" }] }] }),
                "download",
                "drive",
            ),
            (
                "okta",
                json!([{ "uuid": "1", "published": at, "actor": { "alternateId": "ann@example.com" },
                "eventType": "user.session.start", "target": [{ "alternateId": "portal" }] }]),
                "user.session.start",
                "portal",
            ),
            (
                "github",
                json!([{ "_document_id": "1", "@timestamp": 1_777_622_400_000_i64, "actor": "ann@example.com",
                "action": "repo.create", "repo": "example/one" }]),
                "repo.create",
                "example/one",
            ),
            (
                "cloudtrail",
                json!({ "Records": [{ "eventID": "1", "eventTime": at, "eventName": "GetObject",
                "userIdentity": { "arn": "ann@example.com" }, "eventSource": "s3.amazonaws.com" }] }),
                "GetObject",
                "s3.amazonaws.com",
            ),
            (
                "azure-activity",
                json!({ "value": [{ "eventDataId": "1", "eventTimestamp": at, "caller": "ann@example.com",
                "operationName": { "value": "write" }, "resourceId": "/one" }] }),
                "write",
                "/one",
            ),
            (
                "google-cloud",
                json!([{ "insertId": "1", "timestamp": at, "protoPayload": { "methodName": "storage.get",
                "resourceName": "one", "authenticationInfo": { "principalEmail": "ann@example.com" } } }]),
                "storage.get",
                "one",
            ),
        ];
        assert_eq!(all.len(), EXPORTS.len());
        for (id, value, does, object) in all {
            let read = export(id, value);
            assert_eq!(read.outcome, Outcome::Found, "{id}: {}", read.limits);
            let one = &read.events[0];
            let who = (one.actor.as_str(), one.id.as_str(), one.line);
            assert_eq!(who, ("ann@example.com", "1", 1), "{id}");
            let what = (one.does.as_str(), one.object.as_str());
            assert_eq!(what, (does, object), "{id}");
            assert_eq!(moment(&one.at), moment(at), "{id}");
            let line: Value = serde_json::from_slice(&read.parts[0].bytes).unwrap();
            assert_eq!(line, json!(one));
        }
    }

    #[test]
    fn what_an_export_leaves_out_is_said() {
        let one = |id: &str, at: &str| json!({ "uuid": id, "published": at, "eventType": "x" });
        let late = one("2", "2026-05-02T00:00:00Z");
        let read = export(
            "okta",
            json!([
                late,
                one("1", "2026-05-01T00:00:00Z"),
                late,
                one("3", "in May")
            ]),
        );
        assert_eq!((read.outcome, read.events.len()), (Outcome::Partial, 2));
        for told in [
            "2 events from 2026-05-01T00:00:00Z to 2026-05-02",
            "1 records could not",
            "1 stood in the export twice",
            "is not known",
        ] {
            assert!(read.limits.contains(told), "{told}: {}", read.limits);
        }
        assert_eq!(export("okta", json!([])).outcome, Outcome::Nothing);
        assert_eq!(
            export("okta", json!([{ "uuid": "1" }])).outcome,
            Outcome::Unreadable
        );
        assert_eq!(export("okta", json!("text")).outcome, Outcome::Unreadable);
        // A single record without a list around it.
        let alone = export("okta", one("1", "2026-05-01T00:00:00Z"));
        assert_eq!((alone.outcome, alone.events.len()), (Outcome::Found, 1));
        // One object per line, one of them cut.
        let text = format!("{}\n{{\"uuid\":\n", one("1", "2026-05-01T00:00:00Z"));
        let cut = super::read("okta", text.as_bytes()).unwrap();
        assert_eq!((cut.outcome, cut.events.len()), (Outcome::Partial, 1));
        for wrong in [&b"nothing"[..], &[0xff, 0xfe]] {
            assert_eq!(
                super::read("okta", wrong).unwrap().outcome,
                Outcome::Unreadable
            );
        }
        assert!(super::read("fax", b"")
            .unwrap_err()
            .contains("mail, table, entra"));
        // A sign-in has no name of its own there.
        let sign = export(
            "entra",
            json!({ "value": [{ "createdDateTime": "2026-05-01T00:00:00Z" }] }),
        );
        assert_eq!(sign.events[0].does, "sign-in");
        // Two events of one record share its id.
        let two = json!({ "items": [{ "id": { "uniqueQualifier": 7, "time": "2026-05-01T00:00:00Z" },
            "events": [{ "name": "a" }, { "name": "b" }] }] });
        assert_eq!(export("google-workspace", two).events.len(), 2);
    }

    #[test]
    fn a_table_keeps_its_names() {
        let row = |text: &str| -> Value {
            serde_json::from_slice(&table(text.as_bytes()).parts[0].bytes).unwrap()
        };
        let wanted = json!({ "host": "a.example.com", "owner": "IT, Prague" });
        assert_eq!(
            row("\u{feff}host;owner\na.example.com;IT, Prague\n"),
            wanted
        );
        assert_eq!(row("host,owner\na.example.com,\"IT, Prague\"\n"), wanted);
        assert_eq!(row("host\towner\na.example.com\tIT, Prague\n"), wanted);
        let short = table(b"a,b\n1,2\n3\n");
        assert_eq!(short.outcome, Outcome::Partial);
        assert!(short.limits.contains("1 of 2 rows"));
        assert_eq!(table(b"a,b\n").outcome, Outcome::Nothing);
        for wrong in [&b""[..], b"a,a\n1,2\n", b"\xff,b\n1,2\n"] {
            assert_eq!(table(wrong).outcome, Outcome::Unreadable);
        }
    }

    const MAIL: &str = "Received: from b.example.com by a.example.com; Fri, 1 May 2026 08:00:02 +0000\r\n\
        Received: from sender.example by b.example.com; Fri, 1 May 2026 08:00:00 +0000\r\n\
        From: Somebody <x@sender.example>\r\nTo: ann@example.com\r\nSubject: Pay\r\nMIME-Version: 1.0\r\n\
        Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nPay by Friday.\r\n\
        --b\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"../../proof.pdf\"\r\n\
        Content-Transfer-Encoding: base64\r\n\r\nJVBERg==\r\n\
        --b\r\nContent-Disposition: attachment\r\n\r\nraw\r\n\
        --b\r\nContent-Type: text/csv\r\nContent-Disposition: attachment; filename=\"empty.csv\"\r\n\r\n\r\n--b--\r\n";

    #[test]
    fn a_mail_gives_its_headers_its_text_and_its_attachments() {
        let read = read("mail", MAIL.as_bytes()).unwrap();
        let names: Vec<_> = read.parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names[..3], ["headers.txt", "body.txt", "proof.pdf"]);
        let text = |n: usize| String::from_utf8_lossy(&read.parts[n].bytes).into_owned();
        let first = "Received: from b.example.com by a.example.com;";
        assert!(text(0).starts_with(first));
        assert_eq!(text(1).trim(), "Pay by Friday.");
        assert_eq!(
            (text(2).as_str(), read.parts[2].media.as_str()),
            ("%PDF", "application/pdf")
        );
        assert!(read.limits.contains("can be forged"));
        // One that only carries a file has no text, and no empty one is made up for it.
        let only = "From: x@sender.example\r\nMIME-Version: 1.0\r\nContent-Type: application/pdf\r\n\
            Content-Disposition: attachment; filename=\"proof.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERg==\r\n";
        let only = super::read("mail", only.as_bytes()).unwrap();
        let names: Vec<_> = only.parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["headers.txt", "proof.pdf"]);
        assert_eq!(
            super::read("mail", b"").unwrap().outcome,
            Outcome::Unreadable
        );
        assert_eq!(
            (named("a/b\\c\u{7}.txt"), named("x/")),
            ("c.txt".into(), "attachment".into())
        );
    }
}
