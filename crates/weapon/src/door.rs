//! Who may talk to the HTTP server: two rules in front of every route.
//!
//! The server listens on loopback, and a page open in the operator's browser reaches loopback
//! too. The page's origin is therefore judged before any route runs: only the server's own page
//! is let in, and on `/live` also the origins in `live_origins`. A client that is no browser
//! sends no `Origin` and passes this rule. So does a browser with a plain GET, such as for a picture
//! on a foreign page: a GET only reads, and the browser keeps the answer from the page. `lean/Weapon/Live.lean` proves it on a model.
//!
//! Then every request that is more than a read shows the server's local token (`token.rs`), so
//! another program or user of this machine cannot drive the server. `/live` opens with a GET;
//! it asks for the token before it runs or saves a script. Every refusal is logged.

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use weapon_core::secret::Shown;

use crate::app::AppState;
use crate::token;

/// Does `host`, with or without a port, name this machine and nothing else?
fn loopback(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    ["127.0.0.1", "localhost", "[::1]"].contains(&name)
}

/// May a page of `origin` ask the server it calls `host`? The server's own page is let in on
/// loopback names only, so a foreign name that resolves to this machine is refused.
fn welcome(origin: Option<&str>, host: &str, listed: &[String]) -> bool {
    let Some(origin) = origin else { return true };
    let own = loopback(host) && origin.strip_prefix("http://") == Some(host);
    own || listed.iter().any(|o| o.trim_end_matches('/') == origin)
}

/// Why this request is refused, if it is.
fn refusal(headers: &HeaderMap, bind: &str, listed: &[String]) -> Option<&'static str> {
    let text = |name| headers.get(name).map(|v| v.to_str().unwrap_or("?"));
    let host = text(header::HOST);
    // A page read under a rebound name sends no origin for a plain GET. Its host gives it away.
    if loopback(bind) && host.is_some_and(|h| !loopback(h)) {
        return Some("this server answers to loopback names only");
    }
    let known = welcome(text(header::ORIGIN), host.unwrap_or_default(), listed);
    (!known).then_some("a page of this origin may not use this server")
}

pub(crate) async fn guard(State(state): State<AppState>, asked: Request, next: Next) -> Response {
    let listed: &[String] = match asked.uri().path() {
        "/live" => &state.cfg.live_origins,
        _ => &[],
    };
    let name = request(asked.method(), asked.uri().path());
    if let Some(why) = refusal(asked.headers(), &state.cfg.bind, listed) {
        state.turn_away(&name, caller(asked.headers()), why).await;
        return (StatusCode::FORBIDDEN, Json(json!({ "error": why }))).into_response();
    }
    let reads = [Method::GET, Method::HEAD].contains(asked.method());
    if !reads && state.cfg.knows(&bearer(asked.headers())).is_none() {
        let from = caller(asked.headers());
        state.turn_away(&name, from, token::NEEDED).await;
        let how = [(header::WWW_AUTHENTICATE, "Bearer")];
        let answer = Json(json!({ "error": token::NEEDED }));
        return (StatusCode::UNAUTHORIZED, how, answer).into_response();
    }
    next.run(asked).await
}

/// How many strangers' requests a minute are logged one by one.
const LOGGED: u32 = 60;

/// Counts the requests turned down at the door. A page the operator happens to open may send
/// them without end, and a full disk would stop weapon, so past [`LOGGED`] a minute they are
/// only counted; the first one logged in a later minute says how many.
#[derive(Default)]
pub(crate) struct Knocks {
    minute: u64,
    logged: u32,
    left_out: u32,
}

impl Knocks {
    /// Whether to log a request of this minute, and how many were left out before it. One that is not
    /// `in_time` is left out as well: the log is held, and enough wait for it.
    pub(crate) fn note(&mut self, minute: u64, in_time: bool) -> Option<u32> {
        if self.minute != minute {
            (self.minute, self.logged) = (minute, 0);
        }
        if self.logged >= LOGGED || !in_time {
            self.left_out = self.left_out.saturating_add(1);
            return None;
        }
        self.logged += 1;
        Some(std::mem::take(&mut self.left_out))
    }
}

/// How the log names a request. A stranger chose the path, so it is cut.
fn request(method: &Method, path: &str) -> String {
    let path: String = path.chars().take(200).collect();
    format!("{method} {path}")
}

