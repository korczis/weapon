//! From the discovered capabilities and the words to the files Zola reads.
//!
//! Every page, link, graph, search entry and count is derived here, once per language.

use std::collections::BTreeMap;

use crate::cases::{Cases, Told, CLOSING, OPENING};
use crate::code;
use crate::model::Words;
use crate::paper;
use crate::parts;
use crate::relations::{self, Family};
use crate::suites::{Evidence, Operation, State, Test, SUITES};
use crate::topics::Topics;
use crate::uses;
use crate::{LANGS, ORIGIN, ROOT};
use serde_json::{json, Map, Value};
use weapon_core::capability::CapabilityKind;
use weapon_core::Config;

pub(crate) const REPO: &str = "https://github.com/korczis/weaponized";
/// A link of the words to a topic.
const TOPIC: &str = "](topic:";
/// What a node of the graph may say it does to another, and the look of that edge.
const EDGES: [(&str, &str); 5] = [
    ("to", "default"),
    ("later", "peer"),
    ("scans", "offense"),
    ("limits", "defense"),
    ("optional", "surface"),
];
/// The families of pages a `[[menus]]` entry may open: the route and its group of words.
const FAMILIES: [(&str, &str); 3] = [
    ("services", "services"),
    ("applications", "applications"),
    ("use-cases", "usecases"),
];

/// The records of every family of articles.
fn records<'a>(topics: &'a Topics, cases: &'a Cases) -> [(Family, &'a BTreeMap<String, Words>); 4] {
    let [use_cases, applications, services] = cases.records();
    [topics.records(), use_cases, applications, services]
}

/// Every relation between the articles. A use case that no application composes is refused: no
/// reader would be told where it applies.
pub fn relations(topics: &Topics, cases: &Cases) -> Result<relations::Graph, String> {
    let records = records(topics, cases);
    let graph = relations::graph(&records)?;
    let [_, (_, use_cases), ..] = records;
    let composed = |id: &&String| graph.reached("composes", &(Family::UseCase, id.to_string()));
    match use_cases.keys().find(|id| !composed(id)) {
        Some(id) => Err(format!("use-cases/{id}: no application composes it")),
        None => Ok(graph),
    }
}

/// Every page that heads a list of others, and the group of words that names it. The menu, the search
/// and the page take the name from there, so that one thing has one name.
const LISTS: [(&str, &str); 6] = [
    ("services/", "services"),
    ("applications/", "applications"),
    ("use-cases/", "usecases"),
    ("topics/", "topics"),
    ("rules/", "rules"),
    ("tests/", "tests"),
];

/// Every generated file, its path under the site directory first.
// The one projection of every input the site is built from; grouping them into a struct would
// only move the list without making it shorter.
#[allow(clippy::too_many_arguments)]
pub fn files(
    caps: &Value,
    words: &Words,
    about: &Words,
    topics: &Topics,
    cases: &Cases,
    openapi: &Value,
    evidence: &Evidence,
    commit: &str,
    built_at: &str,
) -> Result<Vec<(String, String)>, String> {
    let caps = caps.as_array().filter(|c| !c.is_empty());
    let caps = caps.ok_or("discovery found no capability")?;
    explained(caps, &about.by_lang[0])?;
    let order = topics.order(&words.by_lang[0])?;
    let graph = relations(topics, cases)?;
    let records = records(topics, cases);
    let operations = api_operations(openapi)?;
    let tools = openapi["x-mcp-tools"].as_array();
    let mcp_tools = tools.ok_or("openapi: the document names no MCP tools")?;
    let mut out = Vec::new();
    let mut llms = String::from("# weapon\n");
    let mut results = None;
    for (i, (lang, prefix)) in LANGS.iter().enumerate() {
        let site = Lang {
            lang,
            prefix,
            words: &words.by_lang[i],
            about: &about.by_lang[i],
            commit,
            built_at,
            mcp_tools,
        };
        let entries = site.capabilities(caps);
        let kinds = site.kinds(&entries);
        let mut told = topics.told(i, &order, evidence, commit, |path| site.url(path));
        let mut cases = cases.told(i, evidence, commit, |path| site.url(path));
        for (family, pages) in [
            (Family::Topic, &mut told),
            (Family::UseCase, &mut cases.use_cases),
            (Family::Application, &mut cases.applications),
            (Family::Service, &mut cases.services),
        ] {
            for page in pages {
                let id = (family, s(page, "id").to_string());
                let around = graph.context(&id, &records, i, site.words, &|path| site.url(path))?;
                page["around"] = json!(around);
                if s(page, "lab") == "editor" {
                    let every = site.words["examples"].as_array().into_iter().flatten();
                    let shown = every.map(|e| site.code("rhai", s(e, "path"), s(e, "code")));
                    page["examples"] = shown.collect();
                }
                let parts = parts::contents(family, page, site.words)?;
                let number = |p: &Value| (s(p, "id").to_string(), p["number"].clone());
                page["numbers"] = Value::Object(parts.iter().map(number).collect());
                page["parts"] = json!(parts);
            }
        }
        out.push((
            format!("data/{lang}.json"),
            site.shared(&entries, &kinds, &told, &cases, &operations)?,
        ));
        out.extend(site.pages(&entries, &kinds, &uses::way(evidence)));
        out.extend(site.topic_pages(&told));
        out.extend(site.case_pages(
            "use-cases",
            "usecases",
            "use-cases.html",
            "paper.html",
            &cases.use_cases,
        ));
        out.extend(site.case_pages(
            "applications",
            "applications",
            "applications.html",
            "paper.html",
            &cases.applications,
        ));
        out.extend(site.case_pages(
            "services",
            "services",
            "services.html",
            "paper.html",
            &cases.services,
        ));
        out.push(site.api_page());
        out.extend(site.rules_page());
        let suites = site.suites(evidence, &told, &cases)?;
        out.extend(site.test_pages(&suites, evidence.known.as_deref()));
        results.get_or_insert_with(|| published(&suites, evidence, commit));
        out.push((
            format!("static/data/search.{lang}.json"),
            site.search(&entries, &kinds, &told, &cases, &suites)?,
        ));
        llms.push_str(&site.llms(&entries, &told, &cases, &suites));
    }
    let servers = caps.iter().filter(|c| c["kind"] == "mcp_server");
    let papers = records.iter().flat_map(|(_, all)| all.values());
    let terms = words.same.iter().chain(&about.same);
    let terms = terms
        .chain(papers.flat_map(|w| &w.same))
        .map(String::as_str);
    let same: Vec<&str> = terms.chain(servers.map(|c| s(c, "name"))).collect();
    out.push(("data/same.json".into(), json!(same).to_string()));
    out.push(("static/data/capabilities.json".into(), pretty(&json!(caps))));
    let uses = &words.by_lang[0]["uses"]["all"];
    out.push(("static/data/uses.json".into(), pretty(uses)));
    out.push(("static/openapi.json".into(), pretty(openapi)));
    out.push((
        "static/data/build.json".into(),
        json!({ "commit": commit, "built_at": built_at, "results": evidence.known.is_some() })
            .to_string(),
    ));
    out.push(("static/data/tests.json".into(), results.unwrap_or_default()));
    out.push(("static/llms.txt".into(), llms));
    Ok(out)
}

