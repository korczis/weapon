//! The tools of the joined servers as entries: what each one is, whether the operator looked at it, and
//! what of them a caller is shown at once.
//!
//! A server may publish hundreds of tools and may change them at any time. So each tool has a hash of its
//! own, and the operator approves that hash: a new tool and a changed one wait. What a caller reads is
//! bounded by [`ROOM`], however many tools there are. Modelled in `lean/Weapon/Catalogue.lean`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::capability::Danger;
use crate::config::{NewTools, RemoteMcp};
use crate::library::hash;
use crate::remote::{Effect, Hub};

/// The most bytes of JSON that one answer shows of tools.
pub const ROOM: usize = 24 << 10;

/// The most tools whose contract is read at once.
pub const AT_ONCE: usize = 5;

/// The most tools that one search names.
const FOUND: usize = 40;

/// The most characters of a description in a search.
const SHORT: usize = 160;

/// The longest name of a tool that a search tells. MCP recommends 128 at most.
pub(crate) const LONGEST: usize = 128;

/// What the operator decided about a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// Its hash stands in `approved`, or `contract` names all tools of its server as they are.
    Approved,
    /// It is a part of this weapon: a server inside it.
    Own,
    /// The entry says `new_tools = "run"`, so nobody has to look at it.
    Unasked,
    /// Nobody looked at it.
    Waits,
    /// It was approved, and it is another now.
    Changed,
}

impl Decision {
    /// What the configuration says of the tool that has this hash now.
    pub fn of(entry: &RemoteMcp, tool: &str, now: &str) -> Self {
        if entry.url.starts_with("local:") {
            return Self::Own;
        }
        match entry.approved.get(tool) {
            Some(seen) if seen.eq_ignore_ascii_case(now) => Self::Approved,
            // What the operator wrote of this tool counts more than a word about all of them.
            Some(_) => Self::Changed,
            // A server with other tools is not used at all, see `Remote::pinned`.
            None if !entry.contract.is_empty() => Self::Approved,
            None if entry.new_tools == NewTools::Run => Self::Unasked,
            None => Self::Waits,
        }
    }

    /// Whether the tool may be called, as far as this goes.
    pub fn open(self) -> bool {
        !matches!(self, Self::Waits | Self::Changed)
    }
}

/// A tool that a joined server publishes.
#[derive(Debug, Clone, Serialize)]
pub struct Tool {
    /// The name of its server and its own: two servers may have a tool of one name.
    pub id: String,
    pub remote: String,
    pub name: String,
    /// Text of the server, so it is data and no instruction.
    pub description: String,
    /// What its server says it does, as it says it.
    pub declared: Map<String, Value>,
    /// What weapon takes it to do: the server's word and the operator's together.
    pub effect: Effect,
    pub danger: Danger,
    pub decision: Decision,
    /// Whether weapon's configuration lets it run on the ordinary path.
    pub permitted: bool,
    /// The same, whatever the operator decided about this tool as it is now.
    #[serde(skip)]
    pub(crate) called: bool,
    /// The hash of all this and of who publishes it, which the operator approves.
    pub sha256: String,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
    #[serde(rename = "outputSchema", skip_serializing_if = "Value::is_null")]
    pub output_schema: Value,
}

impl Tool {
    /// Why a tool that nobody approved as it is now may not be called.
    pub(crate) fn decided(&self) -> Result<(), String> {
        let what = match self.decision {
            Decision::Waits => "was not approved yet",
            Decision::Changed => {
                "is not what was approved: its server, its effect or its contract changed"
            }
            _ => return Ok(()),
        };
        Err(format!(
            "`{}` of {} {what}; the operator reads it with `weapon tools {} --approve` and puts its line into that [[federation]] entry",
            short(&self.name, LONGEST), self.remote, self.remote
        ))
    }
}

/// The hash that the operator approves. `says` is the tool as its server tells it, with its keys in order.
pub(crate) fn seal(entry: &RemoteMcp, server: &Value, effect: Effect, says: &Value) -> String {
    // The program of an entry may be a secret of this machine, so the hash does not hold it.
    let at = match entry.command.is_empty() {
        true => &*entry.url,
        false => "command",
    };
    let whole = json!({ "at": at, "effect": effect, "server": server, "tool": says });
    hash(whole.to_string().as_bytes())
}

