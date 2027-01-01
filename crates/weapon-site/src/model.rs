//! The words of the site: a TOML tree whose every text names both languages.

use crate::project::s;
use crate::LANGS;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use toml::Value as Toml;

/// Keys whose plain string is no text a reader reads.
const RAW: [&str; 34] = [
    "example",
    "lang",
    "role",
    "edges",
    "venue",
    "gone",
    "href",
    "id",
    "code",
    "kind",
    "to",
    "scans",
    "limits",
    "later",
    "optional",
    "topic",
    "lab",
    "preset",
    "sources",
    "formula",
    "work",
    "by",
    "status",
    "modelled",
    "category",
    "audience",
    "capabilities",
    "applications",
    "use_cases",
    "services",
    "requires",
    "pack",
    "access",
    "after",
];
/// A term that is the same in both languages is a name, not a sentence.
const SAME_MAX_WORDS: usize = 4;

/// One resolved tree per language, in the order of `LANGS`, and the shared terms.
#[derive(Debug)]
pub struct Words {
    pub by_lang: [Value; 2],
    pub same: Vec<String>,
}

/// The words of the site with the English of each operation and route, which the code alone holds:
/// the OpenAPI document tells it. The words hold the Czech of each and of nothing else, and in `of`
/// the mark of the English it was made from, so that a Czech text left behind stops the build. The
/// requests of a socket are the document's list, `{requests}` in the Czech.
pub fn with_routes(text: &str, openapi: &Value) -> Result<String, String> {
    let mut tree: toml::Table = text.parse().map_err(|e| format!("i18n: {e}"))?;
    let mut faults = Vec::new();
    let mut operations = BTreeMap::new();
    let mut routes = BTreeMap::new();
    for (path, how) in openapi["paths"].as_object().into_iter().flatten() {
        let method = how.get("get").unwrap_or(&how["post"]);
        let requests = method["x-requests"].as_array().into_iter().flatten();
        let requests: Vec<&str> = requests.filter_map(Value::as_str).collect();
        let told = (s(method, "summary"), requests.join(", "));
        match method["x-effect"].is_string() {
            true => operations.insert(&path[1..], told),
            false => routes.insert(path.as_str(), told),
        };
    }
    for (at, mut english) in [("labs.console.asks", operations), ("api.asks", routes)] {
        fn below<'a>(t: &'a mut toml::Table, key: &str) -> Option<&'a mut toml::Table> {
            t.get_mut(key)?.as_table_mut()
        }
        // Words without such a table are not those of the whole site.
        let Some(asks) = at.split('.').try_fold(&mut tree, below) else {
            continue;
        };
        for (name, own) in asks.iter_mut() {
            let own = own.as_table_mut().ok_or(format!("{at}.{name}: no table"))?;
            let about = english.remove(name.as_str());
            let (about, requests) =
                about.ok_or(format!("{at}.{name}: weapon has none of this name"))?;
            if own.insert("en".into(), about.into()).is_some() {
                return Err(format!("{at}.{name}: its English stands in the code"));
            }
            // A new request changes both texts by itself, so it leaves the mark as it is.
            let mut source = about.to_string();
            let mut cs = own
                .get("cs")
                .and_then(Toml::as_str)
                .unwrap_or("")
                .to_string();
            if !requests.is_empty() {
                if !cs.contains(REQUESTS) {
                    faults.push(format!(
                        "{at}.{name}: its Czech types the requests, not {REQUESTS}"
                    ));
                }
                source = source.replace(&requests, REQUESTS);
                cs = cs.replace(REQUESTS, &requests);
                own.insert("cs".into(), cs.clone().into());
            }
            let of = mark(&source);
            if own.remove("of") != Some(Toml::String(of.clone())) {
                faults.push(format!(
                    "{at}.{name}: the Czech was not made from this English; read both, then write of = \"{of}\"\n    en: {about}\n    cs: {cs}"
                ));
            }
        }
        if let Some(name) = english.keys().next() {
            return Err(format!("{at}: `{name}` has no Czech"));
        }
    }
    match faults.is_empty() {
        true => Ok(tree.to_string()),
        false => Err(format!("i18n/site.toml:\n  {}", faults.join("\n  "))),
    }
}

