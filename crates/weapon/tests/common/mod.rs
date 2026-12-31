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

use weapon_core::audit::Audit;
use weapon_core::config::{Config, RemoteMcp};
use weapon_core::remote::Hub;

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