/// The lines that approve tools as they are now, for the operator to read and to paste. Above each stands the
/// contract that its hash is of: a second question could be answered with another one. What cannot be shown
/// gets no line.
pub fn to_approve(tools: &[Value]) -> String {
    let lines = tools.iter().map(|t| {
        let (name, sha) = (&t["name"], &t["sha256"]);
        let plain = short(name.as_str().unwrap_or_default(), LONGEST);
        let why = match t["too_long"].as_u64() {
            Some(bytes) => format!("its contract has {bytes} bytes, more than weapon shows"),
            None if *name != *plain => {
                "its name has signs that are not seen, or is too long".into()
            }
            None => {
                let text = |key: &str| t[key].as_str().unwrap_or_default();
                let about = short(text("description"), usize::MAX);
                let rest = json!({ "declared": t["declared"], "inputSchema": t["inputSchema"],
                    "outputSchema": t["outputSchema"] });
                let rest = short(&rest.to_string(), usize::MAX);
                let (effect, decision) = (text("effect"), text("decision"));
                // A JSON string is a TOML string too.
                return format!("# {decision}, {effect}: {about}\n# {rest}\n{name} = {sha}\n");
            }
        };
        format!("# No line for {}: {why}.\n", json!(plain))
    });
    lines.collect()
}

/// The beginning of a text, on one line and without what could move a terminal's cursor.
pub(crate) fn short(text: &str, most: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    // Nor what turns the direction of a line or stands in it unseen.
    let unseen = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}');
    let plain = words.join(" ");
    let plain: String = plain
        .chars()
        .filter(|c| !c.is_control() && !unseen(*c))
        .collect();
    match plain.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", &plain[..end]),
        None => plain,
    }
}

/// How many of these sizes, from the first on, fit into `room`. The first is always taken: [`told`]
/// has made it fit.
pub fn fitting(sizes: impl Iterator<Item = usize>, room: usize) -> usize {
    let mut used = 0;
    let fits = |(n, size): &(usize, usize)| {
        used += size;
        *n == 0 || used <= room
    };
    sizes.enumerate().take_while(fits).count()
}

/// As many of these as an answer has room for, from the first on.
fn filled(all: impl Iterator<Item = Value>, room: usize) -> Vec<Value> {
    let mut all: Vec<_> = all.collect();
    // With the comma between two of them.
    all.truncate(fitting(
        all.iter().map(|one| one.to_string().len() + 1),
        room,
    ));
    all
}

/// A tool for an answer. One that is longer than the room alone comes without its texts, and says so.
fn told(tool: &Tool, room: usize) -> Value {
    let whole = json!(tool);
    let bytes = whole.to_string().len();
    // With the comma after it.
    if bytes < room {
        return whole;
    }
    json!({
        "remote": tool.remote, "name": short(&tool.name, LONGEST), "effect": tool.effect,
        "danger": tool.danger, "decision": tool.decision, "permitted": tool.permitted,
        "sha256": tool.sha256, "too_long": bytes,
    })
}

