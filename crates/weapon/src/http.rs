//! HTTP surface: what answers each address. The addresses stand in `routes.rs`.

use std::collections::HashMap;
use std::future::IntoFuture;
use std::io::IsTerminal;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{FromRequest, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse};
use axum::Json;
use serde_json::{json, Value};
use weapon_core::operations::OPERATIONS;
use weapon_core::registry::unknown;
use weapon_core::request::{named, Exec, Request as _, Script};
use weapon_core::secret::Shown;
use weapon_core::Config;

use crate::app::AppState;
pub(crate) use crate::routes::router;
use crate::{door, openapi, token};

/// Serve on an already-bound listener until `shutdown` resolves.
///
/// The thin "bind `cfg.bind` and run forever" wrapper lives in `main.rs` (the
/// single coverage-exempt file); everything testable lives here.
pub(crate) async fn serve_on(
    mut cfg: Config,
    listener: tokio::net::TcpListener,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let kept = token::prepare(&mut cfg)?;
    let state = AppState::new(cfg);
    let n = state.registry().await.len();
    let addr = listener.local_addr()?;
    tracing::info!(capabilities = n, %addr, "weapon HTTP listening; Swagger at http://{addr}/swagger");
    println!("weapon serving on http://{addr}  (Swagger UI: http://{addr}/swagger)");
    if let Some(path) = kept {
        let (at, terminal) = (addr.to_string(), std::io::stdout().is_terminal());
        let said = token::told(&at, &path, &state.cfg.local_token, terminal);
        println!("{said}");
    }
    let (leave, left) = tokio::sync::oneshot::channel::<()>();
    let serving = axum::serve(listener, router(state.clone())).with_graceful_shutdown(async {
        let _ = left.await;
    });
    // From the moment it is told, it takes no connection and answers those that it has.
    let told = async {
        shutdown.await;
        let _ = leave.send(());
    };
    let done = state.until_told(serving.into_future(), told).await;
    Ok(done.transpose().map(drop)?)
}

pub(crate) type Answer = (StatusCode, Json<Value>);

/// The body of a request. One that cannot be read is answered like every other fault.
pub(crate) struct Body(pub Value);

#[axum::async_trait]
impl<S: Send + Sync> FromRequest<S> for Body {
    type Rejection = Answer;

    async fn from_request(asked: Request, state: &S) -> Result<Self, Answer> {
        let read = Json::from_request(asked, state).await;
        read.map(|Json(body)| Self(body))
            .map_err(|e| failed(e.status(), e.body_text()))
    }
}

pub(crate) fn failed(status: StatusCode, why: String) -> Answer {
    (status, Json(json!({ "error": why })))
}

/// The answer to one operation.
pub(crate) async fn operate(
    state: AppState,
    name: &'static str,
    headers: HeaderMap,
    input: Value,
) -> Answer {
    let state = door::of(&state, &headers);
    match state.operate(name, input, door::caller(&headers)).await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => refused(&state, e),
    }
}

pub(crate) async fn root() -> Json<Value> {
    let operations: Vec<_> = OPERATIONS.iter().map(|o| format!("/{}", o.name)).collect();
    Json(json!({
        "operations": operations,
        "name": "weapon",
        "version": env!("CARGO_PKG_VERSION"),
        "endpoints": openapi::endpoints(),
        "mcp": "run `weapon mcp` for the stdio MCP surface",
    }))
}

pub(crate) async fn summary(State(state): State<AppState>) -> Json<Value> {
    Json(state.summary().await)
}

pub(crate) async fn openapi_json() -> Json<Value> {
    Json(openapi::document(env!("CARGO_PKG_VERSION")))
}

pub(crate) async fn swagger() -> Html<&'static str> {
    Html(openapi::SWAGGER_HTML)
}

/// A caller that may not look is forbidden, on every route; what it asked wrongly is its own fault.
pub(crate) fn refused(state: &AppState, why: String) -> Answer {
    let blind = state.cfg.may_look().is_err_and(|closed| closed == why);
    let status = if blind {
        StatusCode::FORBIDDEN
    } else {
        StatusCode::BAD_REQUEST
    };
    failed(status, why)
}

/// It takes no input. A body may be left out or be `{}`.
pub(crate) async fn discover(
    State(state): State<AppState>,
    body: Result<Bytes, BytesRejection>,
) -> Answer {
    let body = match body {
        Ok(body) => body,
        Err(e) => return failed(e.status(), e.body_text()),
    };
    let given = match body.is_empty() {
        true => Ok(json!({})),
        false => serde_json::from_slice(&body).map_err(|e| e.to_string()),
    };
    if let Err(why) = given.and_then(|given| named(&json!({}), &given)) {
        let closed = state.may_look("discover", "http").await.err();
        return refused(&state, closed.unwrap_or(why));
    }
    match state.discover("http").await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => refused(&state, e),
    }
}