/// How the log names who asks: the agent of a browser, when `/console` says that it passes on its
/// call, else `http`. It is the client's own word, so nothing is allowed by it; one that names the agent is refused a measure.
pub(crate) fn caller(headers: &HeaderMap) -> &'static str {
    let passed_on = headers.get("x-weapon-caller");
    match passed_on.is_some_and(|v| v == "webmcp") {
        true => "webmcp",
        false => "http",
    }
}

/// The server as the one who sent this request sees it: what it does is noted for them.
pub(crate) fn of(state: &AppState, headers: &HeaderMap) -> AppState {
    let known = state.cfg.knows(&bearer(headers));
    state.by(known.and_then(|known| known.who()))
}

/// The token a request shows, or nothing.
fn bearer(headers: &HeaderMap) -> Shown {
    let shown = headers.get(header::AUTHORIZATION);
    let shown = shown.and_then(|v| v.to_str().ok()).unwrap_or_default();
    shown.strip_prefix("Bearer ").unwrap_or_default().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// lean/Check.lean puts the same cases to the model.
    #[test]
    fn the_door_answers_as_its_model() {
        let all = include_str!("../../../tests/proof-cases.json");
        let all: serde_json::Value = serde_json::from_str(all).unwrap();
        for case in all["door"].as_array().unwrap() {
            let (origin, host) = (case["in"]["origin"].as_str(), case["in"]["host"].as_str());
            let (host, listed) = (host.unwrap(), case["in"]["listed"].as_array().unwrap());
            let listed: Vec<_> = listed.iter().map(|o| o.as_str().unwrap().into()).collect();
            // What the model is told of the host and the page is what they are.
            assert_eq!(case["in"]["loopback"], loopback(host), "{case}");
            let own = origin == Some(&format!("http://{host}"));
            assert_eq!(case["in"]["own"], own, "{case}");
            assert_eq!(case["out"], welcome(origin, host, &listed), "{case}");
        }
    }

    #[test]
    fn only_its_own_page_and_listed_origins_are_welcome() {
        let listed = ["https://a.example/".to_string()];
        for (origin, host, wanted) in [
            (None, "x", true),
            (Some("http://127.0.0.1:8787"), "127.0.0.1:8787", true),
            (Some("http://localhost"), "localhost", true),
            (Some("http://[::1]:1"), "[::1]:1", true),
            (Some("https://a.example"), "127.0.0.1:8787", true),
            (Some("https://b.example"), "127.0.0.1:8787", false),
            (Some("http://127.0.0.1:9999"), "127.0.0.1:8787", false),
            (Some("https://127.0.0.1:8787"), "127.0.0.1:8787", false),
            (Some("null"), "127.0.0.1:8787", false),
            // DNS rebinding: the page and the host agree, and neither is this machine's name.
            (Some("http://evil.example:8787"), "evil.example:8787", false),
        ] {
            assert_eq!(welcome(origin, host, &listed), wanted, "{origin:?} {host}");
        }
    }

    #[test]
    fn a_caller_has_one_of_two_names_whatever_it_says() {
        let mut headers = HeaderMap::new();
        assert_eq!(caller(&headers), "http");
        for (said, wanted) in [("webmcp", "webmcp"), ("cli", "http")] {
            headers.insert("x-weapon-caller", said.parse().unwrap());
            assert_eq!(caller(&headers), wanted);
        }
    }

    #[test]
    fn a_flood_at_the_door_is_counted_and_not_written_out() {
        let mut knocks = Knocks::default();
        let logged = (0..100).filter(|_| knocks.note(7, true).is_some()).count();
        assert_eq!(logged, 60);
        assert_eq!(knocks.note(8, false), None, "enough wait for the log");
        assert_eq!(knocks.note(8, true), Some(41), "a later one tells the rest");
        assert_eq!(knocks.note(8, true), Some(0));
    }

    #[test]
    fn a_loopback_server_answers_to_loopback_names_only() {
        let mut headers = HeaderMap::new();
        assert_eq!(refusal(&headers, "127.0.0.1:8787", &[]), None);
        headers.insert(header::HOST, "evil.example:8787".parse().unwrap());
        assert!(refusal(&headers, "127.0.0.1:8787", &[]).is_some());
        // An operator who binds a network address chose its names.
        assert_eq!(refusal(&headers, "0.0.0.0:8787", &[]), None);
        headers.insert(header::HOST, "localhost:8787".parse().unwrap());
        assert_eq!(refusal(&headers, "127.0.0.1:8787", &[]), None);
    }
}
