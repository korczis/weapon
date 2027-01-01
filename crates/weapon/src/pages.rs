//! The pages this server carries, in English or Czech: `/editor` for Rhai scripts and `/console`
//! for operations, scans and what two of them say together.
//!
//! One shell (`assets/page.html`) holds them all. The scripts, the styles and the words are the
//! site's own or derived from it by `scripts/editor-build.mjs` and committed, so the crate builds
//! without Node.

use std::collections::HashMap;

use axum::extract::{Path, Query};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};
use weapon_cases::report::Language;

const SHELL: &str = include_str!("../assets/page.html");
const DATA: &str = include_str!("../assets/editor-data.json");
/// The name of the product and the switch of light and dark, as the site's own header has them.
const BRAND: &str = include_str!("../../../site/templates/partials/brand.html");
const THEME: &str = include_str!("../../../site/templates/partials/theme-button.html");

pub(crate) struct Page {
    pub path: &'static str,
    /// What it is for, in the OpenAPI document and in the list of surfaces.
    pub about: &'static str,
    /// The page's words in the data, by language.
    words: &'static str,
    /// The attributes of the element its script fills.
    mount: &'static str,
    script: &'static str,
}

const EDITOR: Page = Page {
    path: "/editor",
    about: "The Rhai editor, a page that talks to /live",
    words: "editor",
    mount: "data-rhai-editor data-own data-codemirror=\"/editor/codemirror.js\"",
    script: "editor.js",
};
const CONSOLE: Page = Page {
    path: "/console",
    about: "Operations as forms, scans planned and followed, two scans compared, cases with their evidence and report; a page over the operations and /live",
    words: "console",
    mount: "data-console data-api=\"/swagger\" class=\"grid min-w-0 gap-4\"",
    script: "console.js",
};
pub(crate) const PAGES: [Page; 2] = [EDITOR, CONSOLE];

const JS: &str = "text/javascript";
const FILES: [(&str, &str, &str); 13] = [
    (
        "parts.js",
        JS,
        include_str!("../../../site/static/assets/parts.js"),
    ),
    (
        "icon.svg",
        "image/svg+xml",
        include_str!("../../../site/static/assets/icon.svg"),
    ),
    (
        "shared.js",
        JS,
        include_str!("../../../site/static/assets/shared.js"),
    ),
    (
        "live.js",
        JS,
        include_str!("../../../site/static/assets/live.js"),
    ),
    (
        "editor.js",
        JS,
        include_str!("../../../site/static/assets/editor.js"),
    ),
    (
        "graph.js",
        JS,
        include_str!("../../../site/static/assets/graph.js"),
    ),
    ("console.js", JS, include_str!("../assets/console.js")),
    ("desk.js", JS, include_str!("../assets/desk.js")),
    ("webmcp.js", JS, include_str!("../assets/webmcp.js")),
    ("codemirror.js", JS, include_str!("../assets/codemirror.js")),
    ("cytoscape.js", JS, include_str!("../assets/cytoscape.js")),
    ("elk.js", JS, include_str!("../assets/elk.js")),
    (
        "editor.css",
        "text/css",
        include_str!("../assets/editor.css"),
    ),
];

/// No other page may frame these and steer a reader's clicks, and they load and ask only their
/// own server: `'self'` covers its WebSocket too.
const POLICY: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
                      connect-src 'self'; frame-ancestors 'none'; base-uri 'none'";

type Asked = Query<HashMap<String, String>>;

pub(crate) async fn editor(Query(asked): Asked) -> Response {
    show(&EDITOR, &asked)
}

pub(crate) async fn console(Query(asked): Asked) -> Response {
    show(&CONSOLE, &asked)
}

/// What stands between backticks is a command, on the page as in the terminal.
fn coded(text: &str) -> String {
    let parts = text.split('`').enumerate();
    let part = |(i, part): (usize, &str)| match i % 2 {
        1 => format!("<code>{part}</code>"),
        _ => part.to_string(),
    };
    parts.map(part).collect()
}

