//! The capability model and the single execution path.

use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use serde::{Deserialize, Serialize};

/// Kind of a discovered capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityKind {
    /// A recipe in a `justfile`.
    JustRecipe,
    /// A binary target of a Cargo crate.
    CargoBin,
    /// A standalone script (shell, node, ...).
    Script,
    /// A federated MCP server (informational).
    McpServer,
    /// A Rhai pipeline script stored under the configured scripts directory.
    RhaiPipeline,
    /// A capability contributed by a native plugin (.so/.dll/.dylib).
    Plugin,
    /// Raw command execution (exec mode only).
    Exec,
}

impl CapabilityKind {
    /// The words a caller may filter by, with the kind each stands for.
    pub const WORDS: [(&'static str, Self); 11] = [
        ("just_recipe", Self::JustRecipe),
        ("just", Self::JustRecipe),
        ("cargo_bin", Self::CargoBin),
        ("cargo", Self::CargoBin),
        ("script", Self::Script),
        ("mcp_server", Self::McpServer),
        ("mcp", Self::McpServer),
        ("rhai_pipeline", Self::RhaiPipeline),
        ("rhai", Self::RhaiPipeline),
        ("plugin", Self::Plugin),
        ("exec", Self::Exec),
    ];

    /// The kind a word stands for. An unknown word is an error and never "every kind".
    pub fn parse(word: &str) -> Result<Self, String> {
        let asked = word.to_lowercase();
        let known = Self::WORDS.iter().find(|(name, _)| *name == asked);
        known.map(|(_, kind)| *kind).ok_or_else(|| {
            let names: Vec<_> = Self::WORDS.iter().map(|(name, _)| *name).collect();
            format!("unknown kind `{word}`; known: {}", names.join(", "))
        })
    }
}

/// How dangerous invoking a capability is, surfaced to callers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Danger {
    Low,
    Medium,
    High,
}

/// A concrete, reproducible way to run a capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invocation {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    /// The most extra arguments a call may add; `None` means any number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_extra: Option<usize>,
}

/// A single thing weapon can see and (optionally) run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capability {
    /// Stable, unique slug.
    pub id: String,
    pub kind: CapabilityKind,
    pub name: String,
    pub description: String,
    /// File or directory the capability was discovered from.
    pub source: PathBuf,
    /// Owning submodule, if discovered under `modules_dir`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    pub tags: Vec<String>,
    pub danger: Danger,
    /// How to run it; `None` means descriptive only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invocation: Option<Invocation>,
}

/// The outcome of running a capability or a raw command.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvokeResult {
    /// Process exit code, or `None` if terminated by a signal.
    pub exit: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u128,
}

impl InvokeResult {
    pub fn success(&self) -> bool {
        self.exit == Some(0)
    }
}

/// Turn an arbitrary string into a safe, stable slug.
pub fn slug(parts: &[&str]) -> String {
    let joined = parts.join("-");
    let mut out = String::with_capacity(joined.len());
    let mut last_dash = false;
    for ch in joined.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// Run an [`Invocation`] with optional extra arguments. Blocking.
///
/// This is the only place in the crate that spawns a process.
pub fn execute(inv: &Invocation, extra: &[String]) -> std::io::Result<InvokeResult> {
    if let Some(most) = inv.max_extra.filter(|most| extra.len() > *most) {
        let why = format!("takes at most {most} argument(s), got {}", extra.len());
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, why));
    }
    let started = Instant::now();
    let output = Command::new(&inv.program)
        .args(&inv.args)
        .args(extra)
        .current_dir(&inv.cwd)
        .output()?;
    Ok(InvokeResult {
        exit: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        duration_ms: started.elapsed().as_millis(),
    })
}

/// Run a raw command line through the system shell. Exec mode only; callers
/// must enforce the gate before calling this.
pub fn execute_raw(command: &str, cwd: &std::path::Path) -> std::io::Result<InvokeResult> {
    let started = Instant::now();
    #[cfg(windows)]
    let (shell, flag) = ("cmd", "/C");
    #[cfg(not(windows))]
    let (shell, flag) = ("/bin/sh", "-c");
    let output = Command::new(shell)
        .arg(flag)
        .arg(command)
        .current_dir(cwd)
        .output()?;
    Ok(InvokeResult {
        exit: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        duration_ms: started.elapsed().as_millis(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_is_stable_and_safe() {
        assert_eq!(slug(&["Foo", "Bar baz"]), "foo-bar-baz");
        assert_eq!(slug(&["a//b", "c"]), "a-b-c");
        assert_eq!(slug(&["  weird__name  "]), "weird-name");
    }

    #[test]
    fn execute_captures_output() {
        let inv = Invocation {
            program: "/bin/echo".into(),
            args: vec!["hello".into()],
            cwd: std::env::temp_dir(),
            max_extra: Some(1),
        };
        let r = execute(&inv, &["world".into()]).unwrap();
        assert!(r.success());
        assert_eq!(r.stdout.trim(), "hello world");
        let refused = execute(&inv, &["a".into(), "b".into()]).unwrap_err();
        assert_eq!(refused.to_string(), "takes at most 1 argument(s), got 2");
    }

    #[test]
    fn a_kind_is_known_or_refused() {
        assert_eq!(
            CapabilityKind::parse("Just"),
            Ok(CapabilityKind::JustRecipe)
        );
        for (word, kind) in CapabilityKind::WORDS {
            assert_eq!(CapabilityKind::parse(word), Ok(kind));
        }
        let why = CapabilityKind::parse("scripts").unwrap_err();
        assert!(why.starts_with("unknown kind `scripts`; known: just_recipe,"));
    }

    #[test]
    fn execute_raw_runs_shell() {
        let r = execute_raw("printf 'x%sz' y", &std::env::temp_dir()).unwrap();
        assert!(r.success());
        assert_eq!(r.stdout, "xyz");
    }
}
