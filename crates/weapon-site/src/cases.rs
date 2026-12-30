//! Use cases, applications and services: the tasks people do with weapon, the engagements that
//! compose them, and the work the practice offers a client. One file per entity under
//! `i18n/use-cases/`, `i18n/applications/` and `i18n/services/`, in the same mark grammar as the topics — a work is cited `[@key]`, a topic named `](topic:id)`, a source file
//! `](src:path)`. Every count, cross-link, back-link and reference is derived here, once per
//! language. The front matter carries the identity, the state and the bidirectional cross-refs;
//! the body carries the prose, and `boundary`/`does_not_fit` are required, because a catalogue
//! that only says where a thing fits is marketing, not an honest tool.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Map, Value};

use crate::model::{self, Words};
use crate::paper;
use crate::project::{s, REPO};
use crate::suites::Evidence;
use crate::topics::{cites, marks, tests_of, Mark};

/// The states an entity may declare, strongest first. The label is localised in the template.
const STATUS: [&str; 3] = ["shipped", "partial", "research"];
/// Words a reader takes in per minute.
const PACE: usize = 200;

/// Required keys of a use case.
const USE_CASE_KEYS: [&str; 11] = [
    "title",
    "about",
    "abstract",
    "situation",
    "outcome",
    "boundary",
    "sections",
    "status",
    "category",
    "audience",
    "applications",
];
/// Required keys of an application.
const APPLICATION_KEYS: [&str; 9] = [
    "title",
    "about",
    "abstract",
    "context",
    "fits",
    "does_not_fit",
    "sections",
    "status",
    "use_cases",
];
/// Required keys of a service: what the client brings, what they get, and on what lawful basis.
const SERVICE_KEYS: [&str; 11] = [
    "title",
    "about",
    "abstract",
    "context",
    "supplies",
    "deliverable",
    "basis",
    "does_not_fit",
    "sections",
    "status",
    "applications",
];
/// The prose blocks a reader reads before the sections; the ones an entity lacks are skipped.
pub(crate) const OPENING: [&str; 10] = [
    "abstract",
    "question",
    "evidence",
    "situation",
    "context",
    "fits",
    "does_not_fit",
    "supplies",
    "deliverable",
    "basis",
];
/// The prose blocks after the sections.
pub(crate) const CLOSING: [&str; 2] = ["boundary", "outcome"];

/// Every use case, application and service by its id, and the works they may cite.
#[derive(Debug)]
pub struct Cases {
    use_cases: BTreeMap<String, Words>,
    applications: BTreeMap<String, Words>,
    services: BTreeMap<String, Words>,
    works: Map<String, Value>,
}

/// The rendered entities of one language, each family in a stable order by id.
pub struct Told {
    pub use_cases: Vec<Value>,
    pub applications: Vec<Value>,
    pub services: Vec<Value>,
}

/// Read the works, the use cases, the applications and the services, or answer everything that is wrong with
/// them. `topics` is the set of topic ids a `](topic:id)` link may name.
pub fn load(
    works: &str,
    topics: &BTreeSet<String>,
    use_cases: &[(String, String)],
    applications: &[(String, String)],
    services: &[(String, String)],
) -> Result<Cases, String> {
    let works = model::load(works)?.by_lang[0]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut faults = Vec::new();
    let use_cases = read(use_cases, &mut faults);
    let applications = read(applications, &mut faults);
    let services = read(services, &mut faults);
    let cases = Cases {
        use_cases,
        applications,
        services,
        works,
    };
    if faults.is_empty() {
        faults = cases.faults(topics);
    }
    if faults.is_empty() {
        Ok(cases)
    } else {
        Err(format!(
            "i18n/use-cases + i18n/applications + i18n/services:\n  {}",
            faults.join("\n  ")
        ))
    }
}

fn read(list: &[(String, String)], faults: &mut Vec<String>) -> BTreeMap<String, Words> {
    let mut out = BTreeMap::new();
    for (id, text) in list {
        match model::load(text) {
            Ok(words) => {
                out.insert(id.clone(), words);
            }
            Err(why) => faults.push(format!("{id}: {why}")),
        }
    }
    out
}

