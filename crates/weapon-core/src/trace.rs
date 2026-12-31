//! Follows the text of a shell script to the programs that it starts, and starts none of them.
//!
//! [`crate::shell`] says how the text is built. Here each variable gets the values that the text can
//! give it, `if` and `case` are followed into every branch, a function where it is called, and a
//! wrapper such as `env` or `timeout` to the program behind it. What the text does not tell stays a
//! mark ([`mark`]), and where it matters it is a [`Fact::Unread`].

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

use crate::definition::{bytes_of, MOST_BYTES};
use crate::grammar::{asked, own, program, said, LEAVES};
use crate::shell::{base, mark, read, Joint, Names, Node, Part, Program, Redirect, Simple, Step};
use crate::shell::{Value, Var, PASSING};
use crate::signs::listed;

/// The most values that one word or one variable is followed for, and the longest of them.
const VALUES: usize = 64;
const LONG: usize = 2048;
/// The most ways that one command is read in, and the most steps of one text.
const WAYS: usize = 256;
pub const WORK: usize = 20_000;
/// How deep functions, texts in quotes and wrappers may stand in each other.
const DEEP: usize = 16;

/// Where a text runs, and how.
#[derive(Debug, Clone, Default)]
pub struct Ground<'a> {
    /// The workspace, in which links are looked for. Without it none is.
    pub root: Option<&'a Path>,
    /// The folder of the text, from the workspace on.
    pub folder: &'a str,
    /// What `$0` is.
    pub zero: Option<&'a str>,
    /// What `$1` and the following are, and whether more may follow. None: nothing is known of them.
    pub args: Option<(&'a [String], bool)>,
    /// Whether weapon put marks into the text.
    pub marked: bool,
    /// `set -e` and `set -u`, when the program that reads the text was started with them.
    pub errexit: bool,
    pub nounset: bool,
    /// Whether what `just` is told to run is read as well, so that its name is no sign.
    pub just: bool,
    /// Whether another text started this one with a home folder, a separator or the like of its own.
    pub open: bool,
    /// Whether `zsh` or `ksh` reads the text, which take some constructs in their own way.
    pub other: bool,
}

/// What a program reads.
#[derive(Debug, Clone, Default)]
enum Input {
    #[default]
    Own,
    /// A pipe, and whether something is downloaded into it.
    Pipe(bool),
    File(Vec<String>),
    Text(Vec<String>),
}

/// One program that is started, with its words. `>` stands for a redirection.
#[derive(Debug, Clone)]
pub struct Run {
    pub line: usize,
    pub name: String,
    pub words: Vec<String>,
    /// The folders that it may be started in.
    pub folder: Rc<Vec<String>>,
    /// The file that a shell or another language runs here.
    pub file: Option<String>,
    /// The path of the program itself, when it is named by one.
    pub itself: Option<String>,
    /// Whether the file was read into the text, so that it is followed already.
    pub taken: bool,
    /// For `>`: whether nothing is written, which leaves the file empty.
    pub empties: bool,
    /// For `>`: whether what the file holds stays, as with `>>`.
    pub adds: bool,
    /// Whether it gets something that is downloaded.
    pub loaded: bool,
    /// Whether the text itself defines what the name stands for.
    pub own: bool,
    /// As [`Ground::just`], and as [`Ground::open`] for what is started here.
    pub just: bool,
    pub open: bool,
    /// Code of another language that is no file named here.
    pub code: Option<Code>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Code {
    /// It stands in the text itself.
    Text(String),
    /// Only the program finds it in the workspace. This names the call, as `node --test`.
    Own(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fact {
    /// Something that was not understood, or whose value the text does not tell.
    Unread(&'static str),
    /// What was downloaded is run.
    Download,
}

/// What a text was followed to.
#[derive(Debug, Default)]
pub struct Traced {
    pub runs: Vec<Run>,
    pub facts: BTreeSet<(usize, Fact)>,
    pub work: usize,
    /// Whether something in it is repeated, so that what stands later may have run before.
    pub repeats: bool,
}

/// `$1` and the following.
#[derive(Debug, Clone, Default)]
struct Args {
    known: Vec<String>,
    /// Whether more may follow.
    more: bool,
}

/// What is known at one point of the text.
#[derive(Debug, Clone)]
struct Env {
    /// Shared, because every branch and every call has its own and few of them change.
    vars: Rc<Vars>,
    folder: Rc<Vec<String>>,
    args: Rc<Args>,
    /// Whether anything may have been set, so that no name has its usual value.
    lost: bool,
    errexit: bool,
    nounset: bool,
}

/// What is known after a step that went well, and after one that did not. None: the text ends there.
struct Flow {
    ok: Option<Env>,
    no: Option<Env>,
}

const ENDED: Flow = Flow { ok: None, no: None };

fn one(c: char) -> Vec<String> {
    vec![c.to_string()]
}

/// Whether a word is wholly known, but for the folders that stand in it as marks.
pub fn known(word: &str) -> bool {
    !word.contains([mark::ONE, mark::WORD, mark::MANY, mark::WORDS])
}

/// Whether a word is known to its last letter.
fn plain(word: &str) -> bool {
    !word.contains(mark::is)
}

type Vars = BTreeMap<Rc<str>, Rc<Vec<String>>>;

/// The names that have not the same values in both, found in one walk through the two.
fn apart(a: &Vars, b: &Vars) -> Vec<Rc<str>> {
    let mut odd = Vec::new();
    let (mut a, mut b) = (a.iter().peekable(), b.iter().peekable());
    loop {
        let order = match (a.peek(), b.peek()) {
            (None, None) => return odd,
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (Some((x, _)), Some((y, _))) if Rc::ptr_eq(x, y) => Ordering::Equal,
            (Some((x, _)), Some((y, _))) => x.cmp(y),
        };
        let left = a.next_if(|_| order.is_le());
        let right = b.next_if(|_| order.is_ge());
        match (left, right) {
            (Some((_, x)), Some((_, y))) if Rc::ptr_eq(x, y) || x == y => {}
            (left, right) => odd.extend(left.or(right).map(|(name, _)| name.clone())),
        }
    }
}

fn union(mut a: Vec<String>, b: &[String]) -> Vec<String> {
    for value in b {
        if !a.contains(value) {
            a.push(value.clone());
        }
    }
    // More than that is as good as unknown, and each command would be judged for every one.
    if a.len() > VALUES {
        return one(mark::ONE);
    }
    a
}

/// The usual value of a name that the text does not set, and whether it may be without one.
fn usual(name: &str) -> Option<Vec<String>> {
    Some(match name {
        "HOME" => one(mark::HOME),
        "TMPDIR" => one(mark::TEMP),
        // Where the system keeps its programs, wherever that is.
        "PATH" => vec!["/usr/bin".into()],
        "BASH" => vec!["bash".into()],
        "SECONDS" | "RANDOM" | "LINENO" | "UID" | "EUID" | "PPID" | "BASHPID" | "EPOCHSECONDS" => {
            vec!["0".into()]
        }
        _ => return None,
    })
}

impl Env {
    fn start(folder: String, args: Args) -> Self {
        Self {
            vars: Rc::default(),
            folder: Rc::new(vec![folder]),
            args: Rc::new(args),
            lost: false,
            errexit: false,
            nounset: false,
        }
    }

    fn get(&self, name: &str) -> Vec<String> {
        match self.vars.get(name) {
            Some(values) => values.to_vec(),
            None if self.lost => one(mark::MANY),
            None => usual(name).unwrap_or(one(mark::MANY)),
        }
    }

    fn put(&mut self, name: &str, mut values: Vec<String>) {
        if values.len() > VALUES || values.iter().any(|v| v.len() > LONG) {
            values = one(mark::MANY);
        }
        // What stays as it is needs no copy of all the others.
        if self.vars.get(name).is_none_or(|there| **there != values) {
            Rc::make_mut(&mut self.vars).insert(name.into(), Rc::new(values));
        }
    }

    /// Give a name what it had there.
    fn back(&mut self, name: &str, there: &Self) {
        if self.vars.get(name) == there.vars.get(name) {
            return;
        }
        let vars = Rc::make_mut(&mut self.vars);
        match there.vars.get(name) {
            Some(values) => vars.insert(name.into(), values.clone()),
            None => vars.remove(name),
        };
    }

    fn lose(&mut self) {
        (self.vars, self.lost) = (Rc::default(), true);
        self.folder = Rc::new(one(mark::ONE));
    }

    /// What holds when either of the two does.
    fn join(mut self, other: &Self) -> Self {
        if !Rc::ptr_eq(&self.vars, &other.vars) {
            let odd = apart(&self.vars, &other.vars);
            for name in odd {
                let values = union(self.get(&name), &other.get(&name));
                Rc::make_mut(&mut self.vars).insert(name, Rc::new(values));
            }
        }
        if !Rc::ptr_eq(&self.folder, &other.folder) {
            self.folder = Rc::new(union(self.folder.to_vec(), &other.folder));
        }
        if !Rc::ptr_eq(&self.args, &other.args) {
            let (known, more) = (Vec::new(), true);
            self.args = Rc::new(Args { known, more });
        }
        self.lost |= other.lost;
        self.errexit &= other.errexit;
        self.nounset &= other.nounset;
        self
    }
}

fn either(a: Option<Env>, b: Option<Env>) -> Option<Env> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.join(&b)),
        (a, b) => a.or(b),
    }
}

/// A path from the folder it is named in.
fn from(folder: &str, path: &str) -> String {
    let fixed = [mark::HOME, mark::TEMP, mark::FRESH, mark::ROOT, '/'];
    match path.starts_with(fixed) || path.is_empty() {
        true => path.into(),
        false => format!("{folder}/{path}"),
    }
}

/// Where a path leads.
#[derive(Debug, PartialEq, Eq)]
pub enum Place {
    /// Below the workspace, by its folders.
    Work(Vec<String>),
    /// Below a folder that `mktemp` made, or below one for temporary files: how many names deep.
    Fresh(usize),
    Temp(usize),
    /// `/dev/null` and the like.
    Stream,
    /// No path at all.
    Nothing,
    Outside,
    /// The text does not tell.
    Unsure,
}

/// Follow a path without asking the disk, but for links in the workspace. `through` says whether a
/// link at its end is followed as well.
pub fn place(root: Option<&Path>, folder: &str, path: &str, through: bool) -> Place {
    if path.is_empty() {
        return Place::Nothing;
    }
    let full = from(folder, path);
    let system = |p: &str| {
        full.strip_prefix(p)
            .filter(|r| r.is_empty() || r.starts_with('/'))
    };
    let streams = [
        "/dev/null",
        "/dev/stdout",
        "/dev/stderr",
        "/dev/stdin",
        "/dev/tty",
    ];
    if streams.contains(&full.as_str()) || full.starts_with("/dev/fd/") {
        return Place::Stream;
    }
    let mut letters = full.chars();
    let head = letters.next().unwrap_or(mark::ONE);
    let (kind, rest) = match ["/tmp", "/private/tmp", "/var/tmp"]
        .iter()
        .find_map(|t| system(t))
    {
        Some(rest) => (mark::TEMP, rest),
        None => (head, letters.as_str()),
    };
    let marked = [mark::TEMP, mark::FRESH, mark::ROOT].contains(&kind);
    if !marked {
        // A home folder or a full path is outside, whatever the rest of it is.
        let away = kind == mark::HOME || kind == '/';
        return if away { Place::Outside } else { Place::Unsure };
    }
    if !known(rest) || !(rest.is_empty() || rest.starts_with('/')) {
        return Place::Unsure;
    }
    let mut names: Vec<&str> = Vec::new();
    let linked = |names: &[&str]| {
        let link = |root: &Path| root.join(names.join("/")).is_symlink();
        kind == mark::ROOT && root.is_some_and(link)
    };
    let parts: Vec<_> = rest
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    for (at, part) in parts.iter().enumerate() {
        let last = at + 1 == parts.len();
        let glob = part.contains(mark::GLOB);
        // `.*` and `.?` match `..`, and what a `*` in the middle matches may be a link.
        if glob && (!last || part.starts_with('.') || rest.ends_with('/')) {
            return Place::Unsure;
        }
        if *part == ".." {
            if names.pop().is_none() {
                return Place::Outside;
            }
            continue;
        }
        names.push(part);
        if (!last || through || rest.ends_with('/')) && linked(&names) {
            return Place::Unsure;
        }
    }
    match kind {
        mark::FRESH => Place::Fresh(names.len()),
        // A pattern takes what others put there as well.
        mark::TEMP if rest.contains(mark::GLOB) => Place::Unsure,
        mark::TEMP => Place::Temp(names.len()),
        _ => Place::Work(names.into_iter().map(String::from).collect()),
    }
}

/// A program that starts another one: the letters of its options that take a value and of those that
/// do not, the same for long options, and how many words of its own stand before the program.
type Wrapper = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    usize,
);
const WRAPPERS: [Wrapper; 16] = [
    ("nice", "n", "", &["--adjustment"], &[], 0),
    (
        "timeout",
        "ks",
        "v",
        &["--kill-after", "--signal"],
        LASTS,
        1,
    ),
    (
        "gtimeout",
        "ks",
        "v",
        &["--kill-after", "--signal"],
        LASTS,
        1,
    ),
    (
        "stdbuf",
        "ioe",
        "",
        &["--input", "--output", "--error"],
        &[],
        0,
    ),
    ("nohup", "", "", &[], &[], 0),
    ("setsid", "", "wfc", &[], &["--wait", "--fork", "--ctty"], 0),
    (
        "ionice",
        "cn",
        "t",
        &["--class", "--classdata"],
        &["--ignore"],
        0,
    ),
    ("caffeinate", "tw", "dimsu", &[], &[], 0),
    (
        "time",
        "",
        "pvalqh",
        &[],
        &["--portability", "--verbose"],
        0,
    ),
    ("exec", "a", "cl", &[], &[], 0),
    ("xargs", "InPLdEsaJRS", "0rtxop", COUNTS, NONE_OF_THESE, 0),
    ("watch", "nq", "dtgebcxwpr", &["--interval"], SHOWS, 0),
    (
        "flock",
        "wE",
        "nxsoueFv",
        &["--timeout", "--conflict-exit-code"],
        LOCKS,
        1,
    ),
    (
        "sudo",
        "ugpCrthTUDR",
        "AbEeHKknPSVvilNB",
        &["--user", "--group"],
        &["--preserve-env"],
        0,
    ),
    ("doas", "uC", "nLs", &[], &[], 0),
    (
        "npx",
        "p",
        "yq",
        &["--package"],
        &["--yes", "--no", "--no-install", "--quiet"],
        0,
    ),
];
const LASTS: &[&str] = &["--preserve-status", "--foreground", "--verbose"];
const COUNTS: &[&str] = &[
    "--max-args",
    "--max-procs",
    "--max-lines",
    "--delimiter",
    "--eof",
    "--replace",
    "--max-chars",
    "--arg-file",
];
const NONE_OF_THESE: &[&str] = &["--null", "--no-run-if-empty", "--verbose", "--exit"];
const SHOWS: &[&str] = &[
    "--differences",
    "--no-title",
    "--beep",
    "--errexit",
    "--chgexit",
    "--color",
];
const LOCKS: &[&str] = &[
    "--nonblock",
    "--nb",
    "--exclusive",
    "--shared",
    "--unlock",
    "--close",
];

