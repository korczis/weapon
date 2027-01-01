//! A job's events over `/live`, told as they come:
//!
//! | frame | when |
//! |---|---|
//! | `event` {name, data} | one for each event, in order |
//! | `at` {cursor, held} | after every page, also an empty one, so that silence means a dead link |
//! | `followed` {job, cursor, held, state, records, partial, missed, lost, unsure, stopped} | the end |
//! | `error` {message, cursor, held} | it broke; nothing is tried again here |
//!
//! The events before an `at` were all told, so a new `follow` with its cursor as `after` goes on
//! exactly behind them (`lean/Weapon/Follow.lean`), as long as the scanner's log keeps its numbers.
//! A scanner that is started again may number its events anew. `held` is the number of records before the
//! cursor; a `follow` that brings it back with the cursor hears at the end whether any is `lost`, and one
//! without it hears that this is `unsure`. A page is told whole also when the follow is ended in the
//! middle of it; only a socket that is gone cuts one.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{json, Value};
use tokio::task::JoinError;
use weapon_core::audit::{Ending, Start};
use weapon_core::config::RemoteMcp;
use weapon_core::jobs;
use weapon_core::reactor::Event;
use weapon_core::remote::Hub;
use weapon_core::secret::Known;
use weapon_core::transport::MEETING;

use crate::app::{message, AppState};
use crate::outbox::Tell;

/// Jobs that all sockets together may follow at a time; each holds a thread.
pub const MOST: usize = 16;
/// Jobs one socket may follow at a time.
const MOST_PER_SOCKET: usize = 4;
/// The longest a scanner may keep a question, in milliseconds, so that a follow that is ended
/// soon notices.
const LONGEST_WAIT: u64 = 1000;
/// The seconds after which a scanner that does not answer has failed, however patient its entry is:
/// one that hangs would otherwise hold a place of [`MOST`] all that time.
const LONGEST_ANSWER: u64 = 10;

/// The most questions between two frames: a server is met, and then asked.
const QUESTIONS: u64 = MEETING + 1;

/// The seconds that a follow waits for one answer of this scanner.
fn patience(entry: &RemoteMcp) -> u64 {
    entry.timeout_seconds.min(LONGEST_ANSWER)
}