/// Discovery and the words must name the same capabilities and kinds.
fn explained(caps: &[Value], about: &Value) -> Result<(), String> {
    let ids: Vec<&str> = caps.iter().map(|c| s(c, "id")).collect();
    let mut faults = Vec::new();
    for cap in caps {
        if about["about"][s(cap, "id")].is_null() {
            faults.push(format!("[about] lacks {} (en and cs)", s(cap, "id")));
        }
        if about["kinds"][s(cap, "kind")].is_null() {
            faults.push(format!("[kinds] lacks {} (en and cs)", s(cap, "kind")));
        }
    }
    for id in about["about"].as_object().into_iter().flat_map(Map::keys) {
        if !ids.contains(&id.as_str()) {
            faults.push(format!(
                "[about] explains {id}, which discovery does not find"
            ));
        }
    }
    if faults.is_empty() {
        return Ok(());
    }
    faults.dedup();
    Err(format!(
        "i18n/capabilities.toml:\n  {}",
        faults.join("\n  ")
    ))
}

struct Lang<'a> {
    lang: &'a str,
    prefix: &'a str,
    words: &'a Value,
    about: &'a Value,
    commit: &'a str,
    built_at: &'a str,
    /// The names of weapon's MCP tools, in its order.
    mcp_tools: &'a [Value],
}