/// Words that start the program behind them, with how many words of their own stand between.
pub const PREFIXES: [(&[&str], usize); 11] = [
    (&["uv", "run"], 0),
    (&["poetry", "run"], 0),
    (&["pipenv", "run"], 0),
    (&["bundle", "exec"], 0),
    (&["asdf", "exec"], 0),
    (&["mise", "exec"], 0),
    (&["rustup", "run"], 1),
    (&["direnv", "exec"], 1),
    (&["ip", "netns", "exec"], 1),
    (&["dotenv", "--"], 0),
    (&["dotenv"], 0),
];
/// Programs that start others, or read commands of their own, in ways that are not followed.
const OPAQUE: &[&str] = &[
    "parallel",
    "script",
    "tmux",
    "screen",
    "expect",
    "chroot",
    "unshare",
    "nsenter",
    "nix",
    "nix-shell",
    "fish",
    "csh",
    "tcsh",
    "pwsh",
    "powershell",
    "cmd",
    "nu",
    "xonsh",
    "elvish",
    "strace",
    "ltrace",
    "gdb",
    "lldb",
    "hyperfine",
    "entr",
    "watchexec",
    "nodemon",
    "concurrently",
    "at",
    "batch",
    "systemd-run",
    "busybox",
    "toybox",
    "ed",
    "ex",
    "vi",
    "vim",
    "nvim",
    "emacs",
    "op",
    "doppler",
    "aws-vault",
    "cross-env",
    "chronic",
    "unbuffer",
    "bwrap",
    "runuser",
    "setpriv",
    "gosu",
    "su-exec",
    "m4",
    "bats",
];
/// Commands of the shell that change how the rest is read.
const TURNS: [&str; 11] = [
    "alias", "enable", "bind", "repeat", "autoload", "emulate", "setopt", "unsetopt", "zmodload",
    "coproc", "hash",
];
pub const SHELLS: [&str; 7] = ["sh", "bash", "zsh", "dash", "ksh", "ash", "rbash"];
/// Other languages: the options before the file, as [`crate::grammar`] writes them, and those of
/// them that take code. One that loads another file or a setting stands nowhere, so it is told.
type Language = (&'static str, &'static str, &'static [&'static str]);
const NODE: &str =
    "-e:p:chvi --eval: --print: --check --test --test-reporter: --test-name-pattern: \
    --test-only --test-concurrency: --test-timeout: --experimental-test-coverage \
    --test-coverage-include: --test-coverage-exclude: --test-coverage-lines: \
    --test-coverage-branches: --test-coverage-functions: --no-warnings --no-deprecation \
    --enable-source-maps --trace-warnings --trace-uncaught --max-old-space-size: --input-type: \
    --experimental-strip-types --experimental-vm-modules --expose-gc --stack-size: \
    --unhandled-rejections: --watch --version --help";
const EVAL: &[&str] = &["-e", "-p", "--eval", "--print"];
const PERL: &str = "-wWnpalstT0=i=e:E:vh --version --help";
const DENO: &str = "-Aqhr --allow-all --allow-net= --allow-read= --allow-write= --allow-env= \
    --allow-run= --allow-sys= --no-check --quiet --no-lock --version --help";
const LANGUAGES: [Language; 18] = [
    (
        "python",
        "-bBdEiIOPqRsSuvxVhc:W:X: --version --help",
        &["-c"],
    ),
    ("pypy", "-bBdEiIOPqRsSuvxVhc:W:X: --version --help", &["-c"]),
    ("perl", PERL, &["-e", "-E"]),
    ("ruby", "-wnpalsi=e:vh --version --help", &["-e"]),
    (
        "php",
        "-nr:B:R:E:vhl --run: --version --help",
        &["-r", "-B", "-R", "-E", "--run"],
    ),
    ("lua", "-e:iv", &["-e"]),
    ("node", NODE, EVAL),
    ("nodejs", NODE, EVAL),
    ("deno", DENO, &[]),
    (
        "bun",
        "-e:p:vh --eval: --print: --watch --hot --silent --version --help",
        EVAL,
    ),
    ("tsx", NODE, EVAL),
    (
        "ts-node",
        "-e:p:Tvh --eval: --print: --esm --swc --transpile-only --version --help",
        EVAL,
    ),
    ("osascript", "-e:l:", &["-e"]),
    (
        "rscript",
        "-e: --vanilla --slave --quiet --version --help",
        &["-e"],
    ),
    (
        "r",
        "-e:q --vanilla --slave --quiet --no-save --version --help",
        &["-e"],
    ),
    ("tclsh", "", &[]),
    ("swift", "-e: --version --help", &["-e"]),
    ("groovy", "-e:vh --version --help", &["-e"]),
];
pub const LOADERS: [&str; 6] = ["curl", "wget", "wget2", "fetch", "aria2c", "xh"];
/// Names whose value a program runs, when it is more than the name of a program.
const RUN_BY_NAME: [&str; 9] = [
    "_COMMAND", "EDITOR", "PAGER", "_ASKPASS", "PS4", "CC", "CXX", "BROWSER", "VISUAL",
];
/// Names whose value names a file or a folder that a program runs or reads its settings from, and
/// how such names begin and end.
const RUN_FILE: [&str; 32] = [
    "BASH_ENV",
    "ENV",
    "CDPATH",
    "GIT_EXTERNAL_DIFF",
    "GIT_SSH_COMMAND",
    "GIT_SSH",
    "GIT_PROXY_COMMAND",
    "GIT_EXEC_PATH",
    "GIT_TEMPLATE_DIR",
    "PERL5OPT",
    "PERL5LIB",
    "PERL5DB",
    "PYTHONSTARTUP",
    "PYTHONPATH",
    "PYTHONHOME",
    "RUBYOPT",
    "RUBYLIB",
    "NODE_OPTIONS",
    "NODE_PATH",
    "RUSTC",
    "RUSTDOC",
    "JAVA_TOOL_OPTIONS",
    "_JAVA_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "MAKEFLAGS",
    "MAKEFILES",
    "LESSOPEN",
    "LESSCLOSE",
    "CARGO_HOME",
    "RUSTUP_TOOLCHAIN",
    "ZDOTDIR",
    "KUBECONFIG",
];
const RUN_FILE_STARTS: [&str; 5] = ["LD_", "DYLD_", "GIT_CONFIG", "JUST_", "CARGO_ALIAS_"];
const RUN_FILE_ENDS: [&str; 4] = ["_WRAPPER", "_RUNNER", "_LINKER", "RUSTFLAGS"];
/// Names that say how a text is read or where its paths lead.
const READS: [&str; 5] = ["HOME", "TMPDIR", "IFS", "PWD", "BASH"];

/// How the names of variables begin and end that programs read as options or settings of their own.
const STEERS_STARTS: [&str; 8] = [
    "GIT_",
    "npm_config_",
    "NPM_CONFIG_",
    "CARGO_",
    "GO",
    "TAR_",
    "DOCKER_",
    "TF_",
];
const STEERS_ENDS: [&str; 5] = ["FLAGS", "OPTIONS", "OPTS", "SHELL", "RUSTC"];
/// Those that are known to change nothing but a name, an amount or how something is told.
const HARMLESS: [&str; 34] = [
    "GIT_TERMINAL_PROMPT",
    "GIT_PAGER",
    "GIT_OPTIONAL_LOCKS",
    "GIT_SHA",
    "GIT_COMMIT",
    "GIT_BRANCH",
    "GIT_TAG",
    "CARGO_BUILD_JOBS",
    "CARGO_INCREMENTAL",
    "CARGO_NET_OFFLINE",
    "CARGO_NET_RETRY",
    "GOOS",
    "GOARCH",
    "GOARM",
    "GOMAXPROCS",
    "GOMEMLIMIT",
    "GOGC",
    "GO111MODULE",
    "GO_VERSION",
    "GOTELEMETRY",
    "DOCKER_BUILDKIT",
    "DOCKER_CLI_HINTS",
    "DOCKER_SCAN_SUGGEST",
    "DOCKER_TAG",
    "DOCKER_IMAGE",
    "TF_IN_AUTOMATION",
    "TF_INPUT",
    "TF_LOG",
    "NODE_ENV",
    "NODE_VERSION",
    "NODE_NO_WARNINGS",
    "npm_config_loglevel",
    "npm_config_fund",
    "npm_config_audit",
];
const HARMLESS_STARTS: [&str; 5] = [
    "GIT_AUTHOR_",
    "GIT_COMMITTER_",
    "CARGO_TERM_",
    "CARGO_PROFILE_",
    "TF_VAR_",
];

/// Whether a program may take its orders from a variable of this name.
pub fn steers(name: &str) -> bool {
    let harmless = HARMLESS.contains(&name) || HARMLESS_STARTS.iter().any(|s| name.starts_with(s));
    let node = name.starts_with("NODE_");
    let starts = node || STEERS_STARTS.iter().any(|s| name.starts_with(s));
    !harmless && (starts || STEERS_ENDS.iter().any(|e| name.ends_with(e)))
}

/// Whether a variable of this name may change what a command does that does not name it.
pub fn counts(name: &str) -> bool {
    name == "PATH"
        || steers(name)
        || READS.contains(&name)
        || names_a_file(name)
        || RUN_BY_NAME.iter().any(|e| name.ends_with(e))
}

fn names_a_file(name: &str) -> bool {
    RUN_FILE.contains(&name)
        || RUN_FILE_STARTS.iter().any(|s| name.starts_with(s))
        || RUN_FILE_ENDS.iter().any(|e| name.ends_with(e))
}

/// Whether these words start the program behind them, which is followed.
pub fn passes(name: &str, words: &[String]) -> bool {
    PREFIXES.iter().any(|(prefix, _)| {
        let behind = prefix[1..].iter().zip(words).all(|(a, b)| a == b);
        prefix[0] == name && behind && words.len() >= prefix.len()
    })
}

/// Whether weapon follows what a program of this name starts, or says that it does not.
pub fn starts(name: &str) -> bool {
    let special = [
        "env", "arch", "find", "awk", "gawk", "mawk", "nawk", "sed", "nice",
    ];
    special.contains(&name)
        || SHELLS.contains(&name)
        || OPAQUE.contains(&name)
        || PREFIXES.iter().any(|(words, _)| words[0] == name)
        || WRAPPERS.iter().any(|w| w.0 == name)
        || LANGUAGES.iter().any(|l| l.0 == name)
}

