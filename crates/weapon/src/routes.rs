//! Every address of the server, once: its method, its path, what answers and what the OpenAPI
//! document says of it. The router, the document, the list at `/` and with them the site and the
//! gate of the features are made from this table, so a route cannot be served and not documented.
//!
//! `get` and `post` make a row, and each takes one handler for its one method: a second method is a
//! second row, with its own words.

use axum::extract::{Query, Request as Asked, State};
use axum::handler::Handler;
use axum::http::HeaderMap;
use axum::middleware::{self, Next};
use axum::response::IntoResponse;
use axum::routing::{on, MethodFilter, MethodRouter};
use axum::Router;
use serde_json::{json, Value};
use weapon_core::capability::CapabilityKind;
use weapon_core::operations::OPERATIONS;
use weapon_core::request::{only, Exec, Invoke, Request, Script};

use crate::app::AppState;
use crate::door;
use crate::http::{self, Body};
use crate::live::{self, REQUESTS};
use crate::pages::{self, Page, PAGES};

pub(crate) struct Route {
    /// As the OpenAPI document writes it: `get`, `post`.
    pub method: &'static str,
    /// As the document writes it: `/capabilities/{id}`.
    pub path: String,
    /// The operation in the document. None for what is no answer of the API: the document itself,
    /// the page that shows it, the list of addresses and the files of the pages.
    pub words: Option<Value>,
    answers: MethodRouter<AppState>,
}

fn row<H, T>(method: (&'static str, MethodFilter), path: &str, handler: H) -> Route
where
    H: Handler<T, AppState>,
    T: 'static,
{
    Route {
        method: method.0,
        path: path.into(),
        words: None,
        answers: on(method.1, handler),
    }
}

fn get<H: Handler<T, AppState>, T: 'static>(path: &str, handler: H) -> Route {
    row(("get", MethodFilter::GET), path, handler)
}

fn post<H: Handler<T, AppState>, T: 'static>(path: &str, handler: H) -> Route {
    row(("post", MethodFilter::POST), path, handler)
}

impl Route {
    /// What the document says of it. The door asks every caller of a `post` for the token
    /// (`door.rs` refuses all but a read without it), so no row says that by itself.
    fn told(mut self, mut words: Value) -> Self {
        if self.method == "post" {
            words["security"] = json!([{ "local": [] }]);
            words["responses"]["401"] =
                json!({ "description": "the local token is missing or wrong" });
        }
        if words["requestBody"].is_object() {
            words["responses"]["415"] =
                json!({ "description": "the body is not sent as application/json" });
        }
        // The door refuses before any route does, so no row can forget it.
        if words["responses"]["403"].is_null() {
            words["responses"]["403"] = json!({ "description": "a page of another origin asks, or the host is no name of this machine" });
        }
        if words["x-page"].is_null() && words["responses"]["400"].is_null() {
            words["responses"]["400"] = json!({ "description": "an unknown parameter" });
        }
        self.words = Some(words);
        self
    }

    /// How the log names a look at what there is, for a row that shows it.
    fn looks(&self) -> Option<&str> {
        let words = self.words.as_ref()?;
        (words["responses"]["403"]["description"] == BLIND).then_some(match self.path.as_str() {
            "/capabilities" => "list",
            "/capabilities/{id}" => "describe",
            path => path.trim_start_matches('/'),
        })
    }

    /// The names its document gives to the address after the question mark. None for a page, which
    /// keeps its own state there, and for what is no answer of the API.
    fn query(&self) -> Option<Vec<String>> {
        let words = self.words.as_ref().filter(|w| w["x-page"].is_null())?;
        let all = words["parameters"].as_array().into_iter().flatten();
        let query = all.filter(|p| p["in"] == "query");
        Some(
            query
                .filter_map(|p| p["name"].as_str().map(String::from))
                .collect(),
        )
    }

    /// What answers, behind the check of those names. A caller that may not look is told that first.
    fn strict(self, state: &AppState) -> MethodRouter<AppState> {
        let Some(known) = self.query() else {
            return self.answers;
        };
        let (state, looks) = (state.clone(), self.looks().map(String::from));
        // Not a layer: a method that the path does not have keeps its own answer.
        self.answers.route_layer(middleware::from_fn(
            move |Query(given): Query<Vec<(String, String)>>, asked: Asked, next: Next| {
                let judged = judge(&known, &given);
                let (state, looks) = (state.clone(), looks.clone());
                async move {
                    let Err(why) = judged else {
                        return next.run(asked).await;
                    };
                    let caller = door::caller(asked.headers());
                    let closed = match looks {
                        Some(name) => state.may_look(&name, caller).await.err(),
                        None => None,
                    };
                    http::refused(&state, closed.unwrap_or(why)).into_response()
                }
            },
        ))
    }
}