/// The abstract and every prose block of one entity, as one text, for counting words and marks.
fn prose(entity: &Value) -> String {
    let mut out: Vec<String> = Vec::new();
    let block = |key: &&str| s(entity, key).to_string();
    out.extend(OPENING.iter().map(block));
    let stated = entity["contributions"].as_array().into_iter().flatten();
    out.extend(stated.filter_map(Value::as_str).map(String::from));
    let sections = entity["sections"].as_array().into_iter().flatten();
    out.extend(sections.map(paper::section));
    out.extend(CLOSING.iter().map(block));
    out.join("\n")
}

/// The band a case belongs to: `white` (authorized work), `grey` (at the victim's side) or
/// `dark` (the adversary we model). The functional categories (recon, detection, triage,
/// assurance) are all white work; only `grey` and `dark` name themselves, and an application —
/// which carries no category — is white.
fn band_of(category: &str) -> &'static str {
    match category {
        "grey" => "grey",
        "dark" => "dark",
        _ => "white",
    }
}

/// A deterministic square sigil for a card: a left-right-symmetric 5x5 grid seeded by the id,
/// drawn in the colour of its box, which the style sets by band and theme. Every card gets a unique but on-brand
/// illustration — derived, never a stock photo — in the one look (black, white, one signal red).
fn art(id: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let mut cells = String::new();
    for row in 0..5u32 {
        for col in 0..5u32 {
            let bit = row * 5 + col.min(4 - col);
            if (hash >> bit) & 1 == 1 {
                let (x, y) = (col * 5, row * 5);
                cells.push_str(&format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"4\" height=\"4\"/>"
                ));
            }
        }
    }
    format!(
        "<svg viewBox=\"0 0 25 25\" xmlns=\"http://www.w3.org/2000/svg\" fill=\"currentColor\" \
         aria-hidden=\"true\">{cells}</svg>"
    )
}

impl Cases {
    fn faults(&self, topics: &BTreeSet<String>) -> Vec<String> {
        let mut out = Vec::new();
        for (id, words) in &self.use_cases {
            self.one(id, words, &USE_CASE_KEYS, topics, &mut out);
        }
        for (id, words) in &self.applications {
            self.one(id, words, &APPLICATION_KEYS, topics, &mut out);
        }
        for (id, words) in &self.services {
            self.one(id, words, &SERVICE_KEYS, topics, &mut out);
        }
        self.linked(
            "use case",
            &self.use_cases,
            "applications",
            &self.applications,
            Some("use_cases"),
            &mut out,
        );
        self.linked(
            "application",
            &self.applications,
            "use_cases",
            &self.use_cases,
            Some("applications"),
            &mut out,
        );
        // Neither a service nor an application names what leads to it: `told` derives that side.
        self.linked(
            "use case",
            &self.use_cases,
            "services",
            &self.services,
            None,
            &mut out,
        );
        self.linked(
            "service",
            &self.services,
            "applications",
            &self.applications,
            None,
            &mut out,
        );
        out
    }

    fn one(
        &self,
        id: &str,
        words: &Words,
        keys: &[&str],
        topics: &BTreeSet<String>,
        out: &mut Vec<String>,
    ) {
        for key in keys {
            if words.by_lang[0][*key].is_null() {
                out.push(format!("{id}: no {key}"));
            }
        }
        let status = s(&words.by_lang[0], "status");
        if !status.is_empty() && !STATUS.contains(&status) {
            out.push(format!("{id}: status `{status}` is not one of {STATUS:?}"));
        }
        let [en, cs] = [0, 1].map(|i| marks(&prose(&words.by_lang[i])));
        for (mark, value) in &en {
            let known = match mark {
                Mark::Cite => self.works.contains_key(value),
                Mark::Topic => topics.contains(value),
                Mark::Source | Mark::Test => true,
            };
            if !known {
                out.push(format!("{id}: {value} is no known work or topic"));
            }
        }
        if en != cs {
            out.push(format!("{id}: the languages cite or link different things"));
        }
    }

