//! `/live`: a Rhai editor's WebSocket, one flat JSON object per text frame.
//!
//! A request carries an `id`, and every answer to it carries the same one:
//!
//! | request | answers |
//! |---|---|
//! | (on opening) | `hello` |
//! | `check` {script} | `diagnostics` {items} |
//! | `run` {local, script, token?} | `print`, `log`, `call`, `done`, then `result` or `error` |
//! | `stop` | the running script's `error` |
//! | `files` | `files` {names} |
//! | `open` {name} | `file` {name, script} |
//! | `save` {local, name, script} | `saved` {name, names, capabilities} |
//! | `follow` {local, remote, job, after?} | see `follow.rs` |
//! | `unfollow` | the `followed` of the follow with that id, or nothing |
//!
//! A request that is turned down is answered with `refused` {message}, and so is one with a key it does
//! not take or without one it needs.
//!
//! A web page may open a socket to any address, and the same-origin policy does not stop it. So
//! the server itself refuses an origin that is neither its own loopback page nor configured
//! (`door.rs`). `run`, `save` and `follow` also carry the server's local token in `local`.
//!
//! Anybody who passes the door may open a socket, so there are at most [`MOST`], and one that never
//! showed the token is closed when nothing was said on it for [`IDLE`]. What waits for a reader is
//! bounded in frames and in bytes (`outbox.rs`), and one that takes no frame for [`READS`] is closed,
//! whatever it showed.

use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::{json, Map, Value};
use tokio::sync::OwnedSemaphorePermit;
use tokio::task::JoinError;
use tokio::time::timeout;
use weapon_core::config::RemoteMcp;
use weapon_core::operations::OPERATIONS;
use weapon_core::rhai_engine::{Fault, FUNCTIONS};
use weapon_core::scripts;
use weapon_core::secret::{Known, Shown};

use crate::app::AppState;
use crate::follow::{self, Follow, Follows};
use crate::outbox::{outbox, Frame, Tell, Told};

/// The largest frame a client may send, and so the largest script.
const MAX_FRAME: usize = 256 * 1024;
/// The sockets that a server keeps open at a time.
pub const MOST: usize = 64;
/// How long a socket stays that shows no token and says nothing.
pub const IDLE: Duration = Duration::from_secs(600);
/// How long a socket may take for one frame.
pub const READS: Duration = Duration::from_secs(30);

/// The requests, once: the word on the wire, and what stands beside it. The list of the document
/// comes from here, and the compiler asks for an answer to each.
macro_rules! requests {
    ($($word:literal => $name:ident($takes:ty),)*) => {
        #[derive(Deserialize)]
        #[serde(tag = "type")]
        enum Ask {
            $(#[serde(rename = $word)] $name($takes),)*
        }

        /// What a client may ask.
        pub(crate) const REQUESTS: &[&str] = &[$($word),*];
    };
}

requests! {
    "check" => Check(Check),
    "run" => Run(Locked<Run>),
    "stop" => Stop(Nothing),
    "files" => Files(Nothing),
    "open" => Open(Open),
    "save" => Save(Locked<Save>),
    "follow" => Follow(Locked<Follow>),
    "unfollow" => Unfollow(Nothing),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    script: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    script: String,
    /// The exec token, only for `sh()`.
    token: Option<Shown>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Open {
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    name: String,
    script: String,
}

/// A request that needs the server's local token. What it asks can be read only by showing it.
struct Locked<T> {
    shown: Shown,
    asked: Map<String, Value>,
    takes: PhantomData<T>,
}

impl<'de, T> Deserialize<'de> for Locked<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let mut asked = Map::deserialize(from)?;
        let shown = asked.remove("local");
        let shown = shown.as_ref().and_then(Value::as_str).unwrap_or_default();
        Ok(Self {
            shown: shown.into(),
            asked,
            takes: PhantomData,
        })
    }
}

impl<T: DeserializeOwned> Locked<T> {
    async fn open(self, session: &mut Session, kind: &str) -> Result<(Known, T), String> {
        let known = session.state.knows(&self.shown, kind, "live").await?;
        session.known = true;
        session.state = session.state.by(known.who());
        let asked = serde_json::from_value(self.asked.into());
        Ok((known, asked.map_err(|e| e.to_string())?))
    }
}

