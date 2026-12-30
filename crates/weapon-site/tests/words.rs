//! What the texts of the site and the documents may say: one promise about a scan, one name per thing.

use std::path::{Path, PathBuf};
use toml::Value;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every text a reader gets: the words of the site and the documents of the repository. A decision
/// is history and keeps its words.
fn texts() -> Vec<(String, String)> {
    let root = root();
    let mut out = Vec::new();
    let mut folders = vec![root.join("site/i18n"), root.join("docs")];
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(&folder)
            .unwrap()
            .flatten()
            .map(|e| e.path())
        {
            let kind = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            if path.is_dir() && !path.ends_with("docs/adr") {
                folders.push(path);
            } else if ["toml", "md"].contains(&kind) {
                out.push(path);
            }
        }
    }
    out.extend(["README.md", "PAPER.md"].map(|name| root.join(name)));
    let told = |p: PathBuf| {
        (
            p.strip_prefix(&root).unwrap().display().to_string(),
            read(&p),
        )
    };
    out.into_iter().map(told).collect()
}

/// The sentences of a text that `says` is true of.
fn sentences(text: &str, says: fn(&str) -> bool) -> Vec<String> {
    let text = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let mut ends = vec![0];
    for (at, sign) in text.char_indices() {
        if ".!?|\"".contains(sign) {
            ends.push(at + 1);
        }
    }
    ends.push(text.len());
    let sentences = ends.windows(2).map(|w| text[w[0]..w[1]].trim());
    sentences.filter(|s| says(s)).map(String::from).collect()
}

