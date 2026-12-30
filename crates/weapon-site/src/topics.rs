//! The papers behind the tiles: one topic per file of `i18n/topics/`, in both languages.
//!
//! A text cites a work with `[@key]`, names another topic with `](topic:id)`, a file of the
//! repository with `](src:path)` and the test a sentence rests on with `](test:suite/name)`. Numbers, references, links back and the order are derived.

use crate::model::{self, Words};
use crate::project::{s, REPO};
use crate::suites::Evidence;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Where the landing keeps tiles. Each entry must name the topic that explains it.
const TILES: [&str; 3] = ["/registry/ways", "/surfaces/tabs", "/gate/more"];
/// Words a reader takes in per minute.
const PACE: usize = 200;

/// Every topic by its id, and the works they may cite.
#[derive(Debug)]
pub struct Topics {
    all: BTreeMap<String, Words>,
    works: Map<String, Value>,
}

/// Read the works and the topics, or answer everything that is wrong with them.
pub fn load(works: &str, files: &[(String, String)]) -> Result<Topics, String> {
    let works = model::load(works)?.by_lang[0].as_object().cloned();
    let works = works.unwrap_or_default();
    let mut faults = Vec::new();
    let mut all = BTreeMap::new();
    for (id, text) in files {
        match model::load(text) {
            Ok(words) => {
                all.insert(id.clone(), words);
            }
            Err(why) => faults.push(format!("{id}: {why}")),
        }
    }
    let topics = Topics { all, works };
    if faults.is_empty() {
        faults = topics.faults();
    }
    if faults.is_empty() {
        Ok(topics)
    } else {
        Err(format!("i18n/topics:\n  {}", faults.join("\n  ")))
    }
}

impl Topics {
    fn faults(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (id, words) in &self.all {
            for key in ["title", "about", "abstract", "sections", "sources"] {
                if words.by_lang[0][key].is_null() {
                    out.push(format!("{id}: no {key}"));
                }
            }
            let [en, cs] = [0, 1].map(|i| marks(&texts(&words.by_lang[i])));
            for (mark, value) in &en {
                let known = match mark {
                    Mark::Cite => self.works.contains_key(value),
                    Mark::Topic => value != id && self.all.contains_key(value),
                    Mark::Source | Mark::Test => true,
                };
                if !known {
                    out.push(format!("{id}: {value} is no known work or other topic"));
                }
            }
            if en != cs {
                out.push(format!("{id}: the languages cite or link different things"));
            }
        }
        out
    }

    /// The works that neither a topic nor one of `others` cites.
    pub fn unused(&self, others: &[String]) -> Vec<String> {
        let told = self.all.values().map(|w| cites(&texts(&w.by_lang[0])));
        let used: Vec<String> = told.flatten().chain(others.iter().cloned()).collect();
        let lost = self.works.keys().filter(|k| !used.contains(k));
        lost.map(|k| format!("references.toml: nothing cites {k}"))
            .collect()
    }

    /// The topics in the order the landing first names them, its index of papers before the rest.
    /// Every topic id, sorted, for a cross-link that is not on a landing tile.
    pub fn ids(&self) -> Vec<String> {
        self.all.keys().cloned().collect()
    }

    pub fn order(&self, words: &Value) -> Result<Vec<String>, String> {
        let mut out: Vec<String> = Vec::new();
        let mut faults = Vec::new();
        let groups = words["papers"]["groups"].as_array().into_iter().flatten();
        let papers = groups.map(|g| ("/papers/groups", g["tiles"].as_array()));
        let others = TILES.map(|p| (p, words.pointer(p).and_then(Value::as_array)));
        for (place, tiles) in papers.chain(others) {
            for (i, tile) in tiles.into_iter().flatten().enumerate() {
                let topic = s(tile, "topic");
                if !self.all.contains_key(topic) {
                    faults.push(format!("{place}/{i}: the tile leads to no topic `{topic}`"));
                } else if !out.iter().any(|t| t == topic) {
                    out.push(topic.into());
                }
            }
        }
        let lost = self.all.keys().filter(|id| !out.contains(id));
        faults.extend(lost.map(|id| format!("topics/{id}.toml: no tile leads to it")));
        if faults.is_empty() {
            Ok(out)
        } else {
            Err(format!("i18n/site.toml:\n  {}", faults.join("\n  ")))
        }
    }

