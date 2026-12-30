//! Hand-built OpenAPI 3.0 document plus a Swagger UI page.
//!
//! Building the spec as JSON avoids a build-time asset download, so the crate
//! compiles offline and from a public registry without surprises.

use serde_json::{json, Value};
use weapon_core::operations::OPERATIONS;
use weapon_core::request::{Exec, Invoke, Request, Script};

use crate::live::REQUESTS;
use crate::pages::PAGES;

pub fn document(version: &str) -> Value {
    let kinds = weapon_core::capability::CapabilityKind::WORDS.map(|(word, _)| word);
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
        "paths": {
            "/healthz": {
                "get": { "summary": "Liveness probe", "responses": { "200": { "description": "ok" } } }
            },
            "/summary": {
                "get": {
                    "summary": "Active modes and, in introspect mode, counts per capability kind",
                    "responses": { "200": { "description": "summary", "content": { "application/json": {} } } }
                }
            },
            "/discover": {
                "post": {
                    "summary": "Re-run discovery and return the new capability count (introspect mode)",
                    "responses": { "200": { "description": "discovered" }, "403": { "description": "introspect mode is off" } }
                }
            },
            "/capabilities": {
                "get": {
                    "summary": "List capabilities (introspect mode)",
                    "parameters": [
                        { "name": "query", "in": "query", "schema": { "type": "string" }, "description": "substring over id/name/description" },
                        { "name": "kind", "in": "query", "schema": { "type": "string", "enum": kinds } },
                        { "name": "tag", "in": "query", "schema": { "type": "string" } }
                    ],
                    "responses": { "200": { "description": "array of capabilities" }, "400": { "description": "unknown kind" }, "403": { "description": "introspect mode is off" } }
                }
            },
            "/capabilities/{id}": {
                "get": {
                    "summary": "Describe one capability (introspect mode)",
                    "parameters": [ { "name": "id", "in": "path", "required": true, "schema": { "type": "string" } } ],
                    "responses": { "200": { "description": "capability" }, "403": { "description": "introspect mode is off" }, "404": { "description": "unknown id" } }
                }
            },
            "/invoke": {
                "post": {
                    "summary": "Invoke a capability (orchestrate mode); a recipe takes plain words only, any other needs exec mode and the header x-weapon-token",
                    "parameters": [ { "name": "X-Weapon-Token", "in": "header", "schema": { "type": "string" } } ],
                    "requestBody": { "required": true, "content": { "application/json": { "schema": Invoke::schema() } } },
                    "responses": { "200": { "description": "invocation result" }, "400": { "description": "disabled, not understood or failed; `error` says why" } }
                }
            },
            "/rhai": {
                "post": {
                    "summary": "Run a Rhai pipeline (orchestrate mode) within the bounds of [script] in the configuration, and only while the caller waits; its sh() needs the header x-weapon-token",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": Script::schema() } } },
                    "responses": { "200": { "description": "result is the script's value as text, printed the lines it printed; left_out counts those that did not fit" }, "400": { "description": "disabled or failed" } }
                }
            },
            "/rhai/check": {
                "post": {
                    "summary": "Say whether a Rhai script parses, without running it",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": Script::schema() } } },
                    "responses": { "200": { "description": "ok and diagnostics with message, line and column" }, "400": { "description": "not understood; `error` says why" } }
                }
            },
            "/rhai/functions": {
                "get": {
                    "summary": "The functions weapon gives to a Rhai script",
                    "responses": { "200": { "description": "array of name, signature and about" } }
                }
            },
            "/live": {
                "get": {
                    "summary": format!("WebSocket of the editor and the console: {}; one JSON object per text frame", REQUESTS.join(", ")),
                    "x-requests": REQUESTS,
                    "responses": {
                        "101": { "description": "switched to WebSocket; the first frame is `hello`, and `silence_ms` of each of its `scanners` is the longest time in milliseconds between two frames of a living follow" },
                        "403": { "description": "origin not in live_origins" },
                        "503": { "description": format!("{} sockets are open, the most a server keeps", crate::live::MOST) }
                    }
                }
            },
            "/exec": {
                "post": {
                    "summary": "Run a raw command (exec mode; requires X-Weapon-Token)",
                    "parameters": [ { "name": "X-Weapon-Token", "in": "header", "schema": { "type": "string" } } ],
                    "requestBody": { "required": true, "content": { "application/json": { "schema": Exec::schema() } } },
                    "responses": { "200": { "description": "exec result" }, "400": { "description": "not understood; `error` says why" }, "403": { "description": "disabled or bad token" } }
                }
            }
        }
    });
    for page in &PAGES {
        document["paths"][page.path] = json!({ "get": {
            "summary": page.about,
            "x-page": true,
            "parameters": [ { "name": "lang", "in": "query", "schema": { "type": "string", "enum": ["en", "cs"] } } ],
            "responses": { "200": { "description": "HTML" } }
        } });
    }
    for o in &OPERATIONS {
        let modes = o.needs.modes();
        let mut post = json!({
            "summary": o.about,
            "description": format!("Needs {} mode.", modes.join(" and ")),
            "x-effect": o.effect,
            "x-needs": o.needs,
            "requestBody": { "required": true, "content": { "application/json": { "schema": (o.input)() } } },
            "responses": { "200": { "description": "the answer" }, "400": { "description": "refused or failed; `error` says why" } }
        });
        if modes.contains(&"introspect") {
            post["responses"]["403"] = json!({ "description": "introspect mode is off" });
        }
        document["paths"][format!("/{}", o.name)]["post"] = post;
    }
    // What the door asks of every route: `door.rs` refuses all but a read without the token.
    let paths = document["paths"].as_object_mut().into_iter().flatten();
    for post in paths.filter_map(|(_, path)| path.get_mut("post")) {
        post["security"] = json!([{ "local": [] }]);
        post["responses"]["401"] = json!({ "description": "the local token is missing or wrong" });
    }
    document
}

