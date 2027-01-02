//! What every wrapped tool has to answer. A new entry of the catalog fails here until it has a
//! sample of its output, so nothing is asked of some tools only.

use weapon_arsenal::catalog::{Exit, Gives, LeftOut, Wrapped};
use weapon_arsenal::{programs, Described, Kind, Mode, Parser, Plan, Target, Tool, TOOLS};
use weapon_core::engagement::Action;

/// What a program writes, the findings in it, and whether a cut output can be told from a whole one.
struct Sample {
    text: &'static str,
    findings: usize,
    says_when_done: bool,
}

/// That of nmap is the record of a real run. The others are written by hand after the forms that
/// `src/parse.rs` names.
fn sample(id: &str) -> Sample {
    let (text, findings) = match id {
        "whois" => ("domain: EXAMPLE.COM\nstatus: active\n", 0),
        "dig" => (
            ";; ->>HEADER<<- opcode: QUERY, status: NOERROR, id: 1\nexample.com. 9 IN A 192.0.2.1\n",
            0,
        ),
        "subfinder" => ("a.example.com\nb.example.com\n", 2),
        "gau" => ("https://example.com/a?b\nhttp://www.example.com/\n", 2),
        "dnstwist" => (
            "fuzzer,domain,dns_a\n*original,example.com,192.0.2.1\nhomoglyph,examp1e.com,192.0.2.9\n",
            1,
        ),
        "nmap" => (include_str!("nmap.xml"), 2),
        "jq" => ("{\"a\":1}\n[1,2]\n", 0),
        "git-log" => ("1f0c\t2030-01-01T00:00:00Z\tA\tfirst\n", 0),
        "git-show" => ("commit 1f0c\n\n    first\n\n1\t0\ta.txt\n", 0),
        "git-diff" => ("1\t0\ta.txt\n", 0),
        "git-files" => ("100644 blob 1f0c\ta.txt\n", 0),
        "git-blame" => ("^1f0c (A 2030-01-01T00:00:00Z 1) one\n", 0),
        "git-refs" => ("1f0c\tcommit\trefs/heads/main\n", 0),
        "ffmpeg-probe" => ("{\n    \"streams\": [\n    ]\n}\n", 0),
        // What they make goes into a file, so only remarks are read.
        "ffmpeg-convert" | "ffmpeg-cut" | "ffmpeg-audio" | "ffmpeg-picture" => ("\n", 0),
        _ => panic!("no sample of the output of `{id}`"),
    };
    Sample {
        text,
        findings,
        says_when_done: id == "nmap",
    }
}

fn action() -> Action {
    Action {
        // The addresses of the record of nmap.
        targets: vec!["127.0.0.0/31".into()],
        exclude: vec![],
        ports: "9961-10000".into(),
        rate: 50,
        seconds: 10,
        offline: false,
    }
}

/// A plan of a tool for the first kind it takes.
fn plan(tool: &dyn Wrapped) -> Plan {
    let Described {
        id, takes, mode, ..
    } = tool.describe();
    if mode == Mode::Local {
        let given: &[_] = match id {
            "jq" => &[("filter", ".")],
            "git-diff" => &[("from", "HEAD~1")],
            "git-blame" => &[("file", "a.txt")],
            "ffmpeg-convert" => &[("output", "/b.mp4")],
            "ffmpeg-cut" => &[("output", "/b.mkv"), ("length", "1")],
            "ffmpeg-audio" => &[("output", "/b.m4a")],
            "ffmpeg-picture" => &[("output", "/b.png")],
            _ => &[],
        };
        return tool.plan(None, given, None).unwrap();
    }
    let target = match takes[0] {
        Kind::Networks => "127.0.0.0/31",
        _ => "example.com",
    };
    let action = (mode == Mode::Active).then(action);
    let target = Target::parse(target).unwrap();
    tool.plan(Some(&target), &[], action.as_ref()).unwrap()
}

/// What is missing in what a tool says of itself.
fn lacks(tool: &dyn Wrapped) -> Option<&'static str> {
    let told = tool.describe();
    let known = |code| told.exits.iter().any(|exit| exit.code == code);
    let flags: Vec<_> = told
        .leaves_out
        .iter()
        .flat_map(|l| l.flags.split(' '))
        .collect();
    let twice = (1..flags.len()).any(|n| flags[..n].contains(&flags[n]));
    [
        (told.takes.is_empty(), "a kind of what it takes"),
        (told.gives.is_empty(), "a kind of what it gives"),
        (
            !known(Some(0)) || !known(None),
            "the meaning of its exit codes",
        ),
        (
            flags.is_empty() || twice,
            "the options it leaves out, each once",
        ),
        (told.leaves_out.iter().any(|l| l.why.is_empty()), "a reason"),
    ]
    .into_iter()
    .find_map(|(lacks, what)| lacks.then_some(what))
}

#[test]
fn every_tool_says_what_it_takes_and_gives() {
    for tool in &TOOLS {
        assert_eq!(lacks(tool), None, "{}", tool.id);
        let told = tool.describe();
        assert_eq!((told.id, told.mode), (tool.id, tool.mode));
        assert_eq!(told.schema, tool.schema());
        let Plan { argv, env, .. } = plan(tool);
        // The gate of every other program would take a variable for the program.
        assert!(env.is_empty() || told.mode == Mode::Local, "{}", tool.id);
        assert!(env.iter().all(|set| set.contains('=')), "{}", tool.id);
        for flag in told.leaves_out.iter().flat_map(|l| l.flags.split(' ')) {
            assert!(!argv.iter().any(|word| word == flag), "{}: {flag}", tool.id);
        }
    }
}