fn show(page: &Page, asked: &HashMap<String, String>) -> Response {
    let czech = asked.get("lang").is_some_and(|l| l == "cs");
    let (lang, other) = if czech { ("cs", "en") } else { ("en", "cs") };
    let data: Value = serde_json::from_str(DATA).unwrap_or_default();
    let text = |of: &str, key: &str| data[of][lang][key].as_str().unwrap_or_default().to_string();
    let link = |to: &Page| {
        let here = if to.path == page.path {
            " aria-current=\"page\""
        } else {
            ""
        };
        let (path, name) = (to.path, text(to.words, "link"));
        format!("<a class=\"pickable inline-flex min-h-11 items-center px-3\" href=\"{path}?lang={lang}\"{here}>{name}</a>")
    };
    let mut words = data[page.words][lang].clone();
    if page.path == CONSOLE.path {
        // A case reads on the page as in its report: the words are those of weapon-cases.
        let language = if czech { Language::Cs } else { Language::En };
        words["case"] = weapon_cases::report::words(language);
    }
    let own = json!({ "lang": lang, "words": words, "examples": data["examples"] });
    let html = SHELL
        .replace("{brand}", BRAND.trim_end())
        .replace("{theme_button}", THEME.trim_end())
        .replace("{home}", &format!("{}?lang={lang}", CONSOLE.path))
        .replace("{home_label}", &text("console", "home"))
        .replace("{icon}", "/editor/icon.svg")
        .replace("{theme}", &text("console", "theme"))
        .replace("{lang}", lang)
        .replace("{other}", other)
        .replace("{path}", page.path)
        .replace("{mount}", page.mount)
        .replace("{script}", page.script)
        .replace("{links}", &PAGES.iter().map(link).collect::<String>())
        .replace("{pages}", &text("console", "pages"))
        .replace("{title}", &text(page.words, "title"))
        .replace("{about}", &text(page.words, "about"))
        .replace("{no_script}", &coded(&text(page.words, "no_script")))
        .replace("{other_lang}", &text("editor", "other_lang"))
        // `<` inside a JSON string must not end the script element.
        .replace("{data}", &own.to_string().replace('<', "\\u003c"));
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (header::CONTENT_SECURITY_POLICY, POLICY),
    ];
    (headers, html).into_response()
}

