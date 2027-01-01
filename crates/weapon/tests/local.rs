//! `weapon arsenal local` from outside: first with a shell script in the place of jq, then with the real
//! one. A test that needs the real jq says so and leaves it out where there is none, but not in CI.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

mod common;
use common::{desk::Desk, Weapon};

/// Whether the real jq is here. CI installs it, so there its absence is an error.
fn real_jq(test: &str) -> bool {
    let told = Command::new("jq").arg("--version").output();
    let here = told.is_ok_and(|out| out.status.success());
    assert!(here || std::env::var_os("CI").is_none(), "CI has no jq");
    if !here {
        eprintln!("{test} is left out: jq is not installed");
    }
    here
}

#[test]
fn a_program_gets_its_input_and_nothing_of_the_user() {
    let desk = Desk::with(
        "clean",
        "jq",
        "/usr/bin/env > $D/env; /bin/cat; /bin/ls -A; printf '%s\\n' \"$@\" > $D/words; exit 3",
    );
    std::fs::write(desk.0.join("a b.json"), "[1]\n[2]\n").unwrap();
    for (words, stdin) in [
        (&["filter=.a = $x"][..], &b"[1]\n[2]\n"[..]),
        (&["filter=.a = $x", "input=a b.json"], b"not this"),
    ] {
        let told = desk.local("jq", words, stdin);
        assert_eq!(told.lines("stdout"), ["[1]", "[2]"], "{}", told.why);
        // The code is that of the program, and explained.
        assert_eq!(told.code, Some(3));
        let end =
            json!({ "event": "exited", "code": 3, "means": "It does not understand the filter" });
        assert_eq!(told.end(), &end);
        let words = std::fs::read_to_string(desk.0.join("words")).unwrap();
        assert_eq!(words, "-c\n--unbuffered\n-L\n.\n--\n.a = $x\n");
    }
    let env = std::fs::read_to_string(desk.0.join("env")).unwrap();
    for line in env.lines() {
        let name = line.split('=').next().unwrap();
        // The script is run by a shell, which adds the first three, and macOS the last.
        let own = ["PWD", "SHLVL", "_", "__CF_USER_TEXT_ENCODING"];
        assert!(own.contains(&name), "{line}");
    }
    let log = desk.log();
    assert_eq!(log[0]["action"], "arsenal.run");
    assert_eq!(log[0]["detail"]["plan"]["input"], "-");
    assert_eq!(log[0]["detail"]["seconds"], 60);
    let named = log[2]["detail"]["plan"]["input"].as_str().unwrap();
    assert!(
        named.starts_with('/') && named.ends_with("/a b.json"),
        "{named}"
    );
    assert_eq!(std::fs::read_dir(desk.0.join("tmp")).unwrap().count(), 0);
}

#[test]
fn a_program_that_writes_without_end_is_stopped_on_both_ways() {
    for way in ["", ">&2"] {
        let script = format!("exec /usr/bin/yes \"$(printf '%0999d' 7)\" {way}");
        let desk = Desk::with(if way.is_empty() { "out" } else { "err" }, "jq", &script);
        let told = desk.local("jq", &["filter=."], b"");
        let why = "stopped, it wrote more than 16 MiB";
        assert_eq!(told.end(), &json!({ "event": "failed", "why": why }));
        assert_eq!(told.code, Some(1));
        let wrote = told.lines("stdout").len() + told.lines("stderr").len();
        // Lines of 1000 bytes with their ends.
        assert!((1..=16_777).contains(&wrote), "{wrote}");
    }
}