impl Lang<'_> {
    fn url(&self, path: &str) -> String {
        format!("{ROOT}{}{path}", self.prefix)
    }

    fn source(&self, file: &str) -> String {
        format!("{REPO}/blob/{}/{file}", self.commit)
    }

    fn word(&self, group: &str, key: &str) -> &str {
        s(&self.words[group], key)
    }

    fn capabilities(&self, caps: &[Value]) -> Vec<Value> {
        let mut out: Vec<Value> = caps.iter().map(|c| self.capability(c)).collect();
        out.sort_by_key(|c| (order(s(c, "kind")), s(c, "name").to_string()));
        out
    }

    fn capability(&self, cap: &Value) -> Value {
        let (id, kind) = (s(cap, "id"), s(cap, "kind"));
        let run = &cap["invocation"];
        let args = run["args"].as_array().into_iter().flatten();
        let runs: Vec<&str> = std::iter::once(s(run, "program"))
            .chain(args.filter_map(Value::as_str))
            .filter(|w| !w.is_empty())
            .collect();
        let file = s(cap, "source").strip_prefix("./").unwrap_or_default();
        json!({
            "id": id,
            "name": s(cap, "name"),
            "kind": kind,
            "kind_label": s(&self.about["kinds"][kind], "label"),
            "kind_url": self.url(&kind_path(kind)),
            "about": s(&self.about["about"], id),
            "danger": s(cap, "danger"),
            "unread_code": cap["unread_code"].as_array().cloned().unwrap_or_default(),
            "danger_label": self.word("danger", s(cap, "danger")),
            "file": file,
            "file_url": self.source(file),
            "held": s(&self.words["uses"]["all"][id], "state"),
            "runs": runs.join(" "),
            "call": self.code("sh", "", &format!("weapon invoke {id}")),
            "command": self.code("sh", "", &runs.join(" ")),
            "url": self.url(&format!("c/{id}/")),
        })
    }

    fn kinds(&self, entries: &[Value]) -> Vec<Value> {
        CapabilityKind::names()
            .iter()
            .map(|k| (k, entries.iter().filter(|e| e["kind"] == **k).count()))
            .filter(|(_, n)| *n > 0)
            .map(|(k, n)| {
                let words = &self.about["kinds"][*k];
                json!({ "id": k, "label": s(words, "label"), "about": s(words, "about"),
                        "count": n, "url": self.url(&kind_path(k)) })
            })
            .collect()
    }

    /// What every template of this language reads.
    fn shared(
        &self,
        entries: &[Value],
        kinds: &[Value],
        topics: &[Value],
        cases: &Told,
        operations: &[Value],
    ) -> Result<String, String> {
        let mut all = self.words.clone();
        all["nav"] = json!(self.nav()?);
        self.links(&mut all);
        all["api"]["ops"] = json!(self.operations(operations)?);
        all["marks"] = json!(self.marks(cases)?);
        let tabs = all["surfaces"]["tabs"].as_array_mut();
        for tab in tabs.into_iter().flatten() {
            tab["block"] = self.block(tab);
        }
        all["start"]["block"] = self.block(&all["start"]);
        all["gate"]["block"] = self.code("json", "", s(&all["gate"], "line"));
        all["examples"] = Value::Null; // the page of the editor carries them
        all["rules"]["all"] = Value::Null; // their own page carries them
        all["tests"]["operations"] = Value::Null; // the page of the tests carries them
        all["uses"]["all"] = Value::Null; // the page of each capability carries its own
        all["lang"] = json!(self.lang);
        all["root"] = json!(ROOT);
        all["home"] = json!(self.url(""));
        all["list_url"] = json!(self.url("c/"));
        all["topics_url"] = json!(self.url("topics/"));
        all["use_cases_url"] = json!(self.url("use-cases/"));
        all["applications_url"] = json!(self.url("applications/"));
        all["api_url"] = json!(self.url("api/"));
        all["tests_url"] = json!(self.url("tests/"));
        all["services_url"] = json!(self.url("services/"));
        let short = |t: &Value| json!({ "title": t["title"], "about": t["about"], "url": t["url"], "lab": t["lab"] });
        all["topics_list"] = topics.iter().map(short).collect();
        let brief = |e: &Value| {
            json!({ "title": e["title"], "about": e["about"], "url": e["url"],
            "status": e["status"], "category": e["category"], "audience": e["audience"] })
        };
        all["use_cases_list"] = cases.use_cases.iter().map(&brief).collect();
        all["applications_list"] = cases.applications.iter().map(&brief).collect();
        all["services_list"] = cases.services.iter().map(&brief).collect();
        all["menus"] = self.menus(cases)?;
        all["repo"] = json!(REPO);
        all["commit"] = json!(self.commit);
        all["short"] = json!(self.commit.get(..8).unwrap_or(self.commit));
        all["items"] = json!(entries);
        all["kinds"] = json!(kinds);
        all["mcp_tools"] = json!(self.mcp_tools);
        all["origin"] = json!(ORIGIN);
        // Where weapon serve listens unless it is told otherwise.
        let server = format!("http://{}", Config::default().bind);
        all["labs"]["editor"]["server"] = json!(server);
        all["server"] = json!(server);
        all["lab_cases"] = lab_cases();
        all["graphs"] = json!({ "tools": self.tools() });
        Ok(pretty(&all))
    }

    /// The places the menu, the search and the footer lead to. The name of a list of pages is the one
    /// its own page has, and the line about the projects names those of `[[tools.items]]`.
    fn nav(&self) -> Result<Vec<Value>, String> {
        let mut out = Vec::new();
        for entry in self.words["nav"].as_array().into_iter().flatten() {
            let (mut entry, href) = (entry.clone(), s(entry, "href"));
            let list = LISTS.iter().find(|(path, _)| *path == href);
            if let Some((_, group)) = list {
                if !entry["label"].is_null() {
                    return Err(format!(
                        "[[nav]] {href}: its name stands in [{group}] title"
                    ));
                }
                entry["label"] = json!(self.word(group, "title"));
            }
            if href == "#tools" {
                entry["about"] = json!(self.projects());
            }
            for key in ["label", "about"] {
                if s(&entry, key).is_empty() {
                    return Err(format!("[[nav]] {href}: no {key}"));
                }
            }
            out.push(entry);
        }
        Ok(out)
    }

    /// The names of the projects as a sentence lists them.
    fn projects(&self) -> String {
        let items = self.words["tools"]["items"]
            .as_array()
            .into_iter()
            .flatten();
        let names: Vec<&str> = items.map(|i| s(i, "name")).collect();
        listed(&names, self.word("ui", "and"))
    }

    /// What the marks beside the use cases and applications mean: each that a list shows, once. The
    /// three shades are explained by their own panels.
    fn marks(&self, cases: &Told) -> Result<Vec<Value>, String> {
        let mut out: Vec<Value> = Vec::new();
        let used = |family: &[Value], key: &str| -> Vec<String> {
            family.iter().map(|e| s(e, key).to_string()).collect()
        };
        for (group, ids) in [
            ("category", used(&cases.use_cases, "category")),
            ("status", used(&cases.applications, "status")),
        ] {
            for id in ids {
                let label = &self.words[group][&id];
                let bands = self.words["usecases"]["bands"].as_array();
                let shade = bands.into_iter().flatten().any(|b| s(b, "code") == id);
                if shade || out.iter().any(|o| o["label"] == *label) {
                    continue;
                }
                let about = &self.words["meaning"][&id];
                if about.is_null() {
                    return Err(format!("i18n/site.toml: [meaning] lacks {id} (en and cs)"));
                }
                out.push(json!({ "group": group, "label": label, "about": about }));
            }
        }
        Ok(out)
    }

    /// The operations with what a caller has to know: what each says in this language, and every input
    /// with its words. The console has those of the operations it offers.
    fn operations(&self, operations: &[Value]) -> Result<Vec<Value>, String> {
        let console = &self.words["labs"]["console"];
        let one = |op: &Value| {
            let (mut op, path) = (op.clone(), s(op, "path"));
            let name = path.trim_start_matches('/');
            let asks = [&self.words["api"]["asks"][path], &console["asks"][name]];
            let ask = asks.into_iter().find_map(Value::as_str);
            op["about"] = json!(ask.unwrap_or(s(&op, "summary")));
            for input in op["inputs"].as_array_mut().into_iter().flatten() {
                let key = s(input, "name");
                let key = key.rsplit('.').next().unwrap_or(key);
                let own = &console["fields"][format!("{name}_{key}")];
                let routes = &self.words["api"]["fields"];
                let known = [
                    &routes[format!("{name}_{key}")],
                    &routes[key],
                    own,
                    &console["fields"][key],
                ];
                let word = known.into_iter().find_map(Value::as_str);
                input["about"] = json!(word.ok_or_else(|| {
                    format!("i18n/site.toml: [api.fields] lacks {key} of {path} (en and cs)")
                })?);
            }
            Ok(op)
        };
        operations.iter().map(one).collect()
    }

    /// The dropdowns of the navbar: one per `[[menus]]` entry, which names a family. The label,
    /// the address of the whole list and every item come from the family itself.
    fn menus(&self, cases: &Told) -> Result<Value, String> {
        let mut out = Vec::new();
        for menu in self.words["menus"].as_array().into_iter().flatten() {
            let id = s(menu, "id");
            let family = FAMILIES.iter().find(|(kind, _)| *kind == id);
            let (kind, group) =
                family.ok_or_else(|| format!("[[menus]]: `{id}` is no family of pages"))?;
            let entities = match *kind {
                "services" => &cases.services,
                "applications" => &cases.applications,
                _ => &cases.use_cases,
            };
            let items: Vec<Value> = entities
                .iter()
                .map(|e| json!({ "title": e["title"], "about": e["about"], "url": e["url"] }))
                .collect();
            out.push(json!({ "id": id, "label": self.word(group, "title"),
                             "all": self.word(group, "all"),
                             "url": self.url(&format!("{kind}/")), "items": items }));
        }
        Ok(json!(out))
    }

    /// Point every `href` at this language's own pages, and every tile at its topic.
    fn links(&self, value: &mut Value) {
        match value {
            Value::Object(map) => {
                if let Some(topic) = map.get("topic").and_then(Value::as_str) {
                    let url = self.url(&format!("topics/{topic}/"));
                    map.insert("url".into(), json!(url));
                }
                for (key, inner) in map {
                    match inner.as_str() {
                        Some(href) if key == "href" => *inner = json!(self.href(href)),
                        Some(text) if text.contains(TOPIC) => *inner = json!(self.topics(text)),
                        _ => self.links(inner),
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|v| self.links(v)),
            _ => {}
        }
    }

    /// A text with its links to topics, `](topic:id)` or `](topic:id#section)`, led to their pages. The
    /// gate refuses one that names no page or no section.
    fn topics(&self, text: &str) -> String {
        let mut parts = text.split(TOPIC);
        let mut out = parts.next().unwrap_or_default().to_string();
        for part in parts {
            let (to, rest) = part.split_once(')').unwrap_or((part, ""));
            let (id, section) = to.split_once('#').unwrap_or((to, ""));
            let mark = if section.is_empty() { "" } else { "#" };
            let page = self.url(&format!("topics/{id}/"));
            out.push_str(&format!("]({page}{mark}{section}){rest}"));
        }
        out
    }

    fn href(&self, href: &str) -> String {
        match href.strip_prefix('/') {
            Some(file) => format!("{ROOT}{file}"),
            None if !href.starts_with("https://") => self.url(href),
            None => href.into(),
        }
    }

    /// How the tools fit together: the projects of `[[tools.items]]` and what else stands in
    /// `[[tools.nodes]]`. Each edge is named by what it does.
    fn tools(&self) -> Value {
        let list = |key: &str| self.words["tools"][key].as_array().into_iter().flatten();
        let project = |i: &Value| {
            let mut node = i.clone();
            node["id"] = i["name"].clone();
            node["label"] = i["name"].clone();
            // The page of the project; how weapon works with it is linked beside its text.
            node["topic"] = Value::Null;
            node
        };
        let (mut nodes, mut edges) = (Vec::new(), Vec::new());
        for n in &list("nodes")
            .cloned()
            .chain(list("items").map(project))
            .collect::<Vec<_>>()
        {
            nodes.push(self.node(n));
            for (key, kind) in EDGES {
                let ends = n[key].as_array().into_iter().flatten();
                edges.extend(
                    ends.filter_map(Value::as_str)
                        .map(|to| edge(s(n, "id"), to, kind)),
                );
            }
        }
        self.graph("edges", nodes, edges)
    }

    fn node(&self, n: &Value) -> Value {
        let mut node = json!({ "id": n["id"], "label": n["label"], "role": n["kind"] });
        if let Some(topic) = n["topic"].as_str() {
            node["href"] = json!(self.url(&format!("topics/{topic}/")));
        } else if let Some(href) = n["href"].as_str() {
            node["href"] = json!(self.href(href));
        }
        node
    }

    /// A graph, its legend, and the same facts as rows of text.
    fn graph(&self, named: &str, nodes: Vec<Value>, edges: Vec<Value>) -> Value {
        let mut legend: Vec<Value> = Vec::new();
        for e in &edges {
            let kind = s(e, "kind");
            if !legend.iter().any(|l| l["kind"] == kind) {
                legend.push(json!({ "kind": kind, "label": self.word(named, kind) }));
            }
        }
        let label = |id: &Value| {
            let found = nodes.iter().find(|n| n["id"] == *id);
            found.map_or(Value::Null, |n| n["label"].clone())
        };
        let text: Vec<Value> = nodes
            .iter()
            .map(|n| {
                let out = edges.iter().filter(|e| e["source"] == n["id"]);
                let to: Vec<Value> = out.map(|e| label(&e["target"])).collect();
                json!({ "label": n["label"], "href": s(n, "href"), "to": to })
            })
            .collect();
        json!({ "data": { "nodes": nodes, "edges": edges }, "legend": legend, "text": text })
    }

    /// What uses a capability, each with its address, and the way that all of them share.
    fn uses(&self, id: &str, way: &[&Test]) -> Value {
        let mut uses = self.words["uses"]["all"][id].clone();
        type Address<'a> = &'a dyn Fn(&Value) -> String;
        let gate = |_: &Value| self.source(".ai/repo/ci/gates.yaml");
        let file = |u: &Value| self.source(s(u, "file"));
        let by = |u: &Value| self.url(&format!("c/{}/", s(u, "id")));
        let rule = |u: &Value| self.url(&format!("rules/#{}", s(u, "id")));
        let test = |u: &Value| match u["path"].as_str() {
            Some(path) => self.url(path),
            None => file(u),
        };
        let address: [(&str, Address); 5] = [
            ("gates", &gate),
            ("files", &file),
            ("by", &by),
            ("rules", &rule),
            ("tests", &test),
        ];
        for (kind, url) in address {
            let rows = uses.get_mut(kind).and_then(Value::as_array_mut);
            for one in rows.into_iter().flatten() {
                one["url"] = json!(url(one));
            }
        }
        let row = |t: &&Test| json!({ "name": t.name, "about": t.about, "state": t.state.key(), "url": self.url(&t.path()) });
        uses["way"] = way.iter().map(row).collect();
        uses
    }

    fn pages(&self, entries: &[Value], kinds: &[Value], way: &[&Test]) -> Vec<(String, String)> {
        let list = (self.word("list", "title"), "c/".to_string());
        let mut out = vec![
            self.page(
                "_index",
                "index.html",
                "",
                self.word("meta", "title"),
                self.word("meta", "description"),
                &[],
                json!({}),
                self.landing(),
            ),
            self.page(
                "c/_index",
                "list.html",
                "c/",
                list.0,
                self.word("list", "description"),
                &[],
                json!({}),
                json!([]),
            ),
        ];
        for k in kinds {
            let mine: Vec<&Value> = entries.iter().filter(|e| e["kind"] == k["id"]).collect();
            let path = kind_path(s(k, "id"));
            let file = format!("kind/{}", slug(s(k, "id")));
            out.push(self.page(
                &file,
                "kind.html",
                &path,
                s(k, "label"),
                s(k, "about"),
                std::slice::from_ref(&list),
                json!({ "kind": k, "items": mine }),
                json!([]),
            ));
        }
        for e in entries {
            let others = entries
                .iter()
                .filter(|o| o["kind"] == e["kind"] && o["id"] != e["id"]);
            let others: Vec<&Value> = others.collect();
            let trail = [list.clone(), (s(e, "kind_label"), kind_path(s(e, "kind")))];
            let path = format!("c/{}/", s(e, "id"));
            let rhai = format!("invoke(\"{}\", [])", s(e, "id"));
            let uses = self.uses(s(e, "id"), way);
            let title = format!("{} ({})", s(e, "name"), s(e, "kind_label"));
            out.push(self.page(
                &format!("c/{}", s(e, "id")),
                "capability.html",
                &path,
                &title,
                s(e, "about"),
                &trail,
                json!({ "item": e, "others": others, "uses": uses, "rhai": self.code("rhai", "", &rhai) }),
                json!([]),
            ));
        }
        out
    }

    /// The list of topics and a page for each, with its neighbours in reading order.
    fn topic_pages(&self, topics: &[Value]) -> Vec<(String, String)> {
        let list = (self.word("topics", "title"), "topics/".to_string());
        let mut out = vec![self.page(
            "topics/_index",
            "topics.html",
            "topics/",
            list.0,
            self.word("topics", "description"),
            &[],
            json!({}),
            json!([]),
        )];
        for (i, topic) in topics.iter().enumerate() {
            let mut model = json!({ "topic": self.whole("topics", topic) });
            for (key, at) in [("prev", i.checked_sub(1)), ("next", Some(i + 1))] {
                if let Some(near) = at.and_then(|at| topics.get(at)) {
                    model[key] = json!({ "title": near["title"], "url": near["url"] });
                }
            }
            let path = format!("topics/{}/", s(topic, "id"));
            let cited = topic["refs"].as_array().into_iter().flatten();
            let cited: Vec<Value> = cited
                .map(|r| json!({ "@type": "CreativeWork", "name": r["work"], "url": r["href"] }))
                .collect();
            out.push(self.page(
                &format!("topics/{}", s(topic, "id")),
                "topic.html",
                &path,
                s(topic, "title"),
                s(topic, "about"),
                std::slice::from_ref(&list),
                model,
                json!([{ "@type": "TechArticle", "headline": topic["title"],
                         "abstract": topic["about"], "inLanguage": self.lang,
                         "mainEntityOfPage": format!("{ORIGIN}{}", self.url(&path)),
                         "image": format!("{ORIGIN}{ROOT}{}", self.word("meta", "og_image")),
                         "author": { "@type": "Person", "name": "Tomas Korcak" },
                         "wordCount": topic["words"], "citation": cited }]),
            ));
        }
        out
    }

    /// The API reference: one page listing every OpenAPI operation, each with a stable anchor so
    /// a topic or a capability can link to the exact endpoint it describes.
    fn api_page(&self) -> (String, String) {
        let desc = summary(self.word("api", "description"));
        self.page(
            "api/_index",
            "api.html",
            "api/",
            self.word("api", "title"),
            &desc,
            &[],
            json!({}),
            json!([]),
        )
    }

    /// Each project rule with what holds it; no page where the repository has no rules.
    fn rules_page(&self) -> Option<(String, String)> {
        let all = self.words["rules"]["all"].as_array();
        let mut all = all.filter(|all| !all.is_empty())?.clone();
        let source = |file: &Value| self.source(file.as_str().unwrap_or_default());
        for rule in &mut all {
            rule["url"] = json!(source(&rule["file"]));
            for test in rule["tests"].as_array_mut().into_iter().flatten() {
                let row = test["row"].as_str().map(|row| self.url(row));
                test["url"] = json!(row.unwrap_or_else(|| source(&test["file"])));
                test["row"] = json!(test["row"].is_string());
            }
        }
        Some(self.page(
            "rules/_index",
            "rules.html",
            "rules/",
            self.word("rules", "title"),
            self.word("rules", "description"),
            &[],
            json!({ "rules": all }),
            json!([]),
        ))
    }

    /// Every suite with its tests, each with the claims of this language that rest on it.
    fn suites(
        &self,
        evidence: &Evidence,
        topics: &[Value],
        cases: &Told,
    ) -> Result<Vec<Value>, String> {
        let mut claims: Vec<(&str, Value)> = Vec::new();
        let told = topics.iter().chain(&cases.use_cases);
        for e in told.chain(&cases.applications).chain(&cases.services) {
            // What stands outside a section is claimed by the page.
            let page = json!({ "title": e["title"], "url": e["url"] });
            let rests = e["rests"].as_array().into_iter().flatten();
            claims.extend(rests.map(|r| (s(r, "id"), page.clone())));
            for section in e["sections"].as_array().into_iter().flatten() {
                let title = format!("{}: {}", s(e, "title"), s(section, "title"));
                let claim = json!({ "title": title, "url": format!("{}#{}", s(e, "url"), s(section, "id")) });
                let rests = section["rests"].as_array().into_iter().flatten();
                claims.extend(rests.map(|r| (s(r, "id"), claim.clone())));
            }
        }
        let row = |t: &Test| {
            let id = t.id();
            let cites = claims.iter().filter(|(of, _)| *of == id);
            let mut row = json!({
                "name": t.name, "about": t.about, "suite": t.suite, "state": t.state.key(),
                "source": format!("{}:{}", t.file, t.line),
                "source_url": format!("{REPO}/blob/{}/{}#L{}", self.commit, t.file, t.line),
                "url": self.url(&t.path()),
                "claims": cites.map(|(_, c)| c.clone()).collect::<Vec<_>>(),
            });
            for (key, value) in [("note", &t.note), ("took", &t.took), ("why", &t.why)] {
                if let Some(value) = value {
                    row[key] = json!(value);
                }
            }
            row
        };
        let mut out = Vec::new();
        for id in SUITES {
            let own = evidence.tests.iter().filter(|t| t.suite == id);
            let tests: Vec<Value> = own.map(row).collect();
            if tests.is_empty() {
                continue;
            }
            let words = &self.words["tests"]["suites"][id];
            if words.is_null() {
                return Err(format!(
                    "i18n/site.toml: [tests.suites] lacks {id} (en and cs)"
                ));
            }
            out.push(
                json!({ "id": id, "label": words["label"], "about": words["about"],
                             "url": self.url(&format!("tests/{id}/")), "tests": tests }),
            );
        }
        Ok(out)
    }

    /// How many tests there are, and with results how they ended: `185 tests, all passed`.
    fn ended(&self, id: &str, tests: &[Value], known: bool) -> String {
        let counts = &self.words["tests"]["counts"];
        let words = &counts[if counts[id].is_null() { "tests" } else { id }];
        let n = tests.len();
        let form = match n {
            1 => "one",
            2..=4 => "few",
            _ => "many",
        };
        let mut out = s(words, form).replace("{n}", &n.to_string());
        if known {
            let left = State::LeftOut.key();
            let left = tests.iter().filter(|t| t["state"] == left).count();
            let end = if left == 0 {
                s(words, "passed")
            } else {
                s(counts, "left")
            };
            let end = end.replace("{passed}", &(n - left).to_string());
            out.push_str(&format!(", {}", end.replace("{left}", &left.to_string())));
        }
        out
    }

    /// The table of all tests, and a page for each suite, where every test has its row.
    fn test_pages(&self, suites: &[Value], known: Option<&str>) -> Vec<(String, String)> {
        let list = (self.word("tests", "title"), "tests/".to_string());
        let states = |tests: &[&Value]| -> Value {
            let all = [
                State::Code,
                State::Neighbour,
                State::StandIn,
                State::Model,
                State::Measured,
                State::Published,
                State::LeftOut,
            ];
            let count = |state: State| {
                (
                    state,
                    tests.iter().filter(|t| t["state"] == state.key()).count(),
                )
            };
            let there = all.into_iter().map(count).filter(|(_, n)| *n > 0);
            there
                .map(|(state, n)| json!({ "id": state.key(), "count": n }))
                .collect()
        };
        let of = |suite: &'_ Value| -> Vec<Value> {
            suite["tests"].as_array().cloned().unwrap_or_default()
        };
        let every: Vec<Value> = suites.iter().flat_map(of).collect();
        let results = |id: &str, tests: &[Value]| {
            json!({ "known": known.is_some(), "ended": self.ended(id, tests, known.is_some()),
                    "date": known.unwrap_or_default(), "commit": &self.commit[..self.commit.len().min(7)],
                    "commit_url": format!("{REPO}/commit/{}", self.commit) })
        };
        let short: Vec<Value> = suites
            .iter()
            .map(|x| {
                json!({ "id": x["id"], "label": x["label"], "about": x["about"], "url": x["url"],
                             "count": of(x).len(), "ended": self.ended(s(x, "id"), &of(x), known.is_some()) })
            })
            .collect();
        let mut out = vec![self.page(
            "tests/_index",
            "tests.html",
            "tests/",
            list.0,
            self.word("tests", "description"),
            &[],
            json!({ "tests": every, "suites": short, "results": results("all", &every),
                    "operations": self.words["tests"].get("operations").unwrap_or(&json!({})),
                    "states": states(&every.iter().collect::<Vec<_>>()) }),
            json!([]),
        )];
        for suite in suites {
            let id = s(suite, "id");
            let tests = of(suite);
            out.push(self.page(
                &format!("tests/{id}"),
                "suite.html",
                &format!("tests/{id}/"),
                &format!("{}: {}", self.word("tests", "one"), s(suite, "label")),
                &summary(s(suite, "about")),
                std::slice::from_ref(&list),
                json!({ "suite": suite, "results": results(id, &tests), "states": states(&tests.iter().collect::<Vec<_>>()) }),
                json!([]),
            ));
        }
        out
    }

    /// A use case, application or service list and a page for each, with its neighbours and cross-links.
    /// `group` is the i18n group with the index title and description, `kind` the route segment.
    fn case_pages(
        &self,
        kind: &str,
        group: &str,
        index: &str,
        one: &str,
        entities: &[Value],
    ) -> Vec<(String, String)> {
        let list = (self.word(group, "title"), format!("{kind}/"));
        let mut out = vec![self.page(
            &format!("{kind}/_index"),
            index,
            &format!("{kind}/"),
            list.0,
            self.word(group, "description"),
            &[],
            json!({ "items": entities }),
            json!([]),
        )];
        for (i, e) in entities.iter().enumerate() {
            let mut model = json!({ "item": self.whole(kind, e) });
            for (key, at) in [("prev", i.checked_sub(1)), ("next", Some(i + 1))] {
                if let Some(near) = at.and_then(|at| entities.get(at)) {
                    model[key] = json!({ "title": near["title"], "url": near["url"] });
                }
            }
            let path = format!("{kind}/{}/", s(e, "id"));
            let cited = e["refs"].as_array().into_iter().flatten();
            let cited: Vec<Value> = cited
                .map(|r| json!({ "@type": "CreativeWork", "name": r["work"], "url": r["href"] }))
                .collect();
            let desc = summary(s(e, "about"));
            let at = format!("{ORIGIN}{}", self.url(&path));
            let author = json!({ "@type": "Person", "name": "Tomas Korcak" });
            let mut what = vec![
                json!({ "@type": "ScholarlyArticle", "headline": e["title"], "keywords": e["keywords"],
                        "abstract": e["about"], "inLanguage": self.lang, "mainEntityOfPage": at,
                        "image": format!("{ORIGIN}{ROOT}{}", self.word("meta", "og_image")),
                        "author": author, "wordCount": e["words"], "citation": cited }),
            ];
            if kind == "services" {
                what.push(json!({ "@type": "Service", "name": e["title"], "url": at,
                    "description": e["about"], "provider": { "@type": "Person",
                        "name": "Tomas Korcak",
                        "email": self.words["services"]["contact"]["email"] } }));
            }
            out.push(self.page(
                &format!("{kind}/{}", s(e, "id")),
                one,
                &path,
                s(e, "title"),
                &desc,
                std::slice::from_ref(&list),
                model,
                json!(what),
            ));
        }
        out
    }

    /// One piece of code for the component `Code`.
    fn code(&self, lang: &str, path: &str, text: &str) -> Value {
        code::block(lang, path, text, self.commit, |path| self.url(path))
    }

    /// The code an entry of the landing shows.
    fn block(&self, entry: &Value) -> Value {
        self.code(s(entry, "lang"), s(entry, "example"), s(entry, "code"))
    }

    /// Part the running text of an entity's own page from its blocks of code.
    fn parted(&self, entity: &mut Value, blocks: &[&str]) {
        let part = |of: &mut Value, key: &str| {
            if let Some(text) = of.get_mut(key) {
                let said = text.as_str().unwrap_or_default();
                *text = code::parts(said, self.commit, |path| self.url(path));
            }
        };
        blocks.iter().for_each(|key| part(entity, key));
        let sections = entity["sections"].as_array_mut().into_iter().flatten();
        sections.for_each(|section| part(section, "text"));
    }

    /// A case with what only its own page shows: its drawn figures, its revision and its citation.
    fn whole(&self, kind: &str, e: &Value) -> Value {
        let mut e = e.clone();
        for section in e["sections"].as_array_mut().into_iter().flatten() {
            if section["figure"].is_null() {
                continue;
            }
            let stated = section["figure"]["nodes"].as_array().into_iter().flatten();
            let nodes = stated.map(|n| self.node(n)).collect();
            let drawn = section["figure"]["edges"].as_array().into_iter().flatten();
            let part = |x: &Value, i: usize| x[i].as_str().unwrap_or("default").to_string();
            let edges = drawn
                .map(|x| edge(&part(x, 0), &part(x, 1), &part(x, 2)))
                .collect();
            let mut graph = self.graph("figure_edges", nodes, edges);
            own_words(&mut graph["legend"], &section["figure"]["legend"]);
            section["figure"]["graph"] = graph;
        }
        if e["registers"].is_array() {
            e["register_graph"] = self.registers(&e["registers"]);
        }
        let url = format!("{ORIGIN}{}", self.url(&format!("{kind}/{}/", s(&e, "id"))));
        let revision = self.commit.get(..8).unwrap_or(self.commit);
        e["revision"] = json!(revision);
        e["date"] = json!(self.built_at.get(..10).unwrap_or(self.built_at));
        let cite = paper::bibtex(s(&e, "id"), s(&e, "title"), &url, revision, self.built_at);
        e["bibtex"] = self.code("bibtex", "", &cite);
        self.parted(&mut e, &[OPENING.as_slice(), CLOSING.as_slice()].concat());
        e
    }

    /// Which register says what to ask the next one. A node leads to its entry on the same page.
    fn registers(&self, all: &Value) -> Value {
        let all: Vec<&Value> = all.as_array().into_iter().flatten().collect();
        let role = |access: &str| match access {
            "anyone" => "surface",
            "person" => "core",
            _ => "defense",
        };
        let node = |r: &&Value| {
            let id = s(r, "id");
            json!({ "id": id, "label": r["name"], "role": role(s(r, "access")), "href": format!("#register-{id}") })
        };
        let nodes = all.iter().map(node).collect();
        let before = |r: &&Value| {
            let id = s(r, "id").to_string();
            let after = r["after"].as_array().cloned().unwrap_or_default();
            after
                .iter()
                .filter_map(Value::as_str)
                .map(|from| edge(from, &id, "default"))
                .collect::<Vec<_>>()
        };
        let edges = all.iter().flat_map(before).collect();
        let mut graph = self.graph("figure_edges", nodes, edges);
        own_words(
            &mut graph["legend"],
            &self.words["services"]["registers"]["legend"],
        );
        graph
    }

    /// One content file: its front matter is the page's whole model.
    #[allow(clippy::too_many_arguments)]
    fn page(
        &self,
        file: &str,
        template: &str,
        path: &str,
        title: &str,
        description: &str,
        trail: &[(&str, String)],
        model: Value,
        more: Value,
    ) -> (String, String) {
        // The head of a page and its data show the marks of code as they are, so they go.
        let description = &description.replace('`', "");
        let full = |p: &str| format!("{ORIGIN}{}", self.url(p));
        let mut crumbs = vec![json!({ "name": self.word("ui", "start"), "url": self.url("") })];
        for (name, at) in trail {
            crumbs.push(json!({ "name": name, "url": self.url(at) }));
        }
        if !path.is_empty() {
            let item = &model["item"]["name"];
            let name = item.as_str().unwrap_or(title);
            crumbs.push(json!({ "name": name, "url": self.url(path), "code": item.is_string() }));
        }
        let steps: Vec<Value> = crumbs
            .iter()
            .enumerate()
            .map(|(i, c)| {
                json!({ "@type": "ListItem", "position": i + 1, "name": c["name"],
                    "item": format!("{ORIGIN}{}", s(c, "url")) })
            })
            .collect();
        let mut graph = vec![
            json!({ "@type": "WebPage", "@id": full(path), "url": full(path), "name": title,
                    "description": description, "inLanguage": self.lang }),
            json!({ "@type": "BreadcrumbList", "itemListElement": steps }),
        ];
        graph.extend(more.as_array().cloned().unwrap_or_default());
        let ld = json!({ "@context": "https://schema.org", "@graph": graph });
        let mut extra = json!({
            "crumbs": crumbs,
            "canonical": full(path),
            "alternates": LANGS.map(|(l, p)| json!({
                "lang": l, "path": format!("{ROOT}{p}{path}"),
                "url": format!("{ORIGIN}{ROOT}{p}{path}") })),
            "jsonld": ld.to_string().replace("</", "<\\/"),
        });
        for (key, value) in model.as_object().into_iter().flatten() {
            extra[key] = value.clone();
        }
        // The addresses before the move to Zola were `c/<id>.html`.
        let old = file.starts_with("c/") && !file.ends_with("_index") && self.prefix.is_empty();
        // The page of a capability that is gone leads to the list of those there are.
        let gone = self.words["list"]["gone"].as_array();
        let gone = gone.filter(|_| file == "c/_index").into_iter().flatten();
        let prefix = self.prefix;
        let mut aliases: Vec<String> = gone
            .filter_map(Value::as_str)
            .map(|id| format!("{prefix}c/{id}"))
            .collect();
        if old {
            aliases.push(format!("{file}.html"));
        } else if self.prefix.is_empty() {
            let html: Vec<String> = aliases.iter().map(|a| format!("{a}.html")).collect();
            aliases.extend(html);
        }
        let title = if path.is_empty() {
            title.into()
        } else {
            format!("{title} · weapon")
        };
        let mut front = json!({ "title": title, "description": description,
                                "template": template, "extra": extra });
        if !aliases.is_empty() {
            front["aliases"] = json!(aliases);
        }
        let suffix = if self.prefix.is_empty() {
            String::new()
        } else {
            format!(".{}", self.lang)
        };
        let front = toml::to_string(&front).expect("TOML has no null: a page model holds one");
        (
            format!("content/{file}{suffix}.md"),
            format!("+++\n{front}+++\n"),
        )
    }

    fn landing(&self) -> Value {
        let items = self.words["faq"]["items"].as_array().into_iter().flatten();
        let asked: Vec<Value> = items
            .map(|i| {
                json!({ "@type": "Question", "name": i["q"],
                    "acceptedAnswer": { "@type": "Answer", "text": i["a"] } })
            })
            .collect();
        json!([
            { "@type": "WebSite", "name": "weapon", "url": format!("{ORIGIN}{}", self.url("")),
              "inLanguage": self.lang },
            { "@type": "SoftwareApplication", "name": "weapon",
              "applicationCategory": "SecurityApplication",
              "operatingSystem": "macOS, Linux, Windows", "codeRepository": REPO,
              "description": self.word("meta", "description"),
              "offers": { "@type": "Offer", "price": "0", "priceCurrency": "USD" } },
            { "@type": "FAQPage", "mainEntity": asked },
        ])
    }

    fn search(
        &self,
        entries: &[Value],
        kinds: &[Value],
        topics: &[Value],
        cases: &Told,
        suites: &[Value],
    ) -> Result<String, String> {
        let mut rows: Vec<Value> = self
            .nav()?
            .iter()
            .map(|n| {
                json!({ "name": n["label"], "about": n["about"], "url": self.href(s(n, "href")),
                    "kind": self.word("ui", "explore") })
            })
            .collect();
        // The API page and what the foot of every page links to.
        rows.push(
            json!({ "name": self.word("api", "title"), "about": self.word("api", "description"),
                "url": self.url("api/"), "kind": self.word("api", "one") }),
        );
        for column in self.words["footer"].as_array().into_iter().flatten() {
            let links = column["links"].as_array().into_iter().flatten();
            rows.extend(links.filter(|l| s(l, "href") != "api/").map(|l| {
                json!({ "name": l["label"], "about": "", "url": self.href(s(l, "href")),
                        "kind": column["title"] })
            }));
        }
        let contact = &self.words["services"]["contact"];
        rows.push(json!({ "name": contact["title"], "about": contact["text"],
            "url": format!("{}#contact", self.url("services/")),
            "kind": self.word("services", "one") }));
        for (group, family) in [
            ("services", &cases.services),
            ("usecases", &cases.use_cases),
            ("applications", &cases.applications),
        ] {
            rows.extend(family.iter().map(|e| {
                json!({ "name": e["title"], "about": e["about"], "url": e["url"],
                        "kind": self.word(group, "one") })
            }));
        }
        rows.extend(topics.iter().map(|t| {
            json!({ "name": t["title"], "about": t["about"], "url": t["url"],
                    "kind": self.word("topics", "one") })
        }));
        rows.extend(suites.iter().map(|x| {
            json!({ "name": x["label"], "about": x["about"], "url": x["url"],
                    "kind": self.word("tests", "one") })
        }));
        rows.extend(kinds.iter().map(|k| {
            json!({ "name": k["label"], "about": k["about"], "url": k["url"],
                    "kind": self.word("list", "kind") })
        }));
        rows.extend(entries.iter().map(|e| {
            json!({ "name": e["name"], "about": e["about"], "url": e["url"],
                    "kind": e["kind_label"] })
        }));
        // A script shows them as they are, so the marks of code go.
        Ok(json!(rows).to_string().replace('`', ""))
    }

    fn llms(&self, entries: &[Value], topics: &[Value], cases: &Told, suites: &[Value]) -> String {
        let mut out = format!(
            "\n## {}\n\n> {}\n\n{}\n\n",
            self.word("ui", "lang_name"),
            self.word("meta", "description"),
            self.word("ui", "footer_note"),
        );
        // The same content for a program: what the site serves as data.
        for (file, name) in [
            ("openapi.json", "data_api"),
            ("data/capabilities.json", "data_list"),
        ] {
            out.push_str(&format!(
                "- [{file}]({ORIGIN}{ROOT}{file}): {}\n",
                self.word("ui", name)
            ));
        }
        let served = cases.services.iter().chain(&cases.use_cases);
        for e in served.chain(&cases.applications) {
            let (name, about) = (s(e, "title"), s(e, "about"));
            out.push_str(&format!("- [{name}]({ORIGIN}{}): {about}\n", s(e, "url")));
        }
        for t in topics {
            let (name, about) = (s(t, "title"), s(t, "about"));
            out.push_str(&format!("- [{name}]({ORIGIN}{}): {about}\n", s(t, "url")));
        }
        for x in suites {
            let (name, about) = (s(x, "label"), s(x, "about"));
            let one = self.word("tests", "one");
            out.push_str(&format!(
                "- [{one}: {name}]({ORIGIN}{}): {about}\n",
                s(x, "url")
            ));
        }
        let data = self.word("tests", "data");
        out.push_str(&format!(
            "- [tests.json]({ORIGIN}{ROOT}data/tests.json): {data}\n"
        ));
        for e in entries {
            let (name, about) = (s(e, "name"), s(e, "about"));
            out.push_str(&format!("- [{name}]({ORIGIN}{}): {about}\n", s(e, "url")));
        }
        out
    }
}

