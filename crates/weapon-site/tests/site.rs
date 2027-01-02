//! The projection and the gate, on a small site.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use weapon_site::suites::{Evidence, State, Test};
use weapon_site::{cases, check, model, project, run, topics};

const WORDS: &str = r##"
[ui]
start = { en = "Home page", cs = "Úvodní stránka" }
lang_name = { en = "English", cs = "Čeština" }
data_api = { en = "Routes.", cs = "Cesty." }
data_list = { en = "Found.", cs = "Nalezeno." }
footer_note = { en = "Only yours.", cs = "Jen vaše." }
explore = { en = "Explore", cs = "Prozkoumat" }
[meta]
title = { en = "weapon tools", cs = "weapon nástroje" }
description = { en = "What it is", cs = "Co to je" }
[[nav]]
href = "#a"
label = { en = "First", cs = "První" }
about = { en = "One", cs = "Jedna" }
[[footer]]
title = { en = "For programs", cs = "Pro programy" }
links = [
  { href = "api/", label = { en = "The API", cs = "Rozhraní" } },
  { href = "tests/", label = { en = "What was tested", cs = "Co je otestováno" } },
  { href = "/llms.txt", label = { en = "For models", cs = "Pro modely" } },
]
[[menus]]
id = "services"
[[menus]]
id = "applications"
[[menus]]
id = "use-cases"
[services]
title = { en = "Services", cs = "Služby" }
description = { en = "What we do", cs = "Co děláme" }
all = { en = "All services", cs = "Všechny služby" }
one = { en = "Service", cs = "Služba" }
contact.email = { same = "desk@example.org" }
contact.title = { en = "Contact", cs = "Kontakt" }
context = { en = "The problem", cs = "V čem je problém" }
supplies = { en = "What you bring", cs = "Co dodáte" }
deliverable = { en = "What you receive", cs = "Co dostanete" }
basis = { en = "The lawful basis", cs = "Právní základ" }
does_not_fit = { en = "Where it ends", cs = "Kde služba končí" }
[applications]
context = { en = "The context", cs = "Kontext" }
fits = { en = "Where weapon fits", cs = "Kam weapon patří" }
does_not_fit = { en = "Where it does not fit", cs = "Kam nepatří" }
[paper]
question = { en = "Research question", cs = "Výzkumná otázka" }
introduction = { en = "Introduction", cs = "Úvod" }
limits = { en = "Limitations and scope", cs = "Omezení a rozsah platnosti" }
conclusion = { en = "Conclusion", cs = "Závěr" }
cite = { en = "Cite this paper", cs = "Citovat tento text" }
connections = { en = "Where to check it", cs = "Kde si to ověřit" }
[labs.editor]
examples = { en = "Examples", cs = "Příklady" }
[code.langs]
sh = { same = "Shell" }
rhai = { same = "Rhai" }
[start]
lang = "sh"
code = "ls"
[[surfaces.tabs]]
lang = "rhai"
example = "examples/pipelines/a.rhai"
topic = "one"
title = { en = "Tile", cs = "Dlaždice" }
[[surfaces.tabs]]
lang = "sh"
code = "ls"
topic = "two"
title = { en = "Tile 2", cs = "Dlaždice 2" }
[topics]
title = { en = "Topics", cs = "Témata" }
description = { en = "All topics", cs = "Všechna témata" }
one = { en = "Topic", cs = "Téma" }
abstract = { en = "Abstract", cs = "Abstrakt" }
sources = { en = "In the source code", cs = "Ve zdrojovém kódu" }
references = { en = "References", cs = "Literatura" }
lab = { en = "Lab", cs = "Laboratoř" }
[tests]
title = { en = "Tested", cs = "Otestováno" }
one = { en = "Tests", cs = "Testy" }
description = { en = "Every test", cs = "Každý test" }
data = { en = "The results", cs = "Výsledky" }
[tests.counts]
left = { en = "{passed} passed, {left} not run", cs = "prošlo {passed}, nespuštěno {left}" }
[tests.counts.all]
one = { en = "{n} check", cs = "{n} kontrola" }
few = { en = "{n} checks", cs = "{n} kontroly" }
many = { en = "{n} checks", cs = "{n} kontrol" }
passed = { en = "all passed", cs = "všechny prošly" }
[tests.counts.tests]
one = { same = "{n} test" }
few = { en = "{n} tests", cs = "{n} testy" }
many = { en = "{n} tests", cs = "{n} testů" }
passed = { en = "all passed", cs = "všechny prošly" }
[tests.suites.proofs]
label = { en = "Proofs", cs = "Důkazy" }
about = { en = "Of a model", cs = "O modelu" }
[category]
recon = { en = "Looking", cs = "Hledání" }
triage = { en = "Sorting", cs = "Třídění" }
[status]
shipped = { en = "done", cs = "hotové" }
partial = { en = "half", cs = "napůl" }
[meaning]
recon = { en = "To look", cs = "Hledat" }
triage = { en = "To sort", cs = "Třídit" }
shipped = { en = "It is there", cs = "Je to tu" }
partial = { en = "Half is there", cs = "Půlka je tu" }
[list]
gone = ["old"]
title = { en = "All", cs = "Vše" }
description = { en = "Every one", cs = "Každá" }
kind = { en = "Kind", cs = "Druh" }
[api.fields]
id = { en = "The id", cs = "Jeho id" }
ports = { en = "Some", cs = "Nějaké" }
query = { en = "A part", cs = "Část" }
[danger]
low = { en = "low", cs = "nízké" }
[edges]
offense = { en = "attack", cs = "útok" }
default = { en = "flow", cs = "tok" }
surface = { en = "optional", cs = "volitelné" }
[relations]
more = { en = "Show the others", cs = "Zobrazit další" }
composes.out.use-cases = { en = "It composes", cs = "Skládá" }
composes.in.applications = { en = "Applied in", cs = "Nasazeno v" }
draws-on.out.applications = { en = "The method", cs = "Metoda" }
draws-on.in.services = { en = "As a service", cs = "Jako služba" }
served-by.out.services = { en = "We do this", cs = "Děláme to" }
served-by.in.use-cases = { en = "Cases like this", cs = "Takové případy" }
mentions.out.topics = { en = "Concepts", cs = "Pojmy" }
mentions.in.use-cases = { en = "Papers that use this", cs = "Studie, které to používají" }
[figure_edges]
offense = { en = "attack step", cs = "krok útoku" }
default = { en = "next", cs = "dál" }
[[tools.nodes]]
id = "x"
kind = "offense"
href = "https://example.org/"
label = { en = "tool", cs = "nástroj" }
[[tools.nodes]]
id = "from"
kind = "core"
href = "/llms.txt"
to = ["end"]
optional = ["end"]
scans = ["x"]
label = { en = "from", cs = "odkud" }
[[tools.nodes]]
id = "end"
kind = "core"
topic = "one"
label = { en = "to", cs = "kam" }
[[faq.items]]
q = { en = "Why?", cs = "Proč?" }
a = { en = "Because.", cs = "Protože." }
"##;

const ABOUT: &str = r#"
[kinds.script]
label = { en = "script", cs = "skript" }
about = { en = "A file", cs = "Soubor" }
[kinds.mcp_server]
label = { en = "server", cs = "obsluha" }
about = { en = "A process", cs = "Proces" }
[about]
run-sh = { en = "Runs it", cs = "Spustí to" }
peer = { en = "Another", cs = "Jiný" }
"#;

const WORKS: &str = "[book]\nby = \"A\"\nwork = \"B\"\nhref = \"https://example.org/\"";
const TOPIC: &str = r#"
lab = "guard"
sources = ["a.rs"]
title = { en = "First topic", cs = "První téma" }
about = { en = "On one", cs = "O jedné" }
abstract = { en = "Short [@book].", cs = "Krátce [@book]." }
[[sections]]
id = "s"
title = { en = "Start", cs = "Začátek" }
text = { en = "Text [held](test:proofs/a).", cs = "Věta [drží](test:proofs/a)." }
"#;

/// The line of TOPIC that holds its one text.
fn topic_text() -> &'static str {
    TOPIC.lines().last().unwrap()
}