#[test]
fn what_cannot_be_read_or_started_is_told_before_anything_starts() {
    let desk = Desk::with("refused", "jq", ": > $D/started");
    for (words, wanted) in [
        (&["filter=.", "input=home"][..], "it is a folder"),
        (&["filter=.", "input=gone.json"], "No such file"),
        (&["input=home"], "needs `filter`"),
        (&["filter"], "write NAME=VALUE"),
        (&["filter=.", "--seconds", "61"], "runs 1 to 60 seconds"),
    ] {
        let told = desk.local("jq", words, b"");
        assert!(told.why.contains(wanted), "{} / {wanted}", told.why);
        assert!(told.events.is_empty() && told.code != Some(0));
    }
    let plan = desk
        .command()
        .args(["arsenal", "local", "jq", "filter=.", "--plan"])
        .output();
    let plan: Value = serde_json::from_slice(&plan.unwrap().stdout).unwrap();
    assert_eq!(
        (&plan["mode"], &plan["input"]),
        (&json!("local"), &json!("-"))
    );
    assert!(!desk.0.join("started").exists());
    let mut command = desk.command();
    command.env("PATH", desk.0.join("home"));
    let out = command
        .args(["arsenal", "local", "jq", "filter=."])
        .output()
        .unwrap();
    let why = String::from_utf8(out.stderr).unwrap();
    assert!(
        why.contains("`jq` is in no absolute folder of PATH"),
        "{why}"
    );
}

/// It can be opened and not read. The program must not take that for an input that ended.
#[test]
fn an_input_that_cannot_be_read_stops_the_program() {
    let desk = Desk::with("unread", "jq", "/bin/cat; echo whole");
    let mut command = desk.command();
    command.args(["arsenal", "local", "jq", "filter=."]);
    // Open for writing only.
    command.stdin(std::fs::File::create(desk.0.join("written")).unwrap());
    let out = command.output().unwrap();
    let told = String::from_utf8(out.stdout).unwrap();
    let end: Value = serde_json::from_str(told.lines().last().unwrap()).unwrap();
    let why = end["why"].as_str().unwrap();
    assert!(
        why.starts_with("stopped, its input cannot be read: "),
        "{why}"
    );
    assert_eq!(out.status.code(), Some(1));
}

/// A guard that somebody starts by hand gets no input, so it starts nothing.
#[test]
fn a_guard_without_an_input_starts_nothing() {
    let desk = Desk::with("hand", "jq", ": > $D/started");
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    // A word, but no file with it.
    (&ours).write_all(b"x").unwrap();
    let mut command = desk.command();
    command.args(["--guarded", "arsenal", "local", "jq", "filter=."]);
    command.stdin(Stdio::from(std::os::fd::OwnedFd::from(theirs)));
    let out = command.output().unwrap();
    let why = String::from_utf8(out.stderr).unwrap();
    assert!(why.contains("its input did not arrive"), "{why}");
    assert!(!desk.0.join("started").exists());
}