const STEERED: &str = "a variable whose value is run";
const SUM: &str = "a value that a sum may run";
const NAMELESS: &str = "a program whose name the text does not tell";
const CODE: &str = "code of another language";
const STARTER: &str = "a program that starts others";
const TEXTLESS: &str = "a command that the text does not tell";
const TOO_DEEP: &str = "a construct that is nested too deeply";
const TOO_MUCH: &str = "more steps than weapon follows";
const OPTION: &str = "an option that weapon does not know";
const DIALECT: &str = "a construct that `zsh` and `ksh` take in their own way";
/// Names of programs that are common words as well. Behind a program that weapon does not know they
/// are not taken for a program.
const WORDS: [&str; 14] = [
    "script", "at", "batch", "ed", "ex", "op", "cmd", "screen", "expect", "r", "task", "act", "w",
    "invoke",
];
/// The modules of `python` that only read, tell or serve the folder.
const MODULES: [&str; 5] = ["http.server", "json.tool", "py_compile", "platform", "site"];
/// What `find` may be asked. What starts a program or takes a file away is judged on its own.
const ASKED: &[&str] = &[
    "-name",
    "-iname",
    "-path",
    "-ipath",
    "-wholename",
    "-lname",
    "-type",
    "-maxdepth",
    "-mindepth",
    "-depth",
    "-prune",
    "-print",
    "-print0",
    "-printf",
    "-ls",
    "-o",
    "-a",
    "-or",
    "-and",
    "-not",
    "-newer",
    "-newermt",
    "-mtime",
    "-mmin",
    "-ctime",
    "-cmin",
    "-atime",
    "-amin",
    "-size",
    "-empty",
    "-perm",
    "-user",
    "-group",
    "-nouser",
    "-nogroup",
    "-regex",
    "-iregex",
    "-regextype",
    "-xdev",
    "-mount",
    "-follow",
    "-executable",
    "-readable",
    "-writable",
    "-quit",
    "-true",
    "-false",
    "-links",
    "-inum",
    "-samefile",
    "-daystart",
    "-noleaf",
    "-exec",
    "-execdir",
    "-ok",
    "-okdir",
    "-delete",
    "-fprint",
    "-fprint0",
    "-fprintf",
    "-fls",
];

/// Whether `zsh` or `ksh` may take a text otherwise than `sh`: patterns with code in them, lists,
/// names after `=` and `~`, and values that are not split. None of it is worked out.
fn odd(text: &str) -> bool {
    let sets = |w: &str| w.contains('=') && !w.starts_with('-');
    text.contains(['(', '[', '{', '*', '?', '^', '#', '~', '`'])
        || text.split_whitespace().any(sets)
}

type Functions = BTreeMap<String, Vec<Rc<Vec<Step>>>>;

struct Trace<'a> {
    ground: &'a Ground<'a>,
    out: Traced,
    zero: Option<String>,
    functions: Functions,
    /// The names that functions set.
    inner: Names,
    called: BTreeSet<String>,
    /// Every value that a name was given, and every folder, for what runs at an unknown time.
    ever: BTreeMap<String, Vec<String>>,
    folders: Vec<String>,
    traps: Vec<(String, usize, Env)>,
    /// The functions that are being followed, each with the names that are its own.
    stack: Vec<(String, BTreeSet<String>)>,
    returns: Vec<Option<Env>>,
    /// Whether a failure here ends nothing, whatever `set -e` says.
    ignored: bool,
    input: Input,
    /// How many programs that download were started.
    loads: usize,
    deep: usize,
    /// The ways in which the last command was read.
    last: Vec<Vec<String>>,
    /// How deep the words of programs that weapon does not know are looked through.
    scans: usize,
    /// Whether every variable that is set reaches the programs, as after `set -a`.
    exports: bool,
    /// The file that is read into the text at this point.
    source: Option<String>,
}

/// Follow a text.
pub fn trace(text: &str, line: usize, ground: &Ground) -> Traced {
    let program = read(text, line, ground.marked);
    let folder = match ground.folder {
        "" => mark::ROOT.to_string(),
        folder if folder.starts_with(['/', '.']) || folder.starts_with(mark::is) => folder.into(),
        folder => format!("{}/{folder}", mark::ROOT),
    };
    let (known, more) = ground.args.unwrap_or((&[], true));
    let known = known.to_vec();
    let mut env = Env::start(folder, Args { known, more });
    (env.errexit, env.nounset) = (ground.errexit, ground.nounset);
    for name in READS.iter().filter(|_| ground.open) {
        env.put(name, one(mark::ONE));
    }
    let mut trace = Trace {
        ground,
        out: Traced::default(),
        zero: ground.zero.map(String::from),
        functions: Functions::new(),
        inner: Names::new(),
        called: BTreeSet::new(),
        ever: BTreeMap::new(),
        folders: env.folder.to_vec(),
        traps: Vec::new(),
        stack: Vec::new(),
        returns: Vec::new(),
        ignored: false,
        input: Input::Own,
        loads: 0,
        deep: 0,
        last: Vec::new(),
        scans: 0,
        exports: false,
        source: None,
    };
    if ground.other && odd(text) {
        trace.miss(line, DIALECT);
    }
    trace.whole(program, env);
    trace.out
}

/// Follow a command that is given as its words.
pub fn started(words: &[String], line: usize, ground: &Ground) -> Traced {
    let quoted = |w: &String| format!("'{}'", w.replace('\'', "'\\''"));
    let words: Vec<_> = words.iter().map(quoted).collect();
    trace(&words.join(" "), line, ground)
}

