//! Shared helpers for the neighbour tests.
#![allow(dead_code)] // each test binary uses a different subset of these helpers

//! Each test file (`neighbours`, `majordomus`, ...) starts
//! a real server on a free port in a folder of its own and attaches a weapon [`Hub`] to it, so the
//! spawning and the wait belong here, not copied per file.
//!
//! `scripts/neighbours.sh` finds or builds the programs and names them in the environment; the
//! tests are marked ignored so that a plain `cargo test` says it left them out.

use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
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

pub fn start(
    program: &str,
    name: &str,
    set: impl FnOnce(&mut Command, &str, &PathBuf),
) -> Neighbour {
    let program = std::env::var(program)
        .unwrap_or_else(|_| panic!("{program} names no program; run scripts/neighbours.sh"));
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
        .to_string();
    let dir = std::env::temp_dir().join(format!("weapon-{name}-{}-{port}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut command = Command::new(program);
    set(&mut command, &port, &dir);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = command.spawn().unwrap();
    Neighbour {
        child,
        dir,
        url: format!("http://127.0.0.1:{port}/mcp"),
    }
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
