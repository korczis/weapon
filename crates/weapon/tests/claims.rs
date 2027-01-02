//! The gate of `project.a-proof-says-what-it-covers`: a text that states a number, names a theorem
//! or says which axioms it needs is compared with where that comes from. `docs/claims.toml`
//! lists the numbers.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{json, Value};
use weapon_core::config::ScriptLimits;
use weapon_core::reactor::Limits;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(file: &str) -> String {
    std::fs::read_to_string(root().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn names(folder: &str) -> Vec<String> {
    let entries = std::fs::read_dir(root().join(folder)).expect(folder);
    let name = |e: std::io::Result<std::fs::DirEntry>| e.unwrap().file_name();
    entries.map(|e| name(e).into_string().unwrap()).collect()
}

const EN: [&str; 21] = [
    "none",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
];
const CS: [&str; 21] = [
    "žádný",
    "jeden",
    "dvě",
    "tři",
    "čtyři",
    "pět",
    "šest",
    "sedm",
    "osm",
    "devět",
    "deset",
    "jedenáct",
    "dvanáct",
    "třináct",
    "čtrnáct",
    "patnáct",
    "šestnáct",
    "sedmnáct",
    "osmnáct",
    "devatenáct",
    "dvacet",
];

/// `const NAME: type = 10_000;` in a source file, and of `64 << 20` the 64.
fn constant(source: &str, name: &str) -> u64 {
    let line = source
        .lines()
        .find(|l| l.contains(&format!("const {name}:")));
    let line = line.unwrap_or_else(|| panic!("no constant {name}"));
    let digits = |c: &char| c.is_ascii_digit();
    let value = line.split(" = ").nth(1).unwrap();
    value
        .split(" << ")
        .next()
        .unwrap()
        .chars()
        .filter(digits)
        .collect::<String>()
        .parse()
        .unwrap()
}

/// Every theorem with the axioms it rests on, as `lean/Check.lean` told it.
fn theorems() -> BTreeMap<String, usize> {
    let row = |l: &str| {
        let (name, axioms) = l.split_once(": ").unwrap();
        let count = axioms.split(", ").filter(|a| *a != "none").count();
        (name.rsplit('.').next().unwrap().to_string(), count)
    };
    // What a theorem states stands below its name, moved in.
    let text = read("lean/theorems.txt");
    text.lines()
        .filter(|l| !l.starts_with(' '))
        .map(row)
        .collect()
}

fn facts() -> Value {
    let mut all = json!({});
    for name in names("docs/experiments") {
        let file = format!("docs/experiments/{name}/published.json");
        if root().join(&file).exists() {
            all[&name] =
                serde_json::from_str(&read(&file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        }
    }
    let limits = Limits::default();
    let burst: usize = (0..=limits.depth).map(|d| limits.calls.pow(d)).sum();
    all["limits"] = json!({ "depth": limits.depth, "per_minute": limits.per_minute, "burst": burst,
        "cascade": limits.cascade,
        "calls": limits.calls, "steps": limits.script.operations, "seconds": limits.script.time.as_secs() });
    let starts = all["effect-places"]["process"].as_array().unwrap().len();
    all["effect-places"]["files"] = json!(starts);
    let findings = read("crates/weapon-core/src/findings.rs");
    for name in ["MOST_PORTS", "MOST_RECORDS", "MOST_PAGES", "MOST_RANGES"] {
        all["findings"][name] = constant(&findings, name).into();
    }
    let engine = read("crates/weapon-core/src/rhai_engine.rs");
    for name in ["CALLS", "ARGUMENTS"] {
        all["script"][name] = constant(&engine, name).into();
    }
    // The script itself and each function that runs have variables of their own.
    let usual = ScriptLimits::default();
    let values = usual.variables.get() as u64 * (constant(&engine, "CALLS") + 1);
    all["script"]["mib"] = (values * usual.text_bytes.get() as u64 / (1 << 20)).into();
    let live = read("crates/weapon/src/live.rs");
    all["live"]["READS"] = constant(&live, "READS").into();
    all["findings"]["minutes"] = (constant(&findings, "MOST_TIME") / 60).into();
    let program = read("crates/weapon-core/src/program.rs");
    all["program"] = json!({ "lines": constant(&program, "MOST_LINES"),
        "starts": constant(&program, "STARTS"), "minutes": constant(&program, "WINDOW_MINUTES"),
        "waits": constant(&program, "MOST_UNREAD_BYTES"),
        "line": constant(&read("crates/weapon-core/src/transport.rs"), "MAX_REPLY") });
    let catalogue = &read("crates/weapon-core/src/catalogue.rs");
    let held = read("crates/weapon/tests/remote_tools.rs");
    all["catalogue"] = json!({ "kib": constant(catalogue, "ROOM"), "many": constant(&held, "MANY"),
        "budget": constant(&held, "BUDGET") });
    let door = read("crates/weapon/src/door.rs");
    all["door"] = json!({ "logged": constant(&door, "LOGGED") });
    let (keep, flow) = (
        read("crates/weapon-flow/src/keep.rs"),
        read("crates/weapon-flow/src/flow.rs"),
    );
    let parse = read("crates/weapon-arsenal/src/parse.rs");
    let version = parse
        .split("no answer; nmap ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next());
    all["arsenal"] = json!({ "version": version.expect("the version nmap needs"),
        "targets": constant(&read("crates/weapon-arsenal/src/target.rs"), "MOST"),
        "mib": constant(&keep, "LARGEST") });
    let gate = read("crates/weapon-arsenal/src/gate.rs");
    let param = read("crates/weapon-arsenal/src/param.rs");
    let local = read("crates/weapon-flow/src/local.rs");
    let frames = read("crates/weapon/src/frames.rs");
    all["jq"] = json!({ "seconds": constant(&gate, "MCP_LONGEST"),
        "gib": constant(&gate, "MCP_MEMORY"), "input": constant(&local, "MOST_INPUT"),
        "answer": constant(&local, "MOST_ANSWER"), "frame": constant(&frames, "MOST"),
        "calls": constant(&frames, "MOST_CALLS"),
        "wait": constant(&read("crates/weapon/src/jq.rs"), "LONGEST_WAIT") });
    all["local"] = json!({ "seconds": constant(&gate, "LONGEST"),
        "mib": constant(&gate, "LARGEST"), "bytes": constant(&param, "LONGEST") });
    let lookup = read("crates/weapon-flow/src/lookup.rs");
    all["lookup"] = json!({ "seconds": constant(&lookup, "LONGEST"),
        "mib": constant(&lookup, "LARGEST"),
        "programs": weapon_core::config::Config::default().lookups });
    let reader = read("crates/weapon-flow/src/document.rs");
    all["reader"] = json!({ "seconds": constant(&reader, "LONGEST"),
        "mib": constant(&reader, "LARGEST") });
    let steps = read("crates/weapon-flow/src/steps.rs");
    let intake = read("crates/weapon-cases/src/intake.rs");
    all["intake"] =
        json!({ "tib": constant(&intake, "MOST_TAKEN"), "gib": constant(&intake, "SPARE") });
    all["flows"] = json!({ "hosts": constant(&flow, "MOST_HOSTS"), "slice": constant(&steps, "SLICE"),
        "ranges": constant(&read("crates/weapon-arsenal/src/target.rs"), "MOST"),
        "patience": constant(&flow, "PATIENCE") });
    let config = read("crates/weapon-core/src/config.rs");
    all["token"] = json!({ "shortest": constant(&config, "SHORTEST") });
    let desk = read("crates/weapon-core/src/operations.rs");
    all["rehearsal"] = json!({ "firings": constant(&desk, "FIRINGS"),
        "seconds": constant(&desk, "REHEARSAL"), "each": constant(&desk, "ONE_FIRING") });
    let egress = read("lean/Weapon/Egress.lean");
    let scope = egress
        .lines()
        .filter_map(|l| l.strip_prefix("theorem ")?.split(' ').next());
    let (scope, all_of_them) = (scope.collect::<Vec<_>>(), theorems());
    let free = scope.iter().filter(|t| all_of_them[**t] == 0).count();
    let pin = read("lean/lean-toolchain");
    all["lean"] = json!({ "scope": scope.len(), "scope_no_axiom": free,
        "version": pin.trim().rsplit(":v").next().unwrap() });
    // Every benchmark of every crate, so that a new file is counted without a word here.
    let crates = std::fs::read_dir(root().join("crates")).unwrap();
    let crates = crates.map(|c| c.unwrap().path().join("benches"));
    let crates = crates.collect::<Vec<_>>();
    let count = |what: &str| crates.iter().map(|c| benchmarks(c, what)).sum::<usize>();
    // One that asks a whole operation is named after it; the others measure a single step.
    let operations = count(".bench_function(\"operation_");
    all["bench"] =
        json!({ "steps": count(".bench_function(") - operations, "operations": operations });
    let vectors: Value = serde_json::from_str(&read("tests/lab-vectors.json")).unwrap();
    let tools = vectors["rpc"].as_array().unwrap().iter();
    let tools = tools
        .filter_map(|case| case["out"]["tools"].as_array())
        .next();
    all["mcp"] = json!({ "tools": tools.expect("a case that lists the tools").len() });
    all
}

/// The benchmarks of a folder and of the modules in it; a crate may have none.
fn benchmarks(at: &Path, what: &str) -> usize {
    if let Ok(text) = std::fs::read_to_string(at) {
        return text.matches(what).count();
    }
    let inside = std::fs::read_dir(at).into_iter().flatten();
    inside.map(|f| benchmarks(&f.unwrap().path(), what)).sum()
}

/// A fact as a text writes it: 6,703,200 in English, 6 703 200 in Czech.
fn told(fact: &Value, words: bool, czech: bool) -> String {
    if words {
        let at = fact.as_u64().unwrap() as usize;
        return (if czech { CS } else { EN })[at].to_string();
    }
    let plain = fact.as_str().map_or_else(|| fact.to_string(), String::from);
    if !fact.is_u64() || plain.len() < 4 {
        return if czech && fact.is_f64() {
            plain.replace('.', ",")
        } else {
            plain
        };
    }
    let mut out = String::new();
    for (i, digit) in plain.chars().enumerate() {
        if i > 0 && (plain.len() - i).is_multiple_of(3) {
            out.push(if czech { ' ' } else { ',' });
        }
        out.push(digit);
    }
    out
}

/// The sentence with its facts, and the sources it used.
fn filled(sentence: &str, facts: &Value, czech: bool, used: &mut BTreeSet<String>) -> String {
    let mut parts = sentence.split('{');
    let mut out = parts.next().unwrap().to_string();
    for part in parts {
        let (place, rest) = part.split_once('}').expect("a fact ends with }");
        // `{fact=403?refused|opened}`: what a text says in words of a result.
        let (place, choice) = place
            .split_once('=')
            .map_or((place, None), |(p, c)| (p, Some(c)));
        let (place, words) = place
            .strip_suffix(":w")
            .map_or((place, false), |p| (p, true));
        let fact = facts.pointer(&format!("/{place}"));
        let fact = fact.unwrap_or_else(|| panic!("there is no fact `{place}`"));
        used.insert(place.split('/').next().unwrap().to_string());
        out += &match choice {
            Some(choice) => {
                let (wanted, said) = choice.split_once('?').expect("a value, then ?");
                let (yes, no) = said.split_once('|').expect("two sayings with | between");
                let is = told(fact, false, false) == wanted;
                if is { yes } else { no }.to_string()
            }
            None => told(fact, words, czech),
        };
        out += rest;
    }
    out
}

/// One line, small letters, plain spaces: how a sentence is looked for.
fn plain(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// A text without the marks that lead to its tests: `[60](test:a/b)` says 60.
fn unmarked(text: &str) -> String {
    let mut parts = text.split("](test:");
    let mut out = parts.next().unwrap().to_string();
    for part in parts {
        out.remove(out.rfind('[').expect("a mark begins with ["));
        out += part.split_once(')').expect("a mark ends with )").1;
    }
    out
}

/// The sentences a file does not hold.
fn missing(text: &str, sentences: &[String]) -> Vec<String> {
    let text = plain(&unmarked(text));
    sentences
        .iter()
        .filter(|s| !text.contains(&plain(s)))
        .cloned()
        .collect()
}

#[test]
fn a_text_states_the_numbers_the_repository_knows() {
    let (facts, mut used, mut faults) = (facts(), BTreeSet::new(), Vec::new());
    let claims: toml::Table = read("docs/claims.toml").parse().expect("TOML");
    let claims = json!(claims["claim"]);
    for claim in claims.as_array().unwrap() {
        let file = claim["file"].as_str().unwrap();
        let mut list = |key: &str| -> Vec<String> {
            let all = claim[key].as_array().into_iter().flatten();
            all.map(|s| filled(s.as_str().unwrap(), &facts, key == "cs", &mut used))
                .collect()
        };
        let (says, en, cs) = (list("says"), list("en"), list("cs"));
        let both =
            file.starts_with("site/") == (says.is_empty() && !en.is_empty() && !cs.is_empty());
        assert!(
            both,
            "{file}: a page of the site makes its claims in both languages"
        );
        let gone = missing(&read(file), &[says, en, cs].concat());
        faults.extend(
            gone.into_iter()
                .map(|s| format!("{file} does not say: {s}")),
        );
    }
    let unused = facts
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| !used.contains(*k));
    faults.extend(unused.map(|k| format!("no text is compared with {k}")));
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

#[test]
fn a_wrong_number_is_refused() {
    let marked = "At [most 60](test:a/b::c), [then](topic:x) [none](test:d/e).";
    assert_eq!(unmarked(marked), "At most 60, [then](topic:x) none.");
    let facts = json!({ "a": { "many": 6703200, "share": 1.7, "few": 10, "name": "4.36.0" } });
    let fill = |s: &str, czech| filled(s, &facts, czech, &mut BTreeSet::new());
    assert_eq!(fill("{a/many} and {a/share}", false), "6,703,200 and 1.7");
    assert_eq!(fill("{a/many} a {a/share}", true), "6 703 200 a 1,7");
    assert_eq!(
        fill("{a/few:w}, {a/few}, {a/name}", false),
        "ten, 10, 4.36.0"
    );
    assert_eq!(fill("{a/few:w}", true), "deset");
    let said = |text: &str| missing(text, &[fill("{a/few:w} theorems", false)]).len();
    assert_eq!(
        (
            said("All Ten\n  theorems hold"),
            said("All nine theorems hold")
        ),
        (0, 1)
    );
    assert_eq!(constant("pub const MOST: usize = 10_000;", "MOST"), 10_000);
}

/// Rows `| \`theorem\` | … | none |` of a table, whose last cell does not say what Lean says.
fn wrong_rows(text: &str, theorems: &BTreeMap<String, usize>) -> Vec<String> {
    let says = [
        ("none", 0),
        ("žádné", 0),
        ("two standard", 2),
        ("dva standardní", 2),
    ];
    let row = |line: &str| {
        let cells: Vec<&str> = line
            .trim()
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        let name = cells[0].strip_prefix('`')?.strip_suffix('`')?;
        let count = says.iter().find(|(word, _)| cells.last() == Some(word))?.1;
        (theorems.get(name) != Some(&count)).then(|| line.to_string())
    };
    text.lines().filter_map(row).collect()
}

#[test]
fn a_theorem_that_a_text_names_exists_and_rests_on_what_it_says() {
    let all = theorems();
    let text = read("site/i18n/use-cases/prove-scope-containment.toml");
    assert_eq!(wrong_rows(&text, &all), Vec::<String>::new());
    let known = BTreeMap::from([("real".to_string(), 2)]);
    assert_eq!(wrong_rows("| `real` | x | two standard |", &known).len(), 0);
    assert_eq!(
        wrong_rows("| `real` | x | none |\n| `made_up` | x | none |", &known).len(),
        2
    );

    // A name in code marks with an underscore is a theorem, or it stands somewhere in the sources, also as
    // the variant that serde writes that way.
    let folders = ["lean/Weapon", "crates/weapon-core/src", "crates/weapon/src"];
    let sources = folders
        .iter()
        .flat_map(|f| names(f).into_iter().map(move |n| format!("{f}/{n}")));
    let sources: String = sources.map(|f| read(&f)).collect();
    let variant = |name: &str| -> String {
        let big = |part: &str| part[..1].to_uppercase() + &part[1..];
        name.split('_').map(big).collect()
    };
    let mut gone = Vec::new();
    for file in [
        "PAPER.md",
        "site/i18n/topics/bounded-automation.toml",
        "site/i18n/topics/proofs-and-measurements.toml",
        "site/i18n/use-cases/prove-scope-containment.toml",
    ] {
        let text = read(file);
        let named = text.split('`').skip(1).step_by(2);
        let word = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        let named = named.filter(|n| n.contains('_') && n.chars().all(word));
        gone.extend(
            named
                .filter(|n| {
                    !sources.contains(*n) && !sources.contains(&format!("    {},\n", variant(n)))
                })
                .map(|n| format!("{file}: `{n}`")),
        );
    }
    assert_eq!(gone, Vec::<String>::new(), "nothing has these names");
}
