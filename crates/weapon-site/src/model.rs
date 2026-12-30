//! The words of the site: a TOML tree whose every text names both languages.

use crate::project::s;
use crate::LANGS;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use toml::Value as Toml;

/// Keys whose plain string is no text a reader reads.
const RAW: [&str; 27] = [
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
    "optional",
    "topic",
    "lab",
    "preset",
    "sources",
    "formula",
    "work",
    "by",
    "status",
    "category",
    "audience",
    "capabilities",
    "applications",
    "use_cases",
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
/// the OpenAPI document tells it. The words hold the Czech of each and of nothing else.
pub fn with_routes(text: &str, openapi: &Value) -> Result<String, String> {
    let mut tree: toml::Table = text.parse().map_err(|e| format!("i18n: {e}"))?;
    let mut operations = BTreeMap::new();
    let mut routes = BTreeMap::new();
    for (path, how) in openapi["paths"].as_object().into_iter().flatten() {
        let method = how.get("get").unwrap_or(&how["post"]);
        let summary = s(method, "summary");
        match method["x-effect"].is_string() {
            true => operations.insert(&path[1..], summary),
            false => routes.insert(path.as_str(), summary),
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
            let about = about.ok_or(format!("{at}.{name}: weapon has none of this name"))?;
            if own.insert("en".into(), about.into()).is_some() {
                return Err(format!("{at}.{name}: its English stands in the code"));
            }
        }
        if let Some(name) = english.keys().next() {
            return Err(format!("{at}: `{name}` has no Czech"));
        }
    }
    Ok(tree.to_string())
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
        other => other.as_str().map(Value::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_english_of_a_route_comes_from_the_code() {
        let api = json!({ "paths": {
            "/call": { "post": { "summary": "Call a tool", "x-effect": "change" } },
            "/live": { "get": { "summary": "A socket" } },
        } });
        let told = |asks: &str, routes: &str| {
            let text = format!("[labs.console.asks]\n{asks}\n[api.asks]\n{routes}");
            with_routes(&text, &api)
        };
        let (call, live) = ("call = { cs = 'Volá' }", "'/live' = { cs = 'Soket' }");
        let words = load(&told(call, live).unwrap()).unwrap();
        let [en, cs] = words.by_lang;
        assert_eq!(en["labs"]["console"]["asks"]["call"], "Call a tool");
        assert_eq!(cs["labs"]["console"]["asks"]["call"], "Volá");
        assert_eq!(en["api"]["asks"]["/live"], "A socket");
        for (asks, routes, why) in [
            (
                "call = { en = 'Call', cs = 'Volá' }",
                live,
                "its English stands in the code",
            ),
            (
                "call = { cs = 'Volá' }\nlive = { cs = 'x' }",
                live,
                "live: weapon has none",
            ),
            ("call = 'Volá'", live, "no table"),
            ("", live, "labs.console.asks: `call` has no Czech"),
            (call, "", "api.asks: `/live` has no Czech"),
        ] {
            let said = told(asks, routes).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
        // Words without these tables have nothing to take, and what is no TOML is told.
        assert_eq!(with_routes("a = 1", &api).unwrap(), "a = 1\n");
        assert!(with_routes("a = ", &api).is_err());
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
}
