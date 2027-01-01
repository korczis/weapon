//! A folder for a run of `weapon arsenal local`, and what the run told.

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use super::ANY;

/// A folder of its own with a configuration, which goes with the test.
pub struct Desk(pub PathBuf);

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a run told, and the exit code and error output of weapon.
pub struct Told {
    pub events: Vec<Value>,
    pub code: Option<i32>,
    pub why: String,
}

impl Told {
    /// What the program wrote on one of its two ways.
    pub fn lines(&self, channel: &str) -> Vec<&str> {
        let of = self.events.iter().filter(|e| e["channel"] == channel);
        of.map(|e| e["text"].as_str().unwrap()).collect()
    }

    pub fn end(&self) -> &Value {
        self.events.last().expect(&self.why)
    }
}

impl Desk {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("weapon-local-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["bin", "home", "root", "tmp"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let config = json!({ "root": dir.join("root"), "bind": ANY, "local_token": "local",
            "audit_log": dir.join("audit.jsonl") });
        std::fs::write(dir.join("weapon.toml"), toml::to_string(&config).unwrap()).unwrap();
        Self(dir)
    }

    /// With a script in the place of a program. In it `$D` is the folder.
    pub fn with(name: &str, program: &str, script: &str) -> Self {
        let desk = Self::new(name);
        let (file, at) = (desk.0.join("bin").join(program), desk.0.display());
        std::fs::write(&file, format!("#!/bin/sh\nD='{at}'\n{script}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        desk
    }

    pub fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command.arg("--config").arg(self.0.join("weapon.toml"));
        // Its own first, and then wherever the real one is.
        let path = std::env::var("PATH").unwrap();
        command.env("PATH", format!("{}/bin:{path}", self.0.display()));
        command.env("TMPDIR", self.0.join("tmp"));
        command.env("HOME", self.0.join("home"));
        command.env("SECRET", "of-the-user").current_dir(&self.0);
        command
    }

    /// `arsenal local` of this program with these words and this on its stdin.
    pub fn local(&self, tool: &str, words: &[&str], stdin: &[u8]) -> Told {
        let mut command = self.command();
        command.args(["arsenal", "local", tool]).args(words);
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut weapon = command.stderr(Stdio::piped()).spawn().unwrap();
        // One that refuses may be gone before it has read.
        let _ = weapon.stdin.take().unwrap().write_all(stdin);
        let out = weapon.wait_with_output().unwrap();
        let events = String::from_utf8(out.stdout).unwrap();
        let events = events
            .lines()
            .map(|l| serde_json::from_str(l).unwrap_or_default());
        Told {
            events: events.collect(),
            code: out.status.code(),
            why: String::from_utf8(out.stderr).unwrap(),
        }
    }

    pub fn log(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.0.join("audit.jsonl")).unwrap_or_default();
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
}
