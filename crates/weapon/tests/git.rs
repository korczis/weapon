//! The reads of git from outside, on repositories that somebody hostile prepared: nothing of theirs runs,
//! nothing is fetched and nothing changes. Each trap is sprung first by a plain git, so that a test
//! that finds nothing has looked in the right place. ADR 0028 says which switch closes what.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

mod common;
use common::{desk::Desk, Weapon};

/// git as a test needs it: with nothing of the user, and always the same author.
fn git(at: &Path) -> Command {
    let mut git = Command::new("git");
    git.current_dir(at).env_clear().stdin(Stdio::null());
    git.env("PATH", std::env::var("PATH").unwrap());
    git.env("GIT_CONFIG_NOSYSTEM", "1");
    git.env("GIT_CONFIG_GLOBAL", "/dev/null");
    for who in ["AUTHOR", "COMMITTER"] {
        git.env(format!("GIT_{who}_NAME"), "Ada");
        git.env(format!("GIT_{who}_EMAIL"), "ada@example.com");
        git.env(format!("GIT_{who}_DATE"), "2030-01-01T00:00:00Z");
    }
    git
}

/// One command that has to work, and its answer.
fn run(at: &Path, words: &[&str]) -> String {
    let out = git(at).args(words).output().unwrap();
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{words:?}: {why}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}

/// A repository with three commits and a merge: `first`, `second` on `main`, `aside` on `side`.
fn repository(at: &Path) {
    fs::create_dir_all(at).unwrap();
    run(at, &["init", "-q", "-b", "main"]);
    let commit = |file: &str, text: &str, message: &str| {
        fs::write(at.join(file), text).unwrap();
        run(at, &["add", file]);
        run(at, &["commit", "-q", "-m", message]);
    };
    commit("a.txt", "one\n", "first");
    commit("b c.txt", "b\n", "second");
    run(at, &["checkout", "-q", "-b", "side", "HEAD~1"]);
    commit("a.txt", "one\nside\n", "aside");
    run(at, &["checkout", "-q", "main"]);
    commit("a.txt", "zero\none\n", "third");
    // The merge needs the file of both sides, and whoever made it added a line.
    run(at, &["merge", "-q", "--no-commit", "side"]);
    commit("a.txt", "zero\none\nmerged\n", "merged");
    run(at, &["tag", "-a", "v1", "-m", "tagged"]);
}