const USE_CASE: &str = r#"
category = "recon"
audience = "dfir"
capabilities = []
services = ["vet"]
title = { en = "Do the job", cs = "Udělat práci" }
about = { en = "About the job here.", cs = "O práci tady." }
[situation]
en = "A host [@book]."
cs = "Hostitel [@book]."
[outcome]
en = "See [one](topic:one), [code](src:a.rs) and [proof](test:proofs/a)."
cs = "Viz [one](topic:one), [kód](src:a.rs) a [důkaz](test:proofs/a)."
[boundary]
en = "Recon only."
cs = "Jen recon."
[abstract]
en = "Short."
cs = "Krátce."
[[sections]]
id = "s"
title = { en = "First", cs = "První" }
[sections.text]
en = "Text [@book]."
cs = "Věta [@book]."
"#;

const USE_CASE2: &str = r#"
category = "triage"
audience = "blue-team"
capabilities = []
title = { en = "A later job", cs = "Pozdější práce" }
about = { en = "The second use case.", cs = "Druhý případ užití." }
[situation]
en = "Later [@book]."
cs = "Později [@book]."
[outcome]
en = "[Done](test:proofs/a)."
cs = "[Hotovo](test:proofs/a)."
[boundary]
en = "Bounded."
cs = "Ohraničené."
[abstract]
en = "Brief."
cs = "Stručně."
[[sections]]
id = "s"
title = { en = "Start", cs = "Začátek" }
[sections.text]
en = "More [@book]."
cs = "Více [@book]."
"#;

const APPLICATION: &str = r#"
use_cases = ["job", "later"]
title = { en = "Engagement", cs = "Nasazení akce" }
about = { en = "About the engagement.", cs = "O nasazení akce." }
[context]
en = "Context [@book]."
cs = "Kontext [@book]."
[fits]
en = "[Fits](test:proofs/a) here."
cs = "[Hodí](test:proofs/a) se sem."
[does_not_fit]
en = "No C2."
cs = "Žádné C2."
[abstract]
en = "Short."
cs = "Krátce."
[[sections]]
id = "s"
title = { en = "First", cs = "První" }
[sections.text]
en = "Works [@book]."
cs = "Funguje [@book]."
"#;

/// A use case or a service with everything the build asks of a paper: its own texts, then the apparatus.
fn paper(base: &str) -> String {
    let head = base.split("[[sections]]").next().unwrap();
    let (said, rekl) = ("word ".repeat(330), "slovo ".repeat(330));
    let cited: String = (0..8).map(|i| format!("[@w{i}] ")).collect();
    let first = ["[situation]", "context = "];
    let first = first.into_iter().find(|key| head.contains(key)).unwrap();
    let apparatus = "keywords = { en = \"scans\", cs = \"skeny\" }\n\
         question = { en = \"Which one?\", cs = \"Který?\" }\n\
         evidence = { en = \"The tests.\", cs = \"Testy.\" }\n\
         contributions = [{ en = \"One\", cs = \"Jedna\" }, { en = \"Two\", cs = \"Dvě\" }, \
         { en = \"See [eq:model]\", cs = \"Viz [eq:model]\" }]\n";
    let mut out = head.replacen(first, &format!("{apparatus}{first}"), 1);
    out = out.replace("en = \"Short.\"", &format!("en = \"{said}\""));
    out = out.replace("cs = \"Krátce.\"", &format!("cs = \"{rekl}\""));
    out = out.replace("en = \"Brief.\"", &format!("en = \"{said}\""));
    out = out.replace("cs = \"Stručně.\"", &format!("cs = \"{rekl}\""));
    for role in ["related", "model", "method", "evaluation", "discussion"] {
        let marks = match role {
            "related" => cited.as_str(),
            "model" => "[fig:model] [tab:method] [tab:evaluation]",
            _ => "",
        };
        out.push_str(&format!(
            "[[sections]]\nid = \"{role}\"\nrole = \"{role}\"\n\
             title = {{ en = \"Part {role}\", cs = \"Část {role}\" }}\n\
             text = {{ en = \"{marks} {said}\", cs = \"{marks} {rekl}\" }}\n"
        ));
        out.push_str(match role {
            "model" => {
                "formula = \"a = b\"\n[sections.figure]\n\
                 caption = { en = \"A flow [@w0]\", cs = \"Tok [@w0]\" }\n\
                 nodes = [{ id = \"a\", kind = \"core\", label = { en = \"from\", cs = \"odkud\" } }, \
                 { id = \"b\", kind = \"core\", label = { en = \"to\", cs = \"kam\" } }]\n\
                 edges = [[\"a\", \"b\", \"offense\"], [\"b\", \"a\"]]\n"
            }
            "method" | "evaluation" => {
                "table = { caption = { en = \"Facts\", cs = \"Fakta\" }, \
                 body = { en = \"| one |\", cs = \"| jedna |\" } }\n"
            }
            _ => "",
        });
    }
    out
}

/// The works of the topic, and those only the papers cite.
fn works() -> String {
    let more = (0..8).map(|i| {
        format!("\n[w{i}]\nby = \"W\"\nwork = \"W{i}\"\nhref = \"https://example.org/{i}\"")
    });
    std::iter::once(WORKS.to_string()).chain(more).collect()
}

const SERVICE: &str = r#"
applications = ["engage"]
title = { en = "Vetting", cs = "Prověrka" }
about = { en = "Who stands behind it.", cs = "Kdo za tím stojí." }
abstract = { en = "Short.", cs = "Krátce." }
context = { en = "A question.", cs = "Otázka." }
supplies = { en = "A name.", cs = "Jméno." }
deliverable = { en = "A file.", cs = "Spis." }
basis = { en = "A mandate.", cs = "Mandát." }
does_not_fit = { en = "Not a person.", cs = "Ne osobu." }
outcome = { en = "It holds.", cs = "Platí to." }
[[sections]]
id = "s"
title = { en = "First", cs = "První" }
text = { en = "Text.", cs = "Věta." }
"#;

fn caps() -> Value {
    json!([
        { "id": "peer", "name": "peer", "kind": "mcp_server", "danger": "low", "source": "stdio://peer" },
        { "id": "run-sh", "name": "run.sh", "kind": "script", "danger": "low",
          "source": "./scripts/run.sh",
          "invocation": { "program": "bash", "args": ["./scripts/run.sh"] } },
    ])
}

fn openapi() -> Value {
    json!({
        "openapi": "3.0.3",
        "x-mcp-tools": ["weapon_list", "weapon_scan"],
        "info": { "title": "weapon", "version": "0" },
        "paths": {
            "/invoke": { "post": { "summary": "Invoke a capability", "operationId": "invoke",
                "security": [{ "local": [] }],
                "requestBody": { "content": { "application/json": { "example": { "id": "a" }, "schema": {
                    "required": ["id"], "properties": { "id": { "type": "string" }, "more": {
                        "properties": { "ports": { "type": "array", "items": { "type": "string" } } } } } } } } } } },
            "/live": { "get": { "summary": "A socket", "x-requests": ["run"] } },
            "/editor": { "get": { "summary": "A page", "x-page": true } },
            "/capabilities": { "get": { "summary": "List capabilities", "operationId": "capabilities",
                "parameters": [{ "name": "query", "in": "query", "schema": { "type": "string" } }] } }
        }
    })
}

fn files(caps: &Value, about: &str) -> Result<BTreeMap<String, String>, String> {
    files_of(caps, about, WORDS)
}

fn files_of(caps: &Value, about: &str, words: &str) -> Result<BTreeMap<String, String>, String> {
    files_with(caps, about, words, &Evidence::default())
}

fn files_with(
    caps: &Value,
    about: &str,
    words: &str,
    evidence: &Evidence,
) -> Result<BTreeMap<String, String>, String> {
    files_in(caps, about, model::load(words).unwrap(), evidence)
}

fn files_in(
    caps: &Value,
    about: &str,
    words: model::Words,
    evidence: &Evidence,
) -> Result<BTreeMap<String, String>, String> {
    let about = model::load(about).unwrap();
    let more = TOPIC.replace("First topic", "Second topic");
    let one = format!("letter = {{ same = \"nonce\" }}\n{TOPIC}");
    let topics = [("one".into(), one), ("two".into(), more)];
    let topics = topics::load(WORKS, &topics).unwrap();
    let cases = cases::load(
        WORKS,
        &[
            ("job".into(), USE_CASE.into()),
            ("later".into(), USE_CASE2.into()),
        ],
        &[("engage".into(), APPLICATION.into())],
        &[("vet".into(), SERVICE.into())],
    )
    .unwrap();
    project::files(
        caps,
        &words,
        &about,
        &topics,
        &cases,
        &openapi(),
        evidence,
        "0123456789",
        "now",
    )
    .map(|f| f.into_iter().collect())
}