pub(crate) async fn list_caps(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let asked = |key: &str| params.get(key).map(String::as_str);
    match state.list_json(asked, "http").await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => refused(&state, e),
    }
}

pub(crate) async fn describe_cap(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match state.describe_json(&id, "http").await {
        Ok(Some(v)) => (StatusCode::OK, Json(v)),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": unknown(&id) })),
        ),
        Err(e) => refused(&state, e),
    }
}

pub(crate) async fn invoke(
    State(state): State<AppState>,
    headers: HeaderMap,
    Body(body): Body,
) -> Answer {
    let state = door::of(&state, &headers);
    match state.invoke(&body, &token(&headers), "http").await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => failed(StatusCode::BAD_REQUEST, e),
    }
}

pub(crate) async fn rhai_check(State(state): State<AppState>, Body(body): Body) -> Answer {
    match Script::read(&body) {
        Ok(asked) => (
            StatusCode::OK,
            Json(openapi::checked(&state, asked.script).await),
        ),
        Err(e) => failed(StatusCode::BAD_REQUEST, e),
    }
}

pub(crate) async fn rhai_functions() -> Json<Value> {
    Json(json!(weapon_core::rhai_engine::FUNCTIONS))
}

pub(crate) async fn rhai(
    State(state): State<AppState>,
    headers: HeaderMap,
    Body(body): Body,
) -> Answer {
    let asked = match Script::read(&body) {
        Ok(asked) => asked,
        Err(e) => return failed(StatusCode::BAD_REQUEST, e),
    };
    let state = door::of(&state, &headers);
    match state.rhai(asked.script, &token(&headers), "http").await {
        Ok(said) => (StatusCode::OK, Json(json!(said))),
        Err(e) => failed(StatusCode::BAD_REQUEST, e),
    }
}

/// The exec token the caller sent.
fn token(headers: &HeaderMap) -> Shown {
    let sent = headers.get("x-weapon-token");
    sent.and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .into()
}

