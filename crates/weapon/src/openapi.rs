//! The OpenAPI 3.0 document, made from the table of `routes.rs`, plus a Swagger UI page.
//!
//! Building the spec as JSON avoids a build-time asset download, so the crate
//! compiles offline and from a public registry without surprises.

use std::collections::BTreeSet;

use serde_json::{json, Value};
use weapon_core::operations::OPERATIONS;

use crate::app::AppState;
use crate::routes;

pub fn document(version: &str) -> Value {
    let tools = crate::mcp::tool_defs();
    let tools: Vec<_> = tools.iter().map(|t| &t["name"]).collect();
    let mut document = json!({
        "openapi": "3.0.3",
        // The same operations over MCP, for a reader that lists them (the site does).
        "x-mcp-tools": tools,
        "info": {
            "title": "weapon",
            "version": version,
            "description": "Penetration testing tool: runs your scripts, recipes and Rhai pipelines over HTTP and logs every call.",
            "license": { "name": "MIT" }
        },
        "components": { "securitySchemes": { "local": {
            "type": "http", "scheme": "bearer",
            "description": "The server's local token. `weapon serve` makes one at each start and says where it is."
        } } },
        "paths": {}
    });
    for route in routes::all() {
        if let Some(words) = route.words {
            document["paths"][route.path][route.method] = words;
        }
    }
    document
}

/// Every address but this list and the operations, which a caller lists by themselves.
pub fn endpoints() -> Vec<String> {
    let own = |path: &String| path == "/" || OPERATIONS.iter().any(|o| path[1..] == *o.name);
    let paths = routes::all().into_iter().map(|r| r.path);
    let paths: BTreeSet<_> = paths.filter(|p| !own(p)).collect();
    paths.into_iter().collect()
}

/// The answer of `/rhai/check` and of the MCP tool.
pub async fn checked(state: &AppState, script: String) -> Value {
    let diagnostics = state.check(script).await;
    json!({ "ok": diagnostics.is_empty(), "diagnostics": diagnostics })
}

/// The page runs on the origin of this server, so what it loads from outside is one version, held to
/// its hash: a browser refuses a file that differs.
pub const SWAGGER_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>weapon — Swagger UI</title>
  <link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/swagger-ui-dist@5.36.0/swagger-ui.css"
    integrity="sha384-z/AtSaOHGn5MJ5auAHXUypohywlIWLBZo1jeGmhdpVIbCnFhxAH92cwdV41oyINc" crossorigin="anonymous">
</head>
<body>
  <div id="swagger-ui"></div>
  <script src="https://cdn.jsdelivr.net/npm/swagger-ui-dist@5.36.0/swagger-ui-bundle.js"
    integrity="sha384-fUpRgC19yPykTqzdrUbdAg8NTiu16NEKf9U12J+IJWCg8/1mEI8f2+PEIz60Wyd+" crossorigin="anonymous"></script>
  <script>
    window.ui = SwaggerUIBundle({ url: "/openapi.json", dom_id: "#swagger-ui" });
  </script>
</body>
</html>"##;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::REQUESTS;

    #[test]
    fn what_swagger_loads_from_outside_is_held_to_its_hash() {
        let outside: Vec<&str> = SWAGGER_HTML.split("https://").skip(1).collect();
        assert_eq!(outside.len(), 2);
        for file in outside {
            let tag = file.split('>').next().unwrap();
            assert!(tag.contains("integrity=\"sha384-") && tag.contains("crossorigin"));
            let version = tag.split('@').nth(1).unwrap().split('/').next().unwrap();
            assert_eq!(version.split('.').count(), 3);
        }
    }

    #[test]
    fn every_route_is_documented() {
        let doc = document("0.1.0");
        let told = |method: &str, path: &str| format!("{method} {path}");
        let paths = doc["paths"].as_object().unwrap().iter();
        let documented: BTreeSet<_> = paths
            .flat_map(|(path, how)| how.as_object().unwrap().keys().map(move |m| told(m, path)))
            .collect();
        let rows = routes::all();
        let api = rows.iter().filter(|r| r.words.is_some());
        let api: BTreeSet<_> = api.map(|r| told(r.method, &r.path)).collect();
        assert_eq!(documented, api, "documented and served");
    }

    #[test]
    fn every_request_of_live_is_named() {
        let text = include_str!("live.rs").split("\nuse ").next().unwrap();
        for word in REQUESTS {
            assert!(text.contains(&format!("//! | `{word}`")), "{word}");
        }
        let doc = document("0.1.0");
        let live = &doc["paths"]["/live"]["get"];
        assert_eq!(live["x-requests"], json!(REQUESTS));
        assert!(live["summary"].as_str().unwrap().contains("save, follow"));
        let told = |code: &str| live["responses"][code]["description"].to_string();
        assert!(told("101").contains("silence_ms"), "{live}");
        assert!(told("503").contains("64 "), "{live}");
    }

    #[test]
    fn the_endpoints_are_the_documented_ones() {
        let told = endpoints();
        for path in [
            "/discover",
            "/healthz",
            "/editor",
            "/console",
            "/openapi.json",
        ] {
            assert!(told.iter().any(|t| t == path), "{path}: {told:?}");
        }
        assert!(!told.iter().any(|t| t == "/scan"));
        let doc = document("0.1.0");
        let all = doc["paths"].as_object().unwrap().len();
        // And the three that are no answer of the API.
        assert_eq!(told.len(), all - OPERATIONS.len() + 3);
    }

    #[test]
    fn document_is_valid_shape() {
        let doc = document("0.1.0");
        assert_eq!(doc["openapi"], "3.0.3");
        assert_eq!(doc["info"]["version"], "0.1.0");
        assert!(doc["paths"]["/capabilities"].is_object());
        assert!(doc["paths"]["/invoke"]["post"].is_object());
        for o in OPERATIONS {
            let post = &doc["paths"][format!("/{}", o.name)]["post"];
            assert_eq!(post["summary"], o.about);
            assert_eq!(post["x-needs"], json!(o.needs));
            let looks = o.needs.modes().contains(&"introspect");
            let told = &post["responses"]["403"]["description"];
            assert_eq!(told == "introspect mode is off", looks, "{told}");
        }
    }

    /// What is refused before a route runs is told at each of them: the page of another origin everywhere,
    /// the missing token where something may change, and another content type where there is a body.
    #[test]
    fn the_refusals_before_a_route_are_told() {
        let doc = document("0.1.0");
        for (path, row) in doc["paths"].as_object().unwrap() {
            for (method, words) in row.as_object().unwrap() {
                let told = |code: &str| words["responses"][code]["description"].is_string();
                assert!(told("403"), "{method} {path}");
                assert_eq!(told("401"), method == "post", "{method} {path}");
                let body = words["requestBody"].is_object();
                assert_eq!(told("415"), body, "{method} {path}");
            }
        }
    }
}