pub(crate) async fn upgrade(State(state): State<AppState>, socket: WebSocketUpgrade) -> Response {
    let Ok(place) = state.sockets.clone().try_acquire_owned() else {
        let why = format!("a server keeps at most {MOST} sockets open");
        state.turn_away("GET /live", "live", &why).await;
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": why })),
        )
            .into_response();
    };
    let socket = socket.max_message_size(MAX_FRAME);
    socket.on_upgrade(|socket| serve(state, socket, place))
}

async fn serve(state: AppState, mut socket: WebSocket, _place: OwnedSemaphorePermit) {
    let (tell, mut told) = outbox();
    let mut session = Session {
        state,
        tell,
        known: false,
        running: None,
        follows: Follows::default(),
    };
    let mut frame = Some(Frame::new(session.hello().await));
    loop {
        let (known, idle) = (session.known, session.state.idle);
        let turn = turn(&mut socket, &mut told, &mut session, frame);
        let next = match known {
            true => turn.await,
            false => timeout(idle, turn).await.ok().flatten(),
        };
        let Some(next) = next else { break };
        frame = next;
    }
}

/// Send `frame`, then wait for the next thing to say; `None` when the client is gone.
async fn turn(
    socket: &mut WebSocket,
    told: &mut Told,
    session: &mut Session,
    frame: Option<Frame>,
) -> Option<Option<Frame>> {
    if let Some(mut frame) = frame {
        let sent = socket.send(Message::Text(frame.text()));
        timeout(session.state.reads, sent).await.ok()?.ok()?;
    }
    tokio::select! {
        event = told.recv() => {
            session.told(event.as_ref()?);
            Some(event)
        }
        message = socket.recv() => match message?.ok()? {
            Message::Text(text) => Some(session.answer(&text).await.map(Frame::new)),
            Message::Close(_) => None,
            _ => Some(None),
        },
    }
}

/// How a run ended: a script whose thread was lost has failed like any other.
fn ended(run: Result<Result<String, Fault>, JoinError>) -> Result<String, Fault> {
    run.map_err(|e| Fault::from(e.to_string()))?
}

struct Session {
    state: AppState,
    tell: Tell,
    /// Its client has shown the local token.
    known: bool,
    running: Option<Running>,
    follows: Follows,
}

struct Running {
    id: Value,
    stop: Arc<AtomicBool>,
}

