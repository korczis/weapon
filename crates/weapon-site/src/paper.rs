//! What makes a use case or a service a paper: its apparatus, its numbered floats and the bar it is held to.
//!
//! A paper is read by people who judge the method before the claim. So the build asks for what
//! a reviewer asks for: a question, stated contributions, the kind of evidence, related work, a
//! model, a method, an evaluation, a discussion, and enough cited work to check it all against.
//! Figures, tables and equations are numbered here and must be referred to in the text.

use serde_json::{json, Map, Value};

use crate::cases::{prose, CLOSING, OPENING};
use crate::model::Words;
use crate::project::s;
use crate::relations;
use crate::suites::{Evidence, CONNECTIONS};
use crate::topics::{cites, files_of, operations_of, tests_of};

/// Words a reader takes in per minute.
const PACE: usize = 200;

/// Every use case and every service is a paper. A topic becomes one when it states its question, and then
/// it is held to all of it.
pub fn is_one(record: &Value) -> bool {
    !record["question"].is_null()
}

/// The parts a paper must have, in the order it must have them. The introduction, the limits and
/// the conclusion are the blocks `situation`, `boundary` and `outcome`, those of a service `context`,
/// `does_not_fit` and `outcome`.
pub const ROLES: [&str; 5] = ["related", "model", "method", "evaluation", "discussion"];
/// The texts before the sections that only a paper has.
const APPARATUS: [&str; 4] = ["keywords", "question", "evidence", "contributions"];
/// The least a paper carries, in each language.
const WORDS: usize = 1500;
const ABSTRACT_WORDS: usize = 110;
const CONTRIBUTIONS: usize = 3;
const WORKS: usize = 8;
const FIGURES: usize = 1;
const TABLES: usize = 2;

/// The floats of a section: the key it is written under, the mark that refers to it, and how a
/// reference reads in English and in Czech.
const FLOATS: [(&str, &str, [&str; 2]); 3] = [
    ("figure", "fig", ["Fig. ", "obr. "]),
    ("table", "tab", ["Table ", "tab. "]),
    ("formula", "eq", ["Eq. ", "rov. "]),
];