impl Trace<'_> {
    fn miss(&mut self, line: usize, what: &'static str) {
        self.out.facts.insert((line, Fact::Unread(what)));
    }

    /// Whether there is still room for a step, which is counted.
    fn room(&mut self, line: usize) -> bool {
        let room = self.out.work < WORK;
        match room {
            true => self.out.work += 1,
            false => self.miss(line, TOO_MUCH),
        }
        room
    }

    /// A program of its own: its steps, what it does at its end, and functions that nothing calls.
    fn whole(&mut self, program: Program, env: Env) {
        let functions = std::mem::take(&mut self.functions);
        let inner = std::mem::take(&mut self.inner);
        let called = std::mem::take(&mut self.called);
        let traps = std::mem::take(&mut self.traps);
        let ever = std::mem::take(&mut self.ever);
        let end = env.clone();
        self.steps(program, env);
        while let Some((text, line, at)) = self.traps.pop() {
            let env = self.anytime(at);
            let program = read(&text, line, true);
            self.steps(program, env);
        }
        let names: Vec<_> = self.functions.keys().cloned().collect();
        for name in names {
            if !self.called.contains(&name) {
                let mut env = self.anytime(end.clone());
                let (known, more) = (Vec::new(), true);
                env.args = Rc::new(Args { known, more });
                self.body(&name, env);
            }
        }
        (self.functions, self.inner, self.called) = (functions, inner, called);
        (self.traps, self.ever) = (traps, ever);
    }

    /// What may be known at any time after this one.
    fn anytime(&self, mut env: Env) -> Env {
        for (name, values) in &self.ever {
            let values = union(env.get(name), values);
            env.put(name, values);
        }
        env.folder = Rc::new(union(env.folder.to_vec(), &self.folders));
        env
    }

    /// The steps of a text that runs in the present shell.
    fn steps(&mut self, program: Program, env: Env) -> Flow {
        self.out.work += program.steps / 16;
        for (name, body) in program.functions {
            self.functions.entry(name).or_default().push(body);
        }
        self.inner.extend(program.inner);
        if let Some((line, what)) = program.cut {
            self.miss(line, what);
        }
        self.list(&program.body, env)
    }

    fn list(&mut self, steps: &[Step], mut env: Env) -> Flow {
        let (mut at, mut ended) = (0, false);
        let no = Some(env.clone());
        let ok = no.clone();
        let mut last = Flow { ok, no };
        while at < steps.len() {
            let behind = steps[at + 1..].iter();
            let end = at + 1 + behind.take_while(|s| s.joint != Joint::First).count();
            last = self.chain(&steps[at..end], env.clone());
            // What stands behind an end is read as well.
            match either(last.ok.clone(), last.no.clone()) {
                Some(next) => env = next,
                None => ended = true,
            }
            at = end;
        }
        if ended {
            ENDED
        } else {
            last
        }
    }

    /// Steps with `&&` and `||` between them.
    fn chain(&mut self, steps: &[Step], env: Env) -> Flow {
        let before = self.ignored;
        let mut flow = Flow {
            ok: Some(env.clone()),
            no: None,
        };
        for (at, step) in steps.iter().enumerate() {
            self.ignored = before || at + 1 < steps.len();
            let or = step.joint == Joint::Or;
            let (from, keep) = if or {
                (flow.no, flow.ok)
            } else {
                (flow.ok, flow.no)
            };
            let reached = from.is_some();
            let mut next = self.step(step, from.unwrap_or_else(|| env.clone()));
            if !reached {
                next = ENDED;
            }
            flow = match or {
                true => Flow {
                    ok: either(keep, next.ok),
                    no: next.no,
                },
                false => Flow {
                    ok: next.ok,
                    no: either(keep, next.no),
                },
            };
        }
        self.ignored = before;
        flow
    }

    /// After a command that changes nothing.
    fn after(&self, env: Env) -> Flow {
        self.unless(env.clone(), env)
    }

    fn unless(&self, ok: Env, no: Env) -> Flow {
        let ends = ok.errexit && !self.ignored;
        Flow {
            ok: Some(ok),
            no: (!ends).then_some(no),
        }
    }

    /// Follow something whose failure ends nothing.
    fn asked(&mut self, steps: &[Step], env: Env) -> Flow {
        let before = std::mem::replace(&mut self.ignored, true);
        let flow = self.list(steps, env);
        self.ignored = before;
        flow
    }

    fn step(&mut self, step: &Step, mut env: Env) -> Flow {
        let line = step.line;
        if !self.room(line) {
            return self.after(env);
        }
        match &step.node {
            Node::Function => self.after(env),
            Node::Simple(simple) => self.simple(simple, env, line),
            Node::Test(word) => {
                let values = self.flat(word, &mut env, line);
                self.summed(&values, line);
                self.after(env)
            }
            Node::Sum(word, text) => {
                self.flat(word, &mut env, line);
                let call = Call {
                    line,
                    input: self.input.clone(),
                    loaded: false,
                    simple: None,
                };
                self.within(&[text.trim().to_string()], &env, &call);
                self.after(env)
            }
            Node::Not(steps) => {
                let flow = self.asked(steps, env);
                let (ok, no) = (flow.no, flow.ok);
                Flow { ok, no }
            }
            Node::Pipe(steps) => {
                let (loads, before) = (self.loads, std::mem::take(&mut self.input));
                let mut last = None;
                for (at, step) in steps.iter().enumerate() {
                    self.input = match at {
                        0 => before.clone(),
                        _ => Input::Pipe(self.loads > loads),
                    };
                    let ignored = std::mem::replace(&mut self.ignored, true);
                    let flow = self.step(step, env.clone());
                    self.ignored = ignored;
                    last = either(flow.ok, flow.no);
                }
                self.input = before;
                // Some shells run the last one in the present shell.
                let env = either(last, Some(env.clone())).unwrap_or(env);
                self.after(env)
            }
            Node::Group(apart, body, redirects) => {
                let before = self.input.clone();
                self.compound(redirects, &mut env, line);
                let flow = self.list(body, env.clone());
                self.input = before;
                if *apart {
                    return self.after(env);
                }
                flow
            }
            Node::If(arms, other, redirects) => {
                let before = self.input.clone();
                self.compound(redirects, &mut env, line);
                let (mut out, mut rest) = (ENDED, Some(env.clone()));
                let mut take = |flow: Flow| {
                    out.ok = either(out.ok.take(), flow.ok);
                    out.no = either(out.no.take(), flow.no);
                };
                for (condition, branch) in arms {
                    let reached = rest.is_some();
                    let asked = self.asked(condition, rest.unwrap_or_else(|| env.clone()));
                    let into = asked.ok.is_some() && reached;
                    let flow = self.list(branch, asked.ok.unwrap_or_else(|| env.clone()));
                    if into {
                        take(flow);
                    }
                    rest = asked.no.filter(|_| reached);
                }
                let reached = rest.is_some();
                let flow = self.list(other, rest.unwrap_or(env));
                if reached {
                    take(flow);
                }
                self.input = before;
                out
            }
            Node::While(condition, body, names, redirects) => {
                self.out.repeats = true;
                let before = self.input.clone();
                self.compound(redirects, &mut env, line);
                self.forget(&mut env, names);
                let asked = self.asked(condition, env.clone());
                self.list(body, asked.ok.unwrap_or_else(|| env.clone()));
                self.input = before;
                self.after(either(asked.no, Some(env.clone())).unwrap_or(env))
            }
            Node::For(name, values, body, names, redirects) => {
                self.out.repeats = true;
                let before = self.input.clone();
                self.compound(redirects, &mut env, line);
                let mut all = Vec::new();
                match values {
                    Some(words) => {
                        for word in words {
                            for way in self.fields(word, &mut env, line) {
                                all = union(all, &way);
                            }
                        }
                    }
                    None => {
                        all.clone_from(&env.args.known);
                        all.extend(env.args.more.then(|| mark::ONE.to_string()));
                    }
                }
                // One of many words is one word.
                let single = |v: String| v.replace(mark::MANY, &mark::ONE.to_string());
                let single = |v: String| single(v).replace(mark::WORDS, &mark::WORD.to_string());
                let all: Vec<_> = all.into_iter().map(single).collect();
                self.forget(&mut env, names);
                self.watched(name, &all, line);
                self.set(&mut env, name, all);
                self.list(body, env.clone());
                self.input = before;
                self.after(env)
            }
            Node::Case(of, arms, redirects) => {
                let before = self.input.clone();
                self.compound(redirects, &mut env, line);
                self.flat(of, &mut env, line);
                let mut out = ENDED;
                let mut every = false;
                for (patterns, body) in arms {
                    for pattern in patterns {
                        self.flat(pattern, &mut env, line);
                        every |= matches!(&pattern[..], [Part::Bare(all)] if all == "*");
                    }
                    let flow = self.list(body, env.clone());
                    out.ok = either(out.ok.take(), flow.ok);
                    out.no = either(out.no.take(), flow.no);
                }
                if !every {
                    out.ok = either(out.ok, Some(env));
                }
                self.input = before;
                out
            }
        }
    }

    /// The redirections of a construct count for all that stands in it.
    fn compound(&mut self, redirects: &[Redirect], env: &mut Env, line: usize) {
        if !redirects.is_empty() {
            self.redirect(redirects, env, line, (false, false));
            // What the first command inside leaves of a text is not known.
            self.input = Input::Pipe(false);
        }
    }

    /// Before something that is repeated: what it sets may have been set already.
    fn forget(&mut self, env: &mut Env, names: &Names) {
        for name in names.iter().chain(&self.inner) {
            match name.as_str() {
                "eval" => env.lose(),
                "cd" => env.folder = Rc::new(one(mark::ONE)),
                "" => {}
                name => env.put(name, one(mark::MANY)),
            }
        }
    }

    /// Give a name its values.
    fn set(&mut self, env: &mut Env, name: &str, values: Vec<String>) {
        let known = self.ever.remove(name).unwrap_or_default();
        self.ever.insert(name.into(), union(known, &values));
        env.put(name, values);
    }

    /// Words that the shell may read as a sum, in which `a[$(…)]` runs a command.
    fn summed(&mut self, words: &[String], line: usize) {
        if words.iter().any(|w| w.contains("$(") || w.contains('`')) {
            self.miss(line, SUM);
        }
    }

    /// A value that something may run.
    fn watched(&mut self, name: &str, values: &[String], line: usize) {
        // The name of a program and no path, as in `EDITOR=true`.
        let simple = |v: &String| {
            let plain = |c: char| c.is_ascii_alphanumeric() || "_.+-".contains(c);
            v == ":" || v.chars().all(plain)
        };
        let run = RUN_BY_NAME.iter().any(|end| name.ends_with(end));
        // A sum runs the command in `a[$(…)]`.
        let sum = |v: &String| v.contains("[$(") || v.contains("[`");
        let set = !values.iter().all(String::is_empty);
        if set && names_a_file(name) || run && !values.iter().all(simple) {
            self.miss(line, STEERED);
        }
        // Programs are looked for in these folders, so one of the workspace or an open one counts.
        let near = |v: &String| {
            v.split(':')
                .any(|p| p.contains(mark::ONE) || !p.starts_with(['/', mark::HOME]))
        };
        let temp = |v: &String| {
            v.split(':').any(|p| {
                ["/tmp", "/private", "/var"]
                    .iter()
                    .any(|t| p.starts_with(t))
            })
        };
        if name == "PATH" && values.iter().any(|v| near(v) || temp(v)) {
            self.miss(
                line,
                "a folder for programs that lies in the workspace or is not told",
            );
        }
        if values.iter().any(sum) {
            self.miss(line, SUM);
        }
    }

    /// A value that reaches the programs that the text starts.
    fn handed(&mut self, name: &str, values: &[String], line: usize) {
        if steers(name) && !values.iter().all(String::is_empty) {
            self.miss(line, STEERED);
        }
    }

    fn assign(&mut self, set: &(String, Value), env: &mut Env, line: usize) -> Vec<String> {
        let values = match &set.1 {
            Value::One(word) => self.flat(word, env, line),
            Value::List(words) => {
                let mut ways = vec![String::new()];
                for word in words {
                    let more = self.fields(word, env, line);
                    let lists = more.iter().map(|way| {
                        let one = |f: &String| format!("{f}{}", mark::END);
                        way.iter().map(one).collect::<String>()
                    });
                    ways = product(&ways, &lists.collect::<Vec<_>>());
                }
                ways
            }
            Value::Unknown(words) => {
                for word in words {
                    self.fields(word, env, line);
                }
                one(mark::MANY)
            }
        };
        self.watched(&set.0, &values, line);
        values
    }

    /// The input of a command, after its redirections were followed.
    fn redirect(
        &mut self,
        all: &[Redirect],
        env: &mut Env,
        line: usize,
        (empties, loaded): (bool, bool),
    ) -> Input {
        let mut input = self.input.clone();
        for redirect in all {
            match redirect {
                Redirect::To(word, adds) => {
                    for way in self.fields(word, env, line) {
                        let run = self.run(">", way, env, line);
                        (run.empties, run.loaded, run.adds) = (empties && !adds, loaded, *adds);
                    }
                }
                Redirect::From(word) => {
                    let files = self.fields(word, env, line).concat();
                    // Bash opens a connection for this name.
                    if files
                        .iter()
                        .any(|f| f.starts_with("/dev/tcp/") || f.starts_with("/dev/udp/"))
                    {
                        self.miss(line, "a connection as a file");
                    }
                    input = Input::File(files);
                }
                Redirect::Text(word) => {
                    let word = word.borrow().clone();
                    input = Input::Text(self.flat(&word, env, line));
                }
            }
        }
        input
    }

    fn run(&mut self, name: &str, words: Vec<String>, env: &Env, line: usize) -> &mut Run {
        let at = self.out.runs.len();
        self.out.runs.push(Run {
            line,
            name: name.into(),
            words,
            folder: env.folder.clone(),
            file: None,
            itself: None,
            taken: false,
            empties: false,
            adds: false,
            loaded: false,
            own: false,
            code: None,
            just: self.ground.just,
            open: env.lost || READS.iter().any(|n| env.vars.contains_key(*n)),
        });
        &mut self.out.runs[at]
    }

    fn simple(&mut self, simple: &Simple, mut env: Env, line: usize) -> Flow {
        let mut ways: Vec<Vec<String>> = vec![Vec::new()];
        let loads = self.loads;
        for word in &simple.words {
            let more = self.fields(word, &mut env, line);
            let many = ways.len() * more.len() > WAYS;
            // Too many ways are read as one that is not known.
            let more = if many { vec![one(mark::MANY)] } else { more };
            let both = |a: &Vec<String>| {
                let a = a.clone();
                more.iter()
                    .map(move |b| [&a[..], b].concat())
                    .collect::<Vec<_>>()
            };
            ways = ways.iter().flat_map(both).collect();
            self.out.work += ways.len();
        }
        let nothing = |way: &Vec<String>| match way.first().map(String::as_str) {
            None | Some(":" | "true") => true,
            Some("cat") => way[1..] == ["/dev/null"],
            _ => false,
        };
        let empties = ways.iter().any(nothing);
        let first = ways.iter().filter_map(|way| way.first());
        let load = first
            .into_iter()
            .any(|f| LOADERS.contains(&base(f).as_str()));
        let load = load || self.loads > loads || matches!(self.input, Input::Pipe(true));
        let input = self.redirect(&simple.redirects, &mut env, line, (empties, load));
        if simple.words.is_empty() {
            let mut failed = env.clone();
            for set in &simple.sets {
                let values = self.assign(set, &mut env, line);
                if self.exports {
                    self.handed(&set.0, &values, line);
                }
                // A folder that could not be made leaves an empty name behind.
                let made = values.iter().any(|v| v.starts_with(mark::FRESH));
                if made && (self.ignored || !env.errexit) {
                    let known = self.ever.entry(set.0.clone()).or_default();
                    *known = union(std::mem::take(known), &[String::new()]);
                }
                let empty = if made {
                    vec![String::new()]
                } else {
                    values.clone()
                };
                failed.put(&set.0, empty);
                self.set(&mut env, &set.0, values);
            }
            self.last.clear();
            return self.unless(env, failed);
        }
        let mut inside = env.clone();
        for set in &simple.sets {
            let values = self.assign(set, &mut env, line);
            self.handed(&set.0, &values, line);
            inside.put(&set.0, values);
        }
        let loaded = self.loads > loads;
        let mut out = ENDED;
        for way in &ways {
            if !self.room(line) {
                return self.after(env);
            }
            let call = Call {
                line,
                input: input.clone(),
                loaded,
                simple: Some(simple),
            };
            let flow = self.start(way, inside.clone(), &call);
            // What is set before a command holds for that command alone.
            let back = |left: Option<Env>| {
                left.map(|mut left| {
                    for (name, _) in &simple.sets {
                        left.back(name, &env);
                    }
                    left
                })
            };
            out.ok = either(out.ok.take(), back(flow.ok));
            out.no = either(out.no.take(), back(flow.no));
        }
        self.last = ways;
        out
    }
}

/// Every way of one list followed by every way of the other.
fn product(ways: &[String], more: &[String]) -> Vec<String> {
    if ways.len() * more.len() > WAYS {
        return one(mark::MANY);
    }
    let both = |a: &String| more.iter().map(|b| format!("{a}{b}")).collect::<Vec<_>>();
    ways.iter().flat_map(both).collect()
}

/// Whether a file is one that is run and not one that is only read.
fn runs(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Ok(about) = path.metadata() else {
        return false;
    };
    let name = path.to_string_lossy();
    let shell = [".sh", ".bash", ".zsh", ".ksh"]
        .iter()
        .any(|e| name.ends_with(e));
    let first = || bytes_of(path, MOST_BYTES).is_ok_and(|b| b.starts_with(b"#!"));
    about.is_file() && (shell || about.permissions().mode() & 0o111 != 0 || first())
}

/// `{a,b}` as the words it stands for.
fn braces(text: &str) -> Vec<String> {
    let Some(open) = text.find(mark::OPEN) else {
        return vec![text.into()];
    };
    let (mut depth, mut cuts, mut end) = (0, vec![open], None);
    for (at, c) in text.char_indices().skip_while(|(at, _)| *at < open) {
        match c {
            mark::OPEN => depth += 1,
            mark::COMMA if depth == 1 => cuts.push(at),
            mark::CLOSE => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            end = Some(at);
            break;
        }
    }
    let width = mark::OPEN.len_utf8();
    let (before, Some(end)) = (&text[..open], end) else {
        return braces(&text.replacen(mark::OPEN, "{", 1));
    };
    cuts.push(end);
    let behind = &text[end + width..];
    let inner = &text[open + width..end];
    if cuts.len() == 2 && inner.contains("..") {
        // `{1..3}`: some words that are not counted out.
        return braces(&format!("{before}{}{behind}", mark::ONE));
    }
    if cuts.len() == 2 {
        return braces(&format!("{before}{{{inner}}}{behind}"));
    }
    let choices = cuts.windows(2).map(|c| &text[c[0] + width..c[1]]);
    choices
        .flat_map(|c| braces(&format!("{before}{c}{behind}")))
        .collect()
}

/// The words of a value, whose ends are marked.
fn split(way: &str) -> Vec<String> {
    let mut all = Vec::new();
    for word in way.split(mark::END) {
        // Each brace may double the words, so a word with too many is not known.
        let many = word.matches(mark::COMMA).count() > 8;
        let words = if many { one(mark::MANY) } else { braces(word) };
        let words = words.into_iter().filter(|w| !w.is_empty());
        let shown = |w: String| {
            let w = w.replace(mark::EMPTY, "").replace(mark::COMMA, ",");
            w.replace(mark::CLOSE, "}")
        };
        all.extend(words.map(shown));
    }
    all
}

/// A path without its last name, as `dirname` tells it.
fn parent(path: &str) -> Option<String> {
    let last = path.rsplit('/').next().unwrap_or_default();
    if !known(path) || last.is_empty() || last.contains(mark::GLOB) {
        return None;
    }
    // The folder above one that stands as a mark is not known.
    let bare = !path.contains('/') && path.contains(mark::is);
    let cut = path.strip_suffix(last).unwrap_or(path);
    let cut = cut.trim_end_matches('/');
    match (bare, cut.is_empty(), path.starts_with('/')) {
        (true, ..) => None,
        (_, true, true) => Some("/".into()),
        (_, true, false) => Some(".".into()),
        _ => Some(cut.into()),
    }
}

/// What else is known of a command than its words.
struct Call<'a> {
    line: usize,
    input: Input,
    /// Whether one of its words holds something that is downloaded.
    loaded: bool,
    simple: Option<&'a Simple>,
}