/// A session that ends, by its client or with the server, ends its script too, and [`Follows`] end
/// likewise. It goes before the receiver of the events does, so none runs on without a reader.
impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Session {
    /// The ids of the capabilities, none when introspect mode is off.
    async fn ids(&self) -> Vec<String> {
        if self.state.cfg.may_look().is_err() {
            return Vec::new();
        }
        let reg = self.state.registry().await;
        reg.all().iter().map(|c| c.id.clone()).collect()
    }

    /// The names of the scripts, none when introspect mode is off.
    fn files(&self) -> Vec<String> {
        let open = self.state.cfg.may_look();
        open.map_or_else(|_| Vec::new(), |()| scripts::names(&self.state.cfg))
    }

    /// The scanners, none when introspect mode is off: why weapon may not start or stop a job
    /// there (null when it may), where a page finds what it shows of an event, and after how many
    /// milliseconds without a frame a follow is dead.
    fn scanners(&self) -> Vec<Value> {
        let cfg = &self.state.cfg;
        let told = |r: &RemoteMcp| {
            let scan = r.scan.as_ref().filter(|_| cfg.may_look().is_ok())?;
            let not = |tool: &str| cfg.may_change(&r.name, tool).err();
            Some(
                json!({ "name": r.name, "start": not(&scan.start), "stop": not(&scan.cancel),
                "silence_ms": follow::silence(r),
                "places": scan.places() }),
            )
        };
        cfg.federation.iter().filter_map(told).collect()
    }

    async fn hello(&self) -> Value {
        let modes = &self.state.cfg.modes;
        json!({
            "type": "hello",
            "version": env!("CARGO_PKG_VERSION"),
            "functions": FUNCTIONS,
            "capabilities": self.ids().await,
            "files": self.files(),
            "operations": OPERATIONS,
            "page_tools": crate::mcp::page_tools(),
            "scanners": self.scanners(),
            "introspect": modes.introspect,
            "orchestrate": modes.orchestrate,
            "exec": self.state.cfg.exec_allowed(),
        })
    }

    fn stop(&self) {
        if let Some(script) = &self.running {
            script.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Notice the last word of a script or of a follow. Only the id says whose it is: a follow
    /// that fails must leave the running script where `stop` finds it.
    fn told(&mut self, event: &Frame) {
        if let Some(id) = &event.ends {
            self.follows.over(id);
            self.running.take_if(|script| script.id == *id);
        }
    }

    /// Answers are told apart by their id alone, so no two requests share one.
    fn unused(&self, id: &Value) -> Result<(), String> {
        let runs = self.running.as_ref().is_some_and(|s| s.id == *id);
        if runs || self.follows.has(id) {
            return Err(format!("the id {id} is still in use"));
        }
        Ok(())
    }

    /// The answer to one frame. A run answers later, through `tell`.
    async fn answer(&mut self, frame: &str) -> Option<Value> {
        let mut asked: Map<_, _> = serde_json::from_str(frame).unwrap_or_default();
        let id = asked.remove("id").unwrap_or_default();
        match self.act(asked, &id).await {
            Ok(Value::Null) => None,
            Ok(mut answer) => {
                answer["id"] = id;
                Some(answer)
            }
            Err(why) => Some(json!({ "type": "refused", "id": id, "message": why })),
        }
    }

    async fn act(&mut self, asked: Map<String, Value>, id: &Value) -> Result<Value, String> {
        let asked = serde_json::from_value(asked.into()).map_err(|e| e.to_string())?;
        match asked {
            Ask::Check(Check { script }) => {
                let items = self.state.check(script).await;
                Ok(json!({ "type": "diagnostics", "items": items }))
            }
            Ask::Run(locked) => {
                let (known, asked) = locked.open(self, "run").await?;
                self.run(&known, id.clone(), asked).await?;
                Ok(Value::Null)
            }
            Ask::Stop(Nothing {}) => {
                self.stop();
                Ok(Value::Null)
            }
            Ask::Follow(locked) => {
                let (known, asked) = locked.open(self, "follow").await?;
                self.unused(id)?;
                self.follows
                    .begin(&known, &self.state, &self.tell, id, asked)
                    .await?;
                Ok(Value::Null)
            }
            Ask::Unfollow(Nothing {}) => {
                self.follows.end(id);
                Ok(Value::Null)
            }
            Ask::Files(Nothing {}) => {
                self.state.may_look("files", "live").await?;
                Ok(json!({ "type": "files", "names": self.files() }))
            }
            Ask::Open(Open { name }) => {
                self.state.may_look("open", "live").await?;
                let script = scripts::open(&self.state.cfg, &name).map_err(|e| e.to_string())?;
                Ok(json!({ "type": "file", "name": name, "script": script }))
            }
            Ask::Save(locked) => {
                let (known, Save { name, script }) = locked.open(self, "save").await?;
                self.state.save_script(&known, &name, &script).await?;
                let names = self.files();
                let ids = self.ids().await;
                Ok(json!({ "type": "saved", "name": name, "names": names, "capabilities": ids }))
            }
        }
    }

    async fn run(&mut self, known: &Known, id: Value, asked: Run) -> Result<(), String> {
        if self.running.is_some() {
            return Err("a script is already running".into());
        }
        self.unused(&id)?;
        let token = asked.token.unwrap_or_default();
        let (stop, tell) = (Arc::new(AtomicBool::new(false)), self.tell.clone());
        let (events, tag) = (tell.clone(), id.clone());
        let began = Instant::now();
        let run = self
            .state
            .rhai_run(known, asked.script, &token, stop.clone(), move |event| {
                let mut frame = json!(event);
                frame["id"] = tag.clone();
                events.blocking_send(frame);
            });
        let run = run.await?;
        self.running = Some(Running {
            id: id.clone(),
            stop,
        });
        tokio::spawn(async move {
            let mut last = match ended(run.await) {
                Ok(value) => json!({ "type": "result", "value": value }),
                Err(fault) => json!({ "type": "error", "message": fault.message,
                    "line": fault.line, "column": fault.column }),
            };
            last["id"] = id;
            last["duration_ms"] = json!(began.elapsed().as_millis() as u64);
            tell.send(last).await;
        });
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::app::tests::TOKEN;
    use futures_util::{SinkExt, StreamExt};
    use std::sync::atomic::AtomicU64;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::Message as Frame;
    use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};
    use weapon_core::Config;

    pub type Client = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

    /// A folder of this server alone, also when two tests give one name.
    fn place(name: &str) -> std::path::PathBuf {
        static SERVERS: AtomicU64 = AtomicU64::new(0);
        let (own, nth) = (std::process::id(), SERVERS.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!("weapon-live-{name}-{own}-{nth}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    pub async fn server(name: &str, change: impl Fn(&mut Config)) -> (String, std::path::PathBuf) {
        let root = place(name);
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        std::fs::write(root.join("scripts/say.sh"), "echo \"said $1\"\n").unwrap();
        let mut cfg = Config {
            root: root.clone(),
            audit_log: root.join("audit.jsonl"),
            local_token: "local".into(),
            ..Config::default()
        };
        change(&mut cfg);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        tokio::spawn(crate::http::serve_on(cfg, listener, std::future::pending()));
        (host, root)
    }

    pub async fn join(host: &str, origin: Option<&str>) -> Option<Client> {
        let mut request = format!("ws://{host}/live").into_client_request().unwrap();
        if let Some(origin) = origin {
            let origin = origin.parse().unwrap();
            request.headers_mut().insert("origin", origin);
        }
        connect_async(request).await.ok().map(|(client, _)| client)
    }

    /// Send a frame, one that needs the server's token with it, unless it brings its own.
    pub async fn send(client: &mut Client, mut frame: Value) {
        let locked = ["run", "save", "follow"]
            .iter()
            .any(|t| frame["type"] == *t);
        if locked && frame["local"].is_null() {
            frame["local"] = json!("local");
        }
        client.send(Frame::text(frame.to_string())).await.unwrap();
    }

    /// The next frame. A server that says nothing more fails the test, which would wait for ever.
    pub async fn next(client: &mut Client) -> Value {
        let frame = timeout(Duration::from_secs(60), client.next()).await;
        let frame = frame.expect("the server says nothing").unwrap().unwrap();
        serde_json::from_str(frame.to_text().unwrap()).unwrap()
    }

    pub async fn ask(client: &mut Client, frame: Value) -> Value {
        send(client, frame).await;
        next(client).await
    }

    #[tokio::test]
    async fn a_server_keeps_a_bounded_number_of_sockets() {
        let (host, root) = server("full", |_| ()).await;
        let mut all = Vec::new();
        for _ in 0..64 {
            all.push(join(&host, None).await.unwrap());
        }
        assert!(join(&host, None).await.is_none());
        // One that goes makes room.
        drop(all.pop());
        let end = Instant::now() + std::time::Duration::from_secs(20);
        let mut back = false;
        while !back {
            assert!(Instant::now() < end, "the place is not given back");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            back = join(&host, None).await.is_some();
        }
        let log = std::fs::read_to_string(root.join("audit.jsonl")).unwrap();
        assert!(log.contains("at most 64 sockets"), "{log}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A server whose state is not as at every start.
    async fn altered(name: &str, change: impl Fn(&mut AppState)) -> (String, std::path::PathBuf) {
        let root = place(name);
        let cfg = Config {
            root: root.clone(),
            audit_log: root.join("audit.jsonl"),
            local_token: "local".into(),
            ..Config::default()
        };
        let mut state = AppState::new(cfg);
        change(&mut state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let app = crate::http::router(state);
        tokio::spawn(async move { axum::serve(listener, app).await });
        (host, root)
    }

    /// A stranger may ask for the faults of a script. One frame held every request of the server: with
    /// each `switch` in another the time doubled.
    #[tokio::test]
    async fn a_stranger_cannot_hold_the_server_with_a_script() {
        let (host, root) = server("nested", |_| ()).await;
        let mut c = join(&host, None).await.unwrap();
        next(&mut c).await;
        let begun = Instant::now();
        let nested = format!("{}1{}", "switch 1 { _ => ".repeat(24), "}".repeat(24));
        let said = ask(
            &mut c,
            json!({ "type": "check", "id": 1, "script": nested }),
        )
        .await;
        assert_eq!(said["items"], json!([]));
        let took = begun.elapsed();
        assert!(took < Duration::from_secs(5), "{took:?}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Whoever showed the token may be silent, but not leave what it asked for unread.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_socket_that_takes_no_frame_is_closed() {
        let (host, root) = altered("takes-nothing", |state| {
            state.reads = Duration::from_millis(500)
        })
        .await;
        let mut c = join(&host, None).await.unwrap();
        next(&mut c).await;
        let script = r#"let s = "x"; s.pad(500000, "x"); loop { print(s) }"#;
        send(&mut c, json!({ "type": "run", "id": 1, "script": script })).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        // What the system still held comes, and then the end; the script does not go on.
        let rest = async { while let Some(Ok(_)) = c.next().await {} };
        let ended = timeout(Duration::from_secs(5), rest).await;
        assert!(ended.is_ok(), "the socket is still open");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_socket_without_a_token_does_not_stay_in_silence() {
        let (host, root) = altered("idle", |state| state.idle = Duration::from_millis(500)).await;
        let (mut quiet, mut known) = (join(&host, None).await, join(&host, None).await);
        let (quiet, known) = (quiet.as_mut().unwrap(), known.as_mut().unwrap());
        next(quiet).await;
        next(known).await;
        let said = ask(known, json!({ "type": "run", "id": 1, "script": "1" })).await;
        assert_eq!(said["type"], "result", "{said}");
        let ended = timeout(Duration::from_secs(10), quiet.next()).await;
        let ended = ended.expect("the silent socket is still open");
        assert!(!matches!(ended, Some(Ok(Frame::Text(_)))), "{ended:?}");
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(
            ask(known, json!({ "type": "files", "id": 2 })).await["type"],
            "files"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_script_whose_thread_is_lost_has_failed() {
        let lost = tokio::spawn(std::future::pending::<Result<String, Fault>>());
        lost.abort();
        assert!(ended(lost.await).unwrap_err().message.contains("cancelled"));
        assert_eq!(ended(Ok(Ok("1".into()))).unwrap(), "1");
    }

    #[tokio::test]
    async fn a_script_is_checked_run_saved_and_opened() {
        let (host, root) = server("all", |_| {}).await;
        assert!(join(&host, Some("https://b.example")).await.is_none());
        let own = format!("http://{host}");
        let mut c = join(&host, Some(&own)).await.unwrap();
        let hello = next(&mut c).await;
        assert_eq!(hello["type"], "hello");
        assert_eq!(hello["capabilities"], json!(["local-say-sh"]));
        assert_eq!(hello["functions"][0]["name"], "list");
        assert_eq!(hello["operations"], json!(OPERATIONS));
        assert_eq!(
            (&hello["scanners"], &hello["introspect"]),
            (&json!([]), &json!(true))
        );

        let said = ask(
            &mut c,
            json!({ "type": "check", "id": 1, "script": "let = 1" }),
        )
        .await;
        assert_eq!(
            (&said["id"], &said["items"][0]["line"]),
            (&json!(1), &json!(1))
        );
        let said = ask(&mut c, json!({ "type": "check", "id": 2, "script": "1" })).await;
        assert_eq!(said["items"], json!([]));

        let script = r#"print("a"); invoke("local-say-sh", ["b"]); 3"#;
        send(&mut c, json!({ "type": "run", "id": 3, "script": script })).await;
        let mut seen = Vec::new();
        for _ in 0..4 {
            let frame = next(&mut c).await;
            assert_eq!(frame["id"], 3);
            seen.push(frame["type"].as_str().unwrap().to_string());
            assert!(frame["type"] != "result" || frame["value"] == "3");
        }
        assert_eq!(seen, ["print", "call", "done", "result"]);

        let run = json!({ "type": "run", "id": 4, "script": "let a = 1;\nnope(a)" });
        let said = ask(&mut c, run).await;
        assert_eq!((&said["type"], &said["line"]), (&json!("error"), &json!(2)));

        let save = json!({ "type": "save", "id": 5, "name": "x.rhai", "script": "40 + 2" });
        let said = ask(&mut c, save).await;
        assert_eq!(said["names"], json!(["x.rhai"]));
        assert_eq!(said["capabilities"].as_array().unwrap().len(), 2, "{said}");
        let said = ask(&mut c, json!({ "type": "open", "id": 6, "name": "x.rhai" })).await;
        assert_eq!(said["script"], "40 + 2");
        let said = ask(&mut c, json!({ "type": "files", "id": 7 })).await;
        assert_eq!(said["names"], json!(["x.rhai"]));
        for refused in [
            json!({ "type": "open", "id": 8, "name": "../x.rhai" }),
            json!({ "type": "save", "id": 8, "name": "../x.rhai", "script": "1" }),
            json!({ "type": "dance", "id": 8 }),
        ] {
            assert_eq!(ask(&mut c, refused).await["type"], "refused");
        }
        c.send(Frame::Ping(vec![])).await.unwrap();
        assert!(c.next().await.unwrap().unwrap().is_pong());
        assert_eq!(ask(&mut c, json!("no request")).await["id"], Value::Null);
        c.close(None).await.unwrap();
        let log = std::fs::read_to_string(root.join("audit.jsonl")).unwrap();
        assert!(log.contains("rhai.save"), "{log}");
        assert!(log.contains("\"caller\":\"live\""), "{log}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_script_is_run_or_saved_only_with_the_local_token() {
        let (host, root) = server("local", |_| {}).await;
        let mut c = join(&host, None).await.unwrap();
        next(&mut c).await;
        for kind in ["run", "save"] {
            let asked =
                json!({ "type": kind, "id": 1, "name": "a.rhai", "script": "1", "local": "x" });
            let said = ask(&mut c, asked).await;
            assert_eq!(said["message"], crate::token::NEEDED);
        }
        let log = std::fs::read_to_string(root.join("audit.jsonl")).unwrap();
        assert_eq!(log.matches("\"refused\"").count(), 2, "{log}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Each request as it has to be, with everything it takes.
    fn right() -> [Value; 8] {
        let follow =
            json!({ "type": "follow", "local": "local", "remote": "m", "job": "j", "after": 0 });
        [
            json!({ "type": "check", "script": "1" }),
            json!({ "type": "run", "local": "local", "script": "1", "token": "" }),
            json!({ "type": "stop" }),
            json!({ "type": "files" }),
            json!({ "type": "open", "name": "x.rhai" }),
            json!({ "type": "save", "local": "local", "name": "x.rhai", "script": "1" }),
            follow,
            json!({ "type": "unfollow" }),
        ]
    }

    #[test]
    fn every_request_has_its_right_form() {
        let words = right().map(|r| r["type"].as_str().unwrap().to_string());
        assert_eq!(words.as_slice(), REQUESTS);
        for whole in right() {
            assert!(serde_json::from_value::<Ask>(whole).is_ok());
        }
    }

    #[tokio::test]
    async fn a_request_that_is_mistyped_is_refused_and_changes_nothing() {
        let (host, root) = server("mistyped", |_| {}).await;
        let mut c = join(&host, None).await.unwrap();
        next(&mut c).await;
        let save = json!({ "type": "save", "id": 1, "name": "x.rhai", "script": "40 + 2" });
        assert_eq!(ask(&mut c, save).await["type"], "saved");
        let saved = root.join(".weapon/scripts/x.rhai");

        let limit = std::time::Duration::from_secs(2);
        for whole in right() {
            // One key too many, then each that it needs left out, or put in as a list.
            let mut wrong = vec![(whole.clone(), "scirpt")];
            wrong[0].0["scirpt"] = json!("1");
            for key in ["script", "name", "remote", "job"] {
                if whole[key].is_string() {
                    let (mut less, mut list) = (whole.clone(), whole.clone());
                    less.as_object_mut().unwrap().remove(key);
                    list[key] = json!(["1"]);
                    wrong.extend([(less, key), (list, "sequence")]);
                }
            }
            for (frame, word) in wrong {
                c.send(Frame::text(frame.to_string())).await.unwrap();
                let said = tokio::time::timeout(limit, next(&mut c)).await;
                let said = said.expect("each frame is answered");
                assert_eq!(said["type"], "refused", "{frame}: {said}");
                let why = said["message"].as_str().unwrap();
                assert!(why.contains(word), "{frame}: {why}");
                assert_eq!(std::fs::read_to_string(&saved).unwrap(), "40 + 2");
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn the_editor_gets_no_names_when_introspect_is_off() {
        let (host, root) = server("blind", |cfg| cfg.modes.introspect = false).await;
        let mut c = join(&host, None).await.unwrap();
        std::fs::create_dir_all(root.join(".weapon/scripts")).unwrap();
        std::fs::write(root.join(".weapon/scripts/plan.rhai"), "1").unwrap();
        let hello = next(&mut c).await;
        assert_eq!(
            (&hello["capabilities"], &hello["files"]),
            (&json!([]), &json!([]))
        );
        let files = ask(&mut c, json!({ "type": "files", "id": 1 })).await;
        assert_eq!(files["message"], "introspect mode is disabled");
        let said = ask(
            &mut c,
            json!({ "type": "open", "id": 2, "name": "plan.rhai" }),
        )
        .await;
        assert_eq!(said["message"], "introspect mode is disabled");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn one_script_runs_at_a_time_and_stops_when_asked_or_left() {
        let (host, root) = server("stop", |_| {}).await;
        let mut c = join(&host, None).await.unwrap();
        next(&mut c).await;
        let endless = |id: u8| json!({ "type": "run", "id": id, "script": "loop {}" });
        send(&mut c, json!({ "type": "stop", "id": 0 })).await;
        send(&mut c, endless(1)).await;
        assert_eq!(
            ask(&mut c, endless(2)).await["message"],
            "a script is already running"
        );
        let said = ask(&mut c, json!({ "type": "stop", "id": 3 })).await;
        assert_eq!((&said["type"], &said["id"]), (&json!("error"), &json!(1)));
        // A script without a reader ends: it writes nothing more to the log.
        let flood = json!({ "type": "run", "id": 4, "script": "loop { log(\"on\") }" });
        assert_eq!(ask(&mut c, flood).await["type"], "log");
        c.close(None).await.unwrap();
        while c.next().await.is_some_and(|frame| frame.is_ok()) {}
        let log = || std::fs::metadata(root.join("audit.jsonl")).unwrap().len();
        let mut before = 0;
        for _ in 0..50 {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            if log() == before {
                break;
            }
            before = log();
        }
        assert_eq!(log(), before, "the script still runs");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn the_shell_needs_the_callers_token_and_a_closed_mode_refuses() {
        let open = |cfg: &mut Config| {
            cfg.modes.exec = true;
            cfg.exec_token = TOKEN.into();
        };
        let (host, root) = server("token", open).await;
        let mut c = join(&host, None).await.unwrap();
        assert_eq!(next(&mut c).await["exec"], true);
        let sh = |token: &str| json!({ "type": "run", "id": 1, "script": "sh(\"true\")", "token": token });
        let said = ask(&mut c, sh("wrong")).await;
        assert!(said["message"]
            .as_str()
            .unwrap()
            .contains("invalid or missing exec token"));
        assert_eq!(ask(&mut c, sh(TOKEN)).await["type"], "call");
        // The call ends with its run, and then nine more wrong ones are answered.
        assert_eq!(next(&mut c).await["type"], "done");
        assert_eq!(next(&mut c).await["type"], "result");
        for _ in 1..weapon_core::secret::WRONG {
            ask(&mut c, sh("wrong")).await;
        }
        let said = ask(&mut c, sh(TOKEN)).await;
        let why = said["message"].as_str().unwrap();
        assert!(why.starts_with(crate::app::tests::MANY), "{said}");
        std::fs::remove_dir_all(root).unwrap();

        let (host, root) = server("closed", |cfg| cfg.modes.orchestrate = false).await;
        let mut c = join(&host, None).await.unwrap();
        next(&mut c).await;
        for asked in [
            json!({ "type": "run", "id": 1, "script": "1" }),
            json!({ "type": "save", "id": 1, "name": "a.rhai", "script": "1" }),
        ] {
            let said = ask(&mut c, asked).await;
            assert_eq!(said["message"], "orchestrate mode is disabled");
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