/// Each name is known and given once: of two values one would be dropped without a word.
fn judge(known: &[String], given: &[(String, String)]) -> Result<(), String> {
    let known: Vec<_> = known.iter().map(String::as_str).collect();
    let names: Vec<_> = given.iter().map(|(name, _)| name.as_str()).collect();
    only(&known, names.iter().copied())?;
    let twice = names
        .iter()
        .enumerate()
        .find(|(n, name)| names[..*n].contains(name));
    twice.map_or(Ok(()), |(_, name)| Err(format!("`{name}` is given twice")))
}

/// What the document says of the status 403 of a row that shows what there is.
const BLIND: &str = "introspect mode is off";

fn page(page: &Page) -> Value {
    json!({
        "summary": page.about,
        "x-page": true,
        "parameters": [ { "name": "lang", "in": "query", "schema": { "type": "string", "enum": ["en", "cs"] } } ],
        "responses": { "200": { "description": "HTML" } }
    })
}

/// The table.
pub(crate) fn all() -> Vec<Route> {
    let kinds = CapabilityKind::WORDS.map(|(word, _)| word);
    let mut all = vec![
        get("/", http::root),
        get("/openapi.json", http::openapi_json),
        get("/swagger", http::swagger),
        get("/editor/{file}", pages::file),
        get("/healthz", || async { "ok" }).told(json!({
            "summary": "Liveness probe",
            "responses": { "200": { "description": "ok" } }
        })),
        get("/summary", http::summary).told(json!({
            "summary": "Active modes and, in introspect mode, counts per capability kind",
            "responses": { "200": { "description": "summary", "content": { "application/json": {} } } }
        })),
        post("/discover", http::discover).told(json!({
            "summary": "Re-run discovery and return the new capability count (introspect mode)",
            "responses": { "200": { "description": "discovered" }, "400": { "description": "it takes no input" }, "403": { "description": BLIND } }
        })),
        get("/capabilities", http::list_caps).told(json!({
            "summary": "List capabilities (introspect mode)",
            "parameters": [
                { "name": "query", "in": "query", "schema": { "type": "string" }, "example": "test", "description": "substring over id/name/description" },
                { "name": "kind", "in": "query", "schema": { "type": "string", "enum": kinds } },
                { "name": "tag", "in": "query", "schema": { "type": "string" } }
            ],
            "responses": { "200": { "description": "array of capabilities" }, "400": { "description": "unknown kind or parameter" }, "403": { "description": BLIND } }
        })),
        get("/capabilities/{id}", http::describe_cap).told(json!({
            "summary": "Describe one capability (introspect mode)",
            "parameters": [ { "name": "id", "in": "path", "required": true, "example": "local-root-just-test", "schema": { "type": "string" } } ],
            "responses": { "200": { "description": "capability" }, "403": { "description": BLIND }, "404": { "description": "unknown id" } }
        })),
        post("/invoke", http::invoke).told(json!({
            "summary": "Invoke a capability (orchestrate mode); a recipe takes plain words only, any other needs exec mode and the header x-weapon-token",
            "parameters": [ { "name": "X-Weapon-Token", "in": "header", "schema": { "type": "string" } } ],
            "requestBody": { "required": true, "content": { "application/json": { "schema": Invoke::schema(), "example": { "id": "local-root-just-test" } } } },
            "responses": { "200": { "description": "invocation result" }, "400": { "description": "disabled, not understood or failed; `error` says why" } }
        })),
        post("/rhai", http::rhai).told(json!({
            "summary": "Run a Rhai pipeline (orchestrate mode) within the bounds of [script] in the configuration, and only while the caller waits; its sh() needs the header x-weapon-token",
            "requestBody": { "required": true, "content": { "application/json": { "schema": Script::schema(), "example": { "script": "40 + 2" } } } },
            "responses": { "200": { "description": "result is the script's value as text, printed the lines it printed; left_out counts those that did not fit" }, "400": { "description": "disabled or failed" } }
        })),
        post("/rhai/check", http::rhai_check).told(json!({
            "summary": "Say whether a Rhai script parses, without running it",
            "requestBody": { "required": true, "content": { "application/json": { "schema": Script::schema(), "example": { "script": "40 + 2" } } } },
            "responses": { "200": { "description": "ok and diagnostics with message, line and column" }, "400": { "description": "not understood; `error` says why" } }
        })),
        get("/rhai/functions", http::rhai_functions).told(json!({
            "summary": "The functions weapon gives to a Rhai script",
            "responses": { "200": { "description": "array of name, signature and about" } }
        })),
        get("/live", live::upgrade).told(json!({
            "summary": format!("WebSocket of the editor and the console: {}; one JSON object per text frame", REQUESTS.join(", ")),
            "x-requests": REQUESTS,
            "responses": {
                "101": { "description": "switched to WebSocket; the first frame is `hello`, and `silence_ms` of each of its `scanners` is the longest time in milliseconds between two frames of a living follow" },
                "403": { "description": "origin not in live_origins" },
                "503": { "description": format!("{} sockets are open, the most a server keeps", live::MOST) }
            }
        })),
        post("/exec", http::exec).told(json!({
            "summary": "Run a raw command (exec mode; requires X-Weapon-Token)",
            "parameters": [ { "name": "X-Weapon-Token", "in": "header", "schema": { "type": "string" } } ],
            "requestBody": { "required": true, "content": { "application/json": { "schema": Exec::schema(), "example": { "command": "id" } } } },
            "responses": { "200": { "description": "exec result" }, "400": { "description": "not understood; `error` says why" }, "403": { "description": "disabled or bad token" } }
        })),
        get(PAGES[0].path, pages::editor).told(page(&PAGES[0])),
        get(PAGES[1].path, pages::console).told(page(&PAGES[1])),
    ];
    // The route of an operation: its input is the body, and the modes it needs are those the desk asks.
    all.extend(OPERATIONS.iter().map(|o| {
        let answer = move |State(state): State<AppState>, headers: HeaderMap, Body(input): Body| {
            http::operate(state, o.name, headers, input)
        };
        let modes = o.needs.modes();
        let mut words = json!({
            "summary": o.about,
            "description": format!("Needs {} mode.", modes.join(" and ")),
            "x-effect": o.effect,
            "x-needs": o.needs,
            "requestBody": { "required": true, "content": { "application/json": { "schema": (o.input)() } } },
            "responses": { "200": { "description": "the answer" }, "400": { "description": "refused or failed; `error` says why" } }
        });
        if modes.contains(&"introspect") {
            words["responses"]["403"] = json!({ "description": BLIND });
        }
        post(&format!("/{}", o.name), answer).told(words)
    }));
    all
}