    /// Every id `from` names in `key` must exist in `to` and, where `back` is given, name
    /// `from` back in it.
    fn linked(
        &self,
        what: &str,
        from: &BTreeMap<String, Words>,
        key: &str,
        to: &BTreeMap<String, Words>,
        back: Option<&str>,
        out: &mut Vec<String>,
    ) {
        for (id, words) in from {
            for other in words.by_lang[0][key].as_array().into_iter().flatten() {
                let other = other.as_str().unwrap_or_default();
                match to.get(other) {
                    None => out.push(format!(
                        "{what} {id}: names {key} `{other}`, which does not exist"
                    )),
                    Some(peer) => {
                        let Some(back) = back else { continue };
                        let mut back_to = peer.by_lang[0][back]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str);
                        if !back_to.any(|b| b == id) {
                            out.push(format!(
                                "{what} {id}: `{other}` does not name it back in {back}"
                            ));
                        }
                    }
                }
            }
        }
    }

    /// Every work a use case, an application or a service cites.
    pub fn cited(&self) -> Vec<String> {
        let all = self.use_cases.values().chain(self.applications.values());
        let all = all.chain(self.services.values());
        all.flat_map(|w| cites(&prose(&w.by_lang[0]))).collect()
    }

    /// Every test an entity says it rests on, with the entity.
    pub fn tests(&self) -> Vec<(String, String)> {
        let families = [&self.use_cases, &self.applications, &self.services];
        let named = |(id, words): (&String, &Words)| {
            let at = id.clone();
            tests_of(&prose(&words.by_lang[0]))
                .into_iter()
                .map(move |t| (at.clone(), t))
        };
        families.into_iter().flatten().flat_map(named).collect()
    }

    /// Everything that keeps a use case from being a paper, in either language.
    pub fn papers(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (id, words) in &self.use_cases {
            for (i, (lang, _)) in crate::LANGS.iter().enumerate() {
                out.extend(paper::faults(id, lang, &words.by_lang[i]));
            }
        }
        out
    }

    /// Every family of one language, rendered: marks turned into links and numbered references,
    /// cross-links resolved to their peer's page. An application learns here which services
    /// draw on it, so that side of the link is never typed.
    pub fn told(
        &self,
        lang: usize,
        topics: &[String],
        evidence: &Evidence,
        commit: &str,
        url: impl Fn(&str) -> String,
    ) -> Told {
        let mut use_cases = self.render(
            lang,
            "use-cases",
            &self.use_cases,
            "applications",
            "applications",
            &self.applications,
            topics,
            evidence,
            commit,
            &url,
        );
        let mut applications = self.render(
            lang,
            "applications",
            &self.applications,
            "use_cases",
            "use-cases",
            &self.use_cases,
            topics,
            evidence,
            commit,
            &url,
        );
        let mut services = self.render(
            lang,
            "services",
            &self.services,
            "applications",
            "applications",
            &self.applications,
            topics,
            evidence,
            commit,
            &url,
        );
        for app in &mut applications {
            let names = |s: &&Value| {
                let links = s["links"].as_array().into_iter().flatten();
                links.into_iter().any(|l| l["id"] == app["id"])
            };
            let offered: Vec<Value> = services
                .iter()
                .filter(names)
                .map(|s| json!({ "title": s["title"], "url": s["url"] }))
                .collect();
            app["services"] = json!(offered);
        }
        let named = |case: &Value, service: &Value| {
            let ids = case["services"].as_array().into_iter().flatten();
            ids.into_iter().any(|id| *id == service["id"])
        };
        let brief = |e: &Value| json!({ "title": e["title"], "url": e["url"] });
        for service in &mut services {
            let of = use_cases.iter().filter(|case| named(case, service));
            let cases: Vec<Value> = of.map(brief).collect();
            service["cases"] = json!(cases);
        }
        for case in &mut use_cases {
            let of = services.iter().filter(|service| named(case, service));
            let offered: Vec<Value> = of.map(brief).collect();
            case["services"] = json!(offered);
        }
        Told {
            use_cases,
            applications,
            services,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render(
        &self,
        lang: usize,
        kind: &str,
        from: &BTreeMap<String, Words>,
        key: &str,
        peer_kind: &str,
        to: &BTreeMap<String, Words>,
        topics: &[String],
        evidence: &Evidence,
        commit: &str,
        url: &dyn Fn(&str) -> String,
    ) -> Vec<Value> {
        from.iter()
            .map(|(id, words)| {
                let mut entity = words.by_lang[lang].clone();
                let text = prose(&entity);
                let mut cited: Vec<String> = Vec::new();
                for c in cites(&text) {
                    if !cited.contains(&c) {
                        cited.push(c);
                    }
                }
                let floats = paper::floats(&entity, lang);
                let finish = |text: &str| -> Value {
                    let mut text = paper::referred(text, &floats)
                        .replace("](src:", &format!("]({REPO}/blob/{commit}/"));
                    text = evidence.linked(&text, url);
                    for topic in topics {
                        let at = url(&format!("topics/{topic}/"));
                        text = text.replace(&format!("](topic:{topic})"), &format!("]({at})"));
                    }
                    for (i, mark) in cited.iter().enumerate() {
                        let n = i + 1;
                        text =
                            text.replace(&format!("[@{mark}]"), &format!("[\\[{n}\\]](#ref-{n})"));
                    }
                    json!(text)
                };
                for block in OPENING.into_iter().chain(CLOSING) {
                    if !entity[block].is_null() {
                        entity[block] = finish(s(&entity, block));
                    }
                }
                for section in entity["sections"].as_array_mut().into_iter().flatten() {
                    section["rests"] = evidence.rests(&paper::section(section), url);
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
                let stated = entity
                    .get_mut("contributions")
                    .and_then(Value::as_array_mut);
                for stated in stated.into_iter().flatten() {
                    *stated = finish(stated.as_str().unwrap_or_default());
                }
                paper::numbered(&mut entity, &floats);
                let words = text.split_whitespace().count();
                let links: Vec<Value> = entity[key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter_map(|oid| {
                        to.get(oid).map(|peer| {
                            json!({
                                "id": oid,
                                "title": peer.by_lang[lang]["title"],
                                "about": peer.by_lang[lang]["about"],
                                "status": peer.by_lang[lang]["status"],
                                "url": url(&format!("{peer_kind}/{oid}/")),
                            })
                        })
                    })
                    .collect();
                let band = band_of(s(&entity, "category"));
                entity["id"] = json!(id);
                entity["kind"] = json!(kind);
                entity["band"] = json!(band);
                entity["art"] = json!(art(id));
                entity["url"] = json!(url(&format!("{kind}/{id}/")));
                entity["words"] = json!(words);
                entity["minutes"] = json!(words.div_ceil(PACE));
                entity["refs"] = cited.iter().map(|k| self.works[k].clone()).collect();
                entity["links"] = json!(links);
                entity
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORKS: &str = "[saltzer]\nby = \"S\"\nwork = \"Protection\"\nhref = \"https://e.org/\"\n\
                         [t1046]\nby = \"M\"\nwork = \"T1046\"\nhref = \"https://e.org/t\"";

    fn use_case(apps: &str, extra: &str) -> String {
        format!(
            "category = \"recon\"\naudience = \"red-team\"\nstatus = \"partial\"\n\
             capabilities = []\napplications = [{apps}]\n\
             title = {{ en = \"Prove scope\", cs = \"Dokázat rozsah\" }}\n\
             about = {{ en = \"About en\", cs = \"O cs\" }}\n\
             [situation]\nen = \"A scan [@t1046].\"\ncs = \"Sken [@t1046].\"\n\
             [outcome]\nen = \"Held [@saltzer]. See [code](src:a.rs).\"\n\
             cs = \"Drží [@saltzer]. Viz [kód](src:a.rs).\"\n\
             [boundary]\nen = \"It does recon only.\"\ncs = \"Jen recon.\"\n\
             [abstract]\nen = \"Short.\"\ncs = \"Krátce.\"\n{extra}\
             [[sections]]\nid = \"s\"\ntitle = {{ en = \"First\", cs = \"První\" }}\n\
             [sections.text]\nen = \"See [recon](topic:scoped-recon).\"\n\
             cs = \"Viz [recon](topic:scoped-recon).\""
        )
    }

    fn application(ucs: &str) -> String {
        format!(
            "status = \"shipped\"\nuse_cases = [{ucs}]\n\
             title = {{ en = \"Pentest\", cs = \"Penetrační test\" }}\n\
             about = {{ en = \"About en\", cs = \"O cs\" }}\n\
             [context]\nen = \"A test [@t1046].\"\ncs = \"Test [@t1046].\"\n\
             [fits]\nen = \"Fits here.\"\ncs = \"Hodí se sem.\"\n\
             [does_not_fit]\nen = \"Not a C2.\"\ncs = \"Není C2.\"\n\
             [abstract]\nen = \"Short.\"\ncs = \"Krátce.\"\n\
             [[sections]]\nid = \"s\"\ntitle = {{ en = \"First\", cs = \"První\" }}\n\
             [sections.text]\nen = \"Works [@saltzer].\"\ncs = \"Funguje [@saltzer].\""
        )
    }

    fn service(apps: &str) -> String {
        format!(
            "status = \"partial\"\napplications = [{apps}]\n\
             title = {{ en = \"Vetting\", cs = \"Prověrka\" }}\n\
             about = {{ en = \"About en\", cs = \"O cs\" }}\n\
             [context]\nen = \"A question.\"\ncs = \"Otázka.\"\n\
             [supplies]\nen = \"A name.\"\ncs = \"Jméno.\"\n\
             [deliverable]\nen = \"A file [@saltzer].\"\ncs = \"Spis [@saltzer].\"\n\
             [basis]\nen = \"A mandate.\"\ncs = \"Mandát.\"\n\
             [does_not_fit]\nen = \"Not a person.\"\ncs = \"Ne osobu.\"\n\
             [abstract]\nen = \"Short.\"\ncs = \"Krátce.\"\n\
             [[sections]]\nid = \"s\"\ntitle = {{ en = \"First\", cs = \"První\" }}\n\
             [sections.text]\nen = \"See [recon](topic:scoped-recon).\"\n\
             cs = \"Viz [recon](topic:scoped-recon).\""
        )
    }

    fn topics() -> BTreeSet<String> {
        BTreeSet::from(["scoped-recon".to_string()])
    }

    fn whole() -> Cases {
        let ucs = [("prove".to_string(), use_case("\"pentest\"", ""))];
        let apps = [("pentest".to_string(), application("\"prove\""))];
        let services = [
            ("vet".to_string(), service("\"pentest\"")),
            ("watch".to_string(), service("")),
        ];
        load(WORKS, &topics(), &ucs, &apps, &services).unwrap()
    }

    #[test]
    fn a_whole_pair_resolves_links_numbers_and_cross_refs() {
        let cases = whole();
        let told = cases.told(
            0,
            &["scoped-recon".into()],
            &Evidence::default(),
            "abc",
            |p| format!("/w/{p}"),
        );
        let app = &told.applications;
        let one = &told.use_cases[0];
        assert_eq!(one["url"], "/w/use-cases/prove/");
        assert_eq!(one["kind"], "use-cases");
        // The two cites become [1] and [2] in first-mention order (situation, then outcome).
        assert_eq!(one["refs"][0]["work"], "T1046");
        assert_eq!(one["refs"][1]["work"], "Protection");
        assert_eq!(one["situation"], "A scan [\\[1\\]](#ref-1).");
        let text = one["sections"][0]["text"].as_str().unwrap();
        assert_eq!(text, "See [recon](/w/topics/scoped-recon/).");
        // The cross-link resolves to the application's own page, in this language.
        assert_eq!(one["links"][0]["url"], "/w/applications/pentest/");
        assert_eq!(one["links"][0]["title"], "Pentest");
        assert_eq!(app[0]["links"][0]["url"], "/w/use-cases/prove/");
        assert_eq!(app[0]["minutes"], 1);
        // A service is rendered the same way, and only the one that names it is on its page.
        let vet = &told.services[0];
        assert_eq!(vet["url"], "/w/services/vet/");
        assert_eq!(vet["deliverable"], "A file [\\[1\\]](#ref-1).");
        assert_eq!(vet["links"][0]["url"], "/w/applications/pentest/");
        let offered = json!([{ "title": "Vetting", "url": "/w/services/vet/" }]);
        assert_eq!(app[0]["services"], offered);
    }

    #[test]
    fn a_service_without_its_basis_or_with_an_unknown_application_is_refused() {
        let bad =
            service("\"ghost\"").replace("[basis]\nen = \"A mandate.\"\ncs = \"Mandát.\"\n", "");
        let said = load(WORKS, &topics(), &[], &[], &[("vet".into(), bad)]).unwrap_err();
        assert!(said.contains("vet: no basis"), "{said}");
        assert!(said.contains("service vet: names applications `ghost`, which does not exist"));
    }

    #[test]
    fn a_missing_block_a_bad_status_and_a_broken_cross_ref_are_refused() {
        // boundary dropped, status unknown, applications names one that does not exist.
        let bad = use_case("\"ghost\"", "").replace("status = \"partial\"", "status = \"nope\"");
        let bad = bad.replace(
            "[boundary]\nen = \"It does recon only.\"\ncs = \"Jen recon.\"\n",
            "",
        );
        let said = load(WORKS, &topics(), &[("prove".into(), bad)], &[], &[]).unwrap_err();
        assert!(said.contains("prove: no boundary"));
        assert!(said.contains("status `nope`"));
        assert!(said.contains("names applications `ghost`, which does not exist"));
    }

    #[test]
    fn broken_references_are_refused() {
        // The works file itself must parse before anything is checked against it.
        let said = load("broken =", &topics(), &[], &[], &[]).unwrap_err();
        assert!(said.contains("i18n"));
    }

    #[test]
    fn a_case_that_is_not_whole_is_refused() {
        // A file that model::load itself rejects is named, not swallowed.
        let bad = "title = { en = \"Only one language\" }".to_string();
        let said = load(WORKS, &topics(), &[("half".into(), bad)], &[], &[]).unwrap_err();
        assert!(said.contains("half:"));
    }

    #[test]
    fn a_one_sided_cross_ref_and_an_unknown_mark_are_refused() {
        // The application does not name the use case back.
        let ucs = [("prove".to_string(), use_case("\"pentest\"", ""))];
        let apps = [("pentest".to_string(), application(""))];
        let said = load(WORKS, &topics(), &ucs, &apps, &[]).unwrap_err();
        assert!(said.contains("`pentest` does not name it back in use_cases"));
        // An unknown topic and an unknown work.
        let uc = use_case("\"pentest\"", "")
            .replace("topic:scoped-recon", "topic:ghost")
            .replace("[@t1046]", "[@ghostwork]");
        let apps = [("pentest".to_string(), application("\"prove\""))];
        let said = load(WORKS, &topics(), &[("prove".into(), uc)], &apps, &[]).unwrap_err();
        assert!(said.contains("ghost is no known work or topic"));
        assert!(said.contains("ghostwork is no known work or topic"));
    }

    #[test]
    fn the_languages_must_cite_the_same_marks() {
        let uc = use_case("\"pentest\"", "").replace("cs = \"Sken [@t1046].\"", "cs = \"Sken.\"");
        let apps = [("pentest".to_string(), application("\"prove\""))];
        let said = load(WORKS, &topics(), &[("prove".into(), uc)], &apps, &[]).unwrap_err();
        assert!(said.contains("cite or link different things"));
    }

    #[test]
    fn the_band_follows_the_category() {
        assert_eq!(band_of("grey"), "grey");
        assert_eq!(band_of("dark"), "dark");
        assert_eq!(band_of("recon"), "white");
        assert_eq!(band_of(""), "white");
    }

    #[test]
    fn the_sigil_is_deterministic_and_takes_the_colour_of_its_box() {
        // Same input, same art — it is derived from the id, never random.
        assert_eq!(art("gray-harbor"), art("gray-harbor"));
        // A fixed ink would vanish in one of the two themes.
        assert!(art("x").contains("currentColor") && !art("x").contains("fill=\"#"));
        // Two different ids draw different sigils.
        assert_ne!(art("alpha"), art("omega"));
        let one = art("prove-scope-containment");
        assert!(one.starts_with("<svg") && one.contains("<rect"));
    }
}