impl Trace<'_> {
    /// A word as one value for each way that it can be read, without splitting it.
    fn flat(&mut self, word: &[Part], env: &mut Env, line: usize) -> Vec<String> {
        let ways = self.parts(word, env, line, false);
        let clean = |w: String| {
            let w = w.trim_end_matches(mark::END).replace(mark::END, " ");
            w.replace(mark::EMPTY, "")
        };
        ways.into_iter().map(clean).collect()
    }

    /// A word as the words that it becomes, for each way that it can be read.
    fn fields(&mut self, word: &[Part], env: &mut Env, line: usize) -> Vec<Vec<String>> {
        let ways = self.parts(word, env, line, true);
        ways.iter().map(|way| split(way)).collect()
    }

    fn parts(&mut self, word: &[Part], env: &mut Env, line: usize, splits: bool) -> Vec<String> {
        let mut ways = vec![String::new()];
        let alone = matches!(word, [Part::Bare(text)] if text == "[");
        for (at, part) in word.iter().enumerate() {
            let more = match part {
                Part::Quoted(text) if text.is_empty() => one(mark::EMPTY),
                Part::Quoted(text) => vec![text.clone()],
                Part::Bare(text) if alone => vec![text.clone()],
                Part::Bare(text) => vec![self.bare(text, at == 0, splits)],
                Part::Sum(parts) => {
                    self.flat(parts, env, line);
                    vec!["0".into()]
                }
                Part::Var(var) => {
                    let values = self.var(var, env, line);
                    let list = var.name == "@" || var.name == "*" && !var.quoted;
                    self.shown(values, var.quoted || !splits, var.all || list, env)
                }
                Part::Run { body, quoted, file } => {
                    let told = self.output(body, env);
                    match (told, *file) {
                        (_, true) => one(mark::ONE),
                        (Some(told), _) => told,
                        (None, _) if *quoted || !splits => one(mark::ONE),
                        (None, _) => one(mark::MANY),
                    }
                }
            };
            ways = product(&ways, &more);
        }
        ways
    }

    /// Text without quotes.
    fn bare(&self, text: &str, first: bool, splits: bool) -> String {
        let mut out = String::new();
        let mut rest = text;
        // `~` counts where a path begins, and in a value after a colon as well.
        if let Some(behind) = text.strip_prefix('~').filter(|_| first) {
            match behind.is_empty() || behind.starts_with(['/', ':']) {
                true => out.push(mark::HOME),
                false => out.push('/'),
            }
            rest = behind;
        }
        if !splits {
            return out + rest;
        }
        for c in rest.chars() {
            out.push(match c {
                '*' | '?' | '[' => mark::GLOB,
                '{' => mark::OPEN,
                ',' => mark::COMMA,
                '}' => mark::CLOSE,
                c => c,
            });
        }
        out
    }

    /// What the values of a variable become in a word.
    fn shown(&self, values: Vec<String>, quoted: bool, all: bool, env: &Env) -> Vec<String> {
        let single = |v: String| {
            let v = v.split(mark::END).next().unwrap_or_default().to_string();
            let v = v.replace(mark::MANY, &mark::ONE.to_string());
            v.replace(mark::WORDS, &mark::WORD.to_string())
        };
        if quoted && !all {
            // An empty one is a word as well.
            let kept = |v: String| format!("{}{}", single(v), mark::EMPTY);
            return values.into_iter().map(kept).collect();
        }
        if quoted {
            let kept = |v: String| v.replace(mark::END, &format!("{}{}", mark::EMPTY, mark::END));
            return values.into_iter().map(kept).collect();
        }
        if env.vars.contains_key("IFS") || env.lost {
            return one(mark::MANY);
        }
        let split = |v: String| -> String {
            let v = if all {
                v
            } else {
                v.split(mark::END).next().unwrap_or_default().into()
            };
            let letter = |c: char| match c {
                ' ' | '\t' | '\n' => mark::END,
                '*' | '?' | '[' => mark::GLOB,
                mark::ONE => mark::MANY,
                c => c,
            };
            v.chars().map(letter).collect()
        };
        values.into_iter().map(split).collect()
    }

    fn var(&mut self, var: &Var, env: &mut Env, line: usize) -> Vec<String> {
        let name = var.name.as_str();
        let args = env.args.clone();
        let number = name.parse::<usize>().ok();
        // Whether the name may have no value at all.
        let mut empty = !env.vars.contains_key(name);
        let mut values = match (name, number) {
            ("@" | "*", _) => {
                let ends = args.known.iter().map(|a| format!("{a}{}", mark::END));
                let mut all: String = ends.collect();
                all.extend(args.more.then_some(mark::MANY));
                let joined = name == "*" && var.quoted;
                let all = if joined {
                    all.replace(mark::END, " ")
                } else {
                    all
                };
                vec![all]
            }
            (_, Some(0)) => self.zero.clone().map_or(one(mark::ONE), |zero| vec![zero]),
            (_, Some(n)) => match args.known.get(n - 1) {
                Some(value) => {
                    empty = false;
                    vec![value.clone()]
                }
                None if args.more => one(mark::ONE),
                None => vec![String::new()],
            },
            ("#" | "?" | "$" | "!", _) => vec!["0".into()],
            ("-" | "_", _) => one(mark::ONE),
            ("PWD", _) if empty && !env.lost => env.folder.to_vec(),
            ("BASH_SOURCE", _) if empty => {
                let own = self.source.clone().or(self.zero.clone());
                own.map_or(one(mark::ONE), |own| vec![own])
            }
            _ => env.get(name),
        };
        if var.op == "@" {
            // `${x@P}` runs what stands in the value.
            self.miss(line, "a value that is read once more");
        }
        if name == "@" || name == "*" {
            // Its values keep their own places.
            if var.op.is_empty() {
                return values;
            }
            self.flat(&var.arg, env, line);
            return one(mark::MANY);
        }
        // Without `set -u` a folder whose name is not set leaves the rest of the path at the top.
        let checked = var.op.contains(['-', '=', '?']);
        if name == "TMPDIR" && empty && !env.lost && !env.nounset && !checked {
            values.push(String::new());
        }
        let op = var.op.trim_start_matches(':');
        if var.op.is_empty() {
            return values;
        }
        let arg = self.flat(&var.arg, env, line);
        let strict = var.op.starts_with(':');
        let unset = |v: &String| v.contains(mark::is) || strict && v.is_empty();
        match op {
            "-" | "=" => {
                let open = empty || values.iter().any(unset);
                values.retain(|v| !(strict && v.is_empty()));
                if open {
                    values = union(values, &arg);
                }
                if op == "=" {
                    self.set(env, name, values.clone());
                }
                values
            }
            "?" => {
                values.retain(|v| !(strict && v.is_empty()));
                values
            }
            "+" => union(arg, &[String::new()]),
            "len" => vec!["0".into()],
            _ => {
                let cut = |v: &String| match (op, &arg[..]) {
                    _ if v.contains(mark::END) => None,
                    ("%" | "%%", [end]) if plain(v) || !end.contains(['*', '?', '[']) => {
                        let glob = end.contains(['*', '?', '[', '\\']);
                        match end.as_str() {
                            "/*" if op == "%" => parent(v).filter(|p| p != "." || v.contains('/')),
                            _ if glob || !plain(end) || !known(v) => None,
                            end => Some(v.strip_suffix(end).unwrap_or(v).to_string()),
                        }
                    }
                    ("##", [start]) if start == "*/" && plain(v) => {
                        Some(v.rsplit('/').next().unwrap_or_default().to_string())
                    }
                    _ => None,
                };
                let cut: Option<Vec<_>> = values.iter().map(cut).collect();
                cut.unwrap_or_else(|| one(if var.all { mark::MANY } else { mark::ONE }))
            }
        }
    }

    /// What a substitution writes, where that is known. Its steps are followed.
    fn output(&mut self, body: &[Step], env: &Env) -> Option<Vec<String>> {
        if self.deep == DEEP {
            self.miss(body.first().map_or(1, |s| s.line), TOO_DEEP);
            return None;
        }
        self.last.clear();
        self.deep += 1;
        let returns = std::mem::take(&mut self.returns);
        let flow = self.asked(body, env.clone());
        self.returns = returns;
        self.deep -= 1;
        let last = std::mem::take(&mut self.last);
        let (end, before) = body.split_last()?;
        let moves = |step: &Step| {
            let first = match &step.node {
                Node::Simple(simple) => simple.words.first().map(Vec::as_slice),
                _ => None,
            };
            matches!(first, Some([Part::Bare(cd)]) if cd == "cd")
        };
        if !matches!(end.node, Node::Simple(_)) || end.joint == Joint::Or || last.is_empty() {
            return None;
        }
        let there = flow.ok?;
        let mut told = Vec::new();
        for way in &last {
            // What the text itself defines under such a name tells something else.
            if way
                .first()
                .is_some_and(|name| self.functions.contains_key(name))
            {
                return None;
            }
            let words: Vec<&str> = way.iter().map(String::as_str).collect();
            // A pattern in a word would be a list of files, which these programs do not get.
            let alone = before.is_empty();
            match words[..] {
                ["pwd"] | ["pwd", "-P" | "-L"] if before.iter().all(moves) => {
                    told = union(told, &there.folder);
                }
                ["dirname", path] | ["dirname", "--", path] if alone => {
                    told = union(told, &[parent(path)?]);
                }
                ["basename", path] if alone && plain(path) => {
                    let name = path.rsplit('/').next().unwrap_or_default();
                    told = union(told, &[name.into()]);
                }
                ["realpath", path] | ["readlink", "-f", path] if alone && known(path) => {
                    let one = |f: &String| from(f, path);
                    told = union(told, &there.folder.iter().map(one).collect::<Vec<_>>());
                }
                ["mktemp", ref rest @ ..] if alone && fresh(rest) => {
                    told = union(told, &one(mark::FRESH));
                }
                _ => return None,
            }
        }
        Some(told)
    }

    /// Follow a command to the program it starts. `call` says what else is known of it.
    fn start(&mut self, words: &[String], env: Env, call: &Call) -> Flow {
        self.direct(words, env, call, true)
    }

    /// The same, where `functions` says whether one of the text may stand for the name.
    fn direct(&mut self, words: &[String], mut env: Env, call: &Call, functions: bool) -> Flow {
        let line = call.line;
        let Some((first, rest)) = words.split_first() else {
            return self.after(env);
        };
        // `zsh` takes `=git` for the path of `git`.
        let first = first
            .strip_prefix('=')
            .filter(|f| !f.is_empty())
            .unwrap_or(first);
        if !known(first) || first.contains(mark::GLOB) || first.is_empty() {
            self.miss(line, NAMELESS);
            if call.loaded {
                self.out.facts.insert((line, Fact::Download));
            }
            return self.after(env);
        }
        if self.deep == DEEP {
            self.miss(line, TOO_DEEP);
            return self.after(env);
        }
        let name = program(&base(first), |n| {
            starts(n) || listed(n) || LEAVES.contains(&n)
        });
        self.loads += usize::from(LOADERS.contains(&name.as_str()));
        let functions = functions && self.functions.contains_key(first);
        let run = self.run(&name, rest.to_vec(), &env, line);
        run.loaded = call.loaded || matches!(call.input, Input::Pipe(true));
        run.itself = first.contains('/').then(|| first.into());
        run.own = functions;
        self.deep += 1;
        let flow = match functions {
            true => {
                // Before its function is made the name is that of a program.
                self.program(&name, rest, &env, call);
                self.function(first, rest, env.clone())
            }
            // A file of such a name is no command of the shell.
            false => Some(())
                .filter(|_| !first.contains('/'))
                .and_then(|_| self.builtin(&name, rest, &mut env, call))
                .unwrap_or_else(|| {
                    self.program(&name, rest, &env, call);
                    self.after(env)
                }),
        };
        self.deep -= 1;
        flow
    }

    /// The last program that was noted runs this file.
    fn file(&mut self, file: &str) {
        if let Some(run) = self.out.runs.last_mut() {
            run.file = Some(file.into());
        }
    }

    fn function(&mut self, name: &str, args: &[String], mut env: Env) -> Flow {
        let mut known = args.to_vec();
        let many = |a: &String| a.contains([mark::MANY, mark::WORDS]);
        let more = known.iter().position(many);
        known.truncate(more.unwrap_or(known.len()));
        let more = more.is_some();
        let before = std::mem::replace(&mut env.args, Rc::new(Args { known, more }));
        let mut flow = self.body(name, env);
        for left in [&mut flow.ok, &mut flow.no].into_iter().flatten() {
            left.args = before.clone();
        }
        flow
    }

    /// The steps of every function of this name.
    fn body(&mut self, name: &str, env: Env) -> Flow {
        self.called.insert(name.into());
        let bodies = self.functions.get(name).cloned().unwrap_or_default();
        let mut out = ENDED;
        for body in &bodies {
            let line = body.first().map_or(1, |s| s.line);
            if self.stack.iter().any(|(on, _)| on == name) {
                self.miss(line, "a function that calls itself");
                return self.after(env);
            }
            self.stack.push((name.into(), BTreeSet::new()));
            self.returns.push(None);
            let mut flow = self.list(body, env.clone());
            let left = self.returns.pop().flatten();
            flow.no = either(
                flow.no,
                left.clone().filter(|_| self.ignored || !env.errexit),
            );
            flow.ok = either(flow.ok, left);
            let own = self.stack.pop().map(|(_, own)| own).unwrap_or_default();
            for left in [&mut flow.ok, &mut flow.no].into_iter().flatten() {
                own.iter().for_each(|name| left.back(name, &env));
            }
            out.ok = either(out.ok, flow.ok);
            out.no = either(out.no, flow.no);
        }
        out
    }

    /// A command of the shell itself. None: it is a program, or one that changes nothing here.
    fn builtin(
        &mut self,
        name: &str,
        words: &[String],
        env: &mut Env,
        call: &Call,
    ) -> Option<Flow> {
        let line = call.line;
        let unknown = |w: &String| !known(w);
        match name {
            name if PASSING.contains(&name) => {
                let mut rest = words;
                while let Some(option) = rest.first().filter(|w| w.starts_with('-')) {
                    match option.as_str() {
                        "-v" | "-V" => return Some(self.after(env.clone())),
                        "--" | "-p" => rest = &rest[1..],
                        _ => {
                            self.miss(line, OPTION);
                            return Some(self.after(env.clone()));
                        }
                    }
                }
                let functions = name != "command" && name != "builtin";
                return Some(self.direct(rest, env.clone(), call, functions));
            }
            "exit" | "break" | "continue" => return Some(ENDED),
            "return" => {
                if let Some(left) = self.returns.last_mut() {
                    *left = either(left.take(), Some(env.clone()));
                }
                return Some(ENDED);
            }
            "cd" | "pushd" | "popd" => {
                let plain: Vec<_> = words.iter().filter(|w| !w.starts_with('-')).collect();
                let there = match plain[..] {
                    [to] if known(to) && !to.contains(mark::GLOB) => {
                        let one = |f: &String| from(f, to);
                        env.folder.iter().map(one).collect()
                    }
                    [] if name == "cd" && words.is_empty() => env.get("HOME"),
                    _ => one(mark::ONE),
                };
                let there: Vec<_> = there.iter().map(|f| self.settled(f)).collect();
                let left = env.clone();
                self.folders = union(std::mem::take(&mut self.folders), &there);
                env.folder = Rc::new(there);
                return Some(self.unless(env.clone(), left));
            }
            "set" => {
                let mut words = words.iter();
                while let Some(word) = words.next() {
                    let on = word.starts_with('-');
                    let letters = word.strip_prefix(['-', '+']).unwrap_or_default();
                    if word == "--" || letters.is_empty() || unknown(word) {
                        // The rest are arguments, or it is not told what they are.
                        let (known, more) = (Vec::new(), true);
                        env.args = Rc::new(Args { known, more });
                        env.errexit &= !unknown(word);
                        break;
                    }
                    for letter in letters.chars() {
                        self.exports |= letter == 'a' && on;
                        let long = match letter {
                            'o' => words.next().map_or("", String::as_str),
                            _ => "",
                        };
                        self.exports |= long == "allexport" && on;
                        env.errexit = if letter == 'e' || long == "errexit" {
                            on
                        } else {
                            env.errexit
                        };
                        env.nounset = if letter == 'u' || long == "nounset" {
                            on
                        } else {
                            env.nounset
                        };
                    }
                }
            }
            "shift" => {
                let (known, more) = (
                    env.args.known.iter().skip(1).cloned().collect(),
                    env.args.more,
                );
                let args = match words {
                    [] => Args { known, more },
                    _ => Args {
                        known: Vec::new(),
                        more: true,
                    },
                };
                env.args = Rc::new(args);
            }
            "export" | "local" | "declare" | "readonly" | "typeset" => {
                let own = name != "export" && name != "readonly";
                let letters_x = words.iter().any(|w| w.starts_with('-') && w.contains('x'));
                let mut sets: Vec<(String, Vec<String>)> = Vec::new();
                for word in words {
                    if let Some(letters) = word.strip_prefix('-') {
                        // `-n` makes another name for a variable, `-i` a sum of each value, and
                        // with `-g` it is one of the whole text.
                        let turns = letters.contains(['n', 'i', 'u', 'l', 'c', 'g']);
                        if turns || unknown(word) || name == "export" && letters.contains('f') {
                            self.miss(line, OPTION);
                        }
                        continue;
                    }
                    let (left, value) = word.split_once('=').unwrap_or((word, ""));
                    let letters = |c: char| c.is_ascii_alphanumeric() || c == '_';
                    if left.is_empty() || !left.chars().all(letters) {
                        self.miss(line, "a variable whose name the text does not tell");
                        continue;
                    }
                    if word.contains('=') {
                        self.watched(left, &[value.into()], line);
                        if name == "export" || letters_x {
                            self.handed(left, &[value.into()], line);
                        }
                        sets.push((left.into(), vec![value.into()]));
                    } else if own {
                        sets.push((left.into(), vec![String::new()]));
                    }
                }
                let declares = call.simple.map_or(&[][..], |s| &s.declares);
                for set in declares {
                    let mut values = self.assign(set, env, line);
                    if name == "export" || letters_x {
                        self.handed(&set.0, &values, line);
                    }
                    // Its failure ends nothing, and leaves the name empty.
                    if values.iter().any(|v| v.starts_with(mark::FRESH)) {
                        values.push(String::new());
                    }
                    sets.push((set.0.clone(), values));
                }
                for (name, values) in sets {
                    if let Some((_, names)) = self.stack.last_mut().filter(|_| own) {
                        names.insert(name.clone());
                    }
                    self.set(env, &name, values);
                }
            }
            "unset" | "read" | "mapfile" | "readarray" | "getopts" | "let" | "printf" | "wait" => {
                let given = name != "printf" && name != "wait"
                    || words
                        .iter()
                        .any(|w| w.starts_with("-v") && name == "printf" || w.starts_with("-p"));
                if name == "unset" && words.iter().any(|w| w.starts_with("-f")) {
                    self.miss(line, OPTION);
                }
                if given {
                    self.summed(words, line);
                }
                // A name that is glued to its option, or a command for each line.
                let glued = |w: &String| {
                    let letters = w.strip_prefix('-').unwrap_or_default();
                    match name {
                        "read" => letters.find('a').is_some_and(|at| at + 1 < letters.len()),
                        "printf" => letters.starts_with('v') && letters.len() > 1,
                        "mapfile" | "readarray" => letters.contains('C'),
                        _ => false,
                    }
                };
                if words.iter().take_while(|w| w.starts_with('-')).any(glued) {
                    self.miss(line, OPTION);
                }
                if name == "let" && words.iter().any(unknown) {
                    self.miss(line, "a sum that the text does not tell");
                }
                for word in words.iter().filter(|_| given) {
                    let letters = |c: &char| c.is_ascii_alphanumeric() || *c == '_';
                    let name: String = word.chars().take_while(letters).collect();
                    if unknown(word) && name.is_empty() {
                        env.lose();
                    } else if !name.is_empty() {
                        self.watched(&name, &one(mark::ONE), line);
                        self.set(env, &name, one(mark::MANY));
                    }
                }
            }
            "trap" => {
                let words = words.strip_prefix(&["--".to_string()][..]).unwrap_or(words);
                if let [text, _, ..] = words {
                    if unknown(text) {
                        self.miss(line, TEXTLESS);
                    } else if !["-", "", "-p", "-l"].contains(&text.as_str()) {
                        self.traps.push((text.clone(), line, env.clone()));
                    }
                }
            }
            "eval" => {
                let words = words.strip_prefix(&["--".to_string()][..]).unwrap_or(words);
                let text = words.join(" ");
                if !known(&text) || text.contains(mark::GLOB) {
                    self.textless(line, call.loaded);
                    env.lose();
                } else {
                    return Some(self.steps(read(&text, line, true), env.clone()));
                }
            }
            "source" | "." => {
                let file = words.first().map_or("", String::as_str);
                self.file(file);
                if let Some((path, text)) = self.taken(file, env) {
                    if let Some(run) = self.out.runs.last_mut() {
                        run.taken = true;
                    }
                    return Some(self.source(&path, &text, &words[1..], env.clone(), line));
                }
                self.miss(line, "a file that is read into the text");
                if call.loaded {
                    self.out.facts.insert((line, Fact::Download));
                }
                env.lose();
            }
            "test" | "[" => self.summed(words, line),
            "compgen" | "complete" if words.iter().any(|w| w.starts_with("-C")) => {
                self.miss(line, OPTION);
            }
            name if TURNS.contains(&name) => {
                self.miss(line, "a command that changes how the rest is read")
            }
            "exec" if !words.is_empty() => {
                self.program("exec", words, env, call);
                return Some(ENDED);
            }
            _ => return None,
        }
        Some(self.after(env.clone()))
    }

    /// The text of a file of the workspace that is read into this one, with the path it is named by.
    fn taken(&self, file: &str, env: &Env) -> Option<(String, String)> {
        let root = self.ground.root?;
        let [folder] = &env.folder[..] else {
            return None;
        };
        let Place::Work(names) = place(Some(root), folder, file, true) else {
            return None;
        };
        let bytes = bytes_of(&root.join(names.join("/")), MOST_BYTES).ok()?;
        Some((file.into(), String::from_utf8(bytes).ok()?))
    }

    /// Follow such a text in the present shell. All that is found stands where it is read in.
    fn source(
        &mut self,
        path: &str,
        text: &str,
        args: &[String],
        mut env: Env,
        line: usize,
    ) -> Flow {
        let around = self.source.replace(path.into());
        let given = env.args.clone();
        if !args.is_empty() {
            let many = |a: &String| a.contains([mark::MANY, mark::WORDS]);
            let more = args.iter().any(many);
            let known = if more { Vec::new() } else { args.to_vec() };
            env.args = Rc::new(Args { known, more });
        }
        let mut before = std::mem::take(&mut self.out);
        self.out.work = before.work;
        self.returns.push(None);
        self.deep += 1;
        let mut flow = self.steps(read(text, line, false), env);
        self.deep -= 1;
        let left = self.returns.pop().flatten();
        flow.ok = either(flow.ok, left.clone());
        flow.no = either(flow.no, left);
        let found = std::mem::take(&mut self.out);
        before.work = found.work;
        before
            .facts
            .extend(found.facts.into_iter().map(|(_, fact)| (line, fact)));
        before
            .runs
            .extend(found.runs.into_iter().map(|run| Run { line, ..run }));
        self.out = before;
        self.source = around;
        for left in [&mut flow.ok, &mut flow.no].into_iter().flatten() {
            left.args = given.clone();
        }
        flow
    }

    /// A folder without `..` and `.`, if the text tells it.
    fn settled(&self, folder: &str) -> String {
        match place(self.ground.root, "", folder, true) {
            Place::Work(names) if names.is_empty() => mark::ROOT.into(),
            Place::Work(names) => format!("{}/{}", mark::ROOT, names.join("/")),
            Place::Unsure => mark::ONE.into(),
            _ => folder.into(),
        }
    }

    fn textless(&mut self, line: usize, loaded: bool) {
        self.miss(line, TEXTLESS);
        if loaded {
            self.out.facts.insert((line, Fact::Download));
        }
    }

    /// What a program starts in turn.
    fn program(&mut self, name: &str, words: &[String], env: &Env, call: &Call) {
        let line = call.line;
        if OPAQUE.contains(&name) {
            return self.miss(line, STARTER);
        }
        if SHELLS.contains(&name) {
            return self.shell(name, words, env, call);
        }
        for (prefix, own) in PREFIXES {
            let behind = prefix[1..].iter().zip(words).all(|(a, b)| a == b);
            if prefix[0] == name && behind && words.len() >= prefix.len() {
                let mut rest = &words[(prefix.len() - 1 + own).min(words.len())..];
                rest = rest.strip_prefix(&["--".to_string()][..]).unwrap_or(rest);
                if rest.first().is_some_and(|w| w.starts_with('-')) {
                    return self.miss(line, OPTION);
                }
                // `uv run a.py` starts Python with it.
                let python = name == "uv" && rest.first().is_some_and(|w| w.ends_with(".py"));
                let rest: Vec<_> = python
                    .then(|| "python".into())
                    .into_iter()
                    .chain(rest.iter().cloned())
                    .collect();
                self.start(&rest, env.clone(), call);
                return;
            }
        }
        let prefix = PREFIXES.iter().any(|(words, _)| words[0] == name);
        if prefix && said(name, words).is_none() && own(name, words).is_none() {
            return self.miss(line, STARTER);
        }
        match name {
            "env" => self.env(words, env, call),
            "arch" => {
                let mut rest = words;
                while let [option, behind @ ..] = rest {
                    let known = ["-arm64", "-arm64e", "-x86_64", "-i386"];
                    if !option.starts_with('-') {
                        break;
                    }
                    if !known.contains(&option.as_str()) {
                        return self.miss(line, OPTION);
                    }
                    rest = behind;
                }
                self.start(rest, env.clone(), call);
            }
            "find" => self.find(words, env, call),
            // It hands the page to a program of its own.
            "man"
                if words.iter().any(|w| {
                    w.starts_with('-') && !["-k", "-f", "-w", "-a"].contains(&w.as_str())
                }) =>
            {
                self.miss(line, OPTION);
            }
            "awk" | "gawk" | "mawk" | "nawk" => {
                if !awk(words) {
                    self.miss(line, "a program for `awk` that may do more than print");
                }
            }
            "sed" | "gsed" => {
                if !sed(words) {
                    self.miss(line, "a program for `sed` that weapon does not read");
                }
            }
            _ => match WRAPPERS.iter().find(|w| w.0 == name) {
                Some(wrapper) => self.wrapper(wrapper, words, env, call),
                None => {
                    // `bun` manages packages as well.
                    let file = |w: &String| w.starts_with('-') || w.contains(['.', '/', ':']);
                    let runs = name != "bun" || words.first().is_none_or(file);
                    let runs = runs && own(name, words).is_none();
                    match LANGUAGES.iter().find(|l| l.0 == name).filter(|_| runs) {
                        Some(language) => self.language(language, words, env, call),
                        None => self.other(name, words, env, call),
                    }
                }
            },
        }
    }

    /// A program that starts none by itself, as far as weapon knows. The words of a listed one that
    /// are understood say all of it. For any other one a command may stand among them.
    fn other(&mut self, name: &str, words: &[String], env: &Env, call: &Call) {
        if LEAVES.contains(&name) || name == ">" {
            return;
        }
        match said(name, words) {
            // Behind the name of an image stands a command.
            Some(said) if name == "docker" || name == "podman" => {
                let into = said.options.iter().filter(|(o, _)| o == "--entrypoint");
                let into = into.filter_map(|(_, v)| v.clone());
                let behind = said.operands.get(1..).unwrap_or_default().iter().cloned();
                let words: Vec<_> = into.chain(behind).collect();
                self.within(&words, env, call);
            }
            Some(_) => {}
            // The name of a task is no command, but what it is given may be one.
            None => match own(name, words) {
                Some((_, said)) => self.within(&said.operands, env, call),
                None => self.within(words, env, call),
            },
        }
    }

    /// Look for a command among the words of a program: from each name of a listed program on, and in
    /// each text of more words.
    fn within(&mut self, words: &[String], env: &Env, call: &Call) {
        let line = call.line;
        if words.len() > VALUES {
            self.miss(line, "a command of so many words");
        }
        if self.scans == 3 {
            return self.miss(line, TOO_DEEP);
        }
        self.scans += 1;
        let matters = |name: &str| (starts(name) || listed(name)) && !WORDS.contains(&name);
        for (at, word) in words.iter().enumerate().take(VALUES) {
            if !self.room(call.line) {
                break;
            }
            // `--run=…` holds its text behind the sign.
            let bare = match word.split_once('=') {
                Some((name, value))
                    if name.starts_with('-') || !name.is_empty() && !name.contains([' ', '/']) =>
                {
                    value
                }
                _ => word,
            };
            if let Some(file) = self.near(bare, env) {
                let mut inner = words[at..].to_vec();
                inner[0] = file;
                self.start(&inner, env.clone(), call);
                continue;
            }
            if bare.contains([' ', '\t', '\n', ';', '|', '&', '`', '$']) {
                let text =
                    bare.replace([mark::ONE, mark::MANY, mark::GLOB], &mark::WORD.to_string());
                let before = std::mem::take(&mut self.out);
                self.out.work = before.work;
                self.text(&text, &[], env, call, (false, false));
                let found = std::mem::replace(&mut self.out, before);
                self.out.work = found.work;
                // Without a listed program it is a text like any other, and not code.
                let deep = found
                    .facts
                    .iter()
                    .any(|(_, f)| *f == Fact::Unread(TOO_DEEP));
                if deep
                    || found.runs.iter().any(|run| {
                        let own = |f: &String| self.near(f, env).is_some();
                        matters(&run.name) || run.itself.iter().any(own)
                    })
                {
                    self.out.runs.extend(found.runs);
                    self.out.facts.extend(found.facts);
                }
                continue;
            }
            let name = program(&base(bare), |n| starts(n) || listed(n));
            if matters(&name) {
                let mut inner = words[at..].to_vec();
                inner[0] = bare.into();
                self.start(&inner, env.clone(), call);
            }
        }
        self.scans -= 1;
    }

    /// A word that names a file of the workspace that can be run: by its right to be, by its first line
    /// or by the end of its name. It is given back as a path.
    fn near(&self, word: &str, env: &Env) -> Option<String> {
        let root = self.ground.root.filter(|_| !word.is_empty())?;
        let there = env.folder.iter().any(|folder| {
            let Place::Work(names) = place(Some(root), folder, word, true) else {
                return false;
            };
            runs(&root.join(names.join("/")))
        });
        there.then(|| match word.contains('/') {
            true => word.into(),
            false => format!("./{word}"),
        })
    }

    fn wrapper(&mut self, wrapper: &Wrapper, words: &[String], env: &Env, call: &Call) {
        let (name, takes, bare, longs, flags, own) = *wrapper;
        let line = call.line;
        // `sudo` is a sign of its own, whatever it starts.
        let strict = name != "sudo" && name != "doas";
        let (mut at, mut own) = (0, own);
        while let Some(word) = words.get(at).filter(|w| w.starts_with('-') && w.len() > 1) {
            at += 1;
            if word == "--" {
                break;
            }
            let long = word.split('=').next().unwrap_or_default();
            if word.starts_with("--") {
                let known = longs.contains(&long) || flags.contains(&long);
                if !known && strict {
                    return self.miss(line, OPTION);
                }
                at += usize::from(longs.contains(&long) && !word.contains('='));
                continue;
            }
            if name == "nice" && word[1..].chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            for (n, letter) in word.char_indices().skip(1) {
                if letter == 'c' && ["flock", "npx"].contains(&name) {
                    return self.miss(line, OPTION);
                }
                if takes.contains(letter) {
                    at += usize::from(n + letter.len_utf8() == word.len());
                    break;
                }
                if !bare.contains(letter) && strict {
                    return self.miss(line, OPTION);
                }
            }
        }
        let mut rest = &words[at.min(words.len())..];
        if own > 0 && rest.first().is_some_and(|w| !known(w)) {
            return self.miss(line, NAMELESS);
        }
        own = own.min(rest.len());
        rest = &rest[own..];
        match name {
            "xargs" => {
                let mut rest = rest.to_vec();
                // What it reads stands behind the words, or for a name among them.
                let own = &words[..at.min(words.len())];
                let hole = own.iter().enumerate().find_map(|(at, w)| {
                    let glued = ["-I", "-J", "-i", "--replace="].iter();
                    let name = glued.filter_map(|o| w.strip_prefix(o)).next()?;
                    let next = || own.get(at + 1).map(String::as_str);
                    let next = next().filter(|_| w != "-i").unwrap_or("{}");
                    Some(if name.is_empty() { next } else { name })
                });
                if let Some(hole) = hole.filter(|h| !h.is_empty()) {
                    let open = |w: &String| w.replace(hole, &mark::ONE.to_string());
                    rest = rest.iter().map(open).collect();
                }
                if !rest.is_empty() {
                    rest.push(mark::MANY.into());
                    self.start(&rest, env.clone(), call);
                }
            }
            // Both give their words to `sh -c`, `flock` behind `-c` alone.
            "watch" => self.text(&rest.join(" "), &[], env, call, (false, false)),
            "flock" if rest.first().is_some_and(|w| w == "-c" || w == "--command") => {
                self.text(&rest[1..].join(" "), &[], env, call, (false, false));
            }
            _ => {
                self.start(rest, env.clone(), call);
            }
        }
    }

    fn env(&mut self, words: &[String], env: &Env, call: &Call) {
        let (line, mut env, mut at) = (call.line, env.clone(), 0);
        while let Some(word) = words.get(at) {
            let split = word
                .strip_prefix("-S")
                .or(word.strip_prefix("--split-string="));
            if let Some(text) = split {
                let text = match text.is_empty() {
                    true => words.get(at + 1).map_or("", String::as_str),
                    false => text,
                };
                let rest = words.get(at + 1 + usize::from(split == Some(""))..);
                // Its own quotes and escapes are not read.
                if !known(text) || text.contains(['\'', '"', '\\', '$', '#']) {
                    return self.miss(line, TEXTLESS);
                }
                let mut all: Vec<_> = text.split_whitespace().map(String::from).collect();
                all.extend(rest.unwrap_or_default().iter().cloned());
                return self.env(&all, &env, call);
            }
            match word.as_str() {
                "-i" | "-" | "-0" | "-v" | "--ignore-environment" => at += 1,
                "-u" | "--unset" => at += 2,
                "--" => {
                    at += 1;
                    break;
                }
                word if word.starts_with('-') => return self.miss(line, OPTION),
                word => {
                    let Some((name, value)) = word.split_once('=') else {
                        break;
                    };
                    self.watched(name, &[value.into()], line);
                    self.handed(name, &[value.into()], line);
                    env.put(name, vec![value.into()]);
                    at += 1;
                }
            }
        }
        if at < words.len() {
            self.start(&words[at..], env, call);
        }
    }

    fn find(&mut self, words: &[String], env: &Env, call: &Call) {
        let words = &words[words
            .iter()
            .take_while(|w| ["-H", "-L", "-P", "-E", "-X"].contains(&w.as_str()))
            .count()..];
        let paths: Vec<_> = words
            .iter()
            .take_while(|w| !w.starts_with(['-', '(', '!']))
            .collect();
        let unsure = words.iter().any(|w| w == "-follow") || paths.is_empty();
        // A word that the text does not tell could be `-delete`, unless an option takes it.
        let value = |at: usize| at < paths.len() || words[at - 1].starts_with('-');
        let open = |(at, w): (usize, &String)| {
            w.contains([mark::MANY, mark::WORDS]) || !known(w) && !value(at)
        };
        if words.iter().enumerate().any(open) {
            self.miss(call.line, OPTION);
        }
        let mut inside = false;
        for (at, word) in words.iter().enumerate() {
            let starts = ["-exec", "-execdir", "-ok", "-okdir"].contains(&word.as_str());
            if inside {
                inside = word != ";" && word != "+";
                continue;
            }
            inside = starts;
            // The value of the option before it may begin with a dash as well, as in `-mtime -7`.
            let asked = word
                .strip_prefix('-')
                .is_none_or(|w| w.starts_with(|c: char| c.is_ascii_digit()));
            if !asked && !ASKED.contains(&word.as_str()) {
                self.miss(call.line, OPTION);
            }
            if !starts {
                continue;
            }
            let inner = words[at + 1..]
                .iter()
                .take_while(|w| *w != ";" && *w != "+");
            let inner: Vec<_> = inner.cloned().collect();
            // What is found lies below one of the folders that are searched.
            let found = if unsure {
                one(mark::ONE)
            } else {
                paths.iter().map(|p| p.to_string()).collect()
            };
            for path in found {
                let named = |(at, w): (usize, &String)| match w.as_str() {
                    "{}" if at > 0 => path.clone(),
                    w => w.replace("{}", &mark::ONE.to_string()),
                };
                let inner: Vec<_> = inner.iter().enumerate().map(named).collect();
                self.start(&inner, env.clone(), call);
            }
        }
    }

    /// A shell that is started: its options, then commands in a word, in a file or in its input.
    fn shell(&mut self, name: &str, words: &[String], env: &Env, call: &Call) {
        let line = call.line;
        let other = name == "zsh" || name == "ksh";
        let (mut at, mut commands, mut strict) = (0, false, (false, false));
        // With `-s` the commands come from its input, and the words are their arguments.
        let mut input = false;
        while let Some(word) = words.get(at).filter(|w| w.starts_with(['-', '+'])) {
            at += 1;
            if word == "--" || word == "-" {
                break;
            }
            match word.as_str() {
                "--norc" | "--noprofile" | "--login" | "--posix" => continue,
                "--version" | "--help" => return,
                word if word.starts_with("--") => return self.miss(line, OPTION),
                _ => {}
            }
            for letter in word.chars().skip(1) {
                match letter {
                    'c' => commands = true,
                    's' => input = true,
                    'e' => strict.0 = word.starts_with('-'),
                    'u' => strict.1 = word.starts_with('-'),
                    'o' | 'O' => {
                        let long = words.get(at).map_or("", String::as_str);
                        strict.0 |= long == "errexit";
                        strict.1 |= long == "nounset";
                        if !known(long) {
                            return self.miss(line, OPTION);
                        }
                        at += 1;
                    }
                    letter if "abfhklmnprvxBCEHPT".contains(letter) => {}
                    _ => return self.miss(line, OPTION),
                }
            }
        }
        // With `-n` it reads and runs nothing.
        let checks = |w: &String| w.starts_with('-') && !w.starts_with("--") && w.contains('n');
        if words[..at.min(words.len())].iter().any(checks) && !commands {
            return;
        }
        let rest = &words[at.min(words.len())..];
        if commands {
            return match rest.split_first() {
                Some((text, _)) if other && odd(text) => self.miss(line, DIALECT),
                Some((text, args)) => self.text(text, args, env, call, strict),
                None => self.miss(line, TEXTLESS),
            };
        }
        if let Some(file) = rest.first().filter(|_| !input) {
            self.file(file);
            if !known(file) || file.starts_with("/dev/") {
                self.textless(line, call.loaded);
            }
            return;
        }
        match call.input.clone() {
            Input::Text(texts) => {
                if other && texts.iter().any(|t| odd(t)) {
                    self.miss(line, DIALECT);
                }
                for text in texts {
                    self.text(&text, &[], env, call, strict);
                }
            }
            Input::File(files) if files.iter().all(|f| known(f)) => {
                self.file(files.first().map_or("", String::as_str));
            }
            Input::Pipe(loaded) => self.textless(line, loaded || call.loaded),
            Input::File(_) => self.textless(line, call.loaded),
            Input::Own => self.textless(line, false),
        }
    }

    /// Commands in a word, for a shell of their own.
    fn text(&mut self, text: &str, args: &[String], env: &Env, call: &Call, strict: (bool, bool)) {
        // A plain word that a caller chooses is one word there as well.
        if text.contains([mark::ONE, mark::MANY, mark::GLOB]) {
            return self.textless(call.line, call.loaded);
        }
        // Of the names that are set here it knows those that are exported, which is not followed.
        let folder = env.folder.clone();
        let many = args.iter().any(|a| a.contains([mark::MANY, mark::WORDS]));
        let known = if many {
            Vec::new()
        } else {
            args.iter().skip(1).cloned().collect()
        };
        let mut inner = Env::start(String::new(), Args { known, more: many });
        inner.folder = folder;
        inner.lost = env.lost;
        (inner.errexit, inner.nounset) = strict;
        for name in READS {
            if env.vars.contains_key(name) {
                inner.put(name, one(mark::ONE));
            }
        }
        let zero = std::mem::take(&mut self.zero);
        let (stack, returns) = (
            std::mem::take(&mut self.stack),
            std::mem::take(&mut self.returns),
        );
        let ignored = std::mem::take(&mut self.ignored);
        let input = std::mem::take(&mut self.input);
        self.whole(read(text, call.line, true), inner);
        (self.zero, self.ignored, self.input) = (zero, ignored, input);
        (self.stack, self.returns) = (stack, returns);
    }

    /// A program of another language: its file, or its code, which is not read.
    fn language(&mut self, language: &Language, words: &[String], env: &Env, call: &Call) {
        let (name, options, codes) = *language;
        let line = call.line;
        let loaded = matches!(call.input, Input::Pipe(true)) || call.loaded;
        // `-m` names a module, glued to it or not, also behind letters that take nothing.
        let letters = |w: &str| {
            w.trim_start_matches(|c: char| "bBdEiIOPqRsSuvx".contains(c))
                .strip_prefix('m')
                .map(String::from)
        };
        let modules = name == "python" || name == "pypy";
        let module = |w: &String| w.strip_prefix('-').and_then(letters);
        let at = words
            .iter()
            .take_while(|w| w.starts_with('-') && module(w).is_none())
            .count();
        if let Some(glued) = words.get(at).filter(|_| modules).and_then(module) {
            if asked(options, &words[..at]).is_none() {
                return self.miss(line, OPTION);
            }
            let mut inner = words[at + 1..].to_vec();
            if !glued.is_empty() {
                inner.insert(0, glued);
            }
            let first = inner.first().map_or("", String::as_str);
            if !known(first) || first.is_empty() {
                self.textless(line, call.loaded);
            } else if starts(first) || listed(first) {
                self.start(&inner, env.clone(), call);
            } else if !MODULES.contains(&first) {
                self.code(Code::Own(format!("{name} -m")));
            }
            return;
        }
        // The first word may say what is to be done.
        let verb = words.first().map_or("", String::as_str);
        let eval = name == "deno" && verb == "eval";
        let skip =
            eval || ["deno", "bun"].contains(&name) && ["run", "serve", "test"].contains(&verb);
        // `-pe` is `-p` with the code behind `-e`.
        let one = |w: &String| {
            if name.starts_with("node") && w == "-pe" {
                "-e".into()
            } else {
                w.clone()
            }
        };
        let words: Vec<String> = words[usize::from(skip)..].iter().map(one).collect();
        let Some((said, at)) = asked(options, &words) else {
            return match words.iter().any(|w| !known(w)) {
                true => self.textless(line, call.loaded),
                false => self.miss(line, OPTION),
            };
        };
        let has = |wanted: &[&str]| {
            said.options
                .iter()
                .any(|(o, _)| wanted.contains(&o.as_str()))
        };
        let rest = &words[at..];
        let taken = said
            .options
            .iter()
            .filter(|(o, _)| codes.contains(&o.as_str()));
        let mut code: Vec<String> = taken.map(|(_, c)| c.clone().unwrap_or_default()).collect();
        code.extend(rest.first().filter(|_| eval).cloned());
        let near = |(o, v): &(String, Option<String>)| {
            o != "--test-reporter" || v.iter().all(|v| !v.contains('/'))
        };
        if !said.options.iter().all(near) {
            return self.miss(line, OPTION);
        }
        if !code.is_empty() {
            // With `-i` it writes to the files behind it.
            if has(&["-i"]) && (name == "perl" || name == "ruby") {
                let runs = self.out.runs.len();
                for file in rest {
                    self.run(">", vec![file.clone()], env, line);
                }
                self.out.runs[runs - 1..].rotate_left(1);
            }
            return self.inline(&code.join("\n"), line, loaded);
        }
        if has(&["--version", "--help", "-V", "-h"]) || has(&["-v"]) && rest.is_empty() {
            return;
        }
        if name.starts_with("node") && has(&["--check", "-c"]) && rest.iter().all(|w| known(w)) {
            // It reads the file and tells whether it is well formed.
            return;
        }
        if has(&["--test"]) || name == "deno" && verb == "test" {
            if !rest.iter().all(|w| known(w)) {
                self.textless(line, call.loaded);
            }
            // Each file is looked at, and there may be more that only the program finds: it reads a
            // pattern in quotes itself.
            for file in rest.iter().filter(|f| known(f) && !f.contains('*')) {
                let mut one = self.out.runs.last().cloned().expect("the program is noted");
                (one.file, one.code) = (Some(file.clone()), None);
                let last = self.out.runs.len() - 1;
                self.out.runs.insert(last, one);
            }
            return self.code(Code::Own(format!("{name} --test")));
        }
        match rest.first().filter(|w| *w != "-") {
            Some(file) if !known(file) => self.textless(line, call.loaded),
            Some(file) => {
                self.file(file);
                if file.contains("://") || file.starts_with("npm:") || file.starts_with("jsr:") {
                    self.out.facts.insert((line, Fact::Download));
                }
            }
            None => match call.input.clone() {
                Input::Text(texts) => self.inline(&texts.join("\n"), line, loaded),
                Input::File(files) if files.len() == 1 && known(&files[0]) => self.file(&files[0]),
                _ => self.textless_code(line, loaded),
            },
        }
    }

    /// Code that stands in the text. It is not read, so it is named, and looked through for commands.
    fn inline(&mut self, code: &str, line: usize, loaded: bool) {
        if loaded || !known(code) {
            return self.textless_code(line, loaded);
        }
        self.code(Code::Text(code.into()));
    }

    fn code(&mut self, code: Code) {
        if let Some(run) = self.out.runs.last_mut() {
            run.code = Some(code);
        }
    }

    fn textless_code(&mut self, line: usize, loaded: bool) {
        self.miss(line, CODE);
        if loaded {
            self.out.facts.insert((line, Fact::Download));
        }
    }
}

