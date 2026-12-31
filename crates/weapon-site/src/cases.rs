//! Use cases, applications and services: the tasks people do with weapon, the engagements that
//! compose them, and the work the practice offers a client. One file per entity under
//! `i18n/use-cases/`, `i18n/applications/` and `i18n/services/`, in the same mark grammar as the topics — a work is cited `[@key]`, a topic named `](topic:id)`, a source file
//! `](src:path)`. Every count, cross-link, back-link and reference is derived here, once per
//! language. The front matter carries the identity, the state and the bidirectional cross-refs;
//! the body carries the prose, and `boundary`/`does_not_fit` are required, because a catalogue
//! that only says where a thing fits is marketing, not an honest tool.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::model::{self, Words};
use crate::paper;
use crate::parts;
use crate::project::s;
use crate::relations::{self, Family};
use crate::suites::{Evidence, CONNECTIONS};
use crate::topics::{cites, files_of, marks, operations_of, tests_of, Mark};

/// The states an entity may declare, strongest first. The label is localised in the template.
/// Words a reader takes in per minute.
const PACE: usize = 200;

/// Required keys of a use case.
const USE_CASE_KEYS: [&str; 9] = [
    "title",
    "about",
    "abstract",
    "situation",
    "outcome",
    "boundary",
    "sections",
    "category",
    "audience",
];
/// Required keys of an application.
const APPLICATION_KEYS: [&str; 8] = [
    "title",
    "about",
    "abstract",
    "context",
    "fits",
    "does_not_fit",
    "sections",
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
    "outcome",
    "sections",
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
/// them. Whether the pages they name exist is asked where the pages are related.
pub fn load(
    works: &str,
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
        faults = cases.faults();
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

/// What stands behind a page: a program that does it, with its tests.
const DONE: &str = "shipped";
/// What no text may call its case, in the order of the languages.
const HALF: [&str; 2] = ["*partial*", "*zčásti*"];

/// The state of a page is never typed. A service is the work of people. Any other page describes a
/// method or a model that weapon does not carry out, or it says what weapon does, and then a test
/// has to back it: there is no state between, so nothing half done is shown.
fn status(family: Family, entity: &Value) -> &'static str {
    match family {
        Family::Service => "people",
        _ if entity["modelled"] == true => "research",
        _ => DONE,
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
pub(crate) fn prose(entity: &Value) -> String {
    let all = relations::blocks(entity).into_iter().map(|(_, text)| text);
    all.collect::<Vec<_>>().join("\n")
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
    fn faults(&self) -> Vec<String> {
        let mut out = Vec::new();
        let keys: [&[&str]; 3] = [&USE_CASE_KEYS, &APPLICATION_KEYS, &SERVICE_KEYS];
        for ((family, all), keys) in self.records().into_iter().zip(keys) {
            for (id, words) in all {
                self.one(family, id, words, keys, &mut out);
                out.extend(parts::faults(family, id, &words.by_lang[0]));
            }
        }
        out
    }

    fn one(&self, family: Family, id: &str, words: &Words, keys: &[&str], out: &mut Vec<String>) {
        for key in keys {
            if words.by_lang[0][*key].is_null() {
                out.push(format!("{id}: no {key}"));
            }
        }
        if !words.by_lang[0]["status"].is_null() {
            out.push(format!(
                "{id}: `status` is derived, a record does not state it"
            ));
        }
        let modelled = &words.by_lang[0]["modelled"];
        if !(modelled.is_null() || *modelled == true) {
            out.push(format!("{id}: `modelled` is `true` or it is not there"));
        }
        for (told, half) in words.by_lang.iter().zip(HALF) {
            if prose(told).contains(half) {
                out.push(format!(
                    "{id}: the text calls it {half}; finish the work, or say who does it"
                ));
            }
        }
        if status(family, &words.by_lang[0]) == DONE
            && tests_of(&prose(&words.by_lang[0])).is_empty()
        {
            out.push(format!(
                "{id}: no test backs what it says; name one, or finish the work"
            ));
        }
        let [en, cs] = [0, 1].map(|i| marks(&prose(&words.by_lang[i])));
        for (mark, value) in &en {
            if *mark == Mark::Cite && !self.works.contains_key(value) {
                out.push(format!("{id}: {value} is no known work"));
            }
        }
        if en != cs {
            out.push(format!("{id}: the languages cite or link different things"));
        }
    }

    /// The records of each family, for the relations between pages.
    pub(crate) fn records(&self) -> [(Family, &BTreeMap<String, Words>); 3] {
        [
            (Family::UseCase, &self.use_cases),
            (Family::Application, &self.applications),
            (Family::Service, &self.services),
        ]
    }

    /// Every work a use case, an application or a service cites.
    pub fn cited(&self) -> Vec<String> {
        let all = self.use_cases.values().chain(self.applications.values());
        let all = all.chain(self.services.values());
        all.flat_map(|w| cites(&prose(&w.by_lang[0]))).collect()
    }

    /// Every test an entity says it rests on, with the entity.
    pub fn tests(&self) -> Vec<(String, String)> {
        self.named(tests_of)
    }

    /// Every operation an entity names, with the entity.
    pub fn operations(&self) -> Vec<(String, String)> {
        self.named(operations_of)
    }

    /// Every file an entity leads to, with the entity.
    pub fn files(&self) -> Vec<(String, String)> {
        self.named(files_of)
    }

    fn named(&self, of: fn(&str) -> Vec<String>) -> Vec<(String, String)> {
        let families = [&self.use_cases, &self.applications, &self.services];
        let named = |(id, words): (&String, &Words)| {
            let at = id.clone();
            let all = of(&prose(&words.by_lang[0])).into_iter();
            all.map(move |t| (at.clone(), t))
        };
        families.into_iter().flatten().flat_map(named).collect()
    }

    /// Everything that keeps a use case or a service from being a paper, in either language.
    pub fn papers(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (id, words) in self.use_cases.iter().chain(&self.services) {
            for (i, (lang, _)) in crate::LANGS.iter().enumerate() {
                out.extend(paper::faults(id, lang, &words.by_lang[i]));
            }
        }
        out
    }

    /// Every family of one language, rendered: marks turned into links and numbered references.
    pub fn told(
        &self,
        lang: usize,
        evidence: &Evidence,
        commit: &str,
        url: impl Fn(&str) -> String,
    ) -> Told {
        let [use_cases, applications, services] = self
            .records()
            .map(|(family, all)| self.render(lang, family, all, evidence, commit, &url));
        Told {
            use_cases,
            applications,
            services,
        }
    }

    fn render(
        &self,
        lang: usize,
        family: Family,
        from: &BTreeMap<String, Words>,
        evidence: &Evidence,
        commit: &str,
        url: &dyn Fn(&str) -> String,
    ) -> Vec<Value> {
        let kind = family.path();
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
                    let mut text = evidence.sources(&paper::referred(text, &floats), lang, commit);
                    text = relations::linked(&evidence.linked(&text, url), url);
                    for (i, mark) in cited.iter().enumerate() {
                        let n = i + 1;
                        text =
                            text.replace(&format!("[@{mark}]"), &format!("[\\[{n}\\]](#ref-{n})"));
                    }
                    json!(text)
                };
                let loose = relations::blocks(&entity).into_iter();
                let loose = loose.filter(|(section, _)| section.is_none());
                let loose: Vec<String> = loose.map(|(_, text)| text).collect();
                entity["rests"] = evidence.rests(&loose.join("\n"), url);
                let mut connections = evidence.connections(&text, lang, commit, url);
                let some = CONNECTIONS.iter().any(|k| connections[*k] != json!([]));
                connections["without"] = match entity["without"].is_object() {
                    true => entity["without"].clone(),
                    false => json!({}),
                };
                if some && paper::FAMILIES.contains(&family) {
                    entity["connections"] = connections;
                }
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
                let band = band_of(s(&entity, "category"));
                entity["id"] = json!(id);
                entity["kind"] = json!(kind);
                entity["status"] = json!(status(family, &entity));
                entity["band"] = json!(band);
                entity["art"] = json!(art(id));
                entity["url"] = json!(url(&format!("{kind}/{id}/")));
                entity["words"] = json!(words);
                entity["minutes"] = json!(words.div_ceil(PACE));
                entity["refs"] = cited.iter().map(|k| self.works[k].clone()).collect();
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

    fn use_case(extra: &str) -> String {
        format!(
            "category = \"recon\"\naudience = \"red-team\"\n\
             capabilities = []\n\
             title = {{ en = \"Prove scope\", cs = \"Dokázat rozsah\" }}\n\
             about = {{ en = \"About en\", cs = \"O cs\" }}\n\
             [situation]\nen = \"A scan [@t1046].\"\ncs = \"Sken [@t1046].\"\n\
             [outcome]\nen = \"Held [@saltzer]. See [code](src:a.rs).\"\n\
             cs = \"Drží [@saltzer]. Viz [kód](src:a.rs).\"\n\
             [boundary]\nen = \"It does recon only.\"\ncs = \"Jen recon.\"\n\
             [abstract]\nen = \"[Held](test:proofs/a).\"\ncs = \"[Drží](test:proofs/a).\"\n{extra}\
             [[sections]]\nid = \"s\"\ntitle = {{ en = \"First\", cs = \"První\" }}\n\
             [sections.text]\nen = \"See [recon](topic:scoped-recon).\"\n\
             cs = \"Viz [recon](topic:scoped-recon).\""
        )
    }

    fn application(ucs: &str) -> String {
        format!(
            "use_cases = [{ucs}]\n\
             title = {{ en = \"Pentest\", cs = \"Penetrační test\" }}\n\
             about = {{ en = \"About en\", cs = \"O cs\" }}\n\
             [context]\nen = \"A test [@t1046].\"\ncs = \"Test [@t1046].\"\n\
             [fits]\nen = \"Fits here.\"\ncs = \"Hodí se sem.\"\n\
             [does_not_fit]\nen = \"Not a C2.\"\ncs = \"Není C2.\"\n\
             [abstract]\nen = \"[Held](test:proofs/a).\"\ncs = \"[Drží](test:proofs/a).\"\n\
             [[sections]]\nid = \"s\"\ntitle = {{ en = \"First\", cs = \"První\" }}\n\
             [sections.text]\nen = \"Works [@saltzer].\"\ncs = \"Funguje [@saltzer].\""
        )
    }

    fn service(apps: &str) -> String {
        format!(
            "applications = [{apps}]\n\
             title = {{ en = \"Vetting\", cs = \"Prověrka\" }}\n\
             about = {{ en = \"About en\", cs = \"O cs\" }}\n\
             [context]\nen = \"A question.\"\ncs = \"Otázka.\"\n\
             [supplies]\nen = \"A name.\"\ncs = \"Jméno.\"\n\
             [deliverable]\nen = \"A file [@saltzer].\"\ncs = \"Spis [@saltzer].\"\n\
             [basis]\nen = \"A mandate.\"\ncs = \"Mandát.\"\n\
             [does_not_fit]\nen = \"Not a person.\"\ncs = \"Ne osobu.\"\n\
             [outcome]\nen = \"It holds.\"\ncs = \"Platí to.\"\n\
             [abstract]\nen = \"Short.\"\ncs = \"Krátce.\"\n\
             [[sections]]\nid = \"s\"\ntitle = {{ en = \"First\", cs = \"První\" }}\n\
             [sections.text]\nen = \"See [recon](topic:scoped-recon).\"\n\
             cs = \"Viz [recon](topic:scoped-recon).\""
        )
    }

    fn whole() -> Cases {
        let ucs = [("prove".to_string(), use_case(""))];
        let apps = [("pentest".to_string(), application("\"prove\""))];
        let services = [
            ("vet".to_string(), service("\"pentest\"")),
            ("watch".to_string(), service("")),
        ];
        load(WORKS, &ucs, &apps, &services).unwrap()
    }

    #[test]
    fn a_whole_family_resolves_its_links_and_numbers() {
        let cases = whole();
        let told = cases.told(0, &Evidence::default(), "abc", |p| format!("/w/{p}"));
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
        assert_eq!(app[0]["minutes"], 1);
        // A service is rendered the same way.
        let vet = &told.services[0];
        assert_eq!(vet["url"], "/w/services/vet/");
        assert_eq!(vet["status"], "people");
        assert_eq!(app[0]["status"], "shipped");
        assert_eq!(vet["deliverable"], "A file [\\[1\\]](#ref-1).");
    }

    #[test]
    fn a_service_without_its_basis_is_refused() {
        let bad =
            service("\"ghost\"").replace("[basis]\nen = \"A mandate.\"\ncs = \"Mandát.\"\n", "");
        let said = load(WORKS, &[], &[], &[("vet".into(), bad)]).unwrap_err();
        assert!(said.contains("vet: no basis"), "{said}");
    }

    #[test]
    fn a_missing_block_is_refused() {
        let bad = use_case("").replace(
            "[boundary]\nen = \"It does recon only.\"\ncs = \"Jen recon.\"\n",
            "",
        );
        let said = load(WORKS, &[("prove".into(), bad)], &[], &[]).unwrap_err();
        assert!(said.contains("prove: no boundary"));
    }

    #[test]
    fn the_state_is_derived_and_what_no_test_backs_is_refused() {
        let ask = |text: String| load(WORKS, &[("prove".into(), text)], &[], &[]);
        let state = |text: String| {
            let told = ask(text)?.told(0, &Evidence::default(), "abc", |p| p.into());
            Ok::<_, String>(told.use_cases[0]["status"].clone())
        };
        let untested = || use_case("").replace("(test:proofs/a)", "(src:a.rs)");
        assert_eq!(state(use_case("")).unwrap(), "shipped");
        let modelled = format!("modelled = true\n{}", untested());
        assert_eq!(state(modelled).unwrap(), "research");
        let said = ask(untested()).err().unwrap();
        assert!(said.contains("prove: no test backs what it says"), "{said}");
        let typed = format!("status = \"partial\"\n{}", use_case(""));
        let said = ask(typed).err().unwrap();
        assert!(said.contains("prove: `status` is derived"), "{said}");
        let unclear = format!("modelled = \"yes\"\n{}", use_case(""));
        let said = ask(unclear).err().unwrap();
        assert!(said.contains("prove: `modelled` is `true` or"), "{said}");
        for half in HALF {
            let text = use_case("").replace("Sken [@t1046].", &format!("Sken {half} [@t1046]."));
            let text = text.replace("A scan [@t1046].", &format!("A scan {half} [@t1046]."));
            let said = ask(text).err().unwrap();
            let told = format!("the text calls it {half}");
            assert!(said.contains(&told), "{said}");
        }
    }

    #[test]
    fn broken_references_are_refused() {
        // The works file itself must parse before anything is checked against it.
        let said = load("broken =", &[], &[], &[]).unwrap_err();
        assert!(said.contains("i18n"));
    }

    #[test]
    fn a_case_that_is_not_whole_is_refused() {
        // A file that model::load itself rejects is named, not swallowed.
        let bad = "title = { en = \"Only one language\" }".to_string();
        let said = load(WORKS, &[("half".into(), bad)], &[], &[]).unwrap_err();
        assert!(said.contains("half:"));
    }

    #[test]
    fn an_unknown_work_is_refused() {
        let uc = use_case("").replace("[@t1046]", "[@ghostwork]");
        let said = load(WORKS, &[("prove".into(), uc)], &[], &[]).unwrap_err();
        assert!(said.contains("prove: ghostwork is no known work"), "{said}");
    }

    #[test]
    fn the_languages_must_cite_the_same_marks() {
        let uc = use_case("").replace("cs = \"Sken [@t1046].\"", "cs = \"Sken.\"");
        let apps = [("pentest".to_string(), application("\"prove\""))];
        let said = load(WORKS, &[("prove".into(), uc)], &apps, &[]).unwrap_err();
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