/// The results as data, in the default language.
fn published(suites: &[Value], evidence: &Evidence, commit: &str) -> String {
    pretty(
        &json!({ "commit": commit, "results": evidence.known.is_some(), "ran_on": evidence.known, "suites": suites }),
    )
}

fn edge(source: &str, target: &str, kind: &str) -> Value {
    json!({ "source": source, "target": target, "kind": kind })
}

/// The log records and the callers that two labs show: the cases which the Rust tests judge.
fn lab_cases() -> Value {
    let all: Value = serde_json::from_str(include_str!("../../../tests/lab-vectors.json"))
        .expect("the cases are JSON");
    let audit = all["audit"].as_array().into_iter().flatten();
    let records = audit.map(|case| (s(case, "in").to_string(), case["out"].clone()));
    json!({ "records": records.collect::<serde_json::Map<_, _>>(), "callers": all["detect"] })
}

fn order(kind: &str) -> usize {
    let names = CapabilityKind::names();
    let at = names.iter().position(|k| *k == kind);
    at.unwrap_or(names.len())
}

fn slug(kind: &str) -> String {
    kind.replace('_', "-")
}

fn kind_path(kind: &str) -> String {
    format!("kind/{}/", slug(kind))
}

/// The operations a text can name with `](op:name)`: those that HTTP and MCP both have.
pub fn operations(openapi: &Value) -> Result<Vec<Operation>, String> {
    let all = api_operations(openapi)?;
    let both = all.iter().filter_map(|op| {
        let tool = op["tool"].as_str()?;
        Some(Operation {
            name: tool.trim_start_matches("weapon_").into(),
            anchor: s(op, "anchor").into(),
            tool: tool.into(),
        })
    });
    Ok(both.collect())
}