#[test]
fn the_page_of_the_rules_leads_to_each_test_or_to_its_file() {
    assert!(
        !files(&caps(), ABOUT)
            .unwrap()
            .contains_key("content/rules/_index.md"),
        "no rules, no page"
    );

    let mut words = model::load(WORDS).unwrap();
    for lang in &mut words.by_lang {
        lang["rules"] = json!({ "title": "Rules", "description": "What holds them", "all": [{
            "title": "One", "file": ".ai/one.v1.md", "tests": [
                { "file": "a.rs", "row": "tests/proofs/#a" }, { "file": "b.mjs", "row": null }] }] });
    }
    let files = files_in(&caps(), ABOUT, words, &Evidence::default()).unwrap();
    for (page, here) in [
        ("content/rules/_index.md", "/"),
        ("content/rules/_index.cs.md", "/cs/"),
    ] {
        let front: toml::Table = files[page].trim_matches(['+', '\n']).parse().unwrap();
        let rule = &front["extra"]["rules"][0];
        let blob =
            |file: &str| format!("https://github.com/korczis/weaponized/blob/0123456789/{file}");
        assert_eq!(rule["url"].as_str(), Some(blob(".ai/one.v1.md").as_str()));
        let [with, without] = &rule["tests"].as_array().unwrap()[..] else {
            unreachable!()
        };
        assert_eq!(
            with["url"].as_str(),
            Some(format!("{here}tests/proofs/#a").as_str())
        );
        assert_eq!(with["row"].as_bool(), Some(true));
        assert_eq!(without["url"].as_str(), Some(blob("b.mjs").as_str()));
        assert_eq!(without["row"].as_bool(), Some(false));
    }
}

#[test]
fn what_holds_a_capability_leads_to_its_place_in_the_language_of_the_page() {
    let mut words = model::load(WORDS).unwrap();
    for lang in &mut words.by_lang {
        lang["uses"] = json!({ "all": { "run-sh": {
            "state": "tested", "gates": [{ "id": "g" }], "files": [{ "file": ".githooks/pre-commit" }],
            "by": [{ "id": "peer" }], "rules": [{ "id": "r" }],
            "tests": [{ "path": "tests/gates/#a" }, { "file": "demo/e2e.sh" }] } } });
    }
    // A theorem of the way every capability shares.
    let shared = Test {
        suite: "proofs".into(),
        name: "allowed_iff".into(),
        about: "It holds.".into(),
        note: None,
        file: "lean/A.lean".into(),
        line: 7,
        run: ("lean".into(), "allowed_iff".into()),
        kind: State::Model,
        state: State::Model,
        took: None,
        why: None,
    };
    let evidence = Evidence {
        tests: vec![shared],
        ..Default::default()
    };
    let files = files_in(&caps(), ABOUT, words, &evidence).unwrap();
    let front: toml::Table = files["content/c/run-sh.cs.md"]
        .trim_matches(['+', '\n'])
        .parse()
        .unwrap();
    let extra = &front["extra"];
    let url = |kind: &str, at: usize| extra["uses"][kind][at]["url"].as_str().unwrap().to_string();
    let blob = |file: &str| format!("https://github.com/korczis/weaponized/blob/0123456789/{file}");
    assert_eq!(url("gates", 0), blob(".ai/repo/ci/gates.yaml"));
    assert_eq!(url("files", 0), blob(".githooks/pre-commit"));
    assert_eq!(url("by", 0), "/cs/c/peer/");
    assert_eq!(url("rules", 0), "/cs/rules/#r");
    assert_eq!(url("tests", 0), "/cs/tests/gates/#a");
    assert_eq!(url("tests", 1), blob("demo/e2e.sh"));
    assert!(url("way", 0).starts_with("/cs/tests/proofs/#"));
    assert!(extra["rhai"].to_string().contains("run-sh"));
    let told: Value = serde_json::from_str(&files["static/data/uses.json"]).unwrap();
    assert_eq!(told["run-sh"]["state"], "tested");
}

#[test]
fn every_capability_and_kind_gets_a_page_in_both_languages() {
    let files = files(&caps(), ABOUT).unwrap();
    for page in [
        "_index",
        "c/_index",
        "c/run-sh",
        "c/peer",
        "kind/script",
        "kind/mcp-server",
        "topics/_index",
        "topics/one",
        "topics/two",
        "api/_index",
        "services/_index",
        "services/vet",
    ] {
        assert!(files.contains_key(&format!("content/{page}.md")), "{page}");
        assert!(
            files.contains_key(&format!("content/{page}.cs.md")),
            "{page}.cs"
        );
    }
    let page = &files["content/c/run-sh.cs.md"];
    let front: toml::Table = page.trim_matches(['+', '\n']).parse().unwrap();
    assert_eq!(front["title"].as_str(), Some("run.sh (skript) · weapon"));
    assert_eq!(front["description"].as_str(), Some("Spustí to"));
    assert!(!front.contains_key("aliases"));
    assert!(files["content/c/run-sh.md"].contains("c/run-sh.html"));
    let list = &files["content/c/_index.md"];
    assert!(
        list.contains("\"c/old\"") && list.contains("\"c/old.html\""),
        "{list}"
    );
    assert!(files["content/c/_index.cs.md"].contains("\"cs/c/old\""));

    let cs: Value = serde_json::from_str(&files["data/cs.json"]).unwrap();
    assert_eq!(cs["nav"][0]["href"], "/cs/#a");
    assert_eq!(cs["short"], "01234567");
    assert_eq!(cs["items"][0]["runs"], "bash ./scripts/run.sh");
    assert_eq!(cs["items"][0]["file"], "scripts/run.sh");
    assert_eq!(cs["items"][1]["file"], "");
    let flow = &cs["graphs"]["tools"];
    assert_eq!(flow["data"]["nodes"][1]["href"], "/llms.txt");
    assert_eq!(flow["legend"][2]["label"], "volitelné");
    assert_eq!(flow["text"][1]["to"], json!(["kam", "nástroj", "kam"]));
    assert_eq!(flow["data"]["edges"][1]["kind"], "offense");
    let same: Vec<String> = serde_json::from_str(&files["data/same.json"]).unwrap();
    assert_eq!(
        same,
        [
            "Rhai",
            "Shell",
            "desk@example.org",
            "{n} test",
            "nonce",
            "peer"
        ]
    );
    let search: Value = serde_json::from_str(&files["static/data/search.cs.json"]).unwrap();
    let found = |url: &str| -> Vec<&Value> {
        let rows = search.as_array().unwrap().iter();
        rows.filter(|r| r["url"] == url).collect()
    };
    for url in ["/cs/api/", "/cs/services/#contact", "/cs/services/vet/"] {
        assert_eq!(found(url).len(), 1, "{url}: {search}");
    }
    assert_eq!(found("/cs/services/vet/")[0]["kind"], "Služba");
    // What the foot links to is found under the title of its column, and the API page only once.
    for (url, name) in [
        ("/cs/tests/", "Co je otestováno"),
        ("/llms.txt", "Pro modely"),
    ] {
        let row = json!({ "name": name, "about": "", "url": url, "kind": "Pro programy" });
        assert_eq!(found(url), [&row], "{search}");
    }
    assert_eq!(search.as_array().unwrap().len(), 15);
    assert_eq!(cs["surfaces"]["tabs"][0]["url"], "/cs/topics/one/");
    assert_eq!(flow["data"]["nodes"][2]["href"], "/cs/topics/one/");
    assert_eq!(cs["topics_list"][1]["lab"], "guard");
    let page = &files["content/topics/one.cs.md"];
    let front: toml::Table = page.trim_matches(['+', '\n']).parse().unwrap();
    let extra = &front["extra"];
    assert_eq!(extra["next"]["url"].as_str(), Some("/cs/topics/two/"));
    assert!(extra.get("prev").is_none());
    let ld = extra["jsonld"].as_str().unwrap();
    assert!(
        ld.contains("TechArticle") && ld.contains("\"citation\":[{"),
        "{ld}"
    );
    let llms = &files["static/llms.txt"];
    assert!(llms.contains("/cs/c/run-sh/): Spustí to"));
    for file in ["openapi.json", "data/capabilities.json"] {
        assert!(files.contains_key(format!("static/{file}").as_str()));
        let link = format!("- [{file}](https://weaponized.dev/{file}): ");
        assert_eq!(llms.matches(&link).count(), 2, "{llms}");
    }

    // The OpenAPI document is served verbatim, and the API page lists every operation by anchor.
    let spec: Value = serde_json::from_str(&files["static/openapi.json"]).unwrap();
    assert_eq!(spec["openapi"], "3.0.3");
    let shared: Value = serde_json::from_str(&files["data/en.json"]).unwrap();
    assert_eq!(shared["mcp_tools"], spec["x-mcp-tools"]);
    assert!(spec["paths"]["/invoke"].is_object());
    let ops = cs["api"]["ops"].as_array().unwrap();
    assert_eq!(ops.len(), 4);
    // Sorted by path: /capabilities (GET) first, /invoke (POST) after the page.
    assert_eq!(ops[0]["method"].as_str(), Some("GET"));
    assert_eq!(ops[0]["path"].as_str(), Some("/capabilities"));
    assert_eq!(ops[0]["anchor"].as_str(), Some("capabilities"));
    assert_eq!(ops[2]["method"].as_str(), Some("POST"));
    assert_eq!(ops[2]["anchor"].as_str(), Some("invoke"));
    assert_eq!(ops[2]["summary"].as_str(), Some("Invoke a capability"));
    let en: Value = serde_json::from_str(&files["data/en.json"]).unwrap();
    assert_eq!(en["api_url"], "/api/");
}

