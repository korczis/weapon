//! How the pages belong together: one typed graph over the topics, use cases, applications and
//! services, with its other direction derived.
//!
//! A record states a relation once, on one side, in the field that `DECLARED` names. A text that
//! links another page (`](topic:id)`, `](use-case:id)`) relates to it as well. Everything a page
//! says of its surroundings comes from here, so a link never lacks its way back.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use crate::cases::{CLOSING, OPENING};
use crate::model::Words;
use crate::paper;
use crate::project::s;
use crate::topics::{marks, Mark};

/// The families of pages a relation can join.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    Topic,
    UseCase,
    Application,
    Service,
}

impl Family {
    pub const ALL: [Family; 4] = [
        Family::Topic,
        Family::UseCase,
        Family::Application,
        Family::Service,
    ];

    /// Its folder, in the records and in the addresses.
    pub fn path(self) -> &'static str {
        match self {
            Family::Topic => "topics",
            Family::UseCase => "use-cases",
            Family::Application => "applications",
            Family::Service => "services",
        }
    }

    /// How a text names a page of it: `](topic:id)`.
    pub(crate) fn mark(self) -> &'static str {
        match self {
            Family::Topic => "](topic:",
            Family::UseCase => "](use-case:",
            Family::Application => "](application:",
            Family::Service => "](service:",
        }
    }
}

/// A relation that a record states: in which field, between which families, and whether following
/// it may lead back to the start.
struct Declared {
    rel: &'static str,
    key: &'static str,
    from: &'static [Family],
    to: Family,
    acyclic: bool,
}

/// Every relation a record may state, in the order a page shows them. A field on another family is
/// refused: the other direction is derived, never written.
const DECLARED: [Declared; 4] = [
    Declared {
        rel: "requires",
        key: "requires",
        from: &[Family::Topic, Family::UseCase],
        to: Family::Topic,
        acyclic: true,
    },
    Declared {
        rel: "composes",
        key: "use_cases",
        from: &[Family::Application],
        to: Family::UseCase,
        acyclic: true,
    },
    Declared {
        rel: "draws-on",
        key: "applications",
        from: &[Family::Service],
        to: Family::Application,
        acyclic: true,
    },
    Declared {
        rel: "served-by",
        key: "services",
        from: &[Family::UseCase],
        to: Family::Service,
        acyclic: true,
    },
];
/// The relation of a page to another that its text links.
const MENTIONS: &str = "mentions";
/// How many pages of one relation a reader sees before asking for the rest.
const SHOWN: usize = 5;

/// A page by its family and id.
pub type Id = (Family, String);

/// The records of the families, each with its texts in both languages.
pub type Records<'a> = [(Family, &'a BTreeMap<String, Words>)];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    pub from: Id,
    pub rel: &'static str,
    pub to: Id,
    /// The section whose text names the other page.
    pub at: Option<String>,
}

/// Every relation between pages, in the order the records state them.
#[derive(Debug, Default)]
pub struct Graph {
    pub edges: Vec<Edge>,
}

/// The texts of a record: those of a section with its id, all others without one.
pub(crate) fn blocks(entity: &Value) -> Vec<(Option<&str>, String)> {
    let block = |key: &&str| (None, s(entity, key).to_string());
    let mut out: Vec<(Option<&str>, String)> = OPENING.iter().map(block).collect();
    let stated = entity["contributions"].as_array().into_iter().flatten();
    out.extend(stated.map(|c| (None, c.as_str().unwrap_or_default().to_string())));
    let sections = entity["sections"].as_array().into_iter().flatten();
    out.extend(sections.map(|x| (Some(s(x, "id")), paper::section(x))));
    out.extend(CLOSING.iter().map(block));
    out
}

/// A text with every page it names as the address of that page.
pub(crate) fn linked(text: &str, url: &dyn Fn(&str) -> String) -> String {
    Family::ALL.iter().fold(text.to_string(), |text, family| {
        let mut parts = text.split(family.mark());
        let mut out = String::from(parts.next().unwrap_or_default());
        for part in parts {
            let (id, rest) = part.split_once(')').unwrap_or((part, ""));
            let at = url(&format!("{}/{id}/", family.path()));
            out.push_str(&format!("]({at}){rest}"));
        }
        out
    })
}

