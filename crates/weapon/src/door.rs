//! Who may talk to the HTTP server: one rule in front of every route.
//!
//! The server listens on loopback, and a page open in the operator's browser reaches loopback
//! too. The page's origin is therefore judged before any route runs: only the server's own page
//! is let in, and on `/live` also the origins in `live_origins`. A client that is no browser
//! sends no `Origin` and is let in. `lean/Weapon/Live.lean` proves the rule on a model of it.

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

use crate::app::AppState;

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
    match refusal(asked.headers(), &state.cfg.bind, listed) {
        Some(why) => (StatusCode::FORBIDDEN, Json(json!({ "error": why }))).into_response(),
        None => next.run(asked).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