/// The language of a first line `#!`, when weapon knows all that stands on it.
pub fn speaks(words: &[String]) -> bool {
    let Some((first, rest)) = words.split_first() else {
        return false;
    };
    let name = program(&base(first), |n| LANGUAGES.iter().any(|l| l.0 == n));
    let language = LANGUAGES.iter().find(|l| l.0 == name);
    let rest = &rest[usize::from(rest.first().is_some_and(|w| name == "deno" && w == "run"))..];
    language.is_some_and(|(_, options, codes)| {
        asked(options, rest).is_some_and(|(said, at)| {
            at == rest.len()
                && !said
                    .options
                    .iter()
                    .any(|(o, _)| codes.contains(&o.as_str()))
        })
    })
}

/// Whether `mktemp` with these words makes one file or folder and tells its name.
fn fresh(words: &[&str]) -> bool {
    let (mut names, mut takes) = (0, false);
    for word in words {
        match *word {
            _ if takes => takes = false,
            "-d" | "-q" | "-dq" | "-qd" => {}
            "-t" | "-dt" | "-p" => takes = true,
            word if word.starts_with('-') => return false,
            word if word.contains([mark::MANY, mark::WORDS]) => return false,
            _ => names += 1,
        }
    }
    names < 2
}

/// Whether a program for `awk` only reads and prints, as far as its letters tell. Words that could
/// start a program or write a file are looked for in quotes as well.
fn awk(words: &[String]) -> bool {
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "-F" | "-v" => {
                words.next();
            }
            "--" => {}
            word if word.starts_with("-F") || word.starts_with("-v") => {}
            word if word.starts_with('-') => return false,
            text => {
                let prints = text.contains("print") && text.contains('>');
                let pipes = text.replace("||", "").contains('|');
                let calls = ["system", "getline", "@"].iter().any(|w| text.contains(w));
                return known(text) && !prints && !pipes && !calls;
            }
        }
    }
    false
}

