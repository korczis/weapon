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
//!
//! A web page may open a socket to any address, and the same-origin policy does not stop it. So
//! the server itself refuses an origin that is neither its own loopback page nor configured
//! (`door.rs`). `run` and `save` also carry the server's local token in `local`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use serde_json::{json, Value};
use tokio::sync::mpsc::{channel, Receiver, Sender};
use tokio::task::JoinError;
use weapon_core::rhai_engine::{check, Fault, FUNCTIONS};
use weapon_core::scripts;

use crate::app::AppState;

/// The largest frame a client may send, and so the largest script.
const MAX_FRAME: usize = 256 * 1024;
/// Events a run may be ahead of its reader; then the script waits.
const AHEAD: usize = 256;

pub(crate) async fn upgrade(State(state): State<AppState>, socket: WebSocketUpgrade) -> Response {
    socket
        .max_message_size(MAX_FRAME)
        .on_upgrade(|socket| serve(state, socket))
}

async fn serve(state: AppState, mut socket: WebSocket) {
    let (tell, mut told) = channel(AHEAD);
    let mut session = Session {
        state,
        tell,
        running: None,
    };
    let mut frame = Some(session.hello().await);
    while let Some(next) = turn(&mut socket, &mut told, &mut session, frame).await {
        frame = next;
    }
}