pub(crate) async fn file(Path(name): Path<String>) -> Response {
    match FILES.iter().find(|(file, _, _)| *file == name) {
        Some((_, kind, text)) => ([(header::CONTENT_TYPE, *kind)], *text).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn text(answer: Response) -> String {
        let bytes = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
        String::from_utf8(bytes.unwrap().to_vec()).unwrap()
    }

    /// The page of each kind, and the words it was given.
    async fn shown(page: &Page, lang: &str) -> (String, Value) {
        let asked = Query(HashMap::from([("lang".to_string(), lang.to_string())]));
        let answer = match page.words {
            "editor" => editor(asked).await,
            _ => console(asked).await,
        };
        let policy = answer.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(policy.contains("frame-ancestors 'none'"));
        assert!(policy.contains("connect-src 'self';"));
        let html = text(answer).await;
        let data = html.split("data-page-data>").nth(1).unwrap();
        let data = serde_json::from_str(data.split("</script>").next().unwrap()).unwrap();
        (html, data)
    }

    #[tokio::test]
    async fn every_page_is_whole_in_both_languages() {
        for (page, lang) in PAGES.iter().flat_map(|p| [(p, "en"), (p, "cs")]) {
            let (html, data) = shown(page, lang).await;
            assert!(html.contains(&format!("<html lang=\"{lang}\"")));
            assert_eq!(html.matches("aria-current").count(), 1);
            let shell = html.split("data-page-data>").next().unwrap();
            assert!(!shell.contains(['{', '}']), "{shell}");
            // The logo stands beside the name it shows, so its own text is empty on purpose.
            assert!(!shell.replace(" alt=\"\"", "").contains("\"\""), "{shell}");
            for link in shell.split("<a ").skip(1) {
                let mut parts = link.split("</a>").next().unwrap().split('<');
                let said =
                    parts.any(|part| part.split('>').nth(1).is_some_and(|text| !text.is_empty()));
                assert!(said, "a link without a text: {link}");
            }
            assert_eq!(data["lang"], lang);
        }
    }

    #[tokio::test]
    async fn functions_operations_and_their_fields_have_words() {
        for lang in ["en", "cs"] {
            let (_, data) = shown(&EDITOR, lang).await;
            for f in weapon_core::rhai_engine::FUNCTIONS {
                let about = &data["words"]["functions"][f.name];
                assert!(about.is_string(), "{lang}: no words for {}", f.name);
            }
            let (_, data) = shown(&CONSOLE, lang).await;
            let words = &data["words"];
            let mut lacking = vec![];
            for o in &weapon_core::operations::OPERATIONS {
                assert!(words["asks"][o.name].is_string(), "{lang} {}", o.name);
                let effect = json!(o.effect);
                assert!(words["effects"][effect.as_str().unwrap()].is_string());
                let mut left = vec![(o.input)()];
                while let Some(schema) = left.pop() {
                    for (name, inner) in schema["properties"].as_object().into_iter().flatten() {
                        // A frame around fields has a label and needs no explanation.
                        let group = inner["properties"].is_object();
                        for kind in ["labels", "fields"].iter().take(2 - usize::from(group)) {
                            let own = &words[kind][format!("{}_{name}", o.name)];
                            let known = own.is_string() || words[kind][name].is_string();
                            lacking
                                .extend((!known).then_some(format!("{}.{name}: {kind}", o.name)));
                        }
                        left.push(inner.clone());
                    }
                }
            }
            assert_eq!(lacking, Vec::<String>::new(), "{lang}: no words");
        }
    }

    /// The page shows the raw word where it has none of its own, so nothing fails there: a word that
    /// is missing is found here, from what the server really answers.
    #[tokio::test]
    async fn states_ends_engagements_and_facts_have_words() {
        use weapon_core::config::Progress;
        use weapon_core::{audit::Audit, engagement::Planned, operations::Desk, Config};
        let mut facts = vec![
            json!(Progress::default()),
            json!(Planned {
                steps: Vec::new(),
                ranges: vec![],
                ports: "80".into(),
                rate: 1.0,
                transmits: false,
                fingerprint: "f".into(),
            }),
        ];
        let dir = std::env::temp_dir().join(format!("weapon-words-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("engagement.toml");
        let mut engagements = vec![];
        for (path, year) in [("", ""), ("e", "no year"), ("e", "2001"), ("e", "2999")] {
            let grant = format!(
                "reference = 'r'\ntargets = ['192.0.2.0/24']\nports = '80'\nrate = 1\n\
                 seconds = 1\nexpires = '{year}-01-01T00:00:00Z'"
            );
            std::fs::write(&file, grant).unwrap();
            let mut cfg = Config::default();
            cfg.modes.introspect = true;
            if !path.is_empty() {
                cfg.engagement = file.clone();
            }
            let audit = Audit::new(dir.join("audit.jsonl"));
            let desk = Desk {
                cfg: &cfg,
                audit,
                caller: "test",
                gone: Default::default(),
                until: None,
            };
            let mut told = desk.run("engagement", json!({})).unwrap();
            let state = told.as_object_mut().unwrap().remove("state").unwrap();
            engagements.push(state.as_str().unwrap().to_string());
            facts.push(told);
        }
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(engagements, ["none", "invalid", "expired", "valid"]);
        // The scanner's own words for a job, as the example configuration and its contract have them.
        let open = ["queued", "running"];
        let over = ["succeeded", "failed", "cancelled", "interrupted"];
        let example = include_str!("../../../weapon.example.toml");
        assert!(example.contains(&format!("open = {open:?}")));
        for lang in ["en", "cs"] {
            let (_, data) = shown(&CONSOLE, lang).await;
            let lacks = |kind: &str, name: &str| {
                let word = data["words"][kind][name].as_str();
                assert!(word.is_some_and(|w| !w.is_empty()), "{lang} {kind}.{name}");
            };
            engagements.iter().for_each(|e| lacks("engagements", e));
            open.iter().chain(&over).for_each(|s| lacks("states", s));
            over.iter().for_each(|s| lacks("ends", s));
            let names = facts.iter().flat_map(|f| f.as_object().unwrap().keys());
            names.for_each(|name| lacks("facts", name));
        }
    }

    /// The page says a caveat in its own words, and each of them uses only what the caveat tells.
    #[tokio::test]
    async fn caveats_have_words_that_use_their_values() {
        use weapon_core::findings::{Caveat, Reason};
        for lang in ["en", "cs"] {
            let (_, data) = shown(&CONSOLE, lang).await;
            for reason in Reason::every() {
                let told = json!(Caveat::from(reason));
                let code = told["code"].as_str().unwrap();
                let words = data["words"]["caveat"][code].as_str();
                assert!(words.is_some(), "{lang}: no words for {code}");
                let words = words.unwrap();
                let named: Vec<_> = words.split('{').skip(1).collect();
                let named = named.iter().map(|rest| rest.split('}').next().unwrap());
                let named: Vec<_> = named.collect();
                let values = told["values"].as_object().unwrap();
                for name in &named {
                    let field = ["before", "after"].contains(name);
                    assert!(field || values.contains_key(*name), "{lang} {code}: {name}");
                }
                assert!(values.keys().all(|name| named.contains(&name.as_str())));
            }
        }
    }

    #[tokio::test]
    async fn its_files_are_served_and_no_others() {
        for (name, kind, _) in FILES {
            let answer = file(Path(name.into())).await;
            assert_eq!(answer.headers()[header::CONTENT_TYPE], kind);
            assert!(text(answer).await.len() > 200, "{name}");
        }
        let answer = file(Path("../app.rs".into())).await;
        assert_eq!(answer.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn every_example_runs() {
        use weapon_core::{audit::Audit, rhai_engine, Config, Registry};
        let data: Value = serde_json::from_str(DATA).unwrap();
        let examples = data["examples"].as_array().unwrap();
        assert!(examples.len() >= 4);
        let root = std::env::temp_dir().join(format!("weapon-examples-{}", std::process::id()));
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        std::fs::write(root.join("scripts/hello.sh"), "echo hello\n").unwrap();
        let cfg = Config {
            root: root.clone(),
            ..Config::default()
        };
        let reg = std::sync::Arc::new(Registry::discover(&cfg));
        for example in examples {
            let audit = Audit::new(root.join("audit.jsonl"));
            let script = example["script"].as_str().unwrap();
            let said = rhai_engine::run_script(
                &cfg,
                reg.clone(),
                audit,
                script,
                rhai_engine::By::new("test"),
            );
            assert!(said.is_ok(), "{}: {said:?}", example["name"]);
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