/// How many milliseconds may pass between two frames of a follow of this scanner that is alive.
pub fn silence(entry: &RemoteMcp) -> u64 {
    QUESTIONS * patience(entry) * 1000 + LONGEST_WAIT
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Follow {
    remote: String,
    job: String,
    after: Option<u64>,
    held: Option<u64>,
}

/// The follows of one socket by the id of their request. They end with it.
#[derive(Default)]
pub struct Follows(BTreeMap<String, Arc<AtomicBool>>);

impl Drop for Follows {
    fn drop(&mut self) {
        self.0
            .values()
            .for_each(|s| s.store(true, Ordering::Relaxed));
    }
}

/// The last frame; a follow whose thread was lost has one too.
fn last(told: Result<Value, JoinError>) -> Value {
    told.unwrap_or_else(|e| json!({ "type": "error", "message": e.to_string() }))
}

impl Follows {
    pub fn has(&self, id: &Value) -> bool {
        self.0.contains_key(&id.to_string())
    }

    /// Its last frame was told.
    pub fn over(&mut self, id: &Value) {
        self.0.remove(&id.to_string());
    }

    /// Ask one to end. It answers itself, after the page it is at.
    pub fn end(&self, id: &Value) {
        let stop = self.0.get(&id.to_string());
        stop.into_iter()
            .for_each(|s| s.store(true, Ordering::Relaxed));
    }

    /// Start one, or say why not. The audit log has a line when it begins and one when it ends.
    pub async fn begin(
        &mut self,
        _: &Known,
        state: &AppState,
        tell: &Tell,
        id: &Value,
        asked: Follow,
    ) -> Result<(), String> {
        let Follow {
            remote,
            job,
            after,
            held,
        } = asked;
        let id = id.clone();
        let named = id.as_str().is_some_and(|s| (1..=64).contains(&s.len()));
        if !(named || id.is_i64() || id.is_u64()) {
            return Err("`id` is neither an integer nor a text of 1 to 64 bytes".into());
        }
        if job.is_empty() {
            return Err("`job` is empty".into());
        }
        let mut heard = jobs::Heard::holding(after.unwrap_or(0), held);
        let detail = json!({ "remote": remote, "job": job, "after": heard.cursor });
        state
            .may_orchestrate("follow", "live", detail.clone())
            .await?;
        if let Err(why) = state.cfg.may_look() {
            return Err(state.refuse("follow", "live", detail, &why).await);
        }
        let mut table = state.cfg.job_events(&remote)?.clone();
        state.cfg.job_records(&remote)?;
        table.wait_ms = table.wait_ms.min(LONGEST_WAIT);
        if self.0.len() == MOST_PER_SOCKET {
            let why = format!("a socket follows at most {MOST_PER_SOCKET} jobs at a time");
            return Err(state.refuse("follow", "live", detail, &why).await);
        }
        let Ok(permit) = state.follows.clone().try_acquire_owned() else {
            let why = format!("a server follows at most {MOST} jobs at a time");
            return Err(state.refuse("follow", "live", detail, &why).await);
        };
        // Another process may hold the log, so this waits on a thread of its own, as the end does.
        let audit = state.audit.clone();
        let write = move || audit.begin(Start::Follow, "live", detail);
        let noted = tokio::task::spawn_blocking(write).await;
        let begun = noted
            .map_err(message)?
            .map_err(|e| format!("not followed, the audit log cannot be written: {e}"))?;

        let stop = Arc::new(AtomicBool::new(false));
        self.0.insert(id.to_string(), stop.clone());
        let (state, out, tag) = (state.clone(), tell.clone(), id.clone());
        let read = move || {
            let _permit = permit;
            let mut cfg = (*state.cfg).clone();
            for entry in &mut cfg.federation {
                entry.hurry = Some(patience(entry));
            }
            let mut hub = Hub::new(&cfg, state.audit.clone(), "live");
            let on = || !stop.load(Ordering::Relaxed);
            let mut read = |cursor| jobs::page(&mut hub, &remote, &table, &job, cursor);
            let say = |frame: Value| out.blocking_send(frame);
            let each = |e: Event| {
                say(json!({ "type": "event", "id": tag, "name": e.name, "data": e.data }))
            };
            let mut page = |events: Vec<Event>, at: &jobs::Heard| {
                on() && events.into_iter().all(each)
                    && say(
                        json!({ "type": "at", "id": tag, "cursor": at.cursor, "held": at.held() }),
                    )
            };
            let ended = jobs::follow_from(&mut heard, &mut read, &mut page);
            let end = ended.and_then(|()| {
                let mut end = json!(jobs::end(&mut hub, &state.cfg, &remote, &job, &heard)?);
                (end["type"], end["job"]) = ("followed".into(), job.into());
                end["stopped"] = (!heard.whole).into();
                Ok(end)
            });
            let mut end = end.unwrap_or_else(|why| json!({ "type": "error", "message": why }));
            (end["cursor"], end["held"]) = (heard.cursor.into(), json!(heard.held()));
            end
        };
        let (thread, tell) = (tokio::task::spawn_blocking(read), tell.clone());
        tokio::spawn(async move {
            let mut end = last(thread.await);
            end["id"] = id;
            let mut how = Ending::told(&end);
            if !tell.send(end).await {
                how = how.because("the socket closed");
            }
            // Nobody waits for it here.
            tokio::task::spawn_blocking(move || begun.end(how));
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::{ask, join, next, send, server, Client};
    use axum::http::StatusCode;
    use axum::response::{IntoResponse, Response};
    use axum::{routing::post, Json, Router};
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};
    use weapon_core::config::{Config, ScanTools};

    /// A follow that still runs may write a line while the folder goes.
    fn clear(root: &std::path::Path) {
        while std::fs::remove_dir_all(root).is_err() && root.exists() {}
    }

    /// A scanner that behaves by the name of the job, and counts how often it is asked for events.
    async fn scanner() -> (RemoteMcp, Arc<AtomicUsize>) {
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        let route = post(move |Json(said): Json<Value>| {
            let count = count.clone();
            async move {
                if said["params"]["arguments"]["job"] == "hung" {
                    std::future::pending::<()>().await;
                }
                reply(&said, &count)
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let app = Router::new().route("/mcp", route);
        tokio::spawn(async move { axum::serve(listener, app).await });
        let mut scan: ScanTools =
            toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap();
        scan.events.as_mut().unwrap().page = 3;
        let scan = Some(scan);
        (
            RemoteMcp {
                name: "m".into(),
                url,
                new_tools: weapon_core::config::NewTools::Run,
                scan,
                ..RemoteMcp::default()
            },
            asked,
        )
    }

    fn reply(said: &Value, count: &AtomicUsize) -> Response {
        let result = match said["method"].as_str().unwrap() {
            "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
            "tools/list" => {
                let read = |n: &str| json!({ "name": n, "annotations": { "readOnlyHint": true } });
                let tools = ["masscan_jobs_events", "masscan_jobs_get"].map(read);
                json!({ "tools": tools })
            }
            "tools/call" => {
                let (tool, args) = (&said["params"]["name"], &said["params"]["arguments"]);
                let events = tool == "masscan_jobs_events";
                count.fetch_add(usize::from(events), Ordering::Relaxed);
                let job = args["job"].as_str().unwrap();
                let (after, most) = (args["after"].as_u64(), args["limit"].as_u64());
                let answer = match after.zip(most) {
                    Some((1.., _)) if job == "broken" => {
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response()
                    }
                    Some((after, most)) => page(job, after, most),
                    None if job == "nameless" => json!({}),
                    None if job == "again" => {
                        json!({ "state": "interrupted", "records": 30, "partial": true })
                    }
                    None => json!({ "state": job, "records": 8, "partial": false }),
                };
                json!({ "structuredContent": answer, "content": [] })
            }
            _ => json!({ "protocolVersion": "2025-06-18" }),
        };
        Json(json!({ "jsonrpc": "2.0", "id": said["id"], "result": result })).into_response()
    }

    fn page(job: &str, after: u64, most: u64) -> Value {
        let last = match job {
            "quiet" => 0,
            "endless" | "wide" => u64::MAX,
            "again" => 1,
            _ => 8,
        };
        let end = (after + most).min(last.max(after));
        let text = match job {
            "endless" => "x".repeat(4096),
            "wide" => "x".repeat(256 * 1024),
            _ => String::new(),
        };
        let event = |n| json!({ "type": "record", "data": { "n": n, "text": text } });
        json!({ "events": (after..end).map(event).collect::<Vec<_>>(), "cursor": end,
            "missed": if after == 0 && end > 0 { 2 } else { 0 }, "finished": job != "quiet" && end >= last })
    }

    async fn all(name: &str) -> (String, std::path::PathBuf, Arc<AtomicUsize>) {
        let (entry, asked) = scanner().await;
        let change = |cfg: &mut Config| cfg.federation = vec![entry.clone()];
        let (host, root) = server(name, change).await;
        (host, root, asked)
    }

    async fn client(host: &str) -> Client {
        let mut client = join(host, None).await.unwrap();
        assert_eq!(next(&mut client).await["scanners"][0]["name"], "m");
        client
    }

    fn follow(id: u64, job: &str, after: u64) -> Value {
        json!({ "type": "follow", "id": id, "remote": "m", "job": job, "after": after })
    }

    /// The next frame that is none of a running follow's own.
    async fn word(client: &mut Client) -> Value {
        loop {
            let frame = next(client).await;
            if !["at", "event"].contains(&frame["type"].as_str().unwrap()) {
                return frame;
            }
        }
    }

    async fn log(root: &std::path::Path, wanted: &str, times: usize) -> String {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let log = std::fs::read_to_string(root.join("audit.jsonl")).unwrap_or_default();
            if log.matches(wanted).count() == times {
                return log;
            }
            assert!(Instant::now() < end, "never {times} times {wanted}: {log}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn a_follow_whose_thread_is_lost_has_failed() {
        let lost = tokio::spawn(std::future::pending::<Value>());
        lost.abort();
        let said = last(lost.await);
        assert_eq!(said["type"], "error");
        assert!(said["message"].as_str().unwrap().contains("cancelled"));
    }

    #[tokio::test]
    async fn a_job_is_told_to_its_end_with_a_cursor_after_every_page() {
        let (host, root, _) = all("follow").await;
        let mut c = client(&host).await;
        send(&mut c, follow(1, "short", 0)).await;
        let (mut told, mut cursors) = (Vec::new(), Vec::new());
        let end = loop {
            let frame = next(&mut c).await;
            assert_eq!(frame["id"], 1);
            match frame["type"].as_str().unwrap() {
                "event" => told.push(frame["name"].as_str().unwrap().to_string()),
                "at" => cursors.push(frame["cursor"].as_u64().unwrap()),
                _ => break frame,
            }
        };
        assert_eq!(
            (told.len(), &*told[0], &*told[1]),
            (9, "m.missed", "m.record")
        );
        assert_eq!(cursors, [3, 6, 8]);
        let wanted = json!({ "type": "followed", "id": 1, "job": "short", "cursor": 8, "missed": 2,
            "state": "short", "records": 8, "partial": false, "stopped": false, "lost": false,
            "unsure": false, "held": 10 });
        assert_eq!(end, wanted);
        let log = log(&root, "\"follow.end\"", 1).await;
        assert_eq!(log.matches("\"follow\"").count(), 1, "{log}");
        // The id is free again, and a job without news is told as such until it is let go.
        send(&mut c, follow(1, "quiet", 0)).await;
        assert_eq!(
            next(&mut c).await,
            json!({ "type": "at", "id": 1, "cursor": 0, "held": 0 })
        );
        send(&mut c, json!({ "type": "unfollow", "id": 7 })).await;
        send(&mut c, json!({ "type": "unfollow", "id": 1 })).await;
        let end = word(&mut c).await;
        assert_eq!(
            (&end["type"], &end["stopped"], &end["state"]),
            (&json!("followed"), &json!(true), &json!("quiet"))
        );
        // A job whose state nobody tells has no known end.
        let end = ask(&mut c, follow(2, "nameless", 8)).await;
        assert_eq!((&end["type"], &end["cursor"]), (&json!("at"), &json!(8)));
        let end = next(&mut c).await;
        let why = end["message"].as_str().unwrap();
        assert!(why.contains("the state of nameless"), "{why}");
        clear(&root);
    }

    /// A scanner that was started again numbers its events anew, so its log ends before the cursor.
    #[tokio::test]
    async fn a_follow_says_when_a_restart_took_its_events() {
        let (host, root, _) = all("again").await;
        let mut c = client(&host).await;
        for (id, after) in [(1, 0), (2, 20), (3, 40)] {
            send(&mut c, follow(id, "again", after)).await;
            let end = word(&mut c).await;
            assert_eq!(end["type"], "followed", "{end}");
            assert_eq!(
                (&end["missed"], &end["lost"]),
                (&json!(if after == 0 { 2 } else { 0 }), &json!(true))
            );
        }
        clear(&root);
    }

    /// A scanner that was started again and has a log as long as the old one. Only the count tells it.
    #[tokio::test]
    async fn a_follow_that_brings_its_count_hears_of_a_loss_that_a_cursor_hides() {
        let (host, root, _) = all("longer").await;
        let mut c = client(&host).await;
        for (id, held, lost, unsure) in [(1, json!(1), true, false), (2, json!(null), false, true)]
        {
            let mut asked = follow(id, "longer", 8);
            asked["held"] = held;
            send(&mut c, asked).await;
            let end = word(&mut c).await;
            assert_eq!(
                (&end["lost"], &end["unsure"]),
                (&json!(lost), &json!(unsure)),
                "{end}"
            );
        }
        clear(&root);
    }

    /// Cut after every single frame, between two pages and in the middle of one.
    #[tokio::test]
    async fn a_dropped_socket_costs_no_event_and_doubles_none() {
        let (host, root, _) = all("drop").await;
        // What a page keeps: the events before a cursor. Answers whether the end came.
        async fn hear(c: &mut Client, most: usize, kept: &mut Vec<Value>, at: &mut u64) -> bool {
            let mut page = Vec::new();
            for _ in 0..most {
                let frame = next(c).await;
                match frame["type"].as_str().unwrap() {
                    "event" => page.push(frame["data"].clone()),
                    kind => {
                        kept.append(&mut page);
                        *at = frame["cursor"].as_u64().unwrap();
                        if kind == "followed" {
                            return true;
                        }
                    }
                }
            }
            false
        }
        let (mut whole, mut at) = (Vec::new(), 0);
        let mut c = client(&host).await;
        send(&mut c, follow(1, "short", 0)).await;
        assert!(hear(&mut c, 99, &mut whole, &mut at).await);
        assert_eq!(whole.len(), 9);
        for cut in 1..=13 {
            let (mut kept, mut at) = (Vec::new(), 0);
            let mut c = client(&host).await;
            send(&mut c, follow(1, "short", 0)).await;
            let ended = hear(&mut c, cut, &mut kept, &mut at).await;
            assert_eq!(ended, cut == 13, "{cut}");
            drop(c);
            let mut c = client(&host).await;
            send(&mut c, follow(1, "short", at)).await;
            assert!(hear(&mut c, 99, &mut kept, &mut at).await);
            assert_eq!(kept, whole, "cut after {cut} frames");
        }
        clear(&root);
    }

    /// A page that waits that long and no longer never leaves a living follow.
    #[tokio::test]
    async fn a_page_learns_how_long_a_scanner_may_be_silent() {
        let mut told = Vec::new();
        for timeout in [2, 5, 600] {
            let (mut entry, _) = scanner().await;
            entry.timeout_seconds = timeout;
            let one = |cfg: &mut Config| cfg.federation = vec![entry.clone()];
            let (host, root) = server(&format!("silence-{timeout}"), one).await;
            let mut c = join(&host, None).await.unwrap();
            told.push(
                next(&mut c).await["scanners"][0]["silence_ms"]
                    .as_u64()
                    .unwrap(),
            );
            clear(&root);
        }
        let grows = told[0] < told[1] && told[1] < told[2];
        assert!(told[0] > 2_000 && grows, "{told:?}");
        // No longer than a follow waits itself, however patient the entry is.
        assert!(told[2] < 60_000, "{told:?}");
    }

    /// A scanner may answer a page with megabytes, so what waits for a reader is bounded in bytes too.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_reader_that_does_not_read_holds_the_scanner_back() {
        let (host, root, asked) = all("wide").await;
        let mut c = client(&host).await;
        send(&mut c, follow(1, "wide", 0)).await;
        let mut before = usize::MAX;
        while before != asked.load(Ordering::Relaxed) {
            before = asked.load(Ordering::Relaxed);
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        // A page has 768 KiB of text; the system's own buffers take a few of them.
        assert!((1..=16).contains(&before), "{before} pages were read ahead");
        clear(&root);
    }

    /// A server may cut its tools into pages without end, each of them quick. Its list has the time of
    /// one question all the same, so the follow ends before a page takes the link for dead.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_follow_is_never_silent_for_longer_than_it_says() {
        let route = post(|Json(said): Json<Value>| async move {
            let result = match said["method"].as_str().unwrap() {
                "tools/list" => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    json!({ "tools": [], "nextCursor": "more" })
                }
                _ => json!({ "protocolVersion": "2025-06-18" }),
            };
            Json(json!({ "jsonrpc": "2.0", "id": said["id"], "result": result }))
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        tokio::spawn(
            async move { axum::serve(listener, Router::new().route("/mcp", route)).await },
        );
        let (mut entry, _) = scanner().await;
        (entry.url, entry.timeout_seconds) = (url, 2);
        let one = |cfg: &mut Config| cfg.federation = vec![entry.clone()];
        let (host, root) = server("pages", one).await;
        let mut c = join(&host, None).await.unwrap();
        let silence = next(&mut c).await["scanners"][0]["silence_ms"]
            .as_u64()
            .unwrap();
        send(&mut c, follow(1, "short", 0)).await;
        let said = tokio::time::timeout(Duration::from_millis(silence), next(&mut c)).await;
        let said = said.expect("nothing was said within silence_ms");
        let why = said["message"].as_str().unwrap();
        let late = why.contains("timed out") || why.contains("took longer");
        assert!(late, "{why}");
        clear(&root);
    }

    /// A scanner that hangs keeps one of the 16 places only for a short time.
    #[tokio::test]
    async fn a_scanner_that_hangs_ends_the_follow_soon() {
        let (host, root, _) = all("hung").await;
        let mut c = client(&host).await;
        let begun = Instant::now();
        send(&mut c, follow(1, "hung", 0)).await;
        assert_eq!(next(&mut c).await["type"], "error");
        assert!(begun.elapsed() < Duration::from_secs(30));
        clear(&root);
    }

    #[tokio::test]
    async fn a_follow_that_is_not_right_is_refused() {
        let (host, root, asked) = all("refuse").await;
        let mut c = client(&host).await;
        let with = |key: &str, value: Value| {
            let mut frame = follow(1, "short", 0);
            frame[key] = value;
            frame
        };
        for (frame, wanted) in [
            (with("local", json!("x")), crate::token::NEEDED),
            (with("surprise", json!(1)), "surprise"),
            (with("after", json!(-1)), "u64"),
            (with("after", json!("1")), "u64"),
            (with("job", json!("")), "`job` is empty"),
            (with("id", Value::Null), "`id`"),
            (with("id", json!(1.5)), "`id`"),
            (with("id", json!("")), "`id`"),
            (with("id", json!("i".repeat(65))), "`id`"),
            (with("remote", json!("nobody")), "how nobody tells events"),
        ] {
            let said = ask(&mut c, frame).await;
            assert_eq!(said["type"], "refused", "{said}");
            assert!(said["message"].as_str().unwrap().contains(wanted), "{said}");
        }
        assert_eq!(asked.load(Ordering::Relaxed), 0);
        clear(&root);

        let (mut entry, _) = scanner().await;
        entry.scan.as_mut().unwrap().records = None;
        let bare = |cfg: &mut Config| cfg.federation = vec![entry.clone()];
        let (host, root) = server("bare", bare).await;
        let mut c = client(&host).await;
        let said = ask(&mut c, follow(1, "short", 0)).await;
        let why = said["message"].as_str().unwrap();
        assert!(why.contains("how m tells records"), "{why}");
        clear(&root);

        let (entry, asked) = scanner().await;
        let closed = |cfg: &mut Config| {
            cfg.modes.orchestrate = false;
            cfg.federation = vec![entry.clone()];
        };
        let (host, root) = server("shut", closed).await;
        let mut c = join(&host, None).await.unwrap();
        let hello = next(&mut c).await;
        let why = "orchestrate mode is disabled";
        assert_eq!(
            (
                &hello["scanners"][0]["start"],
                &hello["scanners"][0]["stop"]
            ),
            (&json!(why), &json!(why))
        );
        assert_eq!(ask(&mut c, follow(1, "short", 0)).await["message"], why);
        log(&root, "\"asked\":\"follow\"", 1).await;
        clear(&root);

        let blind = |cfg: &mut Config| {
            cfg.modes.introspect = false;
            cfg.federation = vec![entry.clone()];
        };
        let (host, root) = server("blind-follow", blind).await;
        let mut c = join(&host, None).await.unwrap();
        next(&mut c).await;
        let said = ask(&mut c, follow(1, "short", 0)).await;
        assert_eq!(said["message"], "introspect mode is disabled");
        log(&root, "\"asked\":\"follow\"", 1).await;
        clear(&root);

        let deaf = |cfg: &mut Config| {
            cfg.audit_log = cfg.root.clone();
            cfg.federation = vec![entry.clone()];
        };
        let (host, root) = server("deaf", deaf).await;
        let mut c = client(&host).await;
        let said = ask(&mut c, follow(1, "short", 0)).await;
        let why = said["message"].as_str().unwrap();
        assert!(why.contains("not followed"), "{why}");
        assert_eq!(asked.load(Ordering::Relaxed), 0);
        clear(&root);
    }

    #[tokio::test]
    async fn a_socket_and_the_server_follow_a_bounded_number_of_jobs() {
        let (host, root, _) = all("many").await;
        let mut sockets = Vec::new();
        for _ in 0..MOST / MOST_PER_SOCKET {
            let mut c = client(&host).await;
            for id in 1..=MOST_PER_SOCKET as u64 {
                send(&mut c, follow(id, "quiet", 0)).await;
            }
            send(&mut c, follow(5, "quiet", 0)).await;
            let said = word(&mut c).await;
            assert_eq!(said["message"], "a socket follows at most 4 jobs at a time");
            sockets.push(c);
        }
        let mut late = client(&host).await;
        let said = ask(&mut late, follow(1, "quiet", 0)).await;
        assert_eq!(
            said["message"],
            "a server follows at most 16 jobs at a time"
        );
        log(&root, "\"refused\"", 5).await;
        send(&mut sockets[0], json!({ "type": "unfollow", "id": 2 })).await;
        assert_eq!(word(&mut sockets[0]).await["id"], 2);
        send(&mut sockets[0], follow(2, "short", 8)).await;
        assert_eq!(word(&mut sockets[0]).await["type"], "followed");
        // Sockets that go give their places back.
        drop(sockets);
        log(&root, "the socket closed", 15).await;
        let said = ask(&mut late, follow(1, "short", 8)).await;
        assert_eq!(said["type"], "at");
        clear(&root);
    }

    #[tokio::test]
    async fn a_follow_leaves_a_running_script_alone() {
        let (host, root, _) = all("beside").await;
        let mut c = client(&host).await;
        let run = |id: u8| json!({ "type": "run", "id": id, "script": "loop {}" });
        send(&mut c, run(1)).await;
        let said = ask(&mut c, follow(1, "short", 0)).await;
        assert_eq!(said["message"], "the id 1 is still in use");
        send(&mut c, follow(2, "broken", 0)).await;
        let said = word(&mut c).await;
        assert_eq!(
            (&said["type"], &said["id"], &said["cursor"]),
            (&json!("error"), &json!(2), &json!(3))
        );
        send(&mut c, follow(3, "short", 0)).await;
        assert_eq!(word(&mut c).await["type"], "followed");
        // The script is still known: no second one starts, and `stop` finds it.
        assert_eq!(
            ask(&mut c, run(4)).await["message"],
            "a script is already running"
        );
        let said = ask(&mut c, json!({ "type": "stop", "id": 5 })).await;
        assert_eq!((&said["type"], &said["id"]), (&json!("error"), &json!(1)));
        send(&mut c, follow(6, "quiet", 0)).await;
        send(&mut c, run(6)).await;
        assert_eq!(word(&mut c).await["message"], "the id 6 is still in use");
        clear(&root);
    }

    #[tokio::test]
    async fn an_unread_socket_holds_the_reader_back_and_a_closed_one_ends_it() {
        let (host, root, asked) = all("unread").await;
        let mut c = client(&host).await;
        send(&mut c, follow(1, "endless", 0)).await;
        let still = || async {
            let (mut before, end) = (0, Instant::now() + Duration::from_secs(60));
            loop {
                assert!(Instant::now() < end, "the scanner is read without end");
                tokio::time::sleep(Duration::from_millis(300)).await;
                let now = asked.load(Ordering::Relaxed);
                if now == before && now > 0 {
                    return now;
                }
                before = now;
            }
        };
        let held = still().await;
        for _ in 0..held * 4 {
            next(&mut c).await;
        }
        assert!(still().await > held, "it goes on once it is read");
        drop(c);
        log(&root, "the socket closed", 1).await;
        clear(&root);
    }
}