/// The same over every text a reader gets, each with its file.
fn said(says: fn(&str) -> bool) -> String {
    let one = |(path, text): (String, String)| {
        let found = sentences(&text, says).into_iter();
        found.map(|s| format!("{path}: {s}")).collect::<Vec<_>>()
    };
    texts()
        .into_iter()
        .flat_map(one)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every foreign page is refused, says this sentence. Only a request that names its page is: a
/// browser that loads a picture sends no `Origin`, and that request is let in and may read. Where a
/// link leads is not said, and a refusal somebody caused is not a promise.
fn shuts_every_page_out(sentence: &str) -> bool {
    let shown = sentence.split("](").enumerate().map(|(i, part)| match i {
        0 => part,
        _ => part.split_once(')').map_or("", |(_, after)| after),
    });
    let sentence = shown.collect::<String>().replace("odmítnutí", "");
    let has = |all: &[&str]| all.iter().any(|w| sentence.contains(w));
    has(&["foreign", "cizí"])
        && has(&["page", "stránk", "stránek"])
        && has(&["refuse", "odmít"])
        && !has(&["name", "jmén", "uvád", "uvede", "naming", "origin`"])
}

/// A sentence that promises more about a scan than weapon holds: a scan starts only inside the
/// engagement when weapon is asked for it, and a program of the workspace is not asked.
fn boast(sentence: &str) -> bool {
    let has = |all: &[&str]| all.iter().any(|w| sentence.contains(w));
    let word = |all: &[&str]| {
        let mut words = sentence.split(|c: char| !c.is_alphanumeric());
        words.any(|w| all.contains(&w))
    };
    if has(&[
        "no scope, no",
        "bez rozsahu žádn",
        "whichever way it is asked",
        "ať o něj požádáte kudy",
    ]) {
        return true;
    }
    let scan = word(&[
        "scan", "scans", "scanner", "sken", "skeny", "skener", "skenuje",
    ]);
    let starts = word(&[
        "start",
        "starts",
        "run",
        "runs",
        "scans",
        "permitted",
        "spustí",
        "spouští",
        "běží",
        "proběhne",
        "skenuje",
    ]);
    let only = has(&["only inside", "only within", "jen v ", "jen uvnitř"]);
    let asked = has(&[
        "ask",
        "požád",
        "weapon_scan",
        "weapon scan",
        "`scan`",
        "arsenal",
        "arzenál",
    ]);
    scan && starts && only && !asked
}

#[test]
fn a_page_promises_only_the_scans_weapon_is_asked_for() {
    for bad in [
        "The scanner starts only inside a scope agreed in writing. No scope, no scan.",
        "A scan starts only inside the\naddresses the client agreed to.",
        "weapon skenuje jen v dohodnutém rozsahu.",
        "Rozsah se kontroluje stejně, ať o něj požádáte kudykoli.",
        "It drives masscan, scans only inside what the client agreed to.",
    ] {
        assert!(!sentences(bad, boast).is_empty(), "{bad}");
    }
    for good in [
        "A scan you ask weapon for starts only inside the scope.",
        "Sken, o který požádáte, se spustí jen v rozsahu.",
        "The lab runs only inside the browser.",
    ] {
        assert_eq!(sentences(good, boast), Vec::<String>::new());
    }
    assert_eq!(said(boast), "");
}

#[test]
fn a_page_says_which_foreign_requests_are_refused() {
    for bad in [
        "Requests from foreign web pages are refused.",
        "A web page of a foreign origin is refused, and anything but a GET needs the token.",
        "Volání z cizích webových stránek odmítá.",
        "| Cizí stránky se odmítají | věty |",
    ] {
        assert!(!sentences(bad, shuts_every_page_out).is_empty(), "{bad}");
    }
    for good in [
        "A request that names a foreign web page as its origin is refused.",
        "Požadavek, který uvádí cizí stránku, odmítne.",
    ] {
        assert!(sentences(good, shuts_every_page_out).is_empty(), "{good}");
    }
    assert_eq!(said(shuts_every_page_out), "");
}

fn words() -> Value {
    read(&root().join("site/i18n/site.toml")).parse().unwrap()
}

#[test]
fn the_promise_of_the_landing_names_its_exception() {
    let words = words();
    let topic = read(&root().join("site/i18n/topics/scoped-recon.toml"));
    let topic: Value = topic.parse().unwrap();
    let mut sections = topic["sections"].as_array().unwrap().iter();
    let beside = sections
        .find(|s| s["id"].as_str() == Some("beside"))
        .unwrap();
    for lang in ["en", "cs"] {
        let text = words["surfaces"]["lead"][lang].as_str().unwrap();
        assert!(text.contains("](topic:scoped-recon#beside)"), "{text}");
        // The note at the top speaks of our work. One that speaks of the program owes the exception too.
        let text = words["hero"]["note"][lang].as_str().unwrap();
        assert!(!text.contains("weapon"), "{text}");
        // The section rests on a test that runs such a script.
        let text = beside["text"][lang].as_str().unwrap();
        let test = "](test:weapon/invoke::a_script_of_yours_runs_without_an_engagement)";
        assert!(text.contains(test), "{lang}");
    }
    let readme = read(&root().join("README.md"));
    assert!(readme.contains("(docs/federation.md#limits)"));
}

/// No gate can tell whether a test shows a sentence; these two were cited for what they do not show.
#[test]
fn a_sentence_about_the_token_and_the_rate_cites_the_test_that_shows_it() {
    for (topic, link) in [
        ("exec-gate", "](test:weapon/live::tests::the_shell_needs_the_callers_token_and_a_closed_mode_refuses)"),
        ("local-arsenal", "](test:weapon-arsenal/catalog::tests::a_scan_names_only_what_was_permitted)"),
    ] {
        let text = read(&root().join(format!("site/i18n/topics/{topic}.toml")));
        assert_eq!(text.matches(link).count(), 2, "{topic}: both languages");
    }
}

#[test]
fn a_family_of_pages_has_one_name() {
    let words = words();
    let word = |group: &str, key: &str, lang: &str| {
        let text = &words[group][key];
        let text = text
            .get(lang)
            .or(text.get("same"))
            .unwrap_or_else(|| panic!("{group}.{key}"));
        text.as_str().unwrap().to_lowercase()
    };
    // The name of one member, and the stem that every other text about the family carries.
    for (group, lang, stem) in [
        ("usecases", "en", "use case"),
        ("usecases", "cs", "užití"),
        ("applications", "en", "application"),
        ("applications", "cs", "použití"),
        ("services", "en", "service"),
        ("services", "cs", "služb"),
    ] {
        for key in ["title", "one", "prev", "next"] {
            let text = word(group, key, lang);
            assert!(text.contains(stem), "{group}.{key}.{lang}: {text}");
        }
    }
    assert!(word("applications", "covers", "cs").contains("užití"));
    let named = &words["relations"]["composes"]["in"]["applications"]["cs"];
    assert_eq!(named.as_str(), Some("Použito v"));
    // A list of pages is named by its own title, so the menu does not name it a second time.
    let nav = words["nav"].as_array().unwrap().iter();
    let lists = nav.filter(|n| n["href"].as_str().unwrap().ends_with('/'));
    let typed: Vec<&Value> = lists.filter(|n| n.get("label").is_some()).collect();
    assert!(typed.is_empty(), "{typed:?}");
    for old in [
        "Working paper",
        "Odborný text\"",
        "asazeno v",
        "Další nasazení",
    ] {
        let text = read(&root().join("site/i18n/site.toml"));
        assert!(!text.contains(old), "{old}");
    }
}

#[test]
fn the_text_of_the_projects_counts_and_names_them_all() {
    let words = words();
    let tools = &words["tools"];
    let names: Vec<&str> = tools["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"]["same"].as_str().unwrap())
        .collect();
    let count = [
        ("en", ["Five", "Six", "Seven"]),
        ("cs", ["Pět", "Šest", "Sedm"]),
    ];
    for (lang, numbers) in count {
        let title = tools["title"][lang].as_str().unwrap();
        assert!(
            title.starts_with(numbers[names.len() - 5]),
            "{title}: {}",
            names.len()
        );
        let lead = tools["lead"][lang].as_str().unwrap();
        for name in &names {
            assert!(lead.contains(name), "{lang}: the lead leaves out {name}");
        }
    }
    // What stands in the drawing beside the projects is no project.
    let nodes = tools["nodes"].as_array().unwrap().iter();
    let twice: Vec<&Value> = nodes
        .filter(|n| {
            let label = n["label"]
                .get("same")
                .and_then(Value::as_str)
                .unwrap_or_default();
            names.contains(&label)
        })
        .collect();
    assert!(twice.is_empty(), "{twice:?}");
}