pub(crate) fn router(state: AppState) -> Router {
    let put = |routes: Router<AppState>, one: Route| {
        routes.route(
            &one.path.replace('{', ":").replace('}', ""),
            one.strict(&state),
        )
    };
    all()
        .into_iter()
        .fold(Router::new(), put)
        .layer(middleware::from_fn_with_state(state.clone(), door::guard))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;
    use weapon_core::Config;

    const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

    /// The methods a router answers at each path, among `METHODS`.
    async fn served(app: Router, paths: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for path in paths {
            for method in METHODS {
                let asked = Request::builder()
                    .method(method.to_uppercase().as_str())
                    .uri(path.replace(['{', '}'], ""))
                    .header("authorization", "Bearer local");
                let asked = asked.body(Body::empty()).unwrap();
                let answer = app.clone().oneshot(asked).await.unwrap();
                if answer.status() != StatusCode::METHOD_NOT_ALLOWED {
                    out.push(format!("{method} {path}"));
                }
            }
        }
        out.sort();
        out
    }

    fn state() -> AppState {
        let root = std::env::temp_dir().join(format!("weapon-routes-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        AppState::new(Config {
            audit_log: root.join("audit.jsonl"),
            local_token: "local".into(),
            root,
            ..Config::default()
        })
    }

    #[tokio::test]
    async fn every_method_that_is_served_stands_in_the_table() {
        let mut rows: Vec<_> = all()
            .iter()
            .map(|r| format!("{} {}", r.method, r.path))
            .collect();
        rows.sort();
        let paths: std::collections::BTreeSet<_> = all().into_iter().map(|r| r.path).collect();
        let paths: Vec<_> = paths.into_iter().collect();
        assert_eq!(served(router(state()), &paths).await, rows);
        // The plant of the review: a second method on a path that has one.
        let more = Router::new().route("/summary", MethodRouter::new().post(|| async { "two" }));
        let more = router(state()).merge(more);
        let told = served(more, &["/summary".into()]).await;
        assert_eq!(told, ["get /summary", "post /summary"]);
    }

    /// The calls that would serve an address beside the table, in the sources without their tests.
    fn beside(sources: &[(String, String)]) -> Vec<String> {
        let calls = [
            ".route(",
            ".route_service(",
            ".nest(",
            ".nest_service(",
            ".merge(",
            ".fallback(",
            ".fallback_service(",
            "Router::new(",
        ];
        let own = |(file, text): &(String, String)| {
            let code = text.split("#[cfg(test)]").next().unwrap_or_default();
            let found = calls.iter().flat_map(|c| code.matches(c));
            found.map(|c| format!("{file} {c}")).collect::<Vec<_>>()
        };
        sources.iter().flat_map(own).collect()
    }

    #[test]
    fn no_address_is_served_beside_the_table() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let files = std::fs::read_dir(&folder).unwrap().flatten();
        let mut sources: Vec<_> = files
            .map(|f| {
                let name = f.file_name().to_string_lossy().into_owned();
                (name, std::fs::read_to_string(f.path()).unwrap())
            })
            .collect();
        assert!(sources.len() > 8);
        let one = ["routes.rs .route(", "routes.rs Router::new("];
        assert_eq!(beside(&sources), one);
        let plant = "fn x() { app.route(\"/more\", get(x)) }\n#[cfg(test)] y.merge(z)";
        sources.push(("http.rs".into(), plant.into()));
        assert_eq!(beside(&sources).len(), 3);
    }

    /// Asked of every row, so that a new one is asked too.
    #[tokio::test]
    async fn every_answer_of_the_api_refuses_a_parameter_it_does_not_know() {
        let app = router(state());
        let ask = |method: &str, uri: String| {
            let asked = Request::builder().method(method.to_uppercase().as_str());
            let asked = asked.uri(uri).header("authorization", "Bearer local");
            app.clone().oneshot(asked.body(Body::empty()).unwrap())
        };
        for one in all() {
            let path = one.path.replace(['{', '}'], "");
            let answer = ask(one.method, format!("{path}?knd=script")).await.unwrap();
            let strict = one.query().is_some();
            let (status, head) = (answer.status(), answer.into_body());
            let told = axum::body::to_bytes(head, usize::MAX).await.unwrap();
            let named = String::from_utf8_lossy(&told).contains("unknown field `knd`");
            assert_eq!(named, strict, "{path}");
            assert!(!strict || status == StatusCode::BAD_REQUEST, "{path}");
        }
        let twice = ask("get", "/capabilities?tag=a&tag=b".into()).await;
        assert_eq!(twice.unwrap().status(), StatusCode::BAD_REQUEST);
        let method = ask("put", "/capabilities?knd=a".into()).await;
        assert_eq!(method.unwrap().status(), StatusCode::METHOD_NOT_ALLOWED);
        let known = ask("get", "/capabilities?kind=script&tag=a".into()).await;
        assert_eq!(known.unwrap().status(), StatusCode::OK);
        let bare = ask("get", "/healthz?".into()).await;
        assert_eq!(bare.unwrap().status(), StatusCode::OK);
    }

    /// A name that is not known hides neither the closed mode nor its line in the log.
    #[tokio::test]
    async fn a_caller_that_may_not_look_is_told_so_before_its_names_are_judged() {
        let mut cfg = (*state().cfg).clone();
        cfg.modes.introspect = false;
        cfg.audit_log = cfg.root.join("blind.jsonl");
        let _ = std::fs::remove_file(&cfg.audit_log);
        let (log, app) = (cfg.audit_log.clone(), router(AppState::new(cfg)));
        let mut looks = 0;
        for one in all() {
            let uri = one.path.replace(['{', '}'], "") + "?knd=script";
            let asked = Request::builder().method(one.method.to_uppercase().as_str());
            let asked = asked.uri(uri).header("authorization", "Bearer local");
            let answer = app.clone().oneshot(asked.body(Body::empty()).unwrap());
            let closed = answer.await.unwrap().status() == StatusCode::FORBIDDEN;
            assert_eq!(closed, one.looks().is_some(), "{}", one.path);
            looks += usize::from(closed);
        }
        let log = std::fs::read_to_string(log).unwrap();
        assert_eq!((looks > 3, log.lines().count()), (true, looks), "{log}");
    }

    #[test]
    fn what_has_no_words_is_no_answer_of_the_api() {
        let all = all();
        let apart = all.iter().filter(|r| r.words.is_none());
        let apart: Vec<_> = apart.map(|r| r.path.as_str()).collect();
        assert_eq!(apart, ["/", "/openapi.json", "/swagger", "/editor/{file}"]);
        let pages = PAGES.iter().all(|p| all.iter().any(|r| r.path == p.path));
        assert!(pages, "every page has its row");
        for post in all.iter().filter(|r| r.method == "post") {
            let words = post.words.as_ref().unwrap();
            assert!(words["security"].is_array() && words["responses"]["401"].is_object());
        }
    }
}