/// Every operation of the OpenAPI document, sorted by path then method, each with a stable anchor
/// — its `operationId`, or a slug of the method and path — so a page links to the exact endpoint.
fn api_operations(openapi: &Value) -> Result<Vec<Value>, String> {
    let paths = openapi["paths"]
        .as_object()
        .ok_or("openapi: the document has no paths object")?;
    const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];
    let mut out = Vec::new();
    for (path, item) in paths {
        for method in METHODS {
            let Some(op) = item.get(method).filter(|o| o.is_object()) else {
                continue;
            };
            let fallback: String = format!("{method}-{path}")
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            let anchor = op["operationId"].as_str().unwrap_or(&fallback);
            let name = path[1..].replace('/', "_");
            let tool = format!("weapon_{name}");
            let mcp = openapi["x-mcp-tools"].as_array().into_iter().flatten();
            let body = &op["requestBody"]["content"]["application/json"];
            let mut inputs = Vec::new();
            for p in op["parameters"].as_array().into_iter().flatten() {
                inputs.push(json!({ "name": p["name"], "place": p["in"],
                    "type": typed(&p["schema"]), "required": p["required"] == true,
                    "one_of": p["schema"]["enum"], "example": p["example"] }));
            }
            fields("", &body["schema"], &mut inputs);
            let example = Some(&body["example"]).filter(|e| !e.is_null());
            out.push(json!({
                "method": method.to_uppercase(),
                "path": path,
                "summary": s(op, "summary"),
                "anchor": anchor,
                "token": op["security"].is_array(),
                "how": if op["x-requests"].is_array() { "socket" } else if op["x-page"] == true { "page" } else { "call" },
                "tool": mcp.into_iter().find(|t| **t == *tool),
                "inputs": inputs,
                "example": example.unwrap_or(&body["schema"]["examples"][0]),
            }));
        }
    }
    Ok(out)
}