pub(crate) async fn exec(
    State(state): State<AppState>,
    headers: HeaderMap,
    Body(body): Body,
) -> Answer {
    let asked = match Exec::read(&body) {
        Ok(asked) => asked,
        Err(e) => return failed(StatusCode::BAD_REQUEST, e),
    };
    let state = door::of(&state, &headers);
    match state.exec(asked.command, &token(&headers), "http").await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => failed(StatusCode::FORBIDDEN, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::TOKEN;
    // The tests build requests; the handlers read them.
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    use weapon_core::RemoteMcp;

    fn test_state() -> AppState {
        let dir = std::env::temp_dir().join(format!(
            "weapon-http-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("proj")).unwrap();
        std::fs::write(dir.join("proj/justfile"), "serve:\n\techo hi\n").unwrap();
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::write(dir.join("scripts/say.sh"), "echo \"said $1\"\n").unwrap();
        AppState::new(Config {
            audit_log: dir.join("audit.jsonl"),
            local_token: "local".into(),
            root: dir,
            ..Config::default()
        })
    }

    async fn get(state: AppState, uri: &str) -> (StatusCode, Value) {
        let resp = router(state)
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, val)
    }

    async fn post(
        state: AppState,
        uri: &str,
        body: Value,
        token: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder()
            .method("POST")
            .uri(uri)
            .header("content-type", "application/json")
            .header("authorization", "Bearer local");
        if let Some(t) = token {
            req = req.header("x-weapon-token", t);
        }
        let resp = router(state)
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[tokio::test]
    async fn anything_but_a_read_needs_the_local_token_and_a_refusal_is_logged() {
        let state = test_state();
        let long = format!("/{}", "x".repeat(300));
        for (method, uri, shown, wanted) in [
            ("GET", "/healthz", None, StatusCode::OK),
            ("HEAD", "/healthz", None, StatusCode::OK),
            ("POST", "/discover", Some("Bearer local"), StatusCode::OK),
            ("POST", "/discover", None, StatusCode::UNAUTHORIZED),
            (
                "POST",
                "/invoke",
                Some("Bearer wrong"),
                StatusCode::UNAUTHORIZED,
            ),
            ("POST", "/rhai", Some("local"), StatusCode::UNAUTHORIZED),
            ("DELETE", &long, None, StatusCode::UNAUTHORIZED),
        ] {
            let mut asked = Request::builder().method(method).uri(uri);
            if let Some(shown) = shown {
                asked = asked.header("authorization", shown);
            }
            let asked = asked.body(Body::empty()).unwrap();
            let answer = router(state.clone()).oneshot(asked).await.unwrap();
            assert_eq!(answer.status(), wanted, "{method} {uri}");
        }
        let foreign = Request::builder()
            .uri("/summary")
            .header("origin", "https://b.example");
        let foreign = foreign.body(Body::empty()).unwrap();
        let answer = router(state.clone()).oneshot(foreign).await.unwrap();
        assert_eq!(answer.status(), StatusCode::FORBIDDEN);

        let log = std::fs::read_to_string(&state.cfg.audit_log).unwrap();
        let lines = log
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap());
        let asked: Vec<_> = lines.map(|l| l["detail"]["asked"].clone()).collect();
        let cut = format!("DELETE /{}", "x".repeat(199));
        let all = [
            "POST /discover",
            "POST /invoke",
            "POST /rhai",
            &cut,
            "GET /summary",
        ];
        assert_eq!(json!(asked), json!(all));
        assert!(!log.contains("wrong"), "a shown token is not logged: {log}");
    }

    /// A server that is a program is chosen in the operator's file alone. No request adds, changes or picks
    /// one, on any surface, and nobody without the token causes a start.
    #[cfg(unix)]
    #[tokio::test]
    async fn no_caller_chooses_the_program_of_a_joined_server() {
        use crate::live::tests::{ask, join, next, server};
        let mark = |root: &std::path::Path| root.join("started");
        let own = |cfg: &mut Config| {
            let text = "echo x >> \"$1\"";
            let mark = mark(&cfg.root).display().to_string();
            cfg.federation = vec![RemoteMcp {
                name: "own".into(),
                command: vec![
                    "/bin/sh".into(),
                    "-c".into(),
                    text.into(),
                    "own".into(),
                    mark,
                ],
                sources: vec!["/opt/which-one".into()],
                ..RemoteMcp::default()
            }];
        };
        let mut cfg = Config::clone(&test_state().cfg);
        own(&mut cfg);
        let (state, root) = (AppState::new(cfg.clone()), cfg.root.clone());
        let other = json!(["/usr/bin/touch", mark(&root)]);
        for (operation, input) in [
            ("tools", json!({ "remote": "own", "command": other })),
            ("tools", json!({ "remote": "own", "folder": "/" })),
            (
                "tools",
                json!({ "remote": "own", "pass_env": ["WEAPON_LOCAL_TOKEN"] }),
            ),
            ("tools", json!({ "remote": "own", "env": { "A": "b" } })),
            (
                "tools",
                json!({ "remote": { "name": "new", "command": other } }),
            ),
            ("tools", json!({ "remote": "/usr/bin/touch" })),
            (
                "call",
                json!({ "remote": "own", "tool": "t", "args": {}, "command": other }),
            ),
            ("invoke", json!({ "id": "mcp-own", "args": [mark(&root)] })),
        ] {
            let (status, told) =
                post(state.clone(), &format!("/{operation}"), input.clone(), None).await;
            assert!(!status.is_success(), "{input}: {told}");
            let tool = format!("weapon_{operation}");
            let (told, failed) = crate::mcp::call_tool(&state, &tool, &input).await;
            assert!(failed, "{input}: {told}");
            // The same map in a script.
            let map = input.to_string().replace('{', "#{");
            let script = format!("operate(\"{operation}\", {map})");
            let (status, told) =
                post(state.clone(), "/rhai", json!({ "script": script }), None).await;
            assert!(!status.is_success(), "{input}: {told}");
            assert!(!mark(&root).exists(), "{input}");
        }
        let right = json!({ "remote": "own" });
        let asked = Request::post("/tools").header("content-type", "application/json");
        let asked = asked.body(Body::from(right.to_string())).unwrap();
        let answer = router(state.clone()).oneshot(asked).await.unwrap();
        assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);
        let (_, told) = get(state.clone(), "/summary").await;
        assert_eq!(told["federation"][0]["command"], true);
        let (_, listed) = get(state.clone(), "/capabilities").await;
        // Both are answered without a token, so they do not say which program it is.
        let shown = format!("{told}{listed}");
        for word in ["/bin/sh", "pass_env", "which-one"] {
            assert!(!shown.contains(word), "{shown}");
        }
        assert!(!mark(&root).exists());

        let (host, page) = server("program", own).await;
        let mut socket = join(&host, None).await.unwrap();
        next(&mut socket).await;
        for (shown, more) in [("wrong", json!(null)), ("local", other)] {
            let mut follow =
                json!({ "type": "follow", "id": 1, "remote": "own", "job": "j", "local": shown });
            if !more.is_null() {
                follow["command"] = more;
            }
            let told = ask(&mut socket, follow).await;
            assert_eq!(told["type"], "refused", "{told}");
        }
        assert!(!mark(&page).exists());

        // A program that lies in the examined tree looks there like any other script.
        let script = root.join("scripts/own-server.sh");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "exit 3\n").unwrap();
        let mut inside = cfg.clone();
        let mut without = cfg;
        without.federation.clear();
        inside.federation[0].command = vec!["/bin/sh".into(), script.display().to_string()];
        let mut seen = Vec::new();
        for cfg in [inside.clone(), without] {
            let (_, all) = get(AppState::new(cfg), "/capabilities").await;
            let mut all = all.as_array().unwrap().iter();
            seen.push(all.find(|c| c["name"] == "own-server.sh").unwrap().clone());
        }
        assert_eq!(seen[0], seen[1]);
        let inside = AppState::new(inside);
        let asked = json!({ "id": seen[0]["id"] });
        let (status, told) = post(inside, "/invoke", asked, None).await;
        let why = told.to_string();
        assert!(!status.is_success(), "{why}");
        assert!(why.contains("a file of a joined server"), "{why}");

        // The question that the operator allowed is what starts it.
        let (status, told) = post(state, "/tools", right, None).await;
        let why = told["error"].as_str().unwrap();
        assert!(!status.is_success(), "{why}");
        assert!(why.contains("exit code 0"), "{why}");
        assert!(mark(&root).exists());
        std::fs::remove_dir_all(page).unwrap();
    }

    #[tokio::test]
    async fn the_log_is_checked_over_http() {
        let state = test_state();
        let args = json!({ "id": "local-say-sh", "args": ["hi"] });
        assert_eq!(
            post(state.clone(), "/invoke", args, None).await.0,
            StatusCode::OK
        );
        let (status, told) = post(state.clone(), "/audit", json!({}), None).await;
        let whole = (status, &told["state"], &told["lines"]);
        assert_eq!(whole, (StatusCode::OK, &json!("whole"), &json!(2)));
        let asked = json!({ "hash": told["last"]["hash"] });
        let (_, told) = post(state.clone(), "/audit", asked, None).await;
        assert_eq!(told["noted"]["held"], true, "{told}");
        let asked = json!({ "hash": "0".repeat(64) });
        let (_, told) = post(state, "/audit", asked, None).await;
        assert_eq!(told["noted"]["held"], false, "{told}");
    }

    #[tokio::test]
    async fn a_discovery_takes_no_input() {
        for (body, wanted) in [
            (json!({}), StatusCode::OK),
            (json!({ "root": "/" }), StatusCode::BAD_REQUEST),
            (json!([]), StatusCode::BAD_REQUEST),
        ] {
            let (status, told) = post(test_state(), "/discover", body, None).await;
            assert_eq!(status, wanted, "{told}");
        }
        let asked = Request::post("/discover").header("authorization", "Bearer local");
        let asked = asked.body(Body::from("{")).unwrap();
        let answer = router(test_state()).oneshot(asked).await.unwrap();
        assert_eq!(answer.status(), StatusCode::BAD_REQUEST);
        let long = json!("x".repeat(3 << 20));
        let (status, told) = post(test_state(), "/discover", long, None).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert!(told["error"].is_string(), "{told}");
    }

    #[tokio::test]
    async fn every_operation_has_a_route() {
        let asked = json!({ "name": "l", "questions": [1] });
        let told = post(crate::app::tests::with_library(), "/library", asked, None).await;
        assert_eq!(told, (StatusCode::OK, json!([7])));
        // Handlers run, so their rehearsal is closed with the mode that runs things.
        let mut cfg = (*test_state().cfg).clone();
        cfg.modes.orchestrate = false;
        let asked = json!({ "remote": "m", "job": "j", "script": "" });
        let (status, told) = post(AppState::new(cfg), "/react", asked, None).await;
        let closed = json!({ "error": "orchestrate mode is disabled" });
        assert_eq!((status, told), (StatusCode::BAD_REQUEST, closed));
        let (_, root) = get(test_state(), "/").await;
        for o in OPERATIONS {
            let path = format!("/{}", o.name);
            assert!(root["operations"]
                .as_array()
                .unwrap()
                .contains(&json!(path)));
            let input = (o.input)()["examples"][0].clone();
            // What asks for nothing, brings all it needs or may find nothing is answered; the others miss what the example names.
            let answers = input == json!({})
                || ["correlate", "drift", "find_tools", "open_case"].contains(&o.name);
            let state = test_state();
            // A log that is not there yet cannot be checked.
            state.audit.record("log", "test", json!({}));
            let (status, told) = post(state, &path, input, None).await;
            assert_eq!(status == StatusCode::OK, answers, "{path}: {told}");
            assert!(answers || told["error"].is_string(), "{told}");
        }
    }

    /// Every route there is, so a new one cannot be added outside the door.
    #[tokio::test]
    async fn no_route_answers_a_foreign_page() {
        let doc = openapi::document("0");
        let paths = doc["paths"].as_object().unwrap();
        for (path, methods) in paths {
            for method in methods.as_object().unwrap().keys() {
                for (origin, host) in [
                    (Some("https://evil.example"), "127.0.0.1:8787"),
                    (Some("http://evil.example:8787"), "evil.example:8787"),
                    (None, "evil.example:8787"),
                ] {
                    let mut asked = Request::builder()
                        .method(method.to_uppercase().as_str())
                        .uri(path.replace(['{', '}'], ""))
                        .header("host", host);
                    if let Some(origin) = origin {
                        asked = asked.header("origin", origin);
                    }
                    let asked = asked.body(Body::empty()).unwrap();
                    let answer = router(test_state()).oneshot(asked).await.unwrap();
                    assert_eq!(answer.status(), StatusCode::FORBIDDEN, "{method} {path}");
                    let shared = answer.headers().get("access-control-allow-origin");
                    assert!(shared.is_none(), "{method} {path}");
                }
            }
        }
    }

    #[tokio::test]
    async fn its_own_page_is_answered() {
        let asked = Request::builder()
            .uri("/summary")
            .header("host", "127.0.0.1:8787")
            .header("origin", "http://127.0.0.1:8787");
        let asked = asked.body(Body::empty()).unwrap();
        let answer = router(test_state()).oneshot(asked).await.unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn summary_counts_capabilities() {
        let s = test_state().summary().await;
        assert!(s["capabilities"].as_u64().unwrap() >= 1);
        assert_eq!(s["modes"]["exec"], false);
    }

    #[tokio::test]
    async fn root_and_health_and_openapi_and_swagger() {
        let (st, body) = get(test_state(), "/").await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(body["name"], "weapon");
        assert_eq!(body["endpoints"], json!(openapi::endpoints()));

        let resp = router(test_state())
            .oneshot(
                Request::builder()
                    .uri("/healthz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let (st, doc) = get(test_state(), "/openapi.json").await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(doc["openapi"], "3.0.3");

        let resp = router(test_state())
            .oneshot(
                Request::builder()
                    .uri("/swagger")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn capabilities_list_describe_and_404() {
        let (st, arr) = get(test_state(), "/capabilities?query=serve&kind=just").await;
        assert_eq!(st, StatusCode::OK);
        let id = arr.as_array().unwrap()[0]["id"]
            .as_str()
            .unwrap()
            .to_string();

        let (st, cap) = get(test_state(), &format!("/capabilities/{id}")).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(cap["id"], id);

        let (st, e) = get(test_state(), "/capabilities/gone").await;
        assert_eq!(st, StatusCode::NOT_FOUND);
        assert_eq!(e["error"], unknown("gone"));
    }

    #[tokio::test]
    async fn discover_and_summary_answer_and_an_unknown_kind_is_refused() {
        let (st, body) = post(test_state(), "/discover", json!({}), None).await;
        assert_eq!(st, StatusCode::OK);
        assert!(body["capabilities"].as_u64().unwrap() >= 1);
        let (st, _s) = get(test_state(), "/summary").await;
        assert_eq!(st, StatusCode::OK);
        let (st, told) = get(test_state(), "/capabilities?kind=nonsense").await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        assert!(told["error"].as_str().unwrap().contains("unknown kind"));
    }

    #[tokio::test]
    async fn introspect_off_forbids_what_shows_the_capabilities() {
        let mut cfg = (*test_state().cfg).clone();
        cfg.modes.introspect = false;
        let state = AppState::new(cfg);
        let (st, _) = post(state.clone(), "/discover", json!({}), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        for uri in ["/capabilities", "/capabilities/local-say-sh"] {
            let (st, told) = get(state.clone(), uri).await;
            assert_eq!(st, StatusCode::FORBIDDEN);
            assert_eq!(told["error"], "introspect mode is disabled");
        }
    }

    #[tokio::test]
    async fn invoke_requires_id_and_rhai_requires_script() {
        let (st, _b) = post(test_state(), "/invoke", json!({}), None).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        let (st, _b) = post(test_state(), "/rhai", json!({}), None).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        // valid rhai pipeline runs
        let (st, b) = post(
            test_state(),
            "/rhai",
            json!({"script":"print(5); count()"}),
            None,
        )
        .await;
        assert_eq!((st, &b["printed"]), (StatusCode::OK, &json!(["5"])));
        assert!(b["result"].as_str().unwrap().parse::<i64>().unwrap() >= 1);
    }

    #[tokio::test]
    async fn exec_forbidden_without_token() {
        let (st, _b) = post(test_state(), "/exec", json!({}), None).await;
        assert_eq!(st, StatusCode::BAD_REQUEST); // missing command
        let (st, _b) = post(
            test_state(),
            "/exec",
            json!({"command":"echo x"}),
            Some("wrong"),
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN); // exec disabled
    }

    #[tokio::test]
    async fn serve_on_responds_then_shuts_down() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dir = std::env::temp_dir().join(format!("weapon-serve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = Config {
            audit_log: dir.join("audit.jsonl"),
            root: dir,
            ..Config::default()
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let handle = tokio::spawn(serve_on(cfg, listener, async move {
            let _ = rx.await;
        }));

        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        stream
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).await.unwrap();
        assert!(resp.contains("200"), "got: {resp}");
        assert!(resp.contains("ok"));

        tx.send(()).unwrap();
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn invoke_descriptive_capability_fails_gracefully() {
        // The discovered justfile recipe needs `just`; invoking a descriptive
        // (McpServer) capability must return a 400 rather than panic.
        let dir = std::env::temp_dir().join(format!("weapon-http-fed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = Config {
            audit_log: dir.join("audit.jsonl"),
            local_token: "local".into(),
            root: dir,
            federation: vec![weapon_core::RemoteMcp {
                name: "majordomus".into(),
                url: "http://127.0.0.1:51572/mcp".into(),
                ..Default::default()
            }],
            ..Config::default()
        };
        let (st, _b) = post(
            AppState::new(cfg),
            "/invoke",
            json!({"id":"mcp-majordomus"}),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn invoke_with_arguments_and_a_failing_script() {
        let body = json!({"id":"local-say-sh","args":["x"]});
        let (st, b) = post(test_state(), "/invoke", body, None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(b["stdout"], "said x\n");
        let (st, b) = post(test_state(), "/rhai", json!({"script":"@@"}), None).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        assert!(b["error"].as_str().unwrap().contains("rhai error"));
    }

    /// The hash that a manifest told holds for the next call, and no longer once the file is another.
    #[tokio::test]
    async fn a_changed_definition_is_refused_and_logged() {
        let s = test_state();
        let (st, kept) = post(s.clone(), "/manifest", json!({}), None).await;
        assert_eq!(st, StatusCode::OK, "{kept}");
        let all = kept["capabilities"].as_array().unwrap();
        let say = all.iter().find(|c| c["id"] == "local-say-sh").unwrap();
        let body = json!({ "id": "local-say-sh", "args": ["x"], "expect": say["sha256"] });
        let (st, b) = post(s.clone(), "/invoke", body.clone(), None).await;
        assert_eq!((st, &b["stdout"]), (StatusCode::OK, &json!("said x\n")));
        let file = s.cfg.root.join("scripts/say.sh");
        std::fs::write(file, "echo \"other $1\"\n").unwrap();
        let (st, b) = post(s.clone(), "/invoke", body, None).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        let why = b["error"].as_str().unwrap();
        assert!(why.contains("not the one you expect"), "{why}");
        let log = std::fs::read_to_string(&s.cfg.audit_log).unwrap();
        let last: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
        assert_eq!(last["action"], "refused", "{last}");
        let (st, b) = post(s, "/drift", json!({ "before": kept }), None).await;
        assert_eq!((st, &b["drifted"]), (StatusCode::OK, &json!(true)));
        assert_eq!(b["changed"][0]["id"], "local-say-sh");
    }

    /// The state of a joined server is told without a question to it, so the log has no line of one.
    #[tokio::test]
    async fn the_providers_are_told_and_none_is_asked() {
        let s = test_state();
        let mut cfg = s.cfg.as_ref().clone();
        cfg.federation = vec![weapon_core::config::RemoteMcp {
            name: "far".into(),
            url: "http://127.0.0.1:9/mcp".into(),
            ..Default::default()
        }];
        let s = AppState::new(cfg);
        let (st, told) = post(s.clone(), "/providers", json!({}), None).await;
        assert_eq!(st, StatusCode::OK, "{told}");
        let far = &told["providers"][0];
        assert_eq!(
            (&far["name"], &far["kind"]),
            (&json!("far"), &json!("server"))
        );
        assert_eq!(far["installed"]["is"], Value::Null);
        assert_eq!(far["allowed"]["is"], true);
        let log = std::fs::read_to_string(&s.cfg.audit_log).unwrap_or_default();
        assert!(!log.contains("remote.tools"), "{log}");
    }

    #[tokio::test]
    async fn a_script_over_http_runs_no_other_file() {
        let state = test_state();
        let other = state.cfg.root.join("scripts/other");
        std::fs::write(other.with_extension("rhai"), "fn told() { 7 }").unwrap();
        let import = format!("import \"{}\" as o; o::told()", other.display());
        let body = json!({ "script": import });
        let (st, b) = post(state.clone(), "/rhai", body.clone(), None).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{b}");
        let why = b["error"].as_str().unwrap();
        assert!(why.contains("runs no other file"), "{why}");
        let (_, b) = post(state, "/rhai/check", body, None).await;
        let why = b["diagnostics"][0]["message"].as_str().unwrap_or_default();
        assert!(why.contains("runs no other file"), "{b}");
    }

    #[tokio::test]
    async fn a_script_is_checked_and_its_functions_are_listed() {
        let body = json!({"script":"let = 1"});
        let (st, b) = post(test_state(), "/rhai/check", body, None).await;
        assert_eq!((st, &b["ok"]), (StatusCode::OK, &json!(false)));
        assert_eq!(b["diagnostics"][0]["line"], 1);
        let (_, b) = post(test_state(), "/rhai/check", json!({"script":"1"}), None).await;
        assert_eq!(b, json!({ "ok": true, "diagnostics": [] }));
        let (st, b) = post(test_state(), "/rhai/check", json!({"scirpt":"1"}), None).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        assert!(b["error"].as_str().unwrap().contains("`scirpt`"), "{b}");
        let (_, b) = get(test_state(), "/rhai/functions").await;
        assert_eq!(b[2]["name"], "invoke");
    }

    #[tokio::test]
    async fn exec_runs_with_the_token() {
        let mut cfg = (*test_state().cfg).clone();
        cfg.modes.exec = true;
        cfg.exec_token = TOKEN.into();
        let body = json!({"command":"printf ok"});
        let (st, b) = post(AppState::new(cfg), "/exec", body, Some(TOKEN)).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(b["stdout"], "ok");
    }

    #[tokio::test]
    async fn whoever_guessed_too_often_waits() {
        use crate::app::tests::{guessed, with_a_recipe, MANY};
        let state = with_a_recipe();
        guessed(&state).await;
        let body = json!({"command":"printf ok"});
        let (st, b) = post(state, "/exec", body, Some(TOKEN)).await;
        assert!(!st.is_success());
        assert!(b["error"].as_str().unwrap().starts_with(MANY), "{b}");
    }

    #[tokio::test]
    async fn an_invocation_that_is_mistyped_runs_nothing() {
        let state = test_state();
        for (wrong, word) in crate::app::tests::mistyped("local-say-sh") {
            let (st, told) = post(state.clone(), "/invoke", wrong.clone(), None).await;
            assert_eq!(st, StatusCode::BAD_REQUEST, "{wrong}: {told}");
            assert!(told["error"].as_str().unwrap().contains(word), "{told}");
            let kept = crate::app::tests::last_refusal(&state, "invoke");
            assert_eq!(kept, json!({}), "nothing of what cannot be read");
        }
    }

    #[tokio::test]
    async fn a_recipe_gets_plain_words_and_a_refusal_is_logged_as_one() {
        use crate::app::tests::{answers, asked_of_a_recipe, with_a_recipe};
        let state = with_a_recipe();
        for (input, token, wanted) in asked_of_a_recipe() {
            let (st, told) = post(state.clone(), "/invoke", input.clone(), Some(token)).await;
            let told = match st {
                StatusCode::OK => Ok(told),
                _ => Err(told["error"].to_string().replace("\\\"", "\"")),
            };
            answers(&state, &input, wanted, told);
        }
    }

    #[tokio::test]
    async fn an_unknown_field_never_reaches_the_log() {
        use crate::app::tests::{keeps, last_refusal, looks, with_a_secret};
        for state in [looks(false, true), looks(true, false)] {
            for (name, input) in with_a_secret() {
                let (st, _) = post(state.clone(), &format!("/{name}"), input, None).await;
                assert_ne!(st, StatusCode::OK, "{name}");
            }
            assert!(!keeps(&state, "s3cret"));
            assert_eq!(
                last_refusal(
                    &state,
                    if state.cfg.modes.introspect {
                        "library"
                    } else {
                        "scan"
                    }
                ),
                json!({})
            );
        }
    }

    /// The caller hangs up while the scanner still plans.
    #[tokio::test]
    async fn a_scan_whose_caller_hangs_up_is_not_started() {
        use crate::app::tests::{a_scan, nothing_started, plans, slow_scanner};
        let (state, seen) = slow_scanner();
        let (caller, server) = hanging(&state, "/scan", &a_scan()).await;
        plans(&seen).await;
        drop(caller);
        nothing_started(&state, &seen).await;
        server.abort();
    }

    /// A caller on a real connection that has asked and not yet read the answer, and the server.
    async fn hanging(
        state: &AppState,
        path: &str,
        body: &Value,
    ) -> (
        tokio::net::TcpStream,
        tokio::task::JoinHandle<std::io::Result<()>>,
    ) {
        use tokio::io::AsyncWriteExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = axum::serve(listener, router(state.clone()));
        let server = tokio::spawn(async move { server.await });
        let body = body.to_string();
        let asked = format!(
            "POST {path} HTTP/1.1\r\nhost: {addr}\r\nauthorization: Bearer local\r\n\
             content-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        );
        let mut caller = tokio::net::TcpStream::connect(addr).await.unwrap();
        caller.write_all(asked.as_bytes()).await.unwrap();
        (caller, server)
    }

    #[tokio::test]
    async fn a_script_ends_when_its_caller_hangs_up() {
        let state = test_state();
        let busy = json!({ "script": crate::app::tests::BUSY });
        let (caller, server) = hanging(&state, "/rhai", &busy).await;
        while !state.cfg.audit_log.exists() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        drop(caller);
        let rests = crate::app::tests::rests(&state).await;
        server.abort();
        assert!(rests, "the script goes on without its caller");
    }

    /// Every route with a body, read from the document, so that a new one is held to it too.
    #[tokio::test]
    async fn a_body_that_is_no_json_is_answered_with_an_error() {
        let doc = openapi::document("0");
        let paths = doc["paths"].as_object().unwrap();
        let with_body = paths
            .iter()
            .filter(|(_, how)| how["post"]["requestBody"].is_object());
        for (path, _) in with_body {
            for (kind, body, wanted) in [
                ("application/json", "{\"id\":", StatusCode::BAD_REQUEST),
                ("text/plain", "{}", StatusCode::UNSUPPORTED_MEDIA_TYPE),
            ] {
                let asked = Request::post(path)
                    .header("content-type", kind)
                    .header("authorization", "Bearer local");
                let asked = asked.body(Body::from(body)).unwrap();
                let answer = router(test_state()).oneshot(asked).await.unwrap();
                assert_eq!(answer.status(), wanted, "{path}");
                let told = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
                let told: Value = serde_json::from_slice(&told.unwrap()).unwrap_or_default();
                assert!(told["error"].is_string(), "{path}: {told}");
            }
        }
    }

    #[tokio::test]
    async fn introspect_off_has_one_status_on_every_route() {
        let mut cfg = (*test_state().cfg).clone();
        cfg.modes.introspect = false;
        let state = AppState::new(cfg);
        for (path, input) in [
            ("/discover", json!({})),
            ("/discover", json!({ "root": "/" })),
            ("/tools", json!({})),
            ("/engagement", json!({})),
            ("/tools", json!({ "remote": "m" })),
            ("/jobs", json!({ "remote": "m" })),
            ("/records", json!({ "remote": "m", "job": "j" })),
            ("/events", json!({ "remote": "m", "job": "j" })),
            (
                "/compare",
                json!({ "remote": "m", "before": "j", "after": "k" }),
            ),
            ("/scan", crate::app::tests::a_scan()),
            ("/call", json!({ "remote": "m", "tool": "t", "args": {} })),
            ("/stop", json!({ "remote": "m", "job": "j" })),
            // The mode is asked before the input is read.
            ("/tools", json!({})),
        ] {
            let (st, told) = post(state.clone(), path, input, None).await;
            assert_eq!(told["error"], "introspect mode is disabled", "{path}");
            assert_eq!(st, StatusCode::FORBIDDEN, "{path}");
        }
        // What fails for another reason keeps its own status.
        let (st, _) = post(test_state(), "/tools", json!({}), None).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn introspect_off_names_no_library_of_the_configuration() {
        let entry = json!({ "name": "kept-quiet", "path": "l.wasm", "sha256": "0" });
        let mut cfg = (*test_state().cfg).clone();
        cfg.libraries = vec![serde_json::from_value(entry).unwrap()];
        for (introspect, wanted) in [
            (
                true,
                "no library `x`; the configuration has kept-quiet in `[[library]]`",
            ),
            (false, "no library `x`"),
        ] {
            cfg.modes.introspect = introspect;
            let ask = json!({ "name": "x", "questions": [] });
            let (st, told) = post(AppState::new(cfg.clone()), "/library", ask, None).await;
            assert_eq!(
                (st, &told["error"]),
                (StatusCode::BAD_REQUEST, &json!(wanted))
            );
        }
    }
}