/// Whether every command of a program for `sed` only changes the text that goes through it.
fn sed(words: &[String]) -> bool {
    let (mut scripts, mut given, mut plain) = (Vec::new(), false, None);
    let mut words = words.iter().peekable();
    while let Some(word) = words.next() {
        match word.as_str() {
            "-e" | "--expression" => {
                given = true;
                scripts.extend(words.next());
            }
            "-i" => {
                // The end of the copy that some versions want as a word of its own.
                words.next_if(|w| w.is_empty() || w.starts_with('.'));
            }
            "-l" => {
                words.next();
            }
            "--quiet" | "--silent" | "--regexp-extended" | "--in-place" | "--null-data" => {}
            word if word.starts_with("-i") => {}
            word if word.starts_with("--") => return false,
            word if word.starts_with('-') => {
                let letters = word[1..].strip_suffix('e').unwrap_or(&word[1..]);
                if !letters.chars().all(|c| "nErsuz".contains(c)) {
                    return false;
                }
                if word.ends_with('e') {
                    given = true;
                    scripts.extend(words.next());
                }
            }
            _ => plain = plain.or(Some(word)),
        }
    }
    if !given {
        scripts.extend(plain);
    }
    !scripts.is_empty() && scripts.iter().all(|s| known(s) && sed_script(s))
}