/// The inputs a JSON Schema names, one row each; those of an object inside stand under its name.
fn fields(under: &str, schema: &Value, out: &mut Vec<Value>) {
    let required = |key: &str| {
        let mut names = schema["required"].as_array().into_iter().flatten();
        names.any(|n| *n == *key)
    };
    for (key, field) in schema["properties"].as_object().into_iter().flatten() {
        let name = format!("{under}{key}");
        if field["properties"].is_object() {
            fields(&format!("{name}."), field, out);
        } else {
            out.push(json!({ "name": name, "place": "body", "type": typed(field),
                "required": required(key), "one_of": field["enum"] }));
        }
    }
}

/// The type of a field as JSON Schema names it; `string[]` is a list of texts.
fn typed(schema: &Value) -> String {
    match (s(schema, "type"), s(&schema["items"], "type")) {
        ("array", of) => format!("{}[]", if of.is_empty() { "any" } else { of }),
        (own, _) => own.to_string(),
    }
}

pub(crate) fn s<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

/// Names as a sentence lists them.
fn listed(names: &[&str], and: &str) -> String {
    match names {
        [others @ .., before, last] => {
            let others: String = others.iter().map(|name| format!("{name}, ")).collect();
            format!("{others}{before} {and} {last}")
        }
        _ => names.concat(),
    }
}

