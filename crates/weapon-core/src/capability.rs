//! The capability model and the single execution path.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::secret::Shell;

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

    /// The name of every kind, in the order people are shown them.
    pub fn names() -> Vec<&'static str> {
        let mut names: Vec<_> = Self::WORDS.iter().map(|(_, kind)| kind.word()).collect();
        names.dedup();
        names
    }

    /// The one name of a kind on every surface, the same as in JSON.
    pub fn word(self) -> &'static str {
        match self {
            Self::JustRecipe => "just_recipe",
            Self::CargoBin => "cargo_bin",
            Self::Script => "script",
            Self::McpServer => "mcp_server",
            Self::RhaiPipeline => "rhai_pipeline",
            Self::Plugin => "plugin",
            Self::Exec => "exec",
        }
    }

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
/// This is the only place in the crate that spawns a process. It gets the environment of weapon
/// without the variables named in `hidden`.
pub fn execute(
    inv: &Invocation,
    extra: &[String],
    hidden: &[String],
) -> std::io::Result<InvokeResult> {
    if let Some(most) = inv.max_extra.filter(|most| extra.len() > *most) {
        let why = format!("takes at most {most} argument(s), got {}", extra.len());
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, why));
    }
    let mut command = Command::new(&inv.program);
    command.args(&inv.args).args(extra).current_dir(&inv.cwd);
    run(command, hidden)
}

fn run(mut command: Command, hidden: &[String]) -> std::io::Result<InvokeResult> {
    for name in hidden {
        command.env_remove(name);
    }
    let started = Instant::now();
    let output = command.output().map_err(|why| {
        // The system says the same of a program and of a folder that is not there.
        let text = match command.get_current_dir() {
            Some(folder) if !folder.is_dir() => {
                format!("the folder {} does not exist", folder.display())
            }
            _ if why.kind() == std::io::ErrorKind::NotFound => not_there(command.get_program()),
            _ => return why,
        };
        std::io::Error::new(why.kind(), text)
    })?;
    Ok(InvokeResult {
        exit: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        duration_ms: started.elapsed().as_millis(),
    })
}

/// Which program is missing. One that was named with its folder is not looked up on `PATH`, and the
/// folder is not told, because a caller of the server may read this.
fn not_there(program: &OsStr) -> String {
    let path = Path::new(program);
    let name = path.file_name().unwrap_or(program).to_string_lossy();
    match path == Path::new(&*name) {
        true => {
            format!("the program `{name}` is not on PATH; install it, or add its folder to PATH")
        }
        false => {
            format!("the program `{name}`, or the interpreter it names, is not where it should be")
        }
    }
}

/// Run a raw command line through the system shell, without the variables named in `hidden`.
///
/// The gate is the [`Shell`]: `Config` gives one only while exec mode is on and a token is set, to a
/// server's caller only for that token. What is left to the callers is the audit log: `exec` of the
/// servers and `sh()` of a script write their line before they call this, and log a refusal when there
/// is no `Shell`.
pub fn execute_raw(
    _: &Shell,
    line: &str,
    cwd: &std::path::Path,
    hidden: &[String],
) -> std::io::Result<InvokeResult> {
    #[cfg(windows)]
    let (shell, flag) = ("cmd", "/C");
    #[cfg(not(windows))]
    let (shell, flag) = ("/bin/sh", "-c");
    let mut command = Command::new(shell);
    command.arg(flag).arg(line).current_dir(cwd);
    run(command, hidden)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::tests::with_shell;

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
        let r = execute(&inv, &["world".into()], &[]).unwrap();
        assert!(r.success());
        assert_eq!(r.stdout.trim(), "hello world");
        let refused = execute(&inv, &["a".into(), "b".into()], &[]).unwrap_err();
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
            assert_eq!(CapabilityKind::parse(kind.word()), Ok(kind));
            assert_eq!(serde_json::json!(kind), kind.word());
        }
        let why = CapabilityKind::parse("scripts").unwrap_err();
        assert!(why.starts_with("unknown kind `scripts`; known: just_recipe,"));
    }

    #[test]
    fn a_program_does_not_get_a_hidden_variable() {
        let shell = with_shell().operators_shell().unwrap();
        let told = |hidden: &[String]| {
            let line = "printf %s \"${CARGO_PKG_NAME-none}\"";
            let run = execute_raw(&shell, line, &std::env::temp_dir(), hidden);
            run.unwrap().stdout
        };
        assert_eq!(told(&[]), "weapon-core");
        assert_eq!(told(&["CARGO_PKG_NAME".into()]), "none");
    }

    #[test]
    fn a_missing_folder_is_named_and_a_missing_program_is_not_taken_for_it() {
        let shell = with_shell().operators_shell().unwrap();
        let gone = std::env::temp_dir().join("weapon-no-such-folder");
        let why = execute_raw(&shell, "true", &gone, &[])
            .unwrap_err()
            .to_string();
        assert_eq!(why, format!("the folder {} does not exist", gone.display()));
        let inv = Invocation {
            program: "weapon-no-such-program".into(),
            args: vec![],
            cwd: std::env::temp_dir(),
            max_extra: None,
        };
        let why = execute(&inv, &[], &[]).unwrap_err().to_string();
        assert_eq!(
            why,
            "the program `weapon-no-such-program` is not on PATH; install it, or add its folder to PATH"
        );
        assert_eq!(
            not_there("/secret/place/tool".as_ref()),
            "the program `tool`, or the interpreter it names, is not where it should be"
        );
        // Another failure keeps the system's own words: a folder cannot be run.
        let folder = Invocation {
            program: std::env::temp_dir().display().to_string(),
            ..inv
        };
        let why = execute(&folder, &[], &[]).unwrap_err();
        assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn execute_raw_runs_shell() {
        let shell = with_shell().operators_shell().unwrap();
        let r = execute_raw(&shell, "printf 'x%sz' y", &std::env::temp_dir(), &[]).unwrap();
        assert!(r.success());
        assert_eq!(r.stdout, "xyz");
    }
}