    /// Every topic in one language, its marks turned into links.
    pub fn told(
        &self,
        lang: usize,
        order: &[String],
        evidence: &Evidence,
        commit: &str,
        url: impl Fn(&str) -> String,
    ) -> Vec<Value> {
        let link = |id: &str| {
            let words = &self.all[id].by_lang[lang];
            json!({ "title": words["title"], "about": words["about"],
                    "url": url(&format!("topics/{id}/")) })
        };
        let names = |from: &str, to: &str| {
            let to = (Mark::Topic, to.to_string());
            marks(&texts(&self.all[from].by_lang[lang])).contains(&to)
        };
        let tell = |id: &String| {
            let mut topic = self.all[id].by_lang[lang].clone();
            let text = texts(&topic);
            let mut cited: Vec<String> = Vec::new();
            for key in cites(&text) {
                if !cited.contains(&key) {
                    cited.push(key);
                }
            }
            let finish = |text: &str| {
                let mut text = text.replace("](src:", &format!("]({REPO}/blob/{commit}/"));
                text = evidence.linked(&text, &url);
                for other in order {
                    let at = url(&format!("topics/{other}/"));
                    text = text.replace(&format!("](topic:{other})"), &format!("]({at})"));
                }
                for (i, key) in cited.iter().enumerate() {
                    let n = i + 1;
                    text = text.replace(&format!("[@{key}]"), &format!("[\\[{n}\\]](#ref-{n})"));
                }
                json!(text)
            };
            topic["abstract"] = finish(s(&topic, "abstract"));
            for section in topic["sections"].as_array_mut().into_iter().flatten() {
                section["rests"] = evidence.rests(s(section, "text"), &url);
                section["text"] = finish(s(section, "text"));
            }
            let words = text.split_whitespace().count();
            let sources = topic["sources"].as_array().into_iter().flatten();
            let sources: Vec<Value> = sources
                .filter_map(Value::as_str)
                .map(|p| json!({ "path": p, "url": format!("{REPO}/blob/{commit}/{p}") }))
                .collect();
            topic["id"] = json!(id);
            topic["url"] = json!(url(&format!("topics/{id}/")));
            topic["lab"] = json!(s(&topic, "lab"));
            topic["words"] = json!(words);
            topic["minutes"] = json!(words.div_ceil(PACE));
            topic["sources"] = json!(sources);
            topic["refs"] = cited.iter().map(|k| self.works[k].clone()).collect();
            // What it names is linked in the text; what names it is the way back.
            let back = order.iter().filter(|o| *o != id && names(o, id));
            topic["cited_by"] = back.map(|o| link(o)).collect();
            topic
        };
        order.iter().map(tell).collect()
    }

    /// Every test a topic says it rests on, with the topic.
    pub fn tests(&self) -> Vec<(String, String)> {
        self.named(tests_of)
    }

    /// Every file a topic leads to, with the topic.
    pub fn files(&self) -> Vec<(String, String)> {
        self.named(files_of)
    }

    fn named(&self, of: fn(&str) -> Vec<String>) -> Vec<(String, String)> {
        let named = |(id, words): (&String, &Words)| {
            let at = format!("topics/{id}");
            let all = of(&texts(&words.by_lang[0])).into_iter();
            all.map(move |t| (at.clone(), t))
        };
        self.all.iter().flat_map(named).collect()
    }

    /// Every file of the repository that a topic names.
    pub fn sources(&self) -> Vec<String> {
        let mut out = Vec::new();
        for words in self.all.values() {
            let words = &words.by_lang[0];
            let listed = words["sources"].as_array().into_iter().flatten();
            out.extend(listed.filter_map(Value::as_str).map(String::from));
            let named = marks(&texts(words));
            out.extend(
                named
                    .into_iter()
                    .filter(|m| m.0 == Mark::Source)
                    .map(|m| m.1),
            );
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Mark {
    Cite,
    Topic,
    Source,
    Test,
}

/// The abstract and the sections, as one text.
fn texts(topic: &Value) -> String {
    let sections = topic["sections"].as_array().into_iter().flatten();
    let mut out = String::from(s(topic, "abstract"));
    for section in sections {
        out.push('\n');
        out.push_str(s(section, "text"));
    }
    out
}

fn after(text: &str, start: &str, end: char) -> Vec<String> {
    let parts = text.split(start).skip(1);
    parts
        .filter_map(|p| p.split_once(end))
        .map(|(v, _)| v.into())
        .collect()
}

pub(crate) fn cites(text: &str) -> Vec<String> {
    after(text, "[@", ']')
}

/// The tests a text names, in its order.
pub(crate) fn tests_of(text: &str) -> Vec<String> {
    after(text, "](test:", ')')
}

/// The files a text leads to.
pub(crate) fn files_of(text: &str) -> Vec<String> {
    after(text, "](src:", ')')
}

/// What a text cites and links, sorted, so that word order may differ between languages.
pub(crate) fn marks(text: &str) -> Vec<(Mark, String)> {
    let mut out = Vec::new();
    out.extend(cites(text).into_iter().map(|v| (Mark::Cite, v)));
    let links = [
        ("](topic:", Mark::Topic),
        ("](src:", Mark::Source),
        ("](test:", Mark::Test),
    ];
    for (start, mark) in links {
        out.extend(after(text, start, ')').into_iter().map(|v| (mark, v)));
    }
    out.sort();
    out
}