/// Every address of the API but the operations, which a caller lists by themselves.
pub fn endpoints() -> Vec<String> {
    let document = document("");
    let paths = document["paths"].as_object().into_iter().flatten();
    let own = |path: &String| OPERATIONS.iter().any(|o| path[1..] == *o.name);
    let paths = paths.map(|(path, _)| path.clone()).filter(|p| !own(p));
    paths
        .chain(["/openapi.json", "/swagger"].map(String::from))
        .collect()
}

/// The answer of `/rhai/check` and of the MCP tool.
pub fn checked(script: &str) -> Value {
    let fault = weapon_core::rhai_engine::check(script);
    let diagnostics: Vec<_> = fault.into_iter().collect();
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
    use std::collections::BTreeSet;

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
        let documented: BTreeSet<_> = doc["paths"]
            .as_object()
            .unwrap()
            .iter()
            .flat_map(|(path, how)| how.as_object().unwrap().keys().map(move |m| told(m, path)))
            .collect();
        // Pages and the document itself describe no answer of the API.
        let pages = ["/", "/openapi.json", "/swagger", "/editor/{file}"].map(|p| told("get", p));
        let routes = routes(include_str!("http.rs"));
        let of_operations = OPERATIONS
            .iter()
            .map(|o| told("post", &format!("/{}", o.name)));
        let served: BTreeSet<_> = routes.into_iter().chain(of_operations).collect();
        let api: BTreeSet<_> = served
            .iter()
            .filter(|r| !pages.contains(r))
            .cloned()
            .collect();
        assert!(pages.iter().all(|p| served.contains(p)), "{served:?}");
        assert_eq!(documented, api, "documented and served");
    }

    fn told(method: &str, path: &str) -> String {
        format!("{method} {path}")
    }

    /// Each `.route("/path/:id", get(…))` of a router's source, as the document writes it.
    fn routes(source: &str) -> Vec<String> {
        let source = source.split("#[cfg(test)]").next().unwrap();
        // Only the loop over the operations makes its path; every other route writes it out.
        let written = source.split(".route(").skip(1).map(str::trim_start);
        let written = written.filter_map(|r| r.strip_prefix('"'));
        let route = |r: &str| {
            let (path, how) = r.split_once("\",").expect("a path, then its handler");
            let parts = path.split('/').map(|p| match p.strip_prefix(':') {
                Some(name) => format!("{{{name}}}"),
                None => p.to_string(),
            });
            let path = parts.collect::<Vec<_>>().join("/");
            told(how.trim().split('(').next().unwrap(), &path)
        };
        written.map(route).collect()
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
        assert_eq!(told.len(), all - OPERATIONS.len() + 2);
    }

    #[test]
    fn a_route_is_read_with_its_method() {
        let source = "x.route(\"/a/:id\", get(a)).route(\n\"/b\", post(b)).route(&c, d)\n";
        let source = format!("{source}#[cfg(test)].route(\"/t\", get(t))");
        assert_eq!(routes(&source), ["get /a/{id}", "post /b"]);
    }

    #[test]
    fn document_is_valid_shape() {
        let doc = document("0.1.0");
        assert_eq!(doc["openapi"], "3.0.3");
        assert_eq!(doc["info"]["version"], "0.1.0");
        assert!(doc["paths"]["/capabilities"].is_object());
        assert!(doc["paths"]["/invoke"]["post"].is_object());
        for o in &OPERATIONS {
            let post = &doc["paths"][format!("/{}", o.name)]["post"];
            assert_eq!(post["summary"], o.about);
            assert_eq!(post["x-needs"], json!(o.needs));
            let looks = o.needs.modes().contains(&"introspect");
            assert_eq!(post["responses"]["403"].is_object(), looks);
        }
    }
}