/// A meta description within the 50-to-170-character window the gate asks for, from a longer
/// `about`: the whole text when it already fits, else its first sentences up to the window, else
/// a word-boundary cut with an ellipsis. Lengths are counted in characters, as the gate counts.
fn summary(about: &str) -> String {
    const MIN: usize = 50;
    const MAX: usize = 170;
    if about.chars().count() <= MAX {
        return about.to_string();
    }
    let (mut end, mut count, mut prev) = (None, 0usize, '\0');
    for (at, c) in about.char_indices() {
        count += 1;
        if count > MAX {
            break;
        }
        if c == ' ' && matches!(prev, '.' | '!' | '?') && count > MIN {
            end = Some(at);
        }
        prev = c;
    }
    if let Some(at) = end {
        return about[..at].trim_end().to_string();
    }
    let (mut cut, mut count) = (0, 0usize);
    for (at, c) in about.char_indices() {
        count += 1;
        if count >= MAX {
            break;
        }
        if c == ' ' {
            cut = at;
        }
    }
    format!("{}…", about[..cut].trim_end())
}

fn pretty(value: &Value) -> String {
    format!("{value:#}\n")
}

/// A figure may say in its own words what its arrows mean; the others keep those of every figure.
fn own_words(legend: &mut Value, words: &Value) {
    for line in legend.as_array_mut().into_iter().flatten() {
        if let Some(word) = words[s(line, "kind")].as_str() {
            line["label"] = json!(word);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{listed, summary};

    #[test]
    fn a_figure_names_its_arrows_in_its_own_words() {
        use super::own_words;
        use serde_json::{json, Value};
        let mut legend = json!([{ "kind": "surface", "label": "evidence" }, { "kind": "peer", "label": "exchange" }]);
        own_words(&mut legend, &json!({ "surface": "a share" }));
        assert_eq!(legend[0]["label"], "a share");
        assert_eq!(legend[1]["label"], "exchange");
        own_words(&mut legend, &Value::Null);
        assert_eq!(legend[0]["label"], "a share");
    }

    #[test]
    fn a_legend_names_each_kind_of_arrow_once() {
        use super::Lang;
        use serde_json::json;
        let words = json!({ "edges": { "use": "uses", "hold": "holds" } });
        let lang = Lang {
            lang: "en",
            prefix: "",
            words: &words,
            about: &json!({}),
            commit: "",
            built_at: "",
            mcp_tools: &[],
        };
        let nodes = ["a", "b"].map(|id| json!({ "id": id, "label": id }));
        let edge = |from, to, kind| json!({ "source": from, "target": to, "kind": kind });
        let edges = vec![
            edge("a", "b", "use"),
            edge("b", "a", "use"),
            edge("a", "a", "hold"),
        ];
        let drawn = lang.graph("edges", nodes.to_vec(), edges);
        let legend =
            json!([{ "kind": "use", "label": "uses" }, { "kind": "hold", "label": "holds" }]);
        assert_eq!(drawn["legend"], legend);
    }

    #[test]
    fn a_list_says_what_it_holds_or_that_it_may_hold_anything() {
        use super::typed;
        use serde_json::json;
        assert_eq!(typed(&json!({ "type": "string" })), "string");
        let texts = json!({ "type": "array", "items": { "type": "string" } });
        assert_eq!(typed(&texts), "string[]");
        assert_eq!(typed(&json!({ "type": "array" })), "any[]");
    }

    #[test]
    fn names_are_listed_as_a_sentence_lists_them() {
        for (names, wanted) in [
            (&[][..], ""),
            (&["a"], "a"),
            (&["a", "b"], "a and b"),
            (&["a", "b", "c"], "a, b and c"),
        ] {
            assert_eq!(listed(names, "and"), wanted);
        }
    }

    #[test]
    fn a_short_about_is_its_own_description() {
        let about = "A developer host hands an attacker a map; weapon reads it read-only.";
        assert_eq!(summary(about), about);
    }

    #[test]
    fn a_long_about_is_cut_at_a_sentence_close_inside_the_window() {
        let about = "weapon reads the host read-only, the same enumeration an intruder performs. \
                     Then it records the surface as dated evidence and bounds every scan by a scope \
                     the operator can prove before anything runs on the wire.";
        let got = summary(about);
        assert_eq!(
            got,
            "weapon reads the host read-only, the same enumeration an intruder performs."
        );
        assert!((50..=170).contains(&got.chars().count()));
    }

    #[test]
    fn with_no_sentence_close_it_cuts_at_a_word_and_adds_an_ellipsis() {
        let about = "weapon indexes the capabilities a host already carries and models their use \
                     without ever running one to classify it, and records the surface as dated \
                     evidence bounded by a scope the operator can prove before anything runs";
        assert!(about.chars().count() > 170);
        let got = summary(about);
        assert!(got.ends_with('…'));
        assert!((50..=170).contains(&got.chars().count()));
        // The ellipsis follows a whole word: drop it and the rest is a prefix of the original.
        let body = got.trim_end_matches('…');
        assert!(about.starts_with(body));
        assert!(!body.ends_with(' '));
    }

    #[test]
    fn length_is_counted_in_characters_not_bytes() {
        // Each `č` is two bytes but one character; a 120-character Czech text already fits.
        let about = "č".repeat(120);
        assert_eq!(summary(&about), about);
        // 200 characters must be cut to at most 170 characters, never 170 bytes.
        let long = "č".repeat(200);
        assert!(summary(&long).chars().count() <= 170);
    }
}