/// The words of the capabilities with the English of each that its own file holds, in its first comment. The
/// words hold the Czech of it, and in `of` the mark of the English it was made from. A server of somebody
/// else has no such file here, so both its languages stand in the words.
pub fn with_comments(text: &str, caps: &Value) -> Result<String, String> {
    let mut tree: toml::Table = text.parse().map_err(|e| format!("i18n: {e}"))?;
    let mut faults = Vec::new();
    let caps = caps.as_array().into_iter().flatten();
    let said: BTreeMap<&str, &str> = caps
        .filter_map(|c| Some((s(c, "id"), c["untrusted_text"].as_str()?)))
        .collect();
    let about = tree.get_mut("about").and_then(Toml::as_table_mut);
    for (id, own) in about.into_iter().flat_map(|t| t.iter_mut()) {
        let Some(own) = own.as_table_mut() else {
            continue;
        };
        let known = said.get(id.as_str());
        match (known, own.contains_key("en")) {
            (None, true) => continue,
            (Some(_), true) => faults.push(format!(
                "about.{id}: its English stands in the first comment of its file"
            )),
            (None, false) => faults.push(format!(
                "about.{id}: its file says nothing of itself in a first comment"
            )),
            (Some(en), false) => {
                own.insert("en".into(), (*en).into());
                let of = mark(en);
                if own.remove("of") != Some(Toml::String(of.clone())) {
                    let cs = own.get("cs").and_then(Toml::as_str).unwrap_or("");
                    faults.push(format!("about.{id}: the Czech was not made from this English; read both, then write of = \"{of}\"\n    en: {en}\n    cs: {cs}"));
                }
            }
        }
    }
    match faults.is_empty() {
        true => Ok(tree.to_string()),
        false => Err(format!(
            "i18n/capabilities.toml:\n  {}",
            faults.join("\n  ")
        )),
    }
}

const REQUESTS: &str = "{requests}";