/// Send `frame`, then wait for the next thing to say; `None` when the client is gone.
async fn turn(
    socket: &mut WebSocket,
    told: &mut Receiver<Value>,
    session: &mut Session,
    frame: Option<Value>,
) -> Option<Option<Value>> {
    if let Some(frame) = frame {
        socket.send(Message::Text(frame.to_string())).await.ok()?;
    }
    tokio::select! {
        event = told.recv() => {
            let last = |e: &Value| e["type"] == "result" || e["type"] == "error";
            session.running = session.running.take().filter(|_| !event.as_ref().is_some_and(last));
            Some(event)
        }
        message = socket.recv() => match message?.ok()? {
            Message::Text(text) => Some(session.answer(&text).await),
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
    tell: Sender<Value>,
    running: Option<Arc<AtomicBool>>,
}

/// A session that ends, by its client or with the server, ends its script too. It goes before
/// the receiver of the events does, so the script never runs on without a reader.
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

    async fn hello(&self) -> Value {
        let modes = &self.state.cfg.modes;
        json!({
            "type": "hello",
            "version": env!("CARGO_PKG_VERSION"),
            "functions": FUNCTIONS,
            "capabilities": self.ids().await,
            "files": self.files(),
            "orchestrate": modes.orchestrate,
            "exec": self.state.cfg.exec_allowed(),
        })
    }

    fn stop(&self) {
        if let Some(stop) = &self.running {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// The answer to one frame. A run answers later, through `tell`.
    async fn answer(&mut self, frame: &str) -> Option<Value> {
        let asked: Value = serde_json::from_str(frame).unwrap_or_default();
        let id = asked["id"].clone();
        match self.act(&asked, &id).await {
            Ok(Value::Null) => None,
            Ok(mut answer) => {
                answer["id"] = id;
                Some(answer)
            }
            Err(why) => Some(json!({ "type": "refused", "id": id, "message": why })),
        }
    }

    async fn act(&mut self, asked: &Value, id: &Value) -> Result<Value, String> {
        let text = |key: &str| asked[key].as_str().unwrap_or_default().to_string();
        let cfg = self.state.cfg.clone();
        let kind = asked["type"].as_str().unwrap_or_default();
        if ["run", "save"].contains(&kind) {
            self.state.knows(&text("local"), kind, "live")?;
        }
        match kind {
            "check" => {
                let items: Vec<_> = check(&text("script")).into_iter().collect();
                Ok(json!({ "type": "diagnostics", "items": items }))
            }
            "run" if self.running.is_some() => Err("a script is already running".into()),
            "run" => {
                self.run(id.clone(), text("script"), text("token")).await?;
                Ok(Value::Null)
            }
            "stop" => {
                self.stop();
                Ok(Value::Null)
            }
            "files" => {
                self.state.may_look("files", "live")?;
                Ok(json!({ "type": "files", "names": self.files() }))
            }
            "open" => {
                self.state.may_look("open", "live")?;
                let name = text("name");
                let script = scripts::open(&cfg, &name).map_err(|e| e.to_string())?;
                Ok(json!({ "type": "file", "name": name, "script": script }))
            }
            "save" => {
                let name = text("name");
                self.state.save_script(&name, &text("script")).await?;
                let names = self.files();
                let ids = self.ids().await;
                Ok(json!({ "type": "saved", "name": name, "names": names, "capabilities": ids }))
            }
            other => Err(format!("unknown request: {other}")),
        }
    }

    async fn run(&mut self, id: Value, script: String, token: String) -> Result<(), String> {
        let (stop, tell) = (Arc::new(AtomicBool::new(false)), self.tell.clone());
        let (events, tag) = (tell.clone(), id.clone());
        let began = Instant::now();
        let run = self
            .state
            .rhai_run(script, &token, "live", stop.clone(), move |event| {
                let mut frame = json!(event);
                frame["id"] = tag.clone();
                let _ = events.blocking_send(frame);
            });
        let run = run.await?;
        self.running = Some(stop);
        tokio::spawn(async move {
            let mut last = match ended(run.await) {
                Ok(value) => json!({ "type": "result", "value": value }),
                Err(fault) => json!({ "type": "error", "message": fault.message,
                    "line": fault.line, "column": fault.column }),
            };
            last["id"] = id;
            last["duration_ms"] = json!(began.elapsed().as_millis() as u64);
            let _ = tell.send(last).await;
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::Message as Frame;
    use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};
    use weapon_core::Config;

    type Client = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

    async fn server(name: &str, change: impl Fn(&mut Config)) -> (String, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("weapon-live-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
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

    async fn join(host: &str, origin: Option<&str>) -> Option<Client> {
        let mut request = format!("ws://{host}/live").into_client_request().unwrap();
        if let Some(origin) = origin {
            let origin = origin.parse().unwrap();
            request.headers_mut().insert("origin", origin);
        }
        connect_async(request).await.ok().map(|(client, _)| client)
    }

    /// Send a frame with the server's token, unless it brings its own.
    async fn send(client: &mut Client, mut frame: Value) {
        if frame.is_object() && frame["local"].is_null() {
            frame["local"] = json!("local");
        }
        client.send(Frame::text(frame.to_string())).await.unwrap();
    }

    async fn next(client: &mut Client) -> Value {
        let frame = client.next().await.unwrap().unwrap();
        serde_json::from_str(frame.to_text().unwrap()).unwrap()
    }

    async fn ask(client: &mut Client, frame: Value) -> Value {
        send(client, frame).await;
        next(client).await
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
            json!({ "type": "save", "id": 8, "name": "../x.rhai" }),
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
            cfg.exec_token = "t".into();
        };
        let (host, root) = server("token", open).await;
        let mut c = join(&host, None).await.unwrap();
        assert_eq!(next(&mut c).await["exec"], true);
        let sh = |token: &str| json!({ "type": "run", "id": 1, "script": "sh(\"true\")", "token": token });
        let said = ask(&mut c, sh("wrong")).await;
        assert!(said["message"]
            .as_str()
            .unwrap()
            .contains("exec mode is disabled"));
        assert_eq!(ask(&mut c, sh("t")).await["type"], "call");
        std::fs::remove_dir_all(root).unwrap();

        let (host, root) = server("closed", |cfg| cfg.modes.orchestrate = false).await;
        let mut c = join(&host, None).await.unwrap();
        next(&mut c).await;
        for kind in ["run", "save"] {
            let said = ask(&mut c, json!({ "type": kind, "id": 1, "name": "a.rhai" })).await;
            assert_eq!(said["message"], "orchestrate mode is disabled");
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