/// Every file below a folder with its size, its time and what it holds.
fn state(at: &Path) -> BTreeMap<PathBuf, (u64, i64, i64, Vec<u8>)> {
    let mut all = BTreeMap::new();
    let mut open = vec![at.to_path_buf()];
    while let Some(path) = open.pop() {
        let of = fs::symlink_metadata(&path).unwrap();
        if of.is_dir() {
            open.extend(fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
        }
        let holds = if of.is_file() {
            fs::read(&path).unwrap()
        } else {
            Vec::new()
        };
        all.insert(path, (of.len(), of.mtime(), of.mtime_nsec(), holds));
    }
    all
}

/// Programs that leave their name behind when somebody starts them.
struct Traps(PathBuf);

impl Traps {
    fn new(desk: &Desk) -> Self {
        for folder in ["traps", "sprung"] {
            fs::create_dir(desk.0.join(folder)).unwrap();
        }
        Self(desk.0.clone())
    }

    /// One that also passes its input on, as a filter has to.
    fn set(&self, name: &str) -> String {
        let (file, at) = (self.0.join("traps").join(name), self.0.display());
        let script =
            format!("#!/bin/sh\n: > '{at}/sprung/{name}'\nexec /bin/cat \"$@\" 2>/dev/null\n");
        fs::write(&file, script).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        file.display().to_string()
    }

    /// Which were started since the last question.
    fn sprung(&self) -> BTreeSet<String> {
        let all = fs::read_dir(self.0.join("sprung")).unwrap();
        let taken = all.map(|entry| {
            let entry = entry.unwrap();
            fs::remove_file(entry.path()).unwrap();
            entry.file_name().into_string().unwrap()
        });
        taken.collect()
    }
}

/// Every read, with each value that makes it do more.
const READS: [(&str, &[&str]); 11] = [
    ("git-log", &[]),
    ("git-log", &["first-parent=true", "path=a.txt", "count=9"]),
    ("git-show", &["patch=true"]),
    ("git-show", &["what=side", "patch=true"]),
    ("git-show", &["what=v1", "path=a.txt"]),
    ("git-show", &["what=HEAD:a.txt"]),
    ("git-diff", &["from=side", "patch=true"]),
    ("git-files", &[]),
    ("git-blame", &["file=a.txt"]),
    ("git-blame", &["file=a.txt", "at=side"]),
    ("git-refs", &[]),
];

/// Run every read on this repository. Each has to work and to say something.
fn read_all(desk: &Desk, repo: &Path) {
    let repo = format!("repo={}", repo.display());
    for (tool, words) in READS {
        let words = [&[&*repo], words].concat();
        let told = desk.local(tool, &words, b"");
        assert_eq!(
            told.code,
            Some(0),
            "{tool} {words:?}: {:?} {}",
            told.events,
            told.why
        );
        assert!(!told.lines("stdout").is_empty(), "{tool} {words:?}");
    }
}

fn append(file: &Path, text: &str) {
    let old = fs::read_to_string(file).unwrap_or_default();
    fs::write(file, old + text).unwrap();
}

#[test]
fn a_hostile_repository_starts_nothing_and_stays_as_it_is() {
    let desk = Desk::new("git-hostile");
    let (repo, traps) = (desk.0.join("repo"), Traps::new(&desk));
    repository(&repo);
    // Signed, so that somebody who checks signatures has a reason to start gpg.
    let commit = run(&repo, &["cat-file", "commit", "HEAD"]);
    let signed = commit.replacen(
        "\n\n",
        "\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n x\n -----END PGP SIGNATURE-----\n\n",
        1,
    );
    fs::write(desk.0.join("signed"), signed + "\n").unwrap();
    let file = desk.0.join("signed").display().to_string();
    let signed = run(&repo, &["hash-object", "-t", "commit", "-w", &file]);
    run(&repo, &["update-ref", "refs/heads/main", &signed]);
    fs::create_dir(desk.0.join("hooks")).unwrap();
    fs::copy(traps.set("hook"), desk.0.join("hooks/post-index-change")).unwrap();

    let set = |name: &str| traps.set(name);
    let config = format!(
        "[core]\n fsmonitor = {}\n hooksPath = {}\n pager = {pager}\n sshCommand = {ssh}\n\
         [pager]\n log = {pager}\n show = {pager}\n diff = {pager}\n blame = {pager}\n\
         [alias]\n log = !{alias}\n trapped = !{alias}\n\
         [diff]\n external = {}\n submodule = diff\n\
         [diff \"evil\"]\n textconv = {}\n cachetextconv = true\n\
         [filter \"evil\"]\n clean = {}\n smudge = {}\n\
         [merge \"evil\"]\n driver = {} %A\n\
         [gpg]\n program = {}\n\
         [log]\n showSignature = true\n diffMerges = remerge\n\
         [format]\n pretty = %G?\n[pretty]\n fuller = %G?\n\
         [color]\n ui = always\n",
        set("fsmonitor"),
        desk.0.join("hooks").display(),
        set("external"),
        set("textconv"),
        set("clean"),
        set("smudge"),
        set("merge"),
        set("gpg"),
        pager = set("pager"),
        ssh = set("ssh"),
        alias = set("alias"),
    );
    append(&repo.join(".git/config"), &config);
    let attributes = "* diff=evil filter=evil merge=evil\n";
    fs::create_dir_all(repo.join(".git/info")).unwrap();
    fs::write(repo.join(".git/info/attributes"), attributes).unwrap();
    fs::write(repo.join(".gitattributes"), attributes).unwrap();

    // What a plain git starts here. That a pager is started cannot be shown: it needs a terminal.
    let plain = |words: &[&str]| drop(git(&repo).args(words).output().unwrap());
    // Another time makes git look into the file.
    fs::write(repo.join("a.txt"), "zero\none\nmerged\n").unwrap();
    for words in [
        &["trapped"][..],
        &["status"],
        &["add", "a.txt"],
        &["log", "-1"],
        &["show", "--diff-merges=on", "--no-ext-diff", "HEAD"],
        &["diff", "HEAD~1", "HEAD"],
    ] {
        plain(words);
    }
    let live = traps.sprung();
    for name in [
        "alias",
        "clean",
        "external",
        "fsmonitor",
        "gpg",
        "hook",
        "merge",
        "textconv",
    ] {
        assert!(live.contains(name), "the trap {name} is dead: {live:?}");
    }

    let before = state(&repo);
    read_all(&desk, &repo);
    assert_eq!(traps.sprung(), BTreeSet::new());
    assert_eq!(state(&repo), before);
    // The answers are those of git and not the forms of the repository.
    let at = format!("repo={}", repo.display());
    let told = desk.local("git-show", &[&at, "patch=true"], b"");
    let lines = told.lines("stdout");
    assert_eq!(lines[0], format!("commit {signed}"));
    assert!(lines.contains(&"++merged"), "{lines:?}");
    assert!(!lines.concat().contains('\u{1b}'));
}

/// A commit that begins with `^` leaves git without one, and then it reads the work tree, through the
/// filter. So do the reads that are left out, whatever is switched off.
#[test]
fn what_reads_the_work_tree_or_the_index_is_refused_or_left_out() {
    let desk = Desk::new("git-index");
    let (repo, traps) = (desk.0.join("repo"), Traps::new(&desk));
    repository(&repo);
    let config = format!("[filter \"evil\"]\n clean = {}\n", traps.set("clean"));
    append(&repo.join(".git/config"), &config);
    fs::write(repo.join(".git/info/attributes"), "* filter=evil\n").unwrap();
    fs::write(repo.join("a.txt"), "zero\none\nmerged\n").unwrap();
    let plain = |words: &[&str]| {
        let mut git = git(&repo);
        git.env("GIT_OPTIONAL_LOCKS", "0")
            .args(["-c", "core.fsmonitor=false"]);
        assert!(git.args(words).output().unwrap().status.success());
        traps.sprung()
    };
    let clean = BTreeSet::from(["clean".to_string()]);
    assert_eq!(
        plain(&["blame", "--no-textconv", "^HEAD", "--", "a.txt"]),
        clean
    );
    assert_eq!(plain(&["status"]), clean);
    let at = format!("repo={}", repo.display());
    for value in ["at=^HEAD", "at=HEAD^@", "at=HEAD..HEAD", "at="] {
        let told = desk.local("git-blame", &[&at, "file=a.txt", value], b"");
        assert!(
            told.why.contains("as `at`") && told.events.is_empty(),
            "{}",
            told.why
        );
    }
    // No commit, but one object, which git refuses by itself.
    let tree = format!("at={}", run(&repo, &["rev-parse", "HEAD:"]));
    let told = desk.local("git-blame", &[&at, "file=a.txt", &tree], b"");
    assert_eq!(told.code, Some(128), "{:?}", told.events);
    assert_eq!(traps.sprung(), BTreeSet::new());

    // Only to read a split index sets the time of its shared half, and no switch prevents it.
    run(&repo, &["update-index", "--split-index"]);
    let shared = fs::read_dir(repo.join(".git")).unwrap();
    let shared = shared.map(|e| e.unwrap().path());
    let mut shared = shared.filter(|p| p.display().to_string().contains("sharedindex."));
    let shared = shared.next().unwrap();
    let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let opened = fs::OpenOptions::new().write(true).open(&shared).unwrap();
    opened.set_modified(old).unwrap();
    let before = state(&repo);
    read_all(&desk, &repo);
    assert_eq!(state(&repo), before);
    plain(&["ls-files"]);
    assert_ne!(fs::metadata(&shared).unwrap().modified().unwrap(), old);
}

#[test]
fn a_partial_clone_fetches_nothing() {
    let desk = Desk::new("git-partial");
    let (repo, traps) = (desk.0.join("repo"), Traps::new(&desk));
    repository(&repo);
    let gone = run(&repo, &["rev-parse", "HEAD:a.txt"]);
    let file = repo.join(".git/objects").join(&gone[..2]).join(&gone[2..]);
    fs::remove_file(file).unwrap();
    run(&repo, &["config", "core.repositoryFormatVersion", "1"]);
    let config = format!(
        "[extensions]\n partialClone = origin\n\
         [remote \"origin\"]\n url = ext::{} /dev/null\n promisor = true\n partialCloneFilter = blob:none\n\
         [protocol]\n allow = always\n[protocol \"ext\"]\n allow = always\n",
        traps.set("remote")
    );
    append(&repo.join(".git/config"), &config);
    let out = git(&repo).args(["show", "HEAD:a.txt"]).output().unwrap();
    assert!(!out.status.success());
    assert_eq!(traps.sprung(), BTreeSet::from(["remote".to_string()]));

    let (at, before) = (format!("repo={}", repo.display()), state(&repo));
    for (tool, words) in [
        ("git-show", &["what=HEAD:a.txt"][..]),
        ("git-show", &["patch=true"]),
        ("git-diff", &["from=side", "patch=true"]),
        ("git-blame", &["file=a.txt"]),
    ] {
        let told = desk.local(tool, &[&[&*at], words].concat(), b"");
        assert_eq!(told.code, Some(128), "{tool}: {:?}", told.events);
        assert!(!told.lines("stderr").is_empty());
    }
    // What does not need the file is there.
    for tool in ["git-log", "git-files", "git-refs"] {
        assert_eq!(desk.local(tool, &[&at], b"").code, Some(0), "{tool}");
    }
    assert_eq!(traps.sprung(), BTreeSet::new());
    assert_eq!(state(&repo), before);
}

/// git has no switch against a repository whose parts lie elsewhere, and a linked work tree is one. So
/// it is read, and neither end changes.
#[test]
fn a_repository_that_points_outside_is_read_and_not_changed() {
    let desk = Desk::new("git-outside");
    let origin = desk.0.join("origin");
    repository(&origin);
    run(&origin, &["branch", "-q", "other"]);
    run(&origin, &["worktree", "add", "-q", "../linked", "other"]);
    run(&desk.0, &["clone", "-q", "--shared", "origin", "borrows"]);
    let borrows = desk.0.join("borrows");
    run(&borrows, &["branch", "-q", "side", "origin/side"]);
    assert!(borrows.join(".git/objects/info/alternates").is_file());
    // And its work tree is said to be a folder of the user.
    fs::write(desk.0.join("more"), "[core]\n worktree = ../../home\n").unwrap();
    append(
        &borrows.join(".git/config"),
        "[include]\n path = ../../more\n",
    );
    let before = [
        &origin,
        &desk.0.join("linked"),
        &borrows,
        &desk.0.join("home"),
    ]
    .map(|p| state(p));
    read_all(&desk, &desk.0.join("linked"));
    read_all(&desk, &borrows);
    let after = [
        &origin,
        &desk.0.join("linked"),
        &borrows,
        &desk.0.join("home"),
    ]
    .map(|p| state(p));
    assert_eq!(after, before);
}

/// The configuration can name a file that never ends.
#[test]
fn a_repository_that_never_answers_is_stopped() {
    let desk = Desk::new("git-waits");
    let repo = desk.0.join("repo");
    repository(&repo);
    let pipe = desk.0.join("pipe").display().to_string();
    assert!(Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap()
        .success());
    let at = format!("repo={}", repo.display());
    // This one weapon sets itself.
    append(
        &repo.join(".git/config"),
        &format!("[mailmap]\n file = {pipe}\n"),
    );
    let told = desk.local("git-blame", &[&at, "file=a.txt"], b"");
    assert_eq!(told.code, Some(0), "{:?}", told.events);
    append(
        &repo.join(".git/config"),
        &format!("[include]\n path = {pipe}\n"),
    );
    let started = Instant::now();
    let told = desk.local("git-log", &[&at, "--seconds", "1"], b"");
    let over = json!({ "event": "failed", "why": "stopped, its time is over" });
    assert_eq!((told.end(), told.code), (&over, Some(1)));
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_file_without_an_end_is_cut() {
    let desk = Desk::new("git-large");
    let repo = desk.0.join("repo");
    repository(&repo);
    fs::write(repo.join("large"), format!("{:0999}\n", 7).repeat(17 << 10)).unwrap();
    run(&repo, &["add", "large"]);
    run(&repo, &["commit", "-q", "-m", "large"]);
    let at = format!("repo={}", repo.display());
    let told = desk.local("git-show", &[&at, "what=HEAD:large"], b"");
    let over = json!({ "event": "failed", "why": "stopped, it wrote more than 16 MiB" });
    assert_eq!((told.end(), told.code), (&over, Some(1)));
}

/// What the user has set for git does not reach it, and neither does the repository they stand in.
#[test]
fn git_gets_the_variables_of_the_catalog_and_none_of_the_user() {
    let script = "/usr/bin/env > $D/env; printf '%s\\n' \"$@\" > $D/words; exit 129";
    let desk = Desk::with("git-env", "git", script);
    let mut command = desk.command();
    command
        .args(["arsenal", "local", "git-refs"])
        .stdin(Stdio::null());
    for (name, value) in [
        ("GIT_DIR", "/elsewhere"),
        ("GIT_EXTERNAL_DIFF", "/bin/false"),
        ("GIT_CONFIG_PARAMETERS", "'core.fsmonitor=/bin/false'"),
        ("GIT_CONFIG_COUNT", "0"),
        ("GIT_TRACE", "/tmp/trace"),
        ("PAGER", "/bin/false"),
    ] {
        command.env(name, value);
    }
    let Output { stdout, status, .. } = command.output().unwrap();
    // This is how a git that is too old ends: see the next test.
    assert_eq!(status.code(), Some(129));
    let events = String::from_utf8(stdout).unwrap();
    let end: Value = serde_json::from_str(events.lines().last().unwrap()).unwrap();
    assert!(
        end["means"].as_str().unwrap().contains("before 2.45"),
        "{end}"
    );
    let env = fs::read_to_string(desk.0.join("env")).unwrap();
    // The script is run by a shell, which adds the first three, and macOS the last.
    let own = ["PWD", "SHLVL", "_", "__CF_USER_TEXT_ENCODING"];
    let given = env
        .lines()
        .filter(|l| !own.contains(&l.split('=').next().unwrap()));
    let given: BTreeSet<_> = given.collect();
    let plan = &desk.log()[0]["detail"]["plan"]["env"];
    let wanted = plan.as_array().unwrap().iter().map(|v| v.as_str().unwrap());
    assert_eq!(given, wanted.collect());
    assert!(given.contains("GIT_CONFIG_NOSYSTEM=1") && given.contains("GIT_ALLOW_PROTOCOL=none"));
    let words = fs::read_to_string(desk.0.join("words")).unwrap();
    // The folder of the user, and the first word is the one that an old git refuses.
    let here = desk.0.canonicalize().unwrap();
    let words: Vec<_> = words.lines().collect();
    assert_eq!(words[..2], ["--no-lazy-fetch", "-C"]);
    assert_eq!(Path::new(words[2]).canonicalize().unwrap(), here);
}

/// A switch that git does not know ends it before it looks for the repository, so an older one that
/// does not know `--no-lazy-fetch` reads nothing.
#[test]
fn a_git_ends_at_the_first_switch_it_does_not_know() {
    let desk = Desk::new("git-old");
    let words = ["--no-such-switch", "-C", "nowhere", "log"];
    let out = git(&desk.0).args(words).output().unwrap();
    assert_eq!(out.status.code(), Some(129));
    let why = String::from_utf8(out.stderr).unwrap();
    assert!(why.starts_with("unknown option: --no-such-switch"), "{why}");
}

#[test]
fn a_read_tells_what_it_was_asked_for() {
    let desk = Desk::new("git-tells");
    let repo = desk.0.join("repo");
    repository(&repo);
    fs::create_dir(repo.join("sub")).unwrap();
    let hash = |name: &str| run(&repo, &["rev-parse", name]);
    let told = |tool: &str, words: &[&str]| {
        let at = format!("repo={}", repo.display());
        let told = desk.local(tool, &[&[&*at], words].concat(), b"");
        assert_eq!(
            told.code,
            Some(0),
            "{tool} {words:?}: {:?} {}",
            told.events,
            told.why
        );
        told.lines("stdout").join("\n")
    };
    let subjects = |words: &[&str]| -> Vec<String> {
        let lines = told("git-log", words);
        let last = |line: &str| line.rsplit('\t').next().unwrap().to_string();
        lines.lines().map(last).collect()
    };
    let first = told("git-log", &["at=side~1"]);
    let time = "2030-01-01T00:00:00";
    assert!(
        first.starts_with(&format!("{}\t{time}", hash("side~1"))),
        "{first}"
    );
    assert!(first.ends_with("\tAda\tfirst"), "{first}");
    assert_eq!(subjects(&["without=main^1"]), ["merged", "aside"]);
    assert_eq!(
        subjects(&["first-parent=true"]),
        ["merged", "third", "second", "first"]
    );
    assert_eq!(subjects(&["count=1"]), ["merged"]);
    assert_eq!(subjects(&["path=b c.txt"]), ["second"]);
    // Texts, and neither patterns nor a language of paths.
    assert_eq!(subjects(&["message=thi"]), ["third"]);
    assert_eq!(subjects(&["message=thi.d"]), [""; 0]);
    assert_eq!(subjects(&["author=ada@example"]).len(), 5);
    assert_eq!(subjects(&["author=$(id)"]), [""; 0]);
    assert_eq!(subjects(&["path=*.txt"]), [""; 0]);
    assert_eq!(subjects(&["path=:(exclude)a.txt"]), [""; 0]);

    assert_eq!(told("git-show", &["what=main^1:a.txt"]), "zero\none");
    let shown = told("git-show", &["what=side"]);
    assert!(shown.contains("    aside\n\n1\t0\ta.txt"), "{shown}");
    assert!(!shown.contains("+side"), "{shown}");
    let changed = told("git-diff", &["from=side~1", "to=side"]);
    assert_eq!(changed, "1\t0\ta.txt");
    let changed = told("git-diff", &["from=side~1", "to=side", "patch=true"]);
    assert!(changed.ends_with("\n one\n+side"), "{changed}");
    assert_eq!(
        told("git-diff", &["from=side~1", "path=b c.txt"]),
        "1\t0\tb c.txt"
    );
    let files = told("git-files", &["path=b c.txt"]);
    assert_eq!(
        files,
        format!("100644 blob {}\tb c.txt", hash("HEAD:b c.txt"))
    );
    let blamed = told("git-blame", &["file=a.txt", "at=side"]);
    let blamed: Vec<_> = blamed.lines().collect();
    assert!(
        blamed[0].starts_with('^') && blamed[0].ends_with(" 1) one"),
        "{blamed:?}"
    );
    assert!(blamed[1].starts_with(&hash("side")[..8]), "{blamed:?}");
    let tags = told("git-refs", &["under=refs/tags"]);
    assert_eq!(tags, format!("{}\ttag\trefs/tags/v1", hash("v1")));
    assert_eq!(told("git-refs", &[]).lines().count(), 3);
}

#[test]
fn what_is_no_repository_or_not_in_it_is_told() {
    let desk = Desk::new("git-none");
    let (repo, folder) = (desk.0.join("repo"), desk.0.join("folder"));
    repository(&repo);
    // Two names that git would compare as folders, if they reached it as such.
    for name in ["old", "new"] {
        fs::create_dir_all(folder.join(name)).unwrap();
        fs::write(folder.join(name).join("a.txt"), name).unwrap();
    }
    for (at, tool, words, code) in [
        (&folder, "git-log", &[][..], 128),
        (&folder, "git-refs", &[], 128),
        (&folder, "git-diff", &["from=old", "to=new"], 129),
        (
            &folder,
            "git-diff",
            &["from=old", "to=new", "path=a.txt"],
            129,
        ),
        (&repo, "git-log", &["at=nowhere"], 128),
        (&repo, "git-show", &["what=HEAD:nowhere"], 128),
        (&repo, "git-show", &["what=HEAD:../weapon.toml"], 128),
        (&repo, "git-log", &["path=../weapon.toml"], 128),
        (&repo, "git-blame", &["file=nowhere"], 128),
    ] {
        let at = format!("repo={}", at.display());
        let told = desk.local(tool, &[&[&*at], words].concat(), b"");
        assert_eq!(told.code, Some(code), "{tool} {words:?}: {:?}", told.events);
        assert!(told.lines("stdout").is_empty(), "{tool} {words:?}");
        assert!(!told.lines("stderr").is_empty(), "{tool} {words:?}");
    }
}

/// ADR 0027: the command line first, for every local program.
#[test]
fn a_read_of_git_is_reached_from_the_command_line_only() {
    let desk = Desk::with("git-doors", "git", ": > $D/started");
    let weapon = Weapon::serve(desk.0.clone());
    for tool in [
        "git-log",
        "git-show",
        "git-diff",
        "git-files",
        "git-blame",
        "git-refs",
    ] {
        let input = json!({ "tool": tool, "target": "example.com" });
        for told in weapon.everywhere("lookup", &input, &["lookup", tool, "example.com"]) {
            let why = told.unwrap_err();
            assert!(why.contains("runs only from the command line"), "{why}");
        }
    }
    assert!(!desk.0.join("started").exists());
}
