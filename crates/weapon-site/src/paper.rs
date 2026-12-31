//! What makes a use case a paper: its apparatus, its numbered floats and the bar it is held to.
//!
//! A use case is read by people who judge the method before the claim. So the build asks for what
//! a reviewer asks for: a question, stated contributions, the kind of evidence, related work, a
//! model, a method, an evaluation, a discussion, and enough cited work to check it all against.
//! Figures, tables and equations are numbered here and must be referred to in the text.

use serde_json::{json, Value};

use crate::project::s;
use crate::topics::cites;

/// The parts a paper must have, in the order it must have them. The introduction, the limits and
/// the conclusion are the blocks `situation`, `boundary` and `outcome`.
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
    let blocks = [
        "abstract",
        "question",
        "evidence",
        "situation",
        "boundary",
        "outcome",
    ];
    let mut text: Vec<String> = blocks.iter().map(|k| s(paper, k).to_string()).collect();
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