/// Read every relation, or answer everything that is wrong with them.
pub fn graph(records: &Records) -> Result<Graph, String> {
    let known = |(family, id): &Id| {
        let of = records.iter().filter(|(f, _)| f == family);
        of.into_iter().any(|(_, all)| all.contains_key(id))
    };
    let mut edges: Vec<Edge> = Vec::new();
    let mut faults = Vec::new();
    for (family, all) in records {
        for (id, words) in all.iter() {
            let at = format!("{}/{id}", family.path());
            let record = &words.by_lang[0];
            let mut add = |edge: Edge, stated: &str| {
                if !known(&edge.to) {
                    let to = format!("{}/{}", edge.to.0.path(), edge.to.1);
                    faults.push(format!("{at}: {stated} {to}, which does not exist"));
                } else if edge.to == edge.from {
                    faults.push(format!("{at}: {stated} itself"));
                } else if edge.rel != MENTIONS && edges.contains(&edge) {
                    faults.push(format!("{at}: {stated} `{}` twice", edge.to.1));
                } else {
                    edges.push(edge);
                }
            };
            let mut astray = Vec::new();
            for d in &DECLARED {
                let Some(stated) = record[d.key].as_array() else {
                    continue;
                };
                if !d.from.contains(family) {
                    astray.push(format!(
                        "{at}: `{}` is not stated here; the page derives it from the other side",
                        d.key
                    ));
                    continue;
                }
                for to in stated {
                    let edge = Edge {
                        from: (*family, id.clone()),
                        rel: d.rel,
                        to: (d.to, to.as_str().unwrap_or_default().into()),
                        at: None,
                    };
                    add(edge, &format!("`{}` names", d.key));
                }
            }
            for (section, text) in blocks(record) {
                for (mark, to) in marks(&text) {
                    let Mark::Page(peer) = mark else { continue };
                    let edge = Edge {
                        from: (*family, id.clone()),
                        rel: MENTIONS,
                        to: (peer, to),
                        at: section.map(String::from),
                    };
                    add(edge, "its text links");
                }
            }
            faults.extend(astray);
        }
    }
    let graph = Graph { edges };
    for d in DECLARED.iter().filter(|d| d.acyclic) {
        let round = graph.round(d.rel);
        if !round.is_empty() {
            let round = round.join(", ");
            faults.push(format!("`{}` goes round in a circle: {round}", d.key));
        }
    }
    match faults.is_empty() {
        true => Ok(graph),
        false => Err(format!("relations:\n  {}", faults.join("\n  "))),
    }
}

impl Graph {
    /// The pages that following one relation can lead back to, or to such a page.
    fn round(&self, rel: &str) -> Vec<&str> {
        let mut left: Vec<&Edge> = self.edges.iter().filter(|e| e.rel == rel).collect();
        loop {
            let from: BTreeSet<&Id> = left.iter().map(|e| &e.from).collect();
            let before = left.len();
            // A page that states nothing more cannot be on the way round.
            left.retain(|e| from.contains(&e.to));
            if left.len() == before {
                break;
            }
        }
        let on: BTreeSet<&str> = left.iter().map(|e| e.from.1.as_str()).collect();
        on.into_iter().collect()
    }

    /// Whether a page of `family` is the end of a relation.
    pub fn reached(&self, rel: &str, id: &Id) -> bool {
        self.edges.iter().any(|e| e.rel == rel && e.to == *id)
    }