/// The texts of a section, in reading order.
pub fn section(section: &Value) -> String {
    [
        s(section, "text"),
        s(&section["figure"], "caption"),
        s(&section["table"], "caption"),
        s(&section["table"], "body"),
    ]
    .join("\n")
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// Every float of a paper: its mark, how a reference to it reads, and its anchor.
pub struct Float {
    pub mark: String,
    pub name: String,
    pub anchor: String,
}

/// Number the floats of one paper in reading order, each kind on its own.
pub fn floats(paper: &Value, lang: usize) -> Vec<Float> {
    let mut out = Vec::new();
    for (key, short, names) in FLOATS {
        let with = list(&paper["sections"]).filter(|x| !x[key].is_null());
        for (i, section) in with.enumerate() {
            let id = s(section, "id");
            out.push(Float {
                mark: format!("[{short}:{id}]"),
                name: format!("{}{}", names[lang], i + 1),
                anchor: format!("{short}-{id}"),
            });
        }
    }
    out
}

/// A name as it stands at the start of a sentence.
fn upper(name: &str) -> String {
    let mut name = name.to_string();
    name[..1].make_ascii_uppercase();
    name
}

/// Turn every reference to a float into a link that carries its number.
pub fn referred(text: &str, floats: &[Float]) -> String {
    floats.iter().fold(text.to_string(), |text, f| {
        let mut parts = text.split(&f.mark);
        let mut out = String::from(parts.next().unwrap_or_default());
        for part in parts {
            // A paragraph or a full stop before it: the reference opens a sentence.
            let opens = out.is_empty() || out.ends_with('\n') || out.ends_with(". ");
            let name = if opens {
                upper(&f.name)
            } else {
                f.name.clone()
            };
            out.push_str(&format!("[{name}](#{}){part}", f.anchor));
        }
        out
    })
}

/// Give every float of a rendered paper its name and anchor, for the template.
pub fn numbered(paper: &mut Value, floats: &[Float]) {
    for section in paper["sections"].as_array_mut().into_iter().flatten() {
        let id = s(section, "id").to_string();
        for (_, short, _) in FLOATS {
            let anchor = format!("{short}-{id}");
            if let Some(f) = floats.iter().find(|f| f.anchor == anchor) {
                // The caption starts a sentence, a reference stands inside one.
                section[short] = json!({ "id": anchor, "name": upper(&f.name) });
            }
        }
    }
}

/// An article in one language as its page shows it: marks turned into links, floats and references
/// numbered, the tests each part rests on, and what a reader can check a paper by.
pub fn told(
    record: &Value,
    lang: usize,
    evidence: &Evidence,
    commit: &str,
    url: &dyn Fn(&str) -> String,
    works: &Map<String, Value>,
) -> Value {
    let mut told = record.clone();
    let text = prose(record);
    let mut cited: Vec<String> = Vec::new();
    for key in cites(&text) {
        if !cited.contains(&key) {
            cited.push(key);
        }
    }
    let floats = floats(record, lang);
    let finish = |text: &str| -> Value {
        let mut text = evidence.sources(&referred(text, &floats), lang, commit);
        text = relations::linked(&evidence.linked(&text, url), url);
        for (i, key) in cited.iter().enumerate() {
            let n = i + 1;
            text = text.replace(&format!("[@{key}]"), &format!("[\\[{n}\\]](#ref-{n})"));
        }
        json!(text)
    };
    let loose = relations::blocks(record).into_iter();
    let loose = loose.filter(|(section, _)| section.is_none());
    let loose: Vec<String> = loose.map(|(_, text)| text).collect();
    told["rests"] = evidence.rests(&loose.join("\n"), url);
    let mut connections = evidence.connections(&text, lang, commit, url);
    let some = CONNECTIONS.iter().any(|k| connections[*k] != json!([]));
    let without = record["without"].as_object().cloned();
    connections["without"] = json!(without.unwrap_or_default());
    if some && is_one(record) {
        told["connections"] = connections;
    }
    for block in OPENING.into_iter().chain(CLOSING) {
        if !record[block].is_null() {
            told[block] = finish(s(record, block));
        }
    }
    for section in told["sections"].as_array_mut().into_iter().flatten() {
        section["rests"] = evidence.rests(&self::section(section), url);
        section["text"] = finish(s(section, "text"));
        for (float, key) in [
            ("figure", "caption"),
            ("table", "caption"),
            ("table", "body"),
        ] {
            if section[float][key].is_string() {
                section[float][key] = finish(s(&section[float], key));
            }
        }
    }
    let stated = told.get_mut("contributions").and_then(Value::as_array_mut);
    for stated in stated.into_iter().flatten() {
        *stated = finish(stated.as_str().unwrap_or_default());
    }
    numbered(&mut told, &floats);
    let words = text.split_whitespace().count();
    told["words"] = json!(words);
    told["minutes"] = json!(words.div_ceil(PACE));
    told["refs"] = cited.iter().map(|k| works[k].clone()).collect();
    told
}

/// Everything that keeps one language of a use case from being a paper.
pub fn faults(id: &str, lang: &str, paper: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut say = |why: String| out.push(format!("{id} ({lang}): {why}"));
    for key in APPARATUS {
        if paper[key].is_null() {
            say(format!("a paper needs `{key}`"));
        }
    }
    let sections: Vec<&Value> = list(&paper["sections"]).collect();
    let roles: Vec<&str> = sections.iter().map(|x| s(x, "role")).collect();
    let mut firsts = Vec::new();
    for role in ROLES {
        match roles.iter().position(|r| *r == role) {
            Some(at) => firsts.push(at),
            None => say(format!("no section has the role `{role}`")),
        }
    }
    if !firsts.is_sorted() {
        say(format!("the roles do not follow {ROLES:?}"));
    }
    let blocks = OPENING.iter().chain(&CLOSING);
    let mut text: Vec<String> = blocks.map(|k| s(paper, k).to_string()).collect();
    text.extend(list(&paper["contributions"]).filter_map(|c| c.as_str().map(String::from)));
    text.extend(sections.iter().map(|x| section(x)));
    let text = text.join("\n");
    let mut works = cites(&text);
    works.sort();
    works.dedup();
    let count = |key: &str| sections.iter().filter(|x| !x[key].is_null()).count();
    for (what, has, least) in [
        ("words", text.split_whitespace().count(), WORDS),
        (
            "words in the abstract",
            s(paper, "abstract").split_whitespace().count(),
            ABSTRACT_WORDS,
        ),
        (
            "contributions",
            list(&paper["contributions"]).count(),
            CONTRIBUTIONS,
        ),
        ("cited works", works.len(), WORKS),
        ("figures", count("figure"), FIGURES),
        ("tables", count("table"), TABLES),
    ] {
        if has < least {
            say(format!("{has} {what}, a paper has at least {least}"));
        }
    }
    let floats = floats(paper, 0);
    for f in &floats {
        if !text.contains(&f.mark) {
            say(format!("the text never refers to {}", f.mark));
        }
    }
    for (_, short, _) in FLOATS {
        for part in text.split(&format!("[{short}:")).skip(1) {
            let mark = format!("[{short}:{}]", part.split(']').next().unwrap_or_default());
            if !floats.iter().any(|f| f.mark == mark) {
                say(format!("{mark} refers to nothing"));
            }
        }
    }
    for x in &sections {
        let nodes: Vec<&str> = list(&x["figure"]["nodes"]).map(|n| s(n, "id")).collect();
        for end in list(&x["figure"]["edges"]).flat_map(|e| list(e).take(2)) {
            let end = end.as_str().unwrap_or_default();
            if !nodes.contains(&end) {
                say(format!(
                    "figure of `{}`: an edge names no node `{end}`",
                    s(x, "id")
                ));
            }
        }
        let drawn = |kind: &str| list(&x["figure"]["edges"]).any(|e| e[2] == *kind);
        for kind in x["figure"]["legend"].as_object().into_iter().flatten() {
            if !drawn(kind.0) {
                say(format!(
                    "figure of `{}`: no edge is `{}`",
                    s(x, "id"),
                    kind.0
                ));
            }
        }
    }
    out
}

/// The kinds of `CONNECTIONS` that an article neither leads to nor explains the lack of. Its reader
/// needs a document, a test, a theorem, a benchmark, an experiment and an operation of the API, each
/// named by the sentence it supports. Where one cannot exist, `[without]` says why.
pub fn unconnected(record: &Value) -> Vec<&'static str> {
    let text = prose(record);
    let (tests, files) = (tests_of(&text), files_of(&text));
    let in_suite = |suites: &[&str]| {
        let mut tests = tests.iter().filter_map(|t| t.split_once('/'));
        tests.any(|(suite, _)| suites.contains(&suite))
    };
    let there = |kind: &str| match kind {
        "documents" => files.iter().any(|f| f.starts_with("docs/")),
        "theorems" => in_suite(&["proofs"]),
        "benchmarks" => in_suite(&["benchmarks"]),
        "experiments" => in_suite(&["experiments"]),
        "operations" => !operations_of(&text).is_empty(),
        _ => tests.iter().any(|t| {
            !["proofs/", "benchmarks/", "experiments/"]
                .iter()
                .any(|s| t.starts_with(s))
        }),
    };
    let lost = CONNECTIONS.into_iter().filter(|kind| !there(kind));
    lost.filter(|kind| s(&record["without"], kind).trim().is_empty())
        .collect()
}