#[test]
fn a_tool_without_its_kinds_or_words_is_refused() {
    let whois = || {
        let Tool {
            id,
            program,
            mode,
            about,
            args,
            env,
            gives,
            exits,
            leaves_out,
            reader,
        } = TOOLS[0];
        Tool {
            id,
            program,
            mode,
            about,
            args,
            env,
            gives,
            exits,
            leaves_out,
            reader,
        }
    };
    assert_eq!(lacks(&whois()), None);
    const EXITS: &[Exit] = &[Exit {
        code: Some(0),
        means: "It ended",
    }];
    const TWICE: &[LeftOut] = &[LeftOut {
        flags: "-a -a",
        why: "x",
    }];
    const SILENT: &[LeftOut] = &[LeftOut {
        flags: "-a",
        why: "",
    }];
    const NONE: &[Gives] = &[];
    for (tool, wanted) in [
        (
            Tool {
                args: &[],
                ..whois()
            },
            "a kind of what it takes",
        ),
        (
            Tool {
                gives: NONE,
                ..whois()
            },
            "a kind of what it gives",
        ),
        (
            Tool {
                exits: EXITS,
                ..whois()
            },
            "the meaning of its exit codes",
        ),
        (
            Tool {
                leaves_out: &[],
                ..whois()
            },
            "the options it leaves out, each once",
        ),
        (
            Tool {
                leaves_out: TWICE,
                ..whois()
            },
            "the options it leaves out, each once",
        ),
        (
            Tool {
                leaves_out: SILENT,
                ..whois()
            },
            "a reason",
        ),
    ] {
        assert_eq!(lacks(&tool), Some(wanted));
    }
}

#[test]
fn a_missing_program_is_told() {
    let found = programs([("PATH".into(), "/nowhere".into())]);
    assert_eq!(found.len(), TOOLS.len());
    for (program, tool) in found.into_iter().zip(&TOOLS) {
        let why = program.missing.unwrap();
        assert_eq!(program.name, tool.id);
        assert!(why.contains(tool.program), "{why}");
    }
}

/// `whois` takes names and addresses, so nothing that is a target is of a wrong kind for it.
#[test]
fn a_target_of_a_wrong_kind_is_refused_before_anything_starts() {
    for tool in &TOOLS {
        let wrong = match tool.describe().takes[0] {
            Kind::Target => continue,
            Kind::Host => "192.0.2.0/24",
            _ => "example.com",
        };
        let action = (tool.mode == Mode::Active).then(action);
        let why = tool.plan(&Target::parse(wrong).unwrap(), action.as_ref());
        assert!(why.unwrap_err().starts_with(&format!("`{}` ", tool.id)));
    }
}

fn read(tool: &dyn Wrapped, text: &str) -> (Vec<weapon_arsenal::Finding>, Parser) {
    let mut parser = tool.read(&plan(tool));
    let found = text.lines().flat_map(|line| parser.push(line)).collect();
    (found, parser)
}

#[test]
fn what_is_found_is_of_the_kind_the_tool_names() {
    for tool in &TOOLS {
        let sample = sample(tool.id);
        let (found, parser) = read(tool, sample.text);
        assert_eq!(
            (found.len(), parser.missing()),
            (sample.findings, None),
            "{}",
            tool.id
        );
        for finding in found {
            let gives = tool.gives.iter().find(|g| g.name == finding.kind).unwrap();
            let title = match gives.kind {
                Kind::Ports => finding.title.split('/').next().unwrap(),
                // The title says how a name was made, and the target is the name.
                Kind::Host => &finding.target.to_string(),
                _ => &finding.title,
            };
            assert!(gives.kind.read(title).is_some(), "{}: {title}", tool.id);
        }
    }
}

/// Whoever holds only the plan, as the guard does, gets the reader of the same tool.
#[test]
fn a_plan_leads_to_the_reader_of_its_tool() {
    for tool in &TOOLS {
        let text = sample(tool.id).text;
        let (found, _) = read(tool, text);
        let mut parser = Parser::of(&plan(tool));
        let again: Vec<_> = text.lines().flat_map(|line| parser.push(line)).collect();
        assert_eq!((again, parser.missing()), (found, None), "{}", tool.id);
    }
}

/// After whichever line the output ends, nothing is found that the whole one does not hold, and
/// nmap, the one program that says when it is done, is never taken for whole.
#[test]
fn a_cut_output_finds_nothing_new() {
    for tool in &TOOLS {
        let sample = sample(tool.id);
        let (whole, _) = read(tool, sample.text);
        let lines: Vec<_> = sample.text.lines().collect();
        for at in 0..lines.len() {
            let (found, parser) = read(tool, &lines[..at].join("\n"));
            assert_eq!(found, whole[..found.len()], "{} {at}", tool.id);
            let done = lines[..at].iter().any(|line| line.contains("<finished"));
            assert!(
                !sample.says_when_done || done || parser.missing().is_some(),
                "{at}"
            );
        }
    }
}

#[test]
fn an_output_nobody_can_read_gives_nothing() {
    let odd = [
        "\u{fffd}\0\u{1b}[2J",
        "<<<<",
        "-oN",
        ",,,",
        "://",
        "error: no",
        "\r",
        "",
    ];
    for tool in &TOOLS {
        let (found, parser) = read(tool, &odd.join("\n"));
        assert_eq!((found.len(), parser.unanswered()), (0, 0), "{}", tool.id);
        let says = sample(tool.id).says_when_done;
        assert_eq!(parser.missing().is_some(), says, "{}", tool.id);
    }
}