#[test]
fn a_claim_and_its_test_lead_to_each_other() {
    let test = |name: &str, state: State| Test {
        suite: "proofs".into(),
        name: name.into(),
        about: "It holds.".into(),
        note: None,
        file: "lean/A.lean".into(),
        line: 7,
        run: ("lean".into(), name.into()),
        kind: State::Model,
        state,
        took: Some("3s".into()),
        why: None,
    };
    let mut evidence = Evidence {
        tests: vec![test("a", State::Model), test("b", State::LeftOut)],
        known: Some("2026-12-30".into()),
        ..Evidence::default()
    };
    let of = |evidence: &Evidence| files_with(&caps(), ABOUT, WORDS, evidence);
    let files = of(&evidence).unwrap();
    let front =
        |path: &str| -> toml::Table { files[path].trim_matches(['+', '\n']).parse().unwrap() };
    // From the sentence to the row, in the language of the page.
    let topic = &front("content/topics/one.cs.md")["extra"]["topic"]["sections"][0];
    let url = "/cs/tests/proofs/#a";
    assert!(topic["text"].to_string().contains(url), "{topic}");
    assert_eq!(topic["rests"][0]["url"].as_str(), Some(url));
    assert_eq!(topic["rests"][0]["state"].as_str(), Some("model"));
    // From the row back to the sentence, and to the source at the commit.
    let page = front("content/tests/proofs.cs.md");
    let row = &page["extra"]["suite"]["tests"][0];
    let back = "/cs/topics/one/#s";
    assert_eq!(row["claims"][0]["url"].as_str(), Some(back));
    let source = row["source_url"].as_str().unwrap();
    assert!(
        source.ends_with("/blob/0123456789/lean/A.lean#L7"),
        "{source}"
    );
    assert_eq!(row["took"].as_str(), Some("3s"));
    let states = page["extra"]["states"].to_string();
    assert!(
        states.contains("model") && states.contains("left_out"),
        "{states}"
    );
    let all = front("content/tests/_index.md");
    assert_eq!(all["extra"]["tests"].as_array().unwrap().len(), 2);
    assert_eq!(all["extra"]["suites"][0]["count"].as_integer(), Some(2));
    // How it ended stands in words, for all together, on the card and on the page of the suite.
    let told = |lang: &str, evidence: &Evidence| {
        let files = of(evidence).unwrap();
        let read = |path: &str| -> Value {
            let page: toml::Table = files[path].trim_matches(['+', '\n']).parse().unwrap();
            json!(page["extra"])
        };
        let all = read(&format!("content/tests/_index{lang}.md"));
        let suite = read(&format!("content/tests/proofs{lang}.md"));
        assert_eq!(all["suites"][0]["ended"], suite["results"]["ended"]);
        [&all["results"], &suite["results"]].map(|r| r["ended"].as_str().unwrap().to_string())
    };
    let results = &all["extra"]["results"];
    assert_eq!(results["date"].as_str(), Some("2026-12-30"));
    assert_eq!(results["commit"].as_str(), Some("0123456"));
    let url = results["commit_url"].as_str().unwrap();
    assert!(url.ends_with("/commit/0123456789"), "{url}");
    let en = "2 checks, 1 passed, 1 not run";
    assert_eq!(told("", &evidence), [en, "2 tests, 1 passed, 1 not run"]);
    let cs = "prošlo 1, nespuštěno 1";
    assert_eq!(
        told(".cs", &evidence),
        [format!("2 kontroly, {cs}"), format!("2 testy, {cs}")]
    );
    let many = Evidence {
        tests: ["a", "b", "c", "d", "e"]
            .map(|n| test(n, State::Model))
            .into(),
        known: evidence.known.clone(),
        ..Evidence::default()
    };
    assert_eq!(
        told(".cs", &many),
        ["5 kontrol, všechny prošly", "5 testů, všechny prošly"]
    );
    let unknown = Evidence {
        tests: vec![test("a", State::Unknown)],
        ..Evidence::default()
    };
    assert_eq!(told(".cs", &unknown), ["1 kontrola", "1 test"]);
    // The same as data, in the search and for programs.
    let data: Value = serde_json::from_str(&files["static/data/tests.json"]).unwrap();
    assert_eq!(
        (&data["results"], &data["ran_on"], &data["commit"]),
        (&json!(true), &json!("2026-12-30"), &json!("0123456789"))
    );
    assert_eq!(
        data["suites"][0]["tests"][0]["claims"]
            .as_array()
            .unwrap()
            .len(),
        // The section of both topics, the text and the conclusion of the case, and the application.
        5
    );
    assert!(files["static/data/search.en.json"].contains("/tests/proofs/"));
    assert!(files["static/llms.txt"].contains("/data/tests.json"));
    assert!(files["static/data/build.json"].contains("\"results\":true"));
    // A suite has to say what it is.
    evidence.tests[1].suite = "experiments".into();
    let said = of(&evidence).unwrap_err();
    assert!(said.contains("[tests.suites] lacks experiments"), "{said}");
}

/// The owner's order of 2026-12-30, in docs/register.md: the top of the home page speaks of the
/// trouble we take on. The tools have their own section below it.
#[test]
fn the_top_of_the_home_page_names_no_tool() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../site/i18n/site.toml");
    let words: toml::Value = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut tools: Vec<String> = ["scanner", "radio", "script", "skener", "rádio", "skript"]
        .map(String::from)
        .to_vec();
    for item in words["tools"]["items"].as_array().unwrap() {
        let name = item["name"]["same"].as_str().unwrap().to_lowercase();
        if name != "weapon" {
            tools.push(name);
        }
    }
    assert!(tools.len() > 6, "the tools of the page are read: {tools:?}");
    for (section, key) in [
        ("hero", "badge"),
        ("hero", "title"),
        ("hero", "lead"),
        ("hero", "note"),
        ("meta", "title"),
        ("meta", "description"),
        ("meta", "og_alt"),
    ] {
        for lang in ["en", "cs"] {
            let text = words[section][key][lang].as_str().unwrap().to_lowercase();
            let named: Vec<_> = tools.iter().filter(|t| text.contains(*t)).collect();
            assert!(named.is_empty(), "{section}.{key}.{lang} names {named:?}");
        }
    }
}