fn sed_script(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    // Up to the next mark of this kind, which a backslash or a set in brackets may hold.
    fn part(chars: &mut std::iter::Peekable<std::str::Chars>, end: char) -> bool {
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    chars.next();
                }
                c if c == end => return true,
                // The mark counts for nothing in a set, whose end not every `sed` finds alike.
                '[' if chars
                    .clone()
                    .skip(1)
                    .take_while(|c| *c != ']')
                    .any(|c| c == end) =>
                {
                    return false;
                }
                _ => {}
            }
        }
        false
    }
    while let Some(c) = chars.next() {
        let fine = match c {
            ' ' | '\t' | '\n' | ';' | '{' | '}' | '0'..='9' | '$' | ',' | '!' | '~' | '+' => true,
            'p' | 'd' | 'q' | '=' | 'n' | 'N' | 'D' | 'P' | 'h' | 'H' | 'g' | 'G' | 'x' | 'l' => {
                true
            }
            '/' => part(&mut chars, '/'),
            's' | 'y' => {
                let end = chars.next().unwrap_or(' ');
                let whole = part(&mut chars, end) && part(&mut chars, end);
                // `e` runs the line and `w` writes a file.
                while chars.next_if(|c| "gpiIMm0123456789".contains(*c)).is_some() {}
                whole && !matches!(chars.peek(), Some(c) if !" \n;}".contains(*c))
            }
            _ => false,
        };
        if !fine {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_of_sed_is_read_to_its_end_or_not_at_all() {
        for (text, read) in [
            ("s/a/b/g", true),
            (r"s/\//x/", true),
            // The mark in a set does not end the pattern in every `sed`.
            ("s/[/]/x/", false),
            ("s/a", false),
            ("s/a/b/w out", false),
            ("s/a/b/e", false),
        ] {
            assert_eq!(sed_script(text), read, "{text}");
        }
    }
}