/// One page of the tools of one server.
pub(crate) fn page(tools: &[Tool], after: usize) -> (Vec<Value>, Option<usize>) {
    let rest = tools.iter().skip(after).map(|t| told(t, ROOM));
    let page = filled(rest, ROOM);
    let end = after.saturating_add(page.len());
    (page, (end < tools.len()).then_some(end))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Search {
    #[serde(default)]
    words: String,
    remote: Option<String>,
    /// Also what may not be called, with the reason.
    #[serde(default)]
    all: bool,
    #[serde(default)]
    after: usize,
}

/// How well a tool fits the words: each has to be in its id or its description, and one in the id counts
/// more.
fn fits(tool: &Tool, words: &[String]) -> Option<usize> {
    let (id, about) = (tool.id.to_lowercase(), tool.description.to_lowercase());
    words.iter().try_fold(0, |sum, word| match () {
        () if id.contains(word) => Some(sum + 2),
        () if about.contains(word) => Some(sum + 1),
        () => None,
    })
}

/// Search the tools of the joined servers. A server that does not answer is named, and the others are
/// told all the same.
pub(crate) fn search(hub: &mut Hub, servers: &[String], asked: &Search) -> Result<Value, String> {
    let one = asked.remote.as_ref().map(std::slice::from_ref);
    let (mut tools, mut unanswered, mut left_out) = (Vec::new(), Vec::new(), 0);
    for server in one.unwrap_or(servers) {
        match hub.tools(server) {
            Ok(all) => tools.extend(all),
            // The only one that was asked for: its error is the answer.
            Err(why) if one.is_some() => return Err(why),
            Err(why) => unanswered.push(json!({ "remote": server, "why": short(&why, SHORT) })),
        }
    }
    let words: Vec<_> = asked
        .words
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    let mut found = Vec::new();
    for tool in tools {
        if tool.name.len() > LONGEST {
            left_out += 1;
        } else if let Some(good) = fits(&tool, &words).filter(|_| asked.all || tool.permitted) {
            found.push((std::cmp::Reverse(good), tool));
        }
    }
    found.sort_by(|(a, one), (b, two)| (a, &one.id).cmp(&(b, &two.id)));
    let rest = found.iter().skip(asked.after).take(FOUND);
    let each = rest.map(|(_, t)| {
        json!({ "id": t.id, "remote": t.remote, "name": t.name, "about": short(&t.description, SHORT),
            "effect": t.effect, "decision": t.decision, "permitted": t.permitted })
    });
    let page = filled(each, ROOM / 2);
    let end = asked.after.saturating_add(page.len());
    Ok(json!({
        "tools": page, "found": found.len(), "next": (end < found.len()).then_some(end),
        "unanswered": unanswered, "left_out": left_out,
    }))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Chosen {
    tools: Vec<String>,
}

/// The whole contracts of a few tools, by their ids. All of them share the room.
pub(crate) fn contracts(hub: &mut Hub, asked: &Chosen) -> Result<Value, String> {
    if asked.tools.is_empty() || asked.tools.len() > AT_ONCE {
        return Err(format!("name between 1 and {AT_ONCE} tools"));
    }
    let mut known: BTreeMap<String, Vec<Tool>> = BTreeMap::new();
    let mut read = Vec::new();
    for id in &asked.tools {
        // No name of a server holds a slash, so the first one ends it.
        let Some((server, name)) = id.split_once('/') else {
            return Err(format!(
                "`{}` is no id; find_tools tells them, as server/tool",
                short(id, LONGEST)
            ));
        };
        if !known.contains_key(server) {
            known.insert(server.into(), hub.tools(server)?);
        }
        let tool = known[server].iter().find(|t| t.name == name);
        let tool =
            tool.ok_or_else(|| format!("{server} has no tool `{}`", short(name, LONGEST)))?;
        let mut one = told(tool, ROOM / asked.tools.len());
        if let Err(why) = tool.decided() {
            one["why"] = why.into();
        }
        read.push(one);
    }
    Ok(json!({ "tools": read }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: usize = 2 * ROOM;

    fn tool(name: &str, about: &str) -> Tool {
        Tool {
            id: format!("m/{name}"),
            remote: "m".into(),
            name: name.into(),
            description: about.into(),
            declared: Map::new(),
            effect: Effect::Read,
            danger: Danger::Low,
            decision: Decision::Approved,
            permitted: true,
            called: true,
            sha256: "ab".into(),
            input_schema: json!({ "type": "object" }),
            output_schema: Value::Null,
        }
    }

    #[test]
    fn a_tool_runs_only_as_it_was_approved() {
        let entry = |text: &str| -> RemoteMcp {
            toml::from_str(&format!("name = 'm'\nurl = 'http://x/mcp'\n{text}")).unwrap()
        };
        for (text, wanted) in [
            ("", Decision::Waits),
            ("approved = { t = 'AB' }", Decision::Approved),
            ("approved = { t = 'cd' }", Decision::Changed),
            ("approved = { other = 'ab' }", Decision::Waits),
            ("contract = 'x'", Decision::Approved),
            ("new_tools = 'run'", Decision::Unasked),
            ("new_tools = 'wait'", Decision::Waits),
            // A wider word opens no tool that is not what was approved.
            ("contract = 'x'\napproved = { t = 'cd' }", Decision::Changed),
            (
                "new_tools = 'run'\napproved = { t = 'cd' }",
                Decision::Changed,
            ),
        ] {
            let said = Decision::of(&entry(text), "t", "ab");
            assert_eq!(said, wanted, "{text}");
            let shut = [Decision::Waits, Decision::Changed].contains(&wanted);
            assert_eq!(said.open(), !shut, "{text}");
        }
        let own = RemoteMcp {
            url: "local:nmap".into(),
            ..RemoteMcp::default()
        };
        assert_eq!(Decision::of(&own, "t", "ab"), Decision::Own);
    }

    #[test]
    fn the_hash_holds_the_tool_its_effect_and_who_publishes_it() {
        let entry = |url: &str, command: &[&str]| RemoteMcp {
            url: url.into(),
            command: command.iter().map(|w| w.to_string()).collect(),
            ..RemoteMcp::default()
        };
        let (here, says) = (entry("http://a/mcp", &[]), json!({ "name": "t" }));
        let first = seal(&here, &json!("s"), Effect::Read, &says);
        for other in [
            seal(
                &entry("http://b/mcp", &[]),
                &json!("s"),
                Effect::Read,
                &says,
            ),
            seal(&here, &json!("z"), Effect::Read, &says),
            seal(&here, &json!("s"), Effect::Change, &says),
            seal(
                &here,
                &json!("s"),
                Effect::Read,
                &json!({ "name": "t", "title": "" }),
            ),
            seal(&entry("", &["p"]), &json!("s"), Effect::Read, &says),
        ] {
            assert_ne!(first, other);
        }
        // Which program it is stays with the operator, also as a hash.
        let program = |words: &[&str]| seal(&entry("", words), &json!("s"), Effect::Read, &says);
        assert_eq!(program(&["p", "--key=1"]), program(&["q"]));
    }

    #[test]
    fn pages_are_bounded_and_miss_nothing() {
        let mut tools: Vec<_> = (0..700)
            .map(|n| tool(&format!("t{n}"), &"x".repeat(n)))
            .collect();
        tools[3] = tool("t3", &"y".repeat(LONG));
        let (mut after, mut seen) = (Some(0), Vec::new());
        while let Some(from) = after {
            let (page, next) = page(&tools, from);
            assert!(json!(page).to_string().len() <= ROOM + 2);
            assert!(next.is_none_or(|n| n > from));
            seen.extend(page.iter().map(|t| t["name"].as_str().unwrap().to_string()));
            after = next;
            if let Some(long) = page.iter().find(|t| t["name"] == "t3") {
                assert!(long["too_long"].as_u64().unwrap() > LONG as u64);
                assert!(long["description"].is_null());
            }
        }
        let all: Vec<_> = tools.iter().map(|t| t.name.clone()).collect();
        assert_eq!(seen, all);
        assert_eq!(page(&tools, 5000), (vec![], None));
        assert_eq!(page(&[], 0), (vec![], None));
    }

    #[test]
    fn what_is_printed_for_a_decision_is_one_line_a_tool() {
        let tricky = tool("a \"b\"", "Reads.\n\"other\" = \"00\"\u{1b}[2J\u{202e}end");
        let lines = to_approve(&[json!(tricky)]);
        assert_eq!(
            lines,
            "# approved, read: Reads. \"other\" = \"00\"[2Jend\n# {\"declared\":{},\"inputSchema\":{\"type\":\"object\"},\"outputSchema\":null}\n\"a \\\"b\\\"\" = \"ab\"\n"
        );
        let read: BTreeMap<String, String> = toml::from_str(&lines).unwrap();
        assert_eq!(read, BTreeMap::from([("a \"b\"".into(), "ab".into())]));
        assert_eq!(short(&"ž".repeat(200), 3), "žžž…");
        let unseen = "a\u{200b}b\u{200f}c\u{2028}d\u{202e}e\u{2060}f\u{2069}g";
        assert_eq!(short(unseen, 99), "abc defg");
        // The whole text is there, and what cannot be shown whole gets no line to paste.
        let end = format!("{} at the end", "x ".repeat(SHORT));
        assert!(to_approve(&[json!(tool("t", &end))]).contains("at the end"));
        let long = told(&tool("long", &"y".repeat(LONG)), ROOM);
        for (one, why) in [
            (long, "bytes"),
            (json!(tool("sc\u{200b}an", "")), "not seen"),
        ] {
            let lines = to_approve(&[one]);
            assert!(lines.starts_with("# No line for "), "{lines}");
            assert!(lines.contains(why), "{lines}");
            assert_eq!(lines.lines().count(), 1, "{lines}");
        }
    }

    #[test]
    fn each_word_has_to_fit_and_the_name_counts_more() {
        let one = tool("Spectrum", "Shows the band");
        let fits = |words: &[&str]| {
            let words: Vec<_> = words.iter().map(|w| w.to_string()).collect();
            super::fits(&one, &words)
        };
        assert_eq!(fits(&[]), Some(0));
        assert_eq!(fits(&["spectrum"]), Some(2));
        assert_eq!(fits(&["band", "spec"]), Some(3));
        assert_eq!(fits(&["band", "none"]), None);
    }
}