/// The trouble the owner named on 2026-12-27, discretion and the mandate stand together at the top
/// of the home page, in both languages: rule project.home-page-speaks-for-the-cell.
#[test]
fn the_top_of_the_home_page_names_the_trouble_and_the_mandate() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../site/i18n/site.toml");
    let words: toml::Value = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for (key, lang, wanted) in [
        ("title", "en", ["we don’t ask", "we don’t talk"].as_slice()),
        ("title", "cs", &["neptáme se", "nemluvíme o tom"]),
        (
            "lead",
            "en",
            &[
                "others will not",
                "identity theft",
                "ransomware",
                "extortion",
                "signed mandate",
                "between us",
            ],
        ),
        (
            "lead",
            "cs",
            &[
                "jiní řešit nechtějí",
                "krádež identity",
                "ransomware",
                "vydírání",
                "podepsaný mandát",
                "mezi námi",
            ],
        ),
        ("note", "en", &["legal", "agreed in writing"]),
        ("note", "cs", &["legální", "písemně dohodnuté"]),
    ] {
        let text = words["hero"][key][lang].as_str().unwrap().to_lowercase();
        for part in wanted {
            assert!(
                text.contains(part),
                "hero.{key}.{lang} does not say {part:?}"
            );
        }
    }
}

#[test]
fn a_menu_of_the_navbar_is_its_family_of_pages() {
    let files = files(&caps(), ABOUT).unwrap();
    let cs: Value = serde_json::from_str(&files["data/cs.json"]).unwrap();
    let menus = cs["menus"].as_array().unwrap();
    let services = json!({
        "id": "services", "label": "Služby", "all": "Všechny služby", "url": "/cs/services/",
        "items": [{ "title": "Prověrka", "about": "Kdo za tím stojí.",
                    "url": "/cs/services/vet/" }],
    });
    assert_eq!(menus[0], services);
    assert_eq!(menus[1]["items"][0]["url"], "/cs/applications/engage/");
    assert_eq!(menus[2]["items"].as_array().unwrap().len(), 2);
    // A service says so to a search engine; an application stays a paper.
    assert!(files["content/services/vet.md"].contains(r#""@type":"Service""#));
    assert!(files["content/services/vet.md"].contains(r#""email":"desk@example.org""#));
    assert!(files["content/applications/engage.md"].contains("ScholarlyArticle"));
    assert!(files["static/llms.txt"].contains("[Vetting](https://weaponized.dev/services/vet/)"));

    let wrong = WORDS.replace("id = \"use-cases\"", "id = \"ghosts\"");
    let said = files_of(&caps(), ABOUT, &wrong).unwrap_err();
    assert!(said.contains("`ghosts` is no family of pages"), "{said}");
}

/// A case names the services it belongs to; the service's side of the link is derived.
#[test]
fn a_case_and_its_service_lead_to_each_other() {
    let files = files(&caps(), ABOUT).unwrap();
    let front = |page: &str| -> toml::Value {
        let page = &files[&format!("content/{page}")];
        toml::from_str(page.trim_matches(['+', '\n'])).unwrap()
    };
    let case = front("use-cases/job.cs.md");
    let service = front("services/vet.cs.md");
    let around = |page: &toml::Value, own: &str| -> Vec<String> {
        let groups = page["extra"][own]["around"].as_array().unwrap();
        let told = groups.iter().flat_map(|g| {
            let word = |v: &toml::Value| v.as_str().unwrap().to_string();
            let label = word(&g["label"]);
            let items = g["items"].as_array().unwrap().iter();
            items.map(move |i| format!("{label}: {} {}", word(&i["title"]), word(&i["url"])))
        });
        told.collect()
    };
    // Each relation is written on one side and read on both, a link in a text as well.
    assert_eq!(
        around(&case, "item"),
        [
            "Nasazeno v: Nasazení akce /cs/applications/engage/",
            "Děláme to: Prověrka /cs/services/vet/",
            "Pojmy: První téma /cs/topics/one/",
        ]
    );
    assert_eq!(
        around(&service, "item"),
        [
            "Metoda: Nasazení akce /cs/applications/engage/",
            "Takové případy: Udělat práci /cs/use-cases/job/",
        ]
    );
    let topic = front("topics/one.cs.md");
    let back = "Studie, které to používají: Udělat práci /cs/use-cases/job/";
    assert_eq!(around(&topic, "topic"), [back]);
    let later = front("use-cases/later.md");
    assert_eq!(
        around(&later, "item"),
        ["Applied in: Engagement /applications/engage/"]
    );
}

#[test]
fn a_relation_without_its_words_and_a_case_that_nothing_composes_are_refused() {
    let words = WORDS.replace("draws-on.in.services", "draws-on.in.topics");
    let said = files_of(&caps(), ABOUT, &words).unwrap_err();
    let why = "[relations.draws-on.in] lacks services (en and cs)";
    assert!(said.contains(why), "{said}");
    let topics = topics::load(WORKS, &[("one".into(), TOPIC.into())]).unwrap();
    let words = WORDS.replace("topic = \"two\"", "topic = \"one\"");
    let alone = [("job".into(), USE_CASE.replace("services = [\"vet\"]\n", ""))];
    let cases = cases::load(WORKS, &alone, &[], &[]).unwrap();
    let said = project::files(
        &caps(),
        &model::load(&words).unwrap(),
        &model::load(ABOUT).unwrap(),
        &topics,
        &cases,
        &openapi(),
        &Evidence::default(),
        "0123456789",
        "now",
    )
    .unwrap_err();
    assert_eq!(said, "use-cases/job: no application composes it");
}

#[test]
fn a_name_and_a_mark_stand_in_one_place() {
    let shared = |words: &str| -> Value {
        serde_json::from_str(&files_of(&caps(), ABOUT, words).unwrap()["data/cs.json"]).unwrap()
    };
    // A list is named by its own title, the projects by their items, in the menu and in the drawing.
    let nav = "[[menus]]\nid = \"services\"";
    let more = format!(
        "[[nav]]\nhref = \"services/\"\nabout = {{ en = \"What\", cs = \"Co\" }}\n\
         [[nav]]\nhref = \"#tools\"\nlabel = {{ en = \"Tools\", cs = \"Nástroje\" }}\n{nav}"
    );
    let items = "[[tools.items]]\nhref = \"https://example.org/a\"\ntopic = \"one\"\nkind = \"core\"\n\
        later = [\"b\"]\nname = { same = \"a\" }\n[[tools.items]]\nhref = \"https://example.org/b\"\n\
        kind = \"peer\"\nname = { same = \"b\" }\n[[tools.nodes]]\nid = \"x\"";
    let words = WORDS
        .replace(nav, &more)
        .replace("[[tools.nodes]]\nid = \"x\"", items)
        .replace(
            "[edges]\n",
            "[edges]\npeer = { en = \"not yet\", cs = \"zatím ne\" }\n",
        )
        .replace("[ui]\n", "[ui]\nand = { en = \"and\", cs = \"a\" }\n");
    let words = format!("{words}\n[[usecases.bands]]\ncode = \"triage\"\n");
    let cs = shared(&words);
    assert_eq!(cs["nav"][1]["label"], "Služby");
    assert_eq!(cs["nav"][2]["about"], "a a b");
    let flow = &cs["graphs"]["tools"];
    let node = |id: &str| {
        let nodes = flow["data"]["nodes"].as_array().unwrap();
        nodes.iter().find(|n| n["id"] == id).unwrap().clone()
    };
    assert_eq!(node("a")["href"], "https://example.org/a");
    assert_eq!(node("b")["role"], "peer");
    let legend = flow["legend"].as_array().unwrap();
    assert!(legend.contains(&json!({ "kind": "peer", "label": "zatím ne" })));
    // Each mark of the lists has its meaning, once; a shade is explained by its own panel.
    let marks = cs["marks"].as_array().unwrap();
    assert!(marks.iter().all(|mark| mark["label"] != "Třídění"));
    assert!(marks.contains(&json!({ "group": "category", "label": "Hledání", "about": "Hledat" })));
    for (from, to, why) in [
        (
            "href = \"services/\"\n",
            "href = \"services/\"\nlabel = { en = \"Our\", cs = \"Naše\" }\n",
            "its name stands in [services] title",
        ),
        (
            "about = { en = \"What\", cs = \"Co\" }\n",
            "",
            "[[nav]] services/: no about",
        ),
        (
            "recon = { en = \"To look\", cs = \"Hledat\" }\n",
            "",
            "[meaning] lacks recon",
        ),
    ] {
        let wrong = words.replace(from, to);
        assert_ne!(wrong, words, "{from}");
        let said = files_of(&caps(), ABOUT, &wrong).unwrap_err();
        assert!(said.contains(why), "{said}");
    }
}

#[test]
fn a_text_of_the_site_links_a_topic_and_its_section() {
    let words = WORDS.replace(
        "{ en = \"Because.\", cs = \"Protože.\" }",
        "{ en = \"See [it](topic:one#a) or [all](topic:two).\", cs = \"Viz [to](topic:one#a).\" }",
    );
    let of = |lang: &str| -> Value {
        let files = files_of(&caps(), ABOUT, &words).unwrap();
        serde_json::from_str(&files[&format!("data/{lang}.json")]).unwrap()
    };
    let told = "See [it](/topics/one/#a) or [all](/topics/two/).";
    assert_eq!(of("en")["faq"]["items"][0]["a"], told);
    assert_eq!(
        of("cs")["faq"]["items"][0]["a"],
        "Viz [to](/cs/topics/one/#a)."
    );
}

#[test]
fn an_operation_tells_what_it_takes() {
    let files = files(&caps(), ABOUT).unwrap();
    let cs: Value = serde_json::from_str(&files["data/cs.json"]).unwrap();
    let ops = cs["api"]["ops"].as_array().unwrap();
    let op = |path: &str| ops.iter().find(|o| o["path"] == path).unwrap();
    let invoke = op("/invoke");
    assert_eq!(
        (&invoke["token"], &invoke["how"]),
        (&json!(true), &json!("call"))
    );
    assert_eq!(invoke["example"], json!({ "id": "a" }));
    assert_eq!(invoke["tool"], Value::Null);
    let rows = |op: &Value| -> Vec<String> {
        let all = op["inputs"].as_array().unwrap().iter();
        all.map(|i| {
            format!(
                "{} {} {} {}",
                i["name"], i["type"], i["required"], i["about"]
            )
        })
        .collect()
    };
    let wanted = [
        r#""id" "string" true "Jeho id""#,
        r#""more.ports" "string[]" false "Nějaké""#,
    ];
    assert_eq!(rows(invoke), wanted);
    assert_eq!(
        rows(op("/capabilities")),
        [r#""query" "string" false "Část""#]
    );
    assert_eq!(op("/capabilities")["token"], false);
    assert_eq!(op("/live")["how"], "socket");
    assert_eq!(op("/editor")["how"], "page");
    let less = WORDS.replace("ports = ", "doors = ");
    let said = files_of(&caps(), ABOUT, &less).unwrap_err();
    assert!(
        said.contains("[api.fields] lacks ports of /invoke"),
        "{said}"
    );
}

#[test]
fn a_capability_without_words_and_words_without_a_capability_are_refused() {
    assert!(files(&json!([]), ABOUT)
        .unwrap_err()
        .contains("no capability"));
    let more = json!([{ "id": "new", "name": "new", "kind": "plugin" }]);
    let said = files(&more, ABOUT).unwrap_err();
    for why in [
        "[about] lacks new",
        "[kinds] lacks plugin",
        "[about] explains run-sh",
    ] {
        assert!(said.contains(why), "{said}");
    }
}

const TEXT: &str = "a description that is long enough to be read by a search engine";

fn page(lang: &str, path: &str, said: &str, links: &str) -> String {
    let bare = path.strip_prefix("cs/").unwrap_or(path);
    let base = "https://weaponized.dev/";
    format!(
        r##"<html lang="{lang}"><head><title>T {said}</title>
<meta name="viewport" content="w"><meta name="description" content="{lang} {TEXT}">
<link rel="canonical" href="{base}{path}"><link rel="alternate" hreflang="en" href="{base}{bare}">
<link rel="alternate" hreflang="cs" href="{base}cs/{bare}">
<link rel="alternate" hreflang="x-default" href="{base}{bare}">
<meta property="og:title" content="T {said}"><meta property="og:description" content="d">
<meta property="og:url" content="{base}{path}"><meta property="og:image" content="i">
<meta property="og:locale" content="{lang}_X"><meta name="twitter:card" content="c">
<script type="application/ld+json">{{"@graph":[{{"inLanguage":"{lang}"}}]}}</script></head>
<body><h1 id="main">{said}</h1><a href="#main">{said} top</a>{links}<code>same code</code>
<b translate="no">same name</b><i>MCP</i><hr><p lang="de">Hallo dort</p></b></body></html>"##
    )
}

fn built() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut map = String::new();
    for (lang, prefix, word) in [("en", "", "Hello"), ("cs", "cs/", "Ahoj")] {
        let twin = if lang == "en" { "cs/" } else { "" };
        let other = if lang == "en" { "cs" } else { "en" };
        let links = format!(
            "<a href=\"/{prefix}c/?q=1#main\">{word} c</a><a href=\"https://example.org\">{word} x</a>\
             <a hreflang=\"{other}\" href=\"/{twin}\">{word} l</a><a href=\"/llms.txt\">{word} t</a>"
        );
        out.insert(
            format!("{prefix}index.html"),
            page(lang, prefix, word, &links),
        );
        let at = format!("{prefix}c/");
        out.insert(format!("{at}index.html"), page(lang, &at, word, ""));
        for p in [prefix, &at] {
            map.push_str(&format!("<loc>https://weaponized.dev/{p}</loc>"));
        }
    }
    out.insert("sitemap.xml".into(), map);
    out.insert(
        "404.html".into(),
        "<html lang=\"en\"><a href=\"/cs/\">x</a>".into(),
    );
    out.insert(
        "c/old.html".into(),
        "<meta http-equiv=\"refresh\" content=\"0\">".into(),
    );
    for file in [
        "robots.txt",
        "llms.txt",
        "assets/og.png",
        "assets/og-cs.png",
        "data/build.json",
        "data/capabilities.json",
        "data/tests.json",
    ] {
        out.insert(file.into(), String::new());
    }
    out
}

#[test]
fn a_whole_site_passes() {
    assert_eq!(
        check::faults(&built(), &["MCP".into()]),
        Vec::<String>::new()
    );
}

#[test]
fn each_fault_is_refused() {
    let edit = |file: &str, from: &str, to: &str| {
        let mut site = built();
        let text = site[file].replace(from, to);
        assert_ne!(text, site[file], "{from} is not in {file}");
        site.insert(file.into(), text);
        check::faults(&site, &["MCP".into()]).join("\n")
    };
    let cs = "cs/index.html";
    // A number with its unit reads alike in both languages and is no text left untranslated.
    let mut site = built();
    for file in ["index.html", cs] {
        let text = site[file].replace("</h1>", "</h1><p>15 min</p>");
        assert_ne!(text, site[file]);
        site.insert(file.into(), text);
    }
    let found = check::faults(&site, &["MCP".into()]).join("\n");
    assert!(!found.contains("15 min"), "{found}");
    // The text below a graph joins names; one that is no name is still found.
    for (joined, faulty) in [("MCP, MCP", false), ("MCP, Hello", true)] {
        let mut site = built();
        for file in ["index.html", cs] {
            let text = site[file].replace("</h1>", &format!("</h1><p>{joined}</p>"));
            site.insert(file.into(), text);
        }
        let found = check::faults(&site, &["MCP".into()]).join("\n");
        assert_eq!(found.contains(joined), faulty, "{found}");
    }
    for (file, from, to, why) in [
        (
            cs,
            "Ahoj top",
            "Hello top",
            "same text in both languages: “Hello top”",
        ),
        (cs, "<i>", "<i title=\"Shared words\">", ""),
        (
            cs,
            "<i>",
            "<section id=\"one\"></section><ul data-contents><li><a href=\"#one\">1</a></li></ul><i>",
            "",
        ),
        (
            cs,
            "<i>",
            "<section id=\"one\"></section><section id=\"two\"></section>\
             <ul data-contents><li><a href=\"#one\">1</a></li></ul><i>",
            "cs/index.html: the contents name one, the page has one, two",
        ),
        (cs, "lang=\"cs\"", "lang=\"en\"", "html lang"),
        (cs, "<h1", "<h2", "exactly one h1"),
        (
            cs,
            "<title>T Ahoj</title>",
            "<title></title>",
            "title is empty",
        ),
        (cs, TEXT, "short", "description is not 50"),
        (cs, "viewport", "none", "no viewport"),
        (cs, "rel=\"canonical\"", "rel=\"none\"", "canonical"),
        (
            cs,
            "hreflang=\"en\" href=\"https",
            "hreflang=\"fr\" href=\"https",
            "hreflang does not",
        ),
        (cs, "x-default", "none", "x-default"),
        (cs, "og:title", "none", "og:title"),
        (cs, "og:url", "none", "og:url"),
        (cs, "cs_X", "en_X", "og:locale"),
        (cs, "og:image", "none", "no og:image"),
        (cs, "inLanguage\":\"cs", "inLanguage\":\"en", "JSON-LD"),
        (cs, "@graph", "\"", "JSON-LD"),
        (cs, "llms.txt", "gone.txt", "leads nowhere"),
        (cs, "#main\">Ahoj c", "#gone\">Ahoj c", "names no element"),
        (
            cs,
            "href=\"#main\"",
            "href=\"#gone\"",
            "#gone names no element",
        ),
        (
            cs,
            "https://example.org",
            "http://example.org",
            "neither https, a mailbox nor",
        ),
        (
            cs,
            "hreflang=\"en\" href=\"/",
            "href=\"/",
            "without hreflang",
        ),
        (
            cs,
            "/cs/c/?q=1",
            "/cs/",
            "no page of its language links to it",
        ),
        (
            cs,
            "Ahoj x</a>",
            "<b>Ahoj</b> c</a>",
            "“ahoj c” is the text of links to https://example.org and https://weaponized.dev",
        ),
        (
            cs,
            "Ahoj x</a>",
            "<img alt=\"Ahoj c\"></a>",
            "“ahoj c” is the text",
        ),
        (
            cs,
            "<a href=\"https://example.org\">",
            "<a aria-label=\"Ahoj c\" href=\"https://example.org\">",
            "“ahoj c” is the text",
        ),
        (cs, "Ahoj x</a>", "Ahoj top, jiná</a>", ""),
        (cs, "<i>MCP", "<i>5 s", "a number, an address"),
        (cs, "<i>MCP", "<i>`MCP`", "a backtick is shown"),
        (cs, "<i>MCP", "<table></table><i>MCP", "a table outside"),
        (
            "sitemap.xml",
            "weaponized.dev/cs/c/",
            "weaponized.dev/",
            "not in sitemap.xml",
        ),
    ] {
        let said = edit(file, from, to);
        assert!(said.contains(why), "{from}: {said}");
        assert!(!why.is_empty() || said.is_empty(), "{from}: {said}");
    }
    let mut site = built();
    site.remove("cs/c/index.html");
    site.remove("robots.txt");
    let said = check::faults(&site, &["MCP".into()]).join("\n");
    assert!(said.contains("c/index.html: no page in `cs`") && said.contains("robots.txt: missing"));
    assert!(check::faults(&built(), &[]).join("\n").contains("“MCP”"));
}

fn temp(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("weapon-site-{name}-{}", std::process::id()));
    let dir = root.join("site");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("lean/Weapon")).unwrap();
    std::fs::write(
        root.join("lean/Weapon/Basic.lean"),
        "theorem a : 1 = 1 := rfl\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("examples/pipelines")).unwrap();
    std::fs::write(root.join("examples/pipelines/a.rhai"), "list()\n").unwrap();
    std::fs::create_dir_all(dir.join("i18n/topics")).unwrap();
    std::fs::write(dir.join("i18n/topics/one.toml"), TOPIC).unwrap();
    std::fs::write(dir.join("i18n/topics/two.toml"), TOPIC).unwrap();
    std::fs::write(dir.join("i18n/topics/notes.txt"), "not a topic").unwrap();
    std::fs::create_dir_all(dir.join("i18n/use-cases")).unwrap();
    std::fs::write(dir.join("i18n/use-cases/job.toml"), paper(USE_CASE)).unwrap();
    std::fs::write(dir.join("i18n/use-cases/later.toml"), paper(USE_CASE2)).unwrap();
    std::fs::create_dir_all(dir.join("i18n/applications")).unwrap();
    std::fs::write(dir.join("i18n/applications/engage.toml"), APPLICATION).unwrap();
    std::fs::create_dir_all(dir.join("i18n/services")).unwrap();
    std::fs::write(dir.join("i18n/services/vet.toml"), paper(SERVICE)).unwrap();
    std::fs::write(dir.join("i18n/references.toml"), works()).unwrap();
    std::fs::write(dir.join("i18n/site.toml"), WORDS).unwrap();
    std::fs::write(dir.join("i18n/capabilities.toml"), ABOUT).unwrap();
    std::fs::write(dir.join("caps.json"), caps().to_string()).unwrap();
    std::fs::write(dir.join("openapi.json"), openapi().to_string()).unwrap();
    dir
}

/// The registers of a service stand in the pack of its cases alone, and the page draws and lists them.
#[test]
fn a_service_shows_the_registers_of_its_pack() {
    let dir = temp("registers");
    let [caps, spec] = ["caps.json", "openapi.json"].map(|f| dir.join(f));
    let logs = dir.join("evidence");
    let evidence = logs.to_str().unwrap();
    let data = || {
        let paths = [&caps, &dir, &spec].map(|p| p.to_str().unwrap());
        run(&["data", paths[0], paths[1], "abc", "now", paths[2], evidence])
    };
    let words = "[services.registers]\ntitle = { en = \"Sources\", cs = \"Zdroje\" }\n";
    std::fs::write(dir.join("i18n/site.toml"), format!("{WORDS}\n{words}")).unwrap();
    let vet = dir.join("i18n/services/vet.toml");
    std::fs::write(&vet, format!("pack = \"vet\"\n{}", paper(SERVICE))).unwrap();
    assert!(data().unwrap_err().contains("packs/vet.toml"));
    let packs = dir.join("../crates/weapon-cases/packs");
    std::fs::create_dir_all(&packs).unwrap();
    let pack = packs.join("vet.toml");
    std::fs::write(&pack, "=").unwrap();
    assert!(data().unwrap_err().contains("vet.toml: "));
    std::fs::write(&pack, "id = \"vet\"\n").unwrap();
    assert!(data().unwrap_err().contains("it names no register"));
    let register = |id: &str, access: &str, more: &str| {
        format!(
            "[[register]]\nid = \"{id}\"\naccess = \"{access}\"\nleast = 2\n{more}\n\
             name = {{ en = \"The {id}\", cs = \"Zdroj {id}\" }}\n"
        )
    };
    let all = [
        register("people", "person", ""),
        register("courts", "anyone", "after = [\"people\"]"),
        register("crimes", "shown", "optional = true"),
    ];
    std::fs::write(&pack, all.concat()).unwrap();
    data().unwrap();
    let page = std::fs::read_to_string(dir.join("content/services/vet.cs.md")).unwrap();
    let front: toml::Table = page.trim_matches(['+', '\n']).parse().unwrap();
    let item = json!(front["extra"]["item"]);
    assert_eq!(item["registers"][1]["name"], "Zdroj courts");
    assert_eq!(item["registers"][1]["after"], json!(["people"]));
    let graph = item["register_graph"].to_string();
    for drawn in ["#register-people", "Zdroj crimes"] {
        assert!(graph.contains(drawn), "{drawn}: {graph}");
    }
    // A service that is no TOML is told as every other article, by its name.
    std::fs::write(&vet, "=").unwrap();
    assert!(data().unwrap_err().contains("vet"));
}

#[test]
fn the_commands_write_the_data_and_judge_the_build() {
    let dir = temp("run");
    let (site, caps) = (dir.to_str().unwrap(), dir.join("caps.json"));
    // What each article lacks, for the gate: the papers only connections, the others the bar too.
    let said: Value = serde_json::from_str(&run(&["papers", site]).unwrap()).unwrap();
    let lacks = |check: &str| -> Vec<&str> {
        let of = said
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["check"] == check);
        of.map(|f| f["finding"].as_str().unwrap()).collect()
    };
    assert_eq!(
        lacks("paper"),
        ["applications/engage", "topics/one", "topics/two"]
    );
    assert!(lacks("connections").contains(&"services/vet: benchmarks"));
    assert!(!lacks("connections").contains(&"use-cases/job: theorems"));
    std::fs::write(dir.join("i18n/site.toml"), "=").unwrap();
    let why = run(&["papers", site]).unwrap_err();
    assert!(why.starts_with("i18n/site.toml: "), "{why}");
    std::fs::write(dir.join("i18n/site.toml"), WORDS).unwrap();
    let spec = dir.join("openapi.json");
    let evidence = dir.join("evidence");
    let data = [
        "data",
        caps.to_str().unwrap(),
        site,
        "abc",
        "now",
        spec.to_str().unwrap(),
        evidence.to_str().unwrap(),
    ];
    assert!(run(&data).unwrap().starts_with("site data: "));
    // Without logs the build says that it has no results; where they are demanded, it stops.
    let build = || std::fs::read_to_string(dir.join("static/data/build.json")).unwrap();
    assert!(build().contains("\"results\":false"), "{}", build());
    let demanded = [data.as_slice(), &["demanded"]].concat();
    let said = run(&demanded).unwrap_err();
    assert!(said.contains("no site without its results"), "{said}");
    let said = run(&[data.as_slice(), &["perhaps"]].concat()).unwrap_err();
    assert!(said.contains("usage"), "{said}");
    // A sentence that rests on a test which is gone stops it too.
    let lean = dir.join("../lean/Weapon/Basic.lean");
    std::fs::write(&lean, "theorem b : 1 = 1 := rfl\n").unwrap();
    let said = run(&data).unwrap_err();
    assert!(
        said.contains("topics/one: no suite holds the test `proofs/a`"),
        "{said}"
    );
    std::fs::write(&lean, "theorem a : 1 = 1 := rfl\n").unwrap();
    std::fs::write(&spec, "{}").unwrap();
    assert!(run(&data).unwrap_err().contains("no paths object"));
    std::fs::write(&spec, openapi().to_string()).unwrap();
    std::fs::write(dir.join("content/stale.md"), "").unwrap();
    run(&data).unwrap();
    // The page of a use case is a paper: its figure is drawn from its words, its floats are
    // numbered in its language, and it says how to cite it.
    let page = std::fs::read_to_string(dir.join("content/use-cases/job.cs.md")).unwrap();
    let front: toml::Table = page.trim_matches(['+', '\n']).parse().unwrap();
    let job = &front["extra"]["item"];
    let model = &job["sections"][1];
    assert!(model["text"][0]["text"]
        .as_str()
        .unwrap()
        .contains("[Obr. 1](#fig-model) [tab. 1]"));
    let graph = &model["figure"]["graph"];
    assert_eq!(graph["legend"][0]["label"].as_str(), Some("krok útoku"));
    assert_eq!(graph["text"][1]["to"][0].as_str(), Some("odkud"));
    assert!(model["figure"]["caption"]
        .as_str()
        .unwrap()
        .contains("(#ref-"));
    assert_eq!(
        job["contributions"][2].as_str(),
        Some("Viz [rov. 1](#eq-model)")
    );
    assert!(job["bibtex"]["code"]
        .as_str()
        .unwrap()
        .contains("Revision abc"));
    assert!(front["extra"]["jsonld"]
        .as_str()
        .unwrap()
        .contains("ScholarlyArticle"));
    // A page that is no paper, and a work nothing cites, stop the build.
    std::fs::write(dir.join("i18n/use-cases/job.toml"), USE_CASE).unwrap();
    std::fs::write(
        dir.join("i18n/references.toml"),
        works() + "\n[lost]\nby = \"L\"\nwork = \"L\"\nhref = \"https://example.org/l\"",
    )
    .unwrap();
    let said = run(&data).unwrap_err();
    assert!(said.contains("nothing cites lost"), "{said}");
    assert!(
        said.contains("job (en): no section has the role `method`"),
        "{said}"
    );
    std::fs::write(dir.join("i18n/use-cases/job.toml"), paper(USE_CASE)).unwrap();
    std::fs::write(dir.join("i18n/references.toml"), works()).unwrap();
    assert!(
        !dir.join("content/stale.md").exists(),
        "a page of a gone capability stays"
    );
    assert!(run(&["check", site]).unwrap_err().contains("public"));

    std::fs::write(dir.join("data/same.json"), "[\"MCP\"]").unwrap();
    for (path, text) in built() {
        let path = dir.join("public").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    run(&["set", site]).unwrap();
    assert!(run(&["check", site]).unwrap().contains("4 pages"));
    std::fs::remove_file(dir.join("public/llms.txt")).unwrap();
    assert!(run(&["check", site])
        .unwrap_err()
        .contains("llms.txt: missing"));
    std::fs::write(dir.join("data/same.json"), "no").unwrap();
    assert!(run(&["check", site]).unwrap_err().contains("same.json"));

    // A missing use-cases folder is tolerated as empty; then the applications that named those
    // cases have a dangling cross-reference, and the build refuses it.
    std::fs::remove_dir_all(dir.join("i18n/use-cases")).unwrap();
    let said = run(&data).unwrap_err();
    assert!(said.contains("does not exist"), "{said}");
    std::fs::create_dir_all(dir.join("i18n/use-cases")).unwrap();
    std::fs::write(dir.join("i18n/use-cases/job.toml"), paper(USE_CASE)).unwrap();
    std::fs::write(dir.join("i18n/use-cases/later.toml"), paper(USE_CASE2)).unwrap();

    std::fs::remove_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("data"), "a file in the way").unwrap();
    assert!(run(&data).is_err());
    std::fs::write(dir.join("i18n/references.toml"), "").unwrap();
    let said = run(&data).unwrap_err();
    assert!(said.contains("book is no known work"), "{said}");
    std::fs::write(&spec, "no").unwrap();
    assert!(run(&data).unwrap_err().contains("openapi.json"));
    std::fs::write(&spec, openapi().to_string()).unwrap();
    std::fs::write(&caps, "no").unwrap();
    assert!(run(&data).unwrap_err().contains("caps.json"));
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn the_binary_answers_with_its_exit_code() {
    let dir = temp("bin");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_weapon-site"))
            .args(args)
            .output()
    };
    let help = run(&[]).unwrap();
    assert!(!help.status.success());
    assert!(String::from_utf8_lossy(&help.stderr).contains("usage"));
    let caps = dir.join("caps.json");
    let spec = dir.join("openapi.json");
    let evidence = dir.join("evidence");
    let data = [
        "data",
        caps.to_str().unwrap(),
        dir.to_str().unwrap(),
        "abc",
        "now",
        spec.to_str().unwrap(),
        evidence.to_str().unwrap(),
    ];
    assert!(run(&data).unwrap().status.success());
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn code_comes_from_the_examples_or_names_its_language() {
    let dir = temp("code");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let (caps, site, spec) = (path("caps.json"), path(""), path("openapi.json"));
    let data = || run(&["data", &caps, &site, "abc", "now", &spec, "none"]);
    let topic = |fence: &str| {
        let body =
            format!("text.en = '''\n{fence}\n```\n'''\ntext.cs = '''\nVěta.\n{fence}\n```\n'''");
        let text = TOPIC.replace(topic_text(), &body);
        let text = text.replace("lab = \"guard\"", "lab = \"editor\"");
        std::fs::write(dir.join("i18n/topics/two.toml"), text).unwrap();
    };
    topic("```rhai examples/pipelines/a.rhai");
    data().unwrap();
    let page = std::fs::read_to_string(dir.join("content/topics/two.cs.md")).unwrap();
    let front: toml::Table = page.trim_matches(['+', '\n']).parse().unwrap();
    let told = &front["extra"]["topic"];
    let (block, every) = (&told["sections"][0]["text"][1], &told["examples"][0]);
    assert_eq!(block, every);
    assert_eq!(block["code"].as_str(), Some("list()"));
    let open = "/cs/topics/rhai-editor/?example=a.rhai#lab";
    assert_eq!(block["open"].as_str(), Some(open));
    let shared: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("data/en.json")).unwrap()).unwrap();
    assert_eq!(shared["surfaces"]["tabs"][0]["block"]["name"], "a.rhai");
    assert_eq!(
        shared["start"]["block"],
        json!({ "lang": "sh", "code": "ls" })
    );

    topic("```");
    let said = data().unwrap_err();
    assert!(
        said.contains("i18n/topics/two.toml:11: the code names no language"),
        "{said}"
    );
    topic("```sh");
    for (from, to, why) in [
        (
            "lang = \"rhai\"",
            "",
            "surfaces.tabs: the code names no language",
        ),
        (
            "[start]\nlang = \"sh\"",
            "[start]\nlang = \"bash\"",
            "start: site.toml, [code.langs]: no name for `bash`",
        ),
    ] {
        std::fs::write(dir.join("i18n/site.toml"), WORDS.replace(from, to)).unwrap();
        let said = data().unwrap_err();
        assert!(said.contains(why), "{said}");
    }
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}
