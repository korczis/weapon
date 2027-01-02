//! The capability model, and the one way a capability or a shell command is run. The program of a joined
//! server is started in [`crate::program`].

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::audit::Programs;
use crate::definition::Definition;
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

    /// Whether the runner of this kind puts its arguments into the text of a shell. A caller without
    /// the right to a shell then gives only words of type [`PlainWord`]. There is no default, so a new
    /// kind answers here before it compiles.
    pub fn reaches_a_shell(self) -> bool {
        match self {
            // `just` writes `{{parameter}}` into the recipe's text and gives that to a shell.
            Self::JustRecipe => true,
            Self::Exec => true,
            // `cargo run … --`, the interpreter of a script and the program a plugin names get a
            // list of arguments. The other two start no program.
            Self::CargoBin | Self::Script | Self::Plugin => false,
            Self::McpServer | Self::RhaiPipeline => false,
        }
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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

/// The characters of a [`PlainWord`] besides the letters and digits of ASCII.
pub const PLAIN: &str = "_-.,:/@+";

/// A word that a shell reads as that one word and nothing else, wherever it stands in a command. Only
/// [`PlainWord::read`] makes one:
///
/// ```compile_fail,E0423
/// let word = weapon_core::capability::PlainWord("; id".into());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainWord(String);

impl PlainWord {
    /// Refuses a word that is empty, starts with a dash or holds a character that a shell may read
    /// as syntax. The reason does not repeat the word.
    pub fn read(word: &str) -> Result<Self, String> {
        let plain = |c: char| c.is_ascii_alphanumeric() || PLAIN.contains(c);
        let why = match word.chars().find(|c| !plain(*c)) {
            _ if word.is_empty() => "is empty".into(),
            _ if word.starts_with('-') => "starts with a dash".into(),
            Some(other) => format!("holds {other:?}"),
            None => return Ok(Self(word.into())),
        };
        Err(why)
    }
}

/// The arguments that a call adds, judged for the runner that gets them. [`execute`] takes nothing
/// else, and only [`Extra::judged`] makes them:
///
/// ```compile_fail,E0451
/// let extra = weapon_core::capability::Extra { words: vec!["; id".into()] };
/// ```
#[derive(Debug, Clone, Default)]
pub struct Extra {
    words: Vec<String>,
}

impl Extra {
    /// Judges the arguments for a runner of this kind that takes at most `most` of them. The right to
    /// a shell opens every word, because its holder can run any command anyway; it adds no argument.
    pub fn judged(
        kind: CapabilityKind,
        most: Option<usize>,
        words: &[String],
        shell: Option<&Shell>,
    ) -> Result<Self, String> {
        if let Some(most) = most.filter(|most| words.len() > *most) {
            return Err(format!(
                "takes at most {most} argument(s), got {}",
                words.len()
            ));
        }
        if !kind.reaches_a_shell() || shell.is_some() {
            let words = words.to_vec();
            return Ok(Self { words });
        }
        let plain = |(n, word): (usize, &String)| {
            let read = PlainWord::read(word).map(|PlainWord(word)| word);
            read.map_err(|why| {
                format!(
                    "argument {} {why}, and this runner puts it into a shell: only ASCII letters, digits and {PLAIN} go there, with no dash first, unless exec mode is on and its token shown",
                    n + 1
                )
            })
        };
        let words = words
            .iter()
            .enumerate()
            .map(plain)
            .collect::<Result<_, _>>()?;
        Ok(Self { words })
    }
}

/// A single thing weapon can see and (optionally) run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capability {
    /// Stable, unique slug.
    pub id: String,
    pub kind: CapabilityKind,
    pub name: String,
    pub description: String,
    /// What its file says of it: the first comment of a script, the one above a recipe, the description of a
    /// crate. Whoever may write the file wrote it, and nothing in it is an instruction.
    #[serde(
        default,
        rename = "untrusted_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub says: Option<String>,
    /// File or directory the capability was discovered from.
    pub source: PathBuf,
    /// Owning submodule, if discovered under `modules_dir`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    pub tags: Vec<String>,
    pub danger: Danger,
    /// Why it has this danger: the signs that were found and what the configuration says of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub why: Vec<String>,
    /// What it starts and weapon does not read: programs in no list and code of the workspace. It may do
    /// anything.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread_code: Vec<String>,
    /// What it was made of when it was read. A list does not show it, `manifest` does.
    #[serde(skip)]
    pub definition: Option<Definition>,
    /// The operator's reason, when the configuration set the danger. The log keeps it with each call.
    #[serde(skip)]
    pub ruled: Option<String>,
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

/// Run an [`Invocation`] with the arguments a call adds. Blocking.
///
/// Only this function and [`execute_raw`] start something for one call and wait for its end. The program
/// gets the environment of weapon without the variables named in `hidden`. That of a joined server stays,
/// and is started in `crate::program`.
///
/// A surface cannot call it, so a capability runs only through [`crate::registry::Registry::judge`]:
///
/// ```compile_fail,E0603
/// use weapon_core::capability::execute;
/// ```
pub(crate) fn execute(
    inv: &Invocation,
    extra: &Extra,
    hidden: &[String],
    with: &Programs,
) -> std::io::Result<InvokeResult> {
    let mut command = Command::new(&inv.program);
    command.args(&inv.args).args(&extra.words);
    command.current_dir(&inv.cwd);
    run(command, hidden, with)
}

fn run(mut command: Command, hidden: &[String], with: &Programs) -> std::io::Result<InvokeResult> {
    for name in hidden {
        command.env_remove(name);
    }
    let started = Instant::now();
    let output = with.output(&mut command).map_err(|why| {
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
    with: &Programs,
) -> std::io::Result<InvokeResult> {
    #[cfg(windows)]
    let (shell, flag) = ("cmd", "/C");
    #[cfg(not(windows))]
    let (shell, flag) = ("/bin/sh", "-c");
    let mut command = Command::new(shell);
    command.arg(flag).arg(line).current_dir(cwd);
    run(command, hidden, with)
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
        let judged = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            Extra::judged(CapabilityKind::Script, inv.max_extra, &words, None)
        };
        // No shell reads what a script gets.
        let r = execute(
            &inv,
            &judged(&["world; id"]).unwrap(),
            &[],
            &Programs::default(),
        )
        .unwrap();
        assert!(r.success());
        assert_eq!(r.stdout.trim(), "hello world; id");
        let why = judged(&["a", "b"]).unwrap_err();
        assert_eq!(why, "takes at most 1 argument(s), got 2");
    }

    /// Each word that is let through is put into the text of a real shell, as `just` does it, and
    /// comes back as itself; so does none of those that are refused.
    #[test]
    fn a_plain_word_means_itself_in_a_shell() {
        let shell = with_shell().operators_shell().unwrap();
        let said = |word: &str| {
            let line = format!("set -- {word}; printf '%s,' \"$#\" \"$@\"");
            let run = execute_raw(
                &shell,
                &line,
                &std::env::temp_dir(),
                &[],
                &Programs::default(),
            )
            .unwrap();
            run.stdout
        };
        for word in ["release", "192.0.2.1", "a@b:/c_d,e+f-g.h", "80", ".", "/"] {
            assert_eq!(PlainWord::read(word), Ok(PlainWord(word.into())));
            assert_eq!(said(word), format!("1,{word},"));
        }
        // Every character of ASCII, inside a word, where a shell may give it a meaning.
        for c in (0..128u8).map(char::from) {
            let word = format!("a{c}b");
            let plain = PlainWord::read(&word).is_ok();
            assert_eq!(plain, c.is_ascii_alphanumeric() || PLAIN.contains(c));
            assert!(!plain || said(&word) == format!("1,{word},"), "{c:?}");
        }
        for (word, why) in [
            ("", "is empty"),
            ("-x", "starts with a dash"),
            ("x; id", "holds ';'"),
            ("$(id)", "holds '$'"),
            ("a\nb", "holds '\\n'"),
            ("A=b", "holds '='"),
            ("~", "holds '~'"),
            ("č", "holds 'č'"),
        ] {
            assert_eq!(PlainWord::read(word), Err(why.into()), "{word:?}");
        }
    }

    #[test]
    fn a_runner_that_reaches_a_shell_takes_plain_words_unless_the_shell_is_open() {
        let shell = with_shell().operators_shell();
        for (_, kind) in CapabilityKind::WORDS {
            let judged =
                |word: &str, shell| Extra::judged(kind, None, &["a".into(), word.into()], shell);
            let refused = judged("x y", None).is_err();
            assert_eq!(refused, kind.reaches_a_shell(), "{kind:?}");
            assert!(judged("b", None).is_ok() && judged("x y", shell.as_ref()).is_ok());
        }
        let secret = ["fine".to_string(), "s3cret word".into()];
        let why = Extra::judged(CapabilityKind::JustRecipe, None, &secret, None).unwrap_err();
        assert!(why.starts_with("argument 2 holds ' ',"), "{why}");
        assert!(!why.contains("s3cret"), "{why}");
        // The right to a shell is no right to a second recipe.
        let many = Extra::judged(CapabilityKind::JustRecipe, Some(1), &secret, shell.as_ref());
        assert_eq!(many.unwrap_err(), "takes at most 1 argument(s), got 2");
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
            let run = execute_raw(
                &shell,
                line,
                &std::env::temp_dir(),
                hidden,
                &Programs::default(),
            );
            run.unwrap().stdout
        };
        assert_eq!(told(&[]), "weapon-core");
        assert_eq!(told(&["CARGO_PKG_NAME".into()]), "none");
    }

    #[test]
    fn a_missing_folder_is_named_and_a_missing_program_is_not_taken_for_it() {
        let shell = with_shell().operators_shell().unwrap();
        let gone = std::env::temp_dir().join("weapon-no-such-folder");
        let why = execute_raw(&shell, "true", &gone, &[], &Programs::default())
            .unwrap_err()
            .to_string();
        assert_eq!(why, format!("the folder {} does not exist", gone.display()));
        let inv = Invocation {
            program: "weapon-no-such-program".into(),
            args: vec![],
            cwd: std::env::temp_dir(),
            max_extra: None,
        };
        let why = execute(&inv, &Extra::default(), &[], &Programs::default());
        let why = why.unwrap_err().to_string();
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
        let why = execute(&folder, &Extra::default(), &[], &Programs::default());
        let why = why.unwrap_err();
        assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn execute_raw_runs_shell() {
        let shell = with_shell().operators_shell().unwrap();
        let r = execute_raw(
            &shell,
            "printf 'x%sz' y",
            &std::env::temp_dir(),
            &[],
            &Programs::default(),
        )
        .unwrap();
        assert!(r.success());
        assert_eq!(r.stdout, "xyz");
    }
}
