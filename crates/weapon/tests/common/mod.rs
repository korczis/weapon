//! Shared helpers for the neighbour tests.
#![allow(dead_code)] // each test binary uses a different subset of these helpers

//! Each test file (`neighbours`, `majordomus`, ...) starts
//! a real server on a free port in a folder of its own and attaches a weapon [`Hub`] to it, so the
//! spawning and the wait belong here, not copied per file.
//!
//! `scripts/neighbours.sh` finds or builds the programs and names them in the environment; the
//! tests are marked ignored so that a plain `cargo test` says it left them out.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use weapon_core::audit::Audit;
use weapon_core::config::{Config, NewTools, RemoteMcp};
use weapon_core::remote::Hub;

pub mod desk;

pub struct Neighbour {
    pub child: Child,
    pub dir: PathBuf,
    pub url: String,
}

impl Drop for Neighbour {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A process that ends with its test.
pub struct Ended(pub Child);

impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Start a program that has to be told its port. The port was free a moment ago; when somebody else took
/// it meanwhile, the program ends, and is started with another one.
pub fn start(program: &str, name: &str, set: impl Fn(&mut Command, &str, &PathBuf)) -> Neighbour {
    let program = std::env::var(program)
        .unwrap_or_else(|_| panic!("{program} names no program; run scripts/neighbours.sh"));
    let try_one = |_| {
        let free = TcpListener::bind(ANY).unwrap().local_addr().unwrap();
        let port = free.port().to_string();
        let dir = std::env::temp_dir().join(format!("weapon-{name}-{}-{port}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut command = Command::new(&program);
        set(&mut command, &port, &dir);
        let command = command.stdin(Stdio::null()).stdout(Stdio::null());
        let mut started = Neighbour {
            child: command.stderr(Stdio::null()).spawn().unwrap(),
            dir,
            url: format!("http://127.0.0.1:{port}/mcp"),
        };
        let pause = Duration::from_millis(100);
        let mut lives = || started.child.try_wait().unwrap().is_none();
        let end = Instant::now() + Duration::from_secs(60);
        while lives() && TcpStream::connect(free).is_err() {
            assert!(Instant::now() < end, "{name} does not listen");
            std::thread::sleep(pause);
        }
        // Whoever answers may be the other one, and then this one is about to end.
        std::thread::sleep(pause * 3);
        lives().then_some(started)
    };
    let started = (0..5).find_map(try_one);
    started.unwrap_or_else(|| panic!("{name} ends as soon as it is started"))
}

impl Neighbour {
    pub fn hub(&self, mut entry: RemoteMcp) -> Hub {
        entry.url = self.url.clone();
        entry.new_tools = NewTools::Run;
        let cfg = Config {
            federation: vec![entry.clone()],
            ..Config::default()
        };
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let mut hub = Hub::new(&cfg, Audit::new(self.dir.join("audit.jsonl")), "test");
            match hub.tools(&entry.name) {
                Ok(_) => return hub,
                Err(why) => assert!(Instant::now() < end, "{}: {why}", entry.name),
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    pub fn audit(&self) -> String {
        std::fs::read_to_string(self.dir.join("audit.jsonl")).unwrap_or_default()
    }
}

/// A server of weapon. It takes a free port itself (`bind = "127.0.0.1:0"`) and says which: one that
/// a test looks for beforehand can be somebody else's by the time the server wants it.
#[derive(Debug)]
pub struct Served {
    pub url: String,
    child: Child,
    /// What it says is read by nobody, and a closed pipe would end it.
    _said: BufReader<ChildStdout>,
}

pub const ANY: &str = "127.0.0.1:0";

/// Start `weapon serve`.
pub fn serving(mut command: Command) -> Served {
    let command = command.stdin(Stdio::null()).stderr(Stdio::null());
    let mut child = command.stdout(Stdio::piped()).spawn().unwrap();
    let mut said = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    said.read_line(&mut line).unwrap();
    let url = line
        .split_whitespace()
        .find(|word| word.starts_with("http"));
    let url = url.unwrap_or_else(|| panic!("weapon does not serve: {line}"));
    Served {
        url: url.into(),
        child,
        _said: said,
    }
}

#[cfg(unix)]
impl Served {
    /// Tell it to stop and wait for its end.
    pub fn stop(&mut self) -> std::process::ExitStatus {
        let pid = self.child.id().to_string();
        let told = Command::new("/bin/kill").args(["-TERM", &pid]).status();
        assert!(told.unwrap().success());
        ended(&mut self.child)
    }
}

/// The end of a process that was told to stop.
pub fn ended(child: &mut Child) -> std::process::ExitStatus {
    let began = Instant::now();
    loop {
        if let Some(end) = child.try_wait().unwrap() {
            return end;
        }
        assert!(began.elapsed() < Duration::from_secs(60), "it goes on");
        std::thread::sleep(Duration::from_millis(20));
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Where a [`cutting`] proxy breaks the connection.
#[derive(Clone, Copy, PartialEq)]
pub enum Cut {
    /// The request never reaches the server.
    Before,
    /// The server answers, and the answer is lost.
    After,
}

/// Stands between weapon and the server at `url` and loses each request that holds `word`.
/// Gives its own address and the number of requests it lost.
pub fn cutting(url: &str, word: &'static str, cut: Cut) -> (String, Arc<AtomicUsize>) {
    let to = url.strip_prefix("http://").unwrap();
    let to = to.split('/').next().unwrap().to_string();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let own = format!("http://{}/mcp", listener.local_addr().unwrap());
    let lost = Arc::new(AtomicUsize::new(0));
    let count = lost.clone();
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let mut client = client.unwrap();
            let mut reader = BufReader::new(client.try_clone().unwrap());
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                if line.trim().is_empty() {
                    break;
                }
                head.push_str(&line);
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let hit = String::from_utf8_lossy(&body).contains(word);
            count.fetch_add(usize::from(hit), Ordering::SeqCst);
            if hit && cut == Cut::Before {
                continue;
            }
            let mut server = TcpStream::connect(&to).unwrap();
            // One exchange for each connection, so that the answer ends where the server closes.
            write!(server, "{head}Connection: close\r\n\r\n").unwrap();
            server.write_all(&body).unwrap();
            let mut answer = Vec::new();
            server.read_to_end(&mut answer).unwrap();
            if !hit {
                client.write_all(&answer).unwrap();
            }
        }
    });
    (own, lost)
}

/// A server on a free port that gives `answer` to each request. It ends with the test.
pub fn recorded(answer: impl Fn(&Value) -> Value + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut reader = BufReader::new(stream.unwrap());
            let (mut line, mut length) = (String::new(), 0);
            while reader.read_line(&mut line).unwrap() > 2 {
                let lower = line.to_lowercase();
                if let Some(n) = lower.strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                line.clear();
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let asked: Value = serde_json::from_slice(&body).unwrap();
            let told = json!({ "jsonrpc": "2.0", "id": asked["id"], "result": answer(&asked) });
            let told = told.to_string();
            let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close";
            let length = told.len();
            let whole = format!("{head}\r\ncontent-length: {length}\r\n\r\n{told}");
            reader.into_inner().write_all(whole.as_bytes()).unwrap();
        }
    });
    url
}

/// weapon itself, as an operator runs it: one configuration, the real binary, four ways in.
pub struct Weapon {
    pub config: PathBuf,
    pub dir: PathBuf,
    pub url: String,
    /// Ends with this value.
    server: Served,
}

impl Weapon {
    /// Tell the server to stop and wait for its end, so that it writes what it holds.
    #[cfg(unix)]
    pub fn stop(&mut self) -> std::process::ExitStatus {
        self.server.stop()
    }

    pub fn command(config: &PathBuf) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command
            .arg("--config")
            .arg(config)
            .current_dir(config.parent().unwrap());
        command
    }

    /// Start the server whose configuration stands in `dir`.
    pub fn serve(dir: PathBuf) -> Self {
        let config = dir.join("weapon.toml");
        let mut serve = Self::command(&config);
        serve.arg("serve");
        let server = serving(serve);
        let url = server.url.clone();
        Self {
            config,
            dir,
            url,
            server,
        }
    }

    pub fn cli(&self, words: &[&str]) -> Result<Value, String> {
        let out = Self::command(&self.config).args(words).output().unwrap();
        if !out.status.success() {
            return Err(String::from_utf8(out.stderr).unwrap());
        }
        serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
    }

    pub fn http(&self, name: &str, input: &Value) -> Result<Value, String> {
        let asked = ureq::post(&format!("{}/{name}", self.url));
        match asked.set("authorization", "Bearer local").send_json(input) {
            Ok(answer) => answer.into_json().map_err(|e| e.to_string()),
            Err(ureq::Error::Status(_, answer)) => {
                let told: Value = answer.into_json().unwrap();
                Err(told["error"].as_str().unwrap().into())
            }
            Err(e) => panic!("{e}"),
        }
    }

    pub fn mcp(&self, name: &str, input: &Value) -> Result<Value, String> {
        let mut server = Self::command(&self.config);
        server
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut server = server.spawn().unwrap();
        let ask = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": format!("weapon_{name}"), "arguments": input } });
        writeln!(server.stdin.take().unwrap(), "{ask}").unwrap();
        let out = server.wait_with_output().unwrap();
        let told: Value = serde_json::from_slice(&out.stdout).unwrap();
        let text = told["result"]["content"][0]["text"].as_str().unwrap();
        if told["result"]["isError"] == true {
            return Err(text.into());
        }
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    pub fn rhai(&self, name: &str, input: &Value) -> Result<Value, String> {
        let asked = format!("parse_json(`{input}`)");
        let script = format!("#{{ told: operate(\"{name}\", {asked}) }}.to_json()");
        let answer = self.http("rhai", &json!({ "script": script }))?;
        let text = answer["result"].as_str().unwrap();
        let mut answer: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        Ok(answer["told"].take())
    }

    /// The same question through every door.
    pub fn everywhere(
        &self,
        name: &str,
        input: &Value,
        words: &[&str],
    ) -> [Result<Value, String>; 4] {
        [
            self.cli(words),
            self.http(name, input),
            self.mcp(name, input),
            self.rhai(name, input),
        ]
    }
}