/// The first eight digits of a text's SHA-256: enough to see that it changed.
fn mark(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest[..4]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Read a TOML document, or answer every text that is not whole.
pub fn load(text: &str) -> Result<Words, String> {
    let tree: toml::Table = text.parse().map_err(|e| format!("i18n: {e}"))?;
    let mut faults = Vec::new();
    let mut same = Vec::new();
    let by_lang = resolve(&Toml::Table(tree), "", &mut same, &mut faults);
    if faults.is_empty() {
        Ok(Words { by_lang, same })
    } else {
        Err(format!("i18n is not whole:\n  {}", faults.join("\n  ")))
    }
}

fn resolve(
    value: &Toml,
    path: &str,
    same: &mut Vec<String>,
    faults: &mut Vec<String>,
) -> [Value; 2] {
    match value {
        Toml::Table(t) if t.contains_key("same") => {
            let term = t["same"].as_str().unwrap_or_default().trim();
            if t.len() > 1 || term.is_empty() || term.split_whitespace().count() > SAME_MAX_WORDS {
                faults.push(format!(
                    "{path}: `same` is for one term of at most {SAME_MAX_WORDS} words"
                ));
            }
            same.push(term.into());
            [term.into(), term.into()]
        }
        Toml::Table(t) if LANGS.iter().any(|(l, _)| t.contains_key(*l)) => pair(t, path, faults),
        Toml::Table(t) => {
            let mut out = [Map::new(), Map::new()];
            for (key, inner) in t {
                let at = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                let raw = raw(inner).filter(|_| RAW.contains(&key.as_str()));
                let [en, cs] = match raw {
                    Some(raw) => [raw.clone(), raw],
                    None => resolve(inner, &at, same, faults),
                };
                out[0].insert(key.clone(), en);
                out[1].insert(key.clone(), cs);
            }
            out.map(Value::Object)
        }
        Toml::Array(items) => {
            let mut out = [Vec::new(), Vec::new()];
            for (i, inner) in items.iter().enumerate() {
                let [en, cs] = resolve(inner, &format!("{path}[{i}]"), same, faults);
                out[0].push(en);
                out[1].push(cs);
            }
            out.map(Value::Array)
        }
        _ => {
            faults.push(format!("{path}: a text needs {{ en = …, cs = … }}"));
            [Value::Null, Value::Null]
        }
    }
}

fn pair(t: &toml::Table, path: &str, faults: &mut Vec<String>) -> [Value; 2] {
    let said = LANGS.map(|(l, _)| t.get(l).and_then(Toml::as_str).unwrap_or_default().trim());
    for ((lang, _), text) in LANGS.iter().zip(said) {
        if text.is_empty() {
            faults.push(format!("{path}: no text in `{lang}`"));
        }
    }
    if t.len() > LANGS.len() {
        faults.push(format!("{path}: only `en` and `cs` belong here"));
    }
    if said[0] == said[1] && !said[0].is_empty() {
        faults.push(format!(
            "{path}: both languages say the same; translate it or use `same`"
        ));
    }
    said.map(Value::from)
}

/// A plain string, or a list of them; a pair of texts under the same key is still a pair.
fn raw(value: &Toml) -> Option<Value> {
    match value {
        Toml::Array(items) => items.iter().map(raw).collect(),
        Toml::Boolean(yes) => Some((*yes).into()),
        other => other.as_str().map(Value::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_english_of_a_route_comes_from_the_code() {
        let api = |call: &str, live: &str, requests: &[&str]| {
            json!({ "paths": {
                "/call": { "post": { "summary": call, "x-effect": "change" } },
                "/live": { "get": { "summary": live, "x-requests": requests } },
            } })
        };
        let now = api("Call a tool", "A socket: run, stop", &["run", "stop"]);
        let told = |asks: &str, routes: &str, api: &Value| {
            let text = format!("[labs.console.asks]\n{asks}\n[api.asks]\n{routes}");
            with_routes(&text, api)
        };
        assert_eq!(mark("abc"), "ba7816bf");
        let of = [mark("Call a tool"), mark("A socket: {requests}")];
        let call = &format!("call = {{ cs = 'Volá', of = '{}' }}", of[0]);
        let live = &format!(
            "'/live' = {{ cs = 'Soket: {{requests}}', of = '{}' }}",
            of[1]
        );
        let [en, cs] = load(&told(call, live, &now).unwrap()).unwrap().by_lang;
        assert_eq!(en["labs"]["console"]["asks"]["call"], "Call a tool");
        assert_eq!(cs["labs"]["console"]["asks"]["call"], "Volá");
        assert_eq!(en["api"]["asks"]["/live"], "A socket: run, stop");
        assert_eq!(cs["api"]["asks"]["/live"], "Soket: run, stop");

        // One more request reaches the Czech by itself.
        let more = api(
            "Call a tool",
            "A socket: run, stop, open",
            &["run", "stop", "open"],
        );
        let [_, cs] = load(&told(call, live, &more).unwrap()).unwrap().by_lang;
        assert_eq!(cs["api"]["asks"]["/live"], "Soket: run, stop, open");

        // English that moved on is refused with both texts, and every one of them is told.
        let moved = api("Call one tool", "The socket: run, stop", &["run", "stop"]);
        let said = told(call, live, &moved).unwrap_err();
        for part in [
            "asks.call: the Czech",
            "en: Call one tool",
            "cs: Volá",
            "cs: Soket: run, stop",
        ] {
            assert!(said.contains(part), "{part} in {said}");
        }
        let right = format!("of = \"{}\"", mark("Call one tool"));
        assert!(said.contains(&right), "{said}");

        for (asks, routes, why) in [
            (
                "call = { en = 'Call', cs = 'Volá' }",
                live.as_str(),
                "its English stands in the code",
            ),
            (
                "call = { cs = 'Volá' }",
                live,
                "asks.call: the Czech was not made",
            ),
            ("live = { cs = 'x' }", live, "live: weapon has none"),
            ("call = 'Volá'", live, "no table"),
            ("", live, "labs.console.asks: `call` has no Czech"),
            (call, "", "api.asks: `/live` has no Czech"),
            (
                call,
                "'/live' = { cs = 'Soket: run, stop' }",
                "/live: its Czech types the requests",
            ),
        ] {
            let said = told(asks, routes, &now).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
        // Words without these tables have nothing to take, and what is no TOML is told.
        assert_eq!(with_routes("a = 1", &now).unwrap(), "a = 1\n");
        assert!(with_routes("a = ", &now).is_err());
    }

    #[test]
    fn a_whole_tree_resolves_per_language() {
        let words = load(
            "[a]\nt = { en = \"Hi\", cs = \"Ahoj\" }\nn = { same = \"MCP\" }\nhref = \"#a\"\n\
             to = [\"x\"]\n[[a.l]]\nt = { en = \"One\", cs = \"Jedna\" }",
        )
        .unwrap();
        assert_eq!(words.by_lang[0]["a"]["t"], "Hi");
        assert_eq!(words.by_lang[1]["a"]["t"], "Ahoj");
        assert_eq!(words.by_lang[1]["a"]["l"][0]["t"], "Jedna");
        assert_eq!(words.by_lang[1]["a"]["n"], "MCP");
        assert_eq!(words.by_lang[1]["a"]["to"][0], "x");
        assert_eq!(words.by_lang[0]["a"]["href"], "#a");
        assert_eq!(words.same, ["MCP"]);
        let words = load("kind = { en = \"Kind\", cs = \"Druh\" }").unwrap();
        assert_eq!(words.by_lang[1]["kind"], "Druh");
    }

    #[test]
    fn a_text_in_one_language_is_refused_by_its_path() {
        for (text, why) in [
            ("[a]\nt = { en = \"Hi\" }", "a.t: no text in `cs`"),
            ("[a]\nt = { cs = \"Ahoj\" }", "a.t: no text in `en`"),
            (
                "[a]\nt = { en = \"Hi\", cs = \" \" }",
                "a.t: no text in `cs`",
            ),
            ("[a]\nt = \"Hi\"", "a.t: a text needs"),
            ("a = [\"Hi\"]", "a[0]: a text needs"),
            ("a = true", "a: a text needs"),
            (
                "t = { en = \"Hi\", cs = \"Hi\" }",
                "both languages say the same",
            ),
            (
                "t = { en = \"Hi\", cs = \"Ahoj\", de = \"Hallo\" }",
                "only `en` and `cs`",
            ),
            (
                "t = { same = \"this is a whole sentence\" }",
                "at most 4 words",
            ),
            ("t = { same = \"\" }", "at most 4 words"),
            ("t = { same = \"MCP\", en = \"x\" }", "at most 4 words"),
            ("t = ", "i18n: "),
        ] {
            let said = load(text).unwrap_err();
            assert!(said.contains(why), "{text}: {said}");
        }
    }

    #[test]
    fn the_english_of_a_capability_is_the_comment_of_its_file() {
        let caps = json!([{ "id": "a", "untrusted_text": "Runs a." }, { "id": "server" }]);
        let told = |about: &str| with_comments(&format!("[about]\n{about}\n[about.near]"), &caps);
        let of = mark("Runs a.");
        let right = format!("a = {{ cs = 'Spustí a.', of = '{of}' }}");
        let whole = format!("{right}\nserver = {{ en = 'A server', cs = 'Server' }}\nsame = 1");
        let read: toml::Table = with_comments(&format!("[about]\n{whole}"), &caps)
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(read["about"]["a"]["en"].as_str(), Some("Runs a."));
        for (about, why) in [
            (
                "a = { cs = 'Spustí a.', of = '00000000' }",
                "was not made from this English",
            ),
            ("a = { of = '00000000' }", "was not made from this English"),
            (
                "a = { en = 'Runs a.', cs = 'Spustí a.' }",
                "stands in the first comment",
            ),
            ("server = { cs = 'Server' }", "says nothing of itself"),
        ] {
            let said = told(about).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
        assert!(with_comments("no toml", &caps).is_err());
    }
}