/// What an article lacks, as the gate `papers` lists it: whether it is a paper at all, and each kind
/// of connection.
pub fn findings(id: &str, words: &Words) -> Vec<Value> {
    let mut out = Vec::new();
    let langs = crate::LANGS.iter().zip(&words.by_lang);
    let short: Vec<String> = langs
        .flat_map(|((lang, _), record)| faults(id, lang, record))
        .collect();
    if !short.is_empty() {
        out.push(json!({ "check": "paper", "finding": id, "why": short }));
    }
    // Both languages carry the same marks.
    let lost = unconnected(&words.by_lang[0]).into_iter();
    out.extend(lost.map(
        |kind| json!({ "check": "connections", "finding": format!("{id}: {kind}"), "why": [] }),
    ));
    out
}

/// How to cite the paper, as BibTeX.
pub fn bibtex(id: &str, title: &str, url: &str, revision: &str, date: &str) -> String {
    let year = date.get(..4).unwrap_or(date);
    format!(
        "@techreport{{weapon-{id},\n  author      = {{Korcak, Tomas}},\n  title       = {{{title}}},\n  \
         institution = {{weapon}},\n  year        = {{{year}}},\n  note        = {{Revision {revision}}},\n  \
         url         = {{{url}}}\n}}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper() -> Value {
        let cited: String = (0..WORKS).map(|i| format!("[@w{i}] ")).collect();
        let mut sections: Vec<Value> = ROLES
            .iter()
            .map(|r| json!({ "id": r, "role": r, "title": r, "text": "word ".repeat(WORDS / 5) }))
            .collect();
        sections[0]["text"] = json!(format!("{cited} {}", "word ".repeat(WORDS / 5)));
        sections[1]["text"] = json!(
            "See [fig:model], [tab:method], [tab:evaluation], [eq:model]. ".to_string()
                + "word ".repeat(WORDS / 5).as_str()
        );
        sections[1]["formula"] = json!("a = b");
        sections[1]["figure"] = json!({ "caption": "A flow", "nodes": [{ "id": "a" }, { "id": "b" }], "edges": [["a", "b", "default"]] });
        for i in [2, 3] {
            sections[i]["table"] = json!({ "caption": "Facts", "body": "| a |\n|---|\n| b |" });
        }
        json!({ "abstract": "word ".repeat(ABSTRACT_WORDS), "keywords": "k", "question": "q",
                "evidence": "e", "contributions": ["a", "b", "c"], "sections": sections })
    }

    #[test]
    fn a_whole_paper_passes_and_its_floats_are_numbered() {
        let mut paper = paper();
        assert_eq!(faults("p", "en", &paper), Vec::<String>::new());
        let floats = floats(&paper, 1);
        assert_eq!(
            referred("viz [tab:evaluation] a [eq:model]", &floats),
            "viz [tab. 2](#tab-evaluation) a [rov. 1](#eq-model)"
        );
        assert_eq!(
            referred("[eq:model] a. [eq:model]", &floats),
            "[Rov. 1](#eq-model) a. [Rov. 1](#eq-model)"
        );
        numbered(&mut paper, &floats);
        assert_eq!(
            paper["sections"][3]["tab"],
            json!({ "id": "tab-evaluation", "name": "Tab. 2" })
        );
        assert!(paper["sections"][0]["fig"].is_null());
    }

    #[test]
    fn a_page_that_is_no_paper_is_told_everything_it_lacks() {
        let said = faults("p", "cs", &json!({ "sections": [] })).join("\n");
        for why in [
            "p (cs): a paper needs `question`",
            "no section has the role `method`",
            "0 words, a paper",
            "0 words in the abstract",
            "0 contributions",
            "0 cited works",
            "0 figures",
            "0 tables",
        ] {
            assert!(said.contains(why), "{why}: {said}");
        }
    }

    #[test]
    fn an_article_says_what_it_leads_to_or_why_not() {
        let mut record = paper();
        assert_eq!(unconnected(&record), CONNECTIONS);
        record["question"] = json!(
            "[a](src:docs/a.md) [b](src:a.rs) [c](test:weapon/m::t) [d](test:proofs/T.a) \
             [e](test:benchmarks/line) [f](test:experiments/gate)"
        );
        assert_eq!(unconnected(&record), ["operations"]);
        record["without"] = json!({ "operations": " " });
        assert_eq!(unconnected(&record), ["operations"]);
        let words = |record: &Value| Words {
            by_lang: [record.clone(), record.clone()],
            same: Vec::new(),
        };
        let said = findings("topics/a", &words(&record));
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(said[0]["finding"], "topics/a: operations");
        record["without"] = json!({ "operations": "It asks no server." });
        assert_eq!(unconnected(&record), Vec::<&str>::new());
        record["keywords"] = Value::Null;
        let said = findings("topics/a", &words(&record));
        assert_eq!(said[0]["check"], "paper");
        let why = said[0]["why"].to_string();
        assert!(why.contains("needs `keywords`"), "{why}");
    }

    #[test]
    fn a_wrong_order_a_lost_float_and_a_lost_edge_are_refused() {
        let mut paper = paper();
        paper["sections"].as_array_mut().unwrap().swap(0, 4);
        paper["sections"][1]["text"] = json!("[fig:ghost]");
        paper["sections"][1]["figure"]["edges"] = json!([["a", "z", "default"]]);
        paper["sections"][1]["figure"]["legend"] = json!({ "default": "holds", "peer": "talks" });
        let said = faults("p", "en", &paper).join("\n");
        for why in [
            "the roles do not follow",
            "never refers to [fig:model]",
            "[fig:ghost] refers to nothing",
            "names no node `z`",
            "no edge is `peer`",
        ] {
            assert!(said.contains(why), "{why}: {said}");
        }
        assert!(!said.contains("no edge is `default`"), "{said}");
    }

    #[test]
    fn a_citation_carries_the_year_and_the_revision() {
        let said = bibtex("p", "T", "https://e.org/", "abc", "2026-12-27T00:00:00Z");
        assert!(said.contains("year        = {2026}") && said.contains("Revision abc"));
        assert!(bibtex("p", "T", "u", "abc", "now").contains("{now}"));
    }
}