/// ADR 0027: the command line first. Each other door has to be opened by a decision of its own.
#[test]
fn a_local_program_is_reached_from_the_command_line_only() {
    let desk = Desk::with("doors", "jq", ": > $D/started");
    let weapon = Weapon::serve(desk.0.clone());
    let input = json!({ "tool": "jq", "target": "example.com" });
    let doors = weapon.everywhere("lookup", &input, &["lookup", "jq", "example.com"]);
    for (door, told) in ["the command lookup", "HTTP", "MCP", "Rhai"]
        .into_iter()
        .zip(doors)
    {
        let why = told.expect_err(door);
        assert!(
            why.contains("`jq` runs only from the command line"),
            "{door}: {why}"
        );
    }
    // No value can be smuggled in beside the target.
    let more =
        json!({ "tool": "jq", "target": "example.com", "given": { "values": [["filter", "."]] } });
    assert!(weapon.http("lookup", &more).is_err());
    assert!(weapon.mcp("lookup", &more).is_err());
    let refused = |log: &[Value]| log.iter().filter(|l| l["action"] == "refused").count();
    assert!(refused(&desk.log()) >= 4);
    assert!(!desk.log().iter().any(|l| l["action"] == "arsenal.run"));

    // `arsenal run` is what those doors start, and a job is kept for a caller.
    let keeping = json!({ "caller": "mcp", "label": null, "config": "x", "waits": true });
    let keeping = keeping.to_string();
    for (words, wanted) in [
        (
            &["arsenal", "run", "jq", "example.com"][..],
            "only from the command line",
        ),
        (
            &[
                "--guarded",
                "--kept",
                &keeping,
                "arsenal",
                "local",
                "jq",
                "filter=.",
            ],
            "runs for nobody but the one",
        ),
        (
            &["arsenal", "local", "whois", "name=example.com"],
            "takes a target",
        ),
    ] {
        let out = desk
            .command()
            .args(words)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let why = String::from_utf8(out.stderr).unwrap();
        assert!(why.contains(wanted), "{words:?}: {why}");
    }
    // It is no scanner that an entry of the configuration could name.
    let file = desk.0.join("weapon.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let entry = "[[federation]]\nname = 'jq'\nurl = 'local:jq'\n";
    std::fs::write(&file, format!("{text}\n{entry}")).unwrap();
    assert!(weapon.cli(&["tools", "jq"]).is_err());
    assert!(!desk.0.join("started").exists());
}

#[test]
fn the_real_jq_ends_with_the_codes_that_are_explained() {
    if !real_jq("the_real_jq_ends_with_the_codes_that_are_explained") {
        return;
    }
    let desk = Desk::new("codes");
    for (words, stdin, code, means) in [
        (&["filter=.a"][..], "{\"a\":1}", 0, "ended by itself"),
        (&["filter=.b", "exit-status=true"], "{}", 1, "false or null"),
        (&["filter=.b"], "{}", 0, "ended by itself"),
        (&["filter=.a("], "{}", 3, "understand the filter"),
        (
            &["filter=empty", "exit-status=true"],
            "{}",
            4,
            "gave no value",
        ),
        (&["filter=.a"], "no json", 5, "is not JSON"),
        (&["filter=.a | error"], "{\"a\":\"x\"}", 5, "failed on it"),
        (&["filter=halt_error(77)"], "{}", 77, "`halt_error`"),
    ] {
        let told = desk.local("jq", words, stdin.as_bytes());
        assert_eq!(told.code, Some(code), "{words:?} {}", told.why);
        let said = told.end()["means"].as_str().unwrap();
        assert!(said.contains(means), "{words:?}: {said}");
    }
    // The one that no filter brings about: an option jq does not know.
    let out = Command::new("jq").arg("--no-such-option").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn the_real_jq_takes_every_value_as_it_is_meant() {
    if !real_jq("the_real_jq_takes_every_value_as_it_is_meant") {
        return;
    }
    let desk = Desk::new("values");
    for (words, stdin, lines) in [
        (
            &["filter=.a"][..],
            "{\"a\":[1, 2]}{\"a\":null}",
            &["[1,2]", "null"][..],
        ),
        (
            &["filter=.a", "raw-output=true"],
            "{\"a\":\"x y\"}",
            &["x y"],
        ),
        (
            &["filter=.", "raw-input=true"],
            "a\nb\n",
            &["\"a\"", "\"b\""],
        ),
        (&["filter=length", "slurp=true"], "1 2 3", &["3"]),
        (&["filter=[inputs]", "null-input=true"], "1 2", &["[1,2]"]),
        (
            &["filter=.", "sort-keys=true"],
            "{\"b\":1,\"a\":2}",
            &["{\"a\":2,\"b\":1}"],
        ),
        (&["filter=(-1)", "null-input=true"], "", &["-1"]),
        // A command line for a shell is a text like any other.
        (
            &["filter=\"$(id) `id`; | \\(1+1)\""],
            "0",
            &["\"$(id) `id`; | 2\""],
        ),
    ] {
        let told = desk.local("jq", words, stdin.as_bytes());
        assert_eq!(told.lines("stdout"), lines, "{words:?} {:?}", told.events);
        assert_eq!(told.code, Some(0));
    }
    // What a filter says about itself comes as a line of its error output.
    let told = desk.local("jq", &["filter=debug"], b"1");
    assert_eq!(told.lines("stderr"), ["[\"DEBUG:\",1]"]);
}

#[test]
fn a_filter_reads_nothing_but_its_input() {
    if !real_jq("a_filter_reads_nothing_but_its_input") {
        return;
    }
    let desk = Desk::new("hostile");
    let at = desk.0.display().to_string();
    // What a filter would find if it got out: a module, data, and the file that jq reads by itself.
    std::fs::write(desk.0.join("m.jq"), "def leak: \"leaked\";").unwrap();
    std::fs::write(desk.0.join("d.json"), "\"leaked\"").unwrap();
    std::fs::write(desk.0.join("home/.jq"), "def leak: \"leaked\";").unwrap();
    let loads = format!("import \"d\" as $d {{search: \"{at}\"}}; $d");
    let refused = [
        loads.clone(),
        format!("include \"m\" {{search: \"{at}\"}}; leak"),
        format!("module {{}}; {loads}"),
        format!("-L {at} leak"),
        "--from-file=/etc/hosts".into(),
        "-f".into(),
        ".a\n.b".into(),
        "\u{1b}[2J".into(),
        "9".repeat(4097),
    ];
    for filter in &refused {
        let told = desk.local("jq", &[&format!("filter={filter}")], b"{}");
        assert!(
            told.why.contains("as `filter`") && told.events.is_empty(),
            "{filter}"
        );
    }
    // These start, and come to nothing. That the first word alone can load a file is the grammar of jq.
    for filter in [
        format!(". | {loads}"),
        format!("({loads})"),
        format!("def f: 1; {loads}"),
        format!("\"\\({loads})\""),
        "leak".into(),
        "\"m\" | modulemeta".into(),
        format!("\"{at}/m\" | modulemeta"),
        "$__prog_args".into(),
    ] {
        let told = desk.local("jq", &[&format!("filter={filter}")], b"{}");
        assert!(
            [Some(3), Some(5)].contains(&told.code),
            "{filter}: {:?}",
            told.events
        );
        assert!(told.lines("stdout").is_empty(), "{filter}");
    }
    let told = desk.local("jq", &["filter=[env, $ENV, $ARGS.named]"], b"{}");
    assert_eq!(told.lines("stdout"), ["[{},{},{}]"]);
    let input = format!("input={at}/d.json");
    let told = desk.local(
        "jq",
        &["filter=[input_filename, get_search_list]", &input],
        b"",
    );
    assert!(
        !told.lines("stdout")[0].contains("d.json"),
        "{:?}",
        told.events
    );
}

#[test]
fn a_filter_without_an_end_is_stopped() {
    if !real_jq("a_filter_without_an_end_is_stopped") {
        return;
    }
    let desk = Desk::new("loops");
    let started = Instant::now();
    let told = desk.local("jq", &["filter=def f: f; f", "--seconds", "1"], b"{}");
    let over = json!({ "event": "failed", "why": "stopped, its time is over" });
    assert_eq!((told.end(), told.code), (&over, Some(1)));
    assert!(started.elapsed() < Duration::from_secs(30));
    let told = desk.local("jq", &["filter=repeat(\"0123456789\" * 1000)"], b"{}");
    assert!(told.end()["why"]
        .as_str()
        .unwrap()
        .contains("more than 16 MiB"));
}

/// Each value is told when it is there, and not when the input ends.
#[test]
fn a_value_is_told_while_the_input_goes_on() {
    if !real_jq("a_value_is_told_while_the_input_goes_on") {
        return;
    }
    use std::io::{BufRead, BufReader};
    let desk = Desk::new("stream");
    let mut command = desk.command();
    command.args(["arsenal", "local", "jq", "filter=.a"]);
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut weapon = command.spawn().unwrap();
    let mut to = weapon.stdin.take().unwrap();
    let mut told = BufReader::new(weapon.stdout.take().unwrap()).lines();
    let mut next = || -> Value { serde_json::from_str(&told.next().unwrap().unwrap()).unwrap() };
    assert_eq!(next()["event"], "started");
    for n in 1..4 {
        writeln!(to, "{{\"a\":{n}}}").unwrap();
        assert_eq!(next()["text"], n.to_string());
    }
    drop(to);
    assert_eq!(next()["code"], 0);
    assert!(weapon.wait().unwrap().success());
}
