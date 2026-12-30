//! `/editor`: the Rhai editor as a page of this server, in English or Czech.
//!
//! The page, the script, the styles and the words are the site's own; the last three are derived
//! by `scripts/editor-build.mjs` and committed, so the crate builds without Node.

use std::collections::HashMap;

use axum::extract::{Path, Query};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::Value;

const PAGE: &str = include_str!("../assets/editor.html");
const DATA: &str = include_str!("../assets/editor-data.json");
const FILES: [(&str, &str, &str); 3] = [
    (
        "editor.js",
        "text/javascript",
        include_str!("../../../site/static/assets/editor.js"),
    ),
    (
        "codemirror.js",
        "text/javascript",
        include_str!("../assets/codemirror.js"),
    ),
    (
        "editor.css",
        "text/css",
        include_str!("../assets/editor.css"),
    ),
];

/// No other page may frame the editor and steer a reader's clicks, and it loads only its own.
const POLICY: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
                      connect-src ws: wss:; frame-ancestors 'none'; base-uri 'none'";

pub(crate) async fn page(Query(asked): Query<HashMap<String, String>>) -> Response {
    let czech = asked.get("lang").is_some_and(|l| l == "cs");
    let (lang, other) = if czech { ("cs", "en") } else { ("en", "cs") };
    let data: Value = serde_json::from_str(DATA).unwrap_or_default();
    let words = &data[lang];
    let own = serde_json::json!({ "words": words, "examples": data["examples"] });
    let text = |key: &str| words[key].as_str().unwrap_or_default().to_string();
    let html = PAGE
        .replace("{lang}", lang)
        .replace("{other}", other)
        .replace("{title}", &text("title"))
        .replace("{about}", &text("about"))
        .replace("{other_lang}", &text("other_lang"))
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

    #[tokio::test]
    async fn the_page_is_whole_in_both_languages() {
        for lang in ["en", "cs"] {
            let asked = HashMap::from([("lang".to_string(), lang.to_string())]);
            let answer = page(Query(asked)).await;
            assert!(answer.headers()[header::CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .contains("frame-ancestors 'none'"));
            let html = text(answer).await;
            assert!(html.contains(&format!("<html lang=\"{lang}\"")));
            for left in [
                "{lang}",
                "{other}",
                "{title}",
                "{about}",
                "{other_lang}",
                "{data}",
            ] {
                assert!(!html.contains(left), "{left}");
            }
            let data = html.split("data-editor-data>").nth(1).unwrap();
            let data: Value =
                serde_json::from_str(data.split("</script>").next().unwrap()).unwrap();
            for f in weapon_core::rhai_engine::FUNCTIONS {
                let about = &data["words"]["functions"][f.name];
                assert!(about.is_string(), "{lang}: no words for {}", f.name);
            }
        }
    }

    #[tokio::test]
    async fn its_files_are_served_and_no_others() {
        for (name, kind, _) in FILES {
            let answer = file(Path(name.into())).await;
            assert_eq!(answer.headers()[header::CONTENT_TYPE], kind);
            assert!(text(answer).await.len() > 500, "{name}");
        }
        let answer = file(Path("../app.rs".into())).await;
        assert_eq!(answer.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn every_example_runs() {
        use weapon_core::{audit::Audit, rhai_engine::run_script, Config, Registry};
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
        // What each of them says is asked in tests/examples.rs, on the command line.
        for example in examples {
            let audit = Audit::new(root.join("audit.jsonl"));
            let script = example["script"].as_str().unwrap();
            let said = run_script(&cfg, reg.clone(), audit, script, "test");
            assert!(said.is_ok(), "{}: {said:?}", example["name"]);
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