    /// The surroundings of a page: its relations as groups with a label, each page once, in the
    /// group that says the most. `words` are the site's, and must label every relation in use.
    pub fn context(
        &self,
        id: &Id,
        records: &Records,
        lang: usize,
        words: &Value,
        url: &dyn Fn(&str) -> String,
    ) -> Result<Vec<Value>, String> {
        let record = |(family, id): &Id| -> &Value {
            let of = records.iter().find(|(f, _)| f == family);
            &of.expect("the graph holds known pages only").1[id].by_lang[lang]
        };
        let stated = DECLARED
            .iter()
            .flat_map(|d| [(d.rel, "out"), (d.rel, "in")]);
        let ways = stated.chain([(MENTIONS, "in"), (MENTIONS, "out")]);
        let mut seen: BTreeSet<&Id> = BTreeSet::new();
        let mut out = Vec::new();
        for (rel, way) in ways {
            for family in Family::ALL {
                // Each page with how often it is named, and the first section that names it.
                let mut peers: Vec<(&Id, usize, Option<&str>)> = Vec::new();
                for edge in self.edges.iter().filter(|e| e.rel == rel) {
                    let (own, peer) = match way {
                        "out" => (&edge.from, &edge.to),
                        _ => (&edge.to, &edge.from),
                    };
                    if own != id || peer.0 != family || seen.contains(peer) {
                        continue;
                    }
                    let at = edge.at.as_deref().filter(|_| way == "in");
                    match peers.iter_mut().find(|(p, _, _)| *p == peer) {
                        Some((_, times, first)) => {
                            *times += 1;
                            *first = first.or(at);
                        }
                        None => peers.push((peer, 1, at)),
                    }
                }
                if peers.is_empty() {
                    continue;
                }
                let label = &words["relations"][rel][way][family.path()];
                let label = label.as_str().ok_or_else(|| {
                    format!(
                        "i18n/site.toml: [relations.{rel}.{way}] lacks {} (en and cs)",
                        family.path()
                    )
                })?;
                // What a page names most often stands first; the rest keep their order.
                peers.sort_by_key(|(_, times, _)| Reverse(*times));
                seen.extend(peers.iter().map(|(peer, _, _)| *peer));
                let mut items: Vec<Value> = peers
                    .iter()
                    .map(|(peer, _, at)| {
                        let of = record(peer);
                        let page = url(&format!("{}/{}/", family.path(), peer.1));
                        let mut item = json!({ "title": of["title"], "url": page });
                        if let Some(at) = at {
                            let sections = of["sections"].as_array().into_iter().flatten();
                            let named = sections.into_iter().find(|x| s(x, "id") == *at);
                            item["url"] = json!(format!("{page}#{at}"));
                            item["where"] = named.map_or(Value::Null, |x| x["title"].clone());
                        }
                        item
                    })
                    .collect();
                let more = items.split_off(items.len().min(SHOWN));
                out.push(json!({ "id": format!("{rel}-{way}-{}", family.path()),
                                 "label": label, "items": items, "more": more }));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model;

    fn record(title: &str, more: &str, text: &str) -> Words {
        let text = format!(
            "{more}\ntitle = {{ en = \"{title}\", cs = \"{title} cs\" }}\n\
             abstract = {{ en = \"Short {title}.\", cs = \"Krátce {title}.\" }}\n\
             [[sections]]\nid = \"s\"\ntitle = {{ en = \"In {title}\", cs = \"V {title}\" }}\n\
             text = {{ en = \"Text {text}\", cs = \"Věta {text}\" }}"
        );
        model::load(&text).unwrap()
    }

    type All = BTreeMap<String, Words>;

    fn all(list: &[(&str, &str, &str)]) -> All {
        let one = |(id, more, text): &(&str, &str, &str)| (id.to_string(), record(id, more, text));
        list.iter().map(one).collect()
    }

    fn asked(topics: &All, cases: &All) -> Result<Graph, String> {
        graph(&[(Family::Topic, topics), (Family::UseCase, cases)])
    }

    fn labels() -> Value {
        json!({ "relations": {
            "requires": { "out": { "topics": "Read first" }, "in": { "topics": "Builds on this" } },
            "mentions": { "in": { "topics": "Topics", "use-cases": "Papers" },
                          "out": { "topics": "Concepts", "use-cases": "Studies" } } } })
    }

    #[test]
    fn a_page_is_told_once_where_it_says_the_most_and_leads_to_the_section() {
        let topics = all(&[
            ("base", "", "plain"),
            (
                "top",
                "requires = [\"base\"]",
                "[b](topic:base) [c](use-case:job)",
            ),
        ]);
        let cases = all(&[("job", "", "[b](topic:base) [t](topic:top) [t](topic:top)")]);
        let graph = asked(&topics, &cases).unwrap();
        let records = [(Family::Topic, &topics), (Family::UseCase, &cases)];
        let of = |family, id: &str| {
            let id = (family, id.to_string());
            let url = |path: &str| format!("/{path}");
            graph.context(&id, &records, 0, &labels(), &url).unwrap()
        };
        let base = of(Family::Topic, "base");
        // The topic that needs it also links it: the stronger relation stands, the other does not.
        assert_eq!(
            json!(base),
            json!([
                { "id": "requires-in-topics", "label": "Builds on this", "more": [],
                  "items": [{ "title": "top", "url": "/topics/top/" }] },
                { "id": "mentions-in-use-cases", "label": "Papers", "more": [],
                  "items": [{ "title": "job", "url": "/use-cases/job/#s", "where": "In job" }] },
            ])
        );
        let top = of(Family::Topic, "top");
        assert_eq!(top[0]["label"], "Read first");
        assert_eq!(top[1]["items"][0]["where"], "In job");
        assert_eq!(top.len(), 2);
        // What a paper names twice stands before what it names once.
        let job = of(Family::UseCase, "job");
        assert_eq!(job[0]["label"], "Topics");
        assert_eq!(job[1]["items"][0]["title"], "base");
        assert!(graph.reached("requires", &(Family::Topic, "base".into())));
        assert!(!graph.reached("requires", &(Family::Topic, "top".into())));
    }

    #[test]
    fn the_first_pages_are_shown_and_the_rest_are_kept() {
        let names = ["a", "b", "c", "d", "e", "f", "g"];
        let linking = names.map(|id| {
            (
                id,
                "",
                if id == "f" {
                    "[x](topic:x) [x](topic:x)"
                } else {
                    "[x](topic:x)"
                },
            )
        });
        let (topics, cases) = (all(&[("x", "", "")]), all(&linking));
        let graph = asked(&topics, &cases).unwrap();
        let records = [(Family::Topic, &topics), (Family::UseCase, &cases)];
        let id = (Family::Topic, "x".to_string());
        let told = graph
            .context(&id, &records, 1, &labels(), &|p| p.into())
            .unwrap();
        let titles = |key: &str| -> Vec<String> {
            let items = told[0][key].as_array().unwrap().iter();
            items.map(|i| s(i, "title").to_string()).collect()
        };
        assert_eq!(titles("items"), ["f cs", "a cs", "b cs", "c cs", "d cs"]);
        assert_eq!(titles("more"), ["e cs", "g cs"]);
        let none = graph.context(&id, &records, 0, &json!({}), &|p| p.into());
        assert!(none
            .unwrap_err()
            .contains("[relations.mentions.in] lacks use-cases"));
    }

    #[test]
    fn what_no_page_answers_to_is_refused() {
        let topics = all(&[
            ("a", "requires = [\"b\", \"b\", \"ghost\", \"a\"]", ""),
            ("b", "requires = [\"c\"]", "[x](topic:none)"),
            ("c", "requires = [\"b\"]", ""),
            ("d", "", "[own](topic:d)"),
        ]);
        let cases = all(&[("job", "applications = [\"any\"]", "")]);
        let said = asked(&topics, &cases).unwrap_err();
        for why in [
            "topics/a: `requires` names `b` twice",
            "topics/a: `requires` names topics/ghost, which does not exist",
            "topics/a: `requires` names itself",
            "topics/b: its text links topics/none, which does not exist",
            "topics/d: its text links itself",
            "use-cases/job: `applications` is not stated here",
            "`requires` goes round in a circle: a, b, c",
        ] {
            assert!(said.contains(why), "{why}: {said}");
        }
    }

    #[test]
    fn every_family_has_its_mark_and_its_address() {
        let text = "[a](topic:a) [b](use-case:b) [c](application:c) [d](service:d) [e](topic:e";
        assert_eq!(
            linked(text, &|path| format!("/{path}")),
            "[a](/topics/a/) [b](/use-cases/b/) [c](/applications/c/) [d](/services/d/) [e](/topics/e/)"
        );
    }
}
