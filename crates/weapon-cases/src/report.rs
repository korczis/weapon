//! The text for a client, in English or Czech, and the manifest that a machine reads. Both are made from the
//! same state and name the hash of its last line, so an old report can be told from a new one.
//!
//! Whatever is uncertain stands in the text: what nobody reviewed, what contradicts, which source did not
//! answer, and what the method cannot show.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::acquisition::{self, Acquisition, Kind};
use crate::case::{Case, Judged};
use crate::cite::Cite;
use crate::item::{Course, Holds, State, KINDS};
use crate::journal::hash;
use crate::measure::Stage;
use crate::outcome::Outcome;
use crate::pack::{self, End, LACKS};
use crate::redact::redact;
use crate::store::Cases;
use crate::who::Eyes;

/// The form of the manifest.
pub const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Cs,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub text: String,
    pub manifest: Value,
}

/// A text of somebody else, on one line and without a meaning in Markdown.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in redact(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
    {
        if c.is_control() {
            continue;
        }
        if "\\`*_[]<>#|!".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// What a client reads for the names of the program: the facts, and the values that a fact may only have.
#[derive(Deserialize)]
struct Named {
    kind: BTreeMap<String, pack::Text>,
    fact: BTreeMap<String, pack::Text>,
    value: BTreeMap<String, pack::Text>,
    /// What happened to the material, for the page alone.
    step: BTreeMap<String, pack::Text>,
}

static NAMED: LazyLock<Named> =
    LazyLock::new(|| toml::from_str(include_str!("../words.toml")).expect("read by a test"));

struct Words(Language);

impl Words {
    fn of<'a>(&self, both: [&'a str; 2]) -> &'a str {
        both[self.0 as usize]
    }

    fn text<'a>(&self, both: &'a pack::Text) -> &'a str {
        self.of([&both.en, &both.cs])
    }

    /// One fact as a client reads it. A name without a word, from a newer form, stands as it is.
    fn fact(&self, kind: &str, name: &str, value: &str) -> String {
        let fixed = |f: &&crate::item::Fact| f.name == name && matches!(f.holds, Holds::OneOf(_));
        let kind = KINDS.iter().find(|k| k.name == kind);
        let word = kind
            .and_then(|k| k.facts.iter().find(fixed))
            .and_then(|_| NAMED.value.get(value));
        let told = word.map_or_else(|| plain(value), |w| self.text(w).into());
        let name = NAMED.fact.get(name).map_or(name, |w| self.text(w));
        format!("{name}: {told}")
    }
}

/// The parts of a report in their order, and the kinds that stand in each.
const PARTS: &[([&str; 2], &[&str])] = &[
    (["Answer", "Odpověď"], &["decision"]),
    (["Findings", "Nálezy"], &["finding"]),
    (
        ["Requirements", "Požadavky"],
        &["requirement", "assessment"],
    ),
    (["Statements", "Tvrzení"], &["claim", "observation"]),
    (
        ["Competing explanations", "Možná vysvětlení"],
        &["hypothesis"],
    ),
    (["Who and what", "Kdo a co"], &["entity"]),
    (["Relations", "Vztahy"], &["relation"]),
    (["Recommendations", "Doporučení"], &["recommendation"]),
    (["Measures", "Opatření"], &["action"]),
    (["Open questions", "Otevřené otázky"], &["question"]),
];

/// Where a case stands, as a client reads it.
fn ends(end: End) -> [&'static str; 2] {
    match end {
        End::Open => [
            "The case is open. This is no final report.",
            "Případ je otevřený. Toto není závěrečná zpráva.",
        ],
        End::Answered => ["The question is answered.", "Otázka je zodpovězena."],
        End::CannotDecide => [
            "The available material does not allow an answer.",
            "Z dostupných podkladů nelze rozhodnout.",
        ],
    }
}

/// What all sources that were asked say together.
fn together(outcome: Outcome) -> [&'static str; 2] {
    match outcome {
        Outcome::Found => ["Every source answered in full, and at least one has a record.", "Každý zdroj odpověděl úplně a aspoň jeden záznam má."],
        Outcome::Nothing => ["Every source answered in full, and none has a matching record.", "Každý zdroj odpověděl úplně a žádný odpovídající záznam nemá."],
        _ => ["Not every source answered in full. That no record was found there does not mean that there is none.", "Ne každý zdroj odpověděl úplně. Že se v něm záznam nenašel, neznamená, že tam není."],
    }
}

/// What a page needs to show a case in one language: the words of a report, the parts it has, and
/// where a review may lead from each state.
pub fn words(language: Language) -> Value {
    let say = Words(language);
    let of = |all: &BTreeMap<String, pack::Text>| -> serde_json::Map<String, Value> {
        let word = |(name, text): (&String, &pack::Text)| (name.clone(), json!(say.text(text)));
        all.iter().map(word).collect()
    };
    let states = State::ALL.iter();
    let ways = |course: Course| -> serde_json::Map<String, Value> {
        let from = |s: &State| {
            let to = State::ALL.iter().filter(|to| s.leads_to(**to, course));
            (s.word().into(), json!(to.collect::<Vec<_>>()))
        };
        State::ALL.iter().map(from).collect()
    };
    let kinds = KINDS.iter().map(|k| {
        let word = NAMED.kind.get(k.name).map_or(k.name, |w| say.text(w));
        let told =
            json!({ "word": word, "cites": k.cites, "ways": ways(k.course), "facts": k.facts });
        (k.name.to_string(), told)
    });
    let outcomes = Outcome::ALL.iter().map(|o| {
        let told = json!({ "word": say.of(o.told()), "whole": o.is_whole(), "together": say.of(together(*o)) });
        (o.word().to_string(), told)
    });
    let acquired = Kind::ALL.iter().map(|k| {
        let told = json!({ "word": say.of(k.told()), "admits": say.of(k.admits()) });
        (k.word().to_string(), told)
    });
    let ends = [End::Open, End::Answered, End::CannotDecide];
    let ends = ends.map(|e| {
        (
            json!(e).as_str().unwrap_or_default().to_string(),
            json!(say.of(self::ends(e))),
        )
    });
    json!({
        "kinds": kinds.collect::<serde_json::Map<_, _>>(),
        "facts": of(&NAMED.fact),
        "values": of(&NAMED.value),
        "states": states.map(|s| (s.word().to_string(), json!(say.of(s.told())))).collect::<serde_json::Map<_, _>>(),
        "steps": of(&NAMED.step),
        "stages": Stage::ALL.iter().map(|s| (s.word().to_string(), json!({ "word": say.of(s.told()), "again": s.may_repeat(), "on": Stage::ALL.iter().any(|to| s.leads_to(*to)) }))).collect::<serde_json::Map<_, _>>(),
        "outcomes": outcomes.collect::<serde_json::Map<_, _>>(),
        "ends": serde_json::Map::from_iter(ends),
        "lacks": LACKS.map(|both| (both[0].to_string(), json!(say.of(both)))).into_iter().collect::<serde_json::Map<_, _>>(),
        "acquisitions": acquired.collect::<serde_json::Map<_, _>>(),
        "parts": PARTS.iter().map(|(title, kinds)| json!({ "title": say.of(*title), "kinds": kinds })).collect::<Vec<_>>(),
    })
}

struct Writer<'a> {
    cases: &'a Cases,
    case: &'a Case,
    say: Words,
    text: String,
}

impl Writer<'_> {
    fn line(&mut self, text: &str) {
        let _ = writeln!(self.text, "{text}");
    }

    fn head(&mut self, both: [&str; 2]) {
        let title = self.say.of(both);
        self.line(&format!("\n## {title}\n"));
    }

    /// How the material came to be, as somebody said it, and what it cannot show.
    fn acquired(&mut self, of: &Acquisition) {
        let word = self.say.of(of.given.kind.told());
        let by = self.say.of(["as told by", "jak uvádí"]);
        let mut all = vec![format!("{word}, {by} {}", plain(&of.given.by))];
        for (name, _, label) in acquisition::FACTS {
            let label = self.say.of(label);
            all.push(match of.given.facts.get(name) {
                Some(text) => format!("{label}: {}", plain(text)),
                None => format!("{label}: {}", self.say.of(["nobody said", "nikdo neuvedl"])),
            });
        }
        if !of.missing.is_empty() {
            let word = self.say.of(["missing", "chybí"]);
            all.push(format!("{word}: {}", plain(&of.missing.join(", "))));
        }
        let word = self.say.of([
            "weapon vouches for the bytes from",
            "za bajty ručí weapon od",
        ]);
        all.push(format!("{word} {}", of.vouched_from));
        all.push(self.say.of(of.given.kind.admits()).into());
        for text in all {
            self.line(&format!("  - {text}"));
        }
    }

    fn places(&mut self, both: [&str; 2], places: &[Cite]) -> Result<(), String> {
        for cite in places {
            let word = self.say.of(both);
            let line = match self.cases.excerpt(self.case, cite)? {
                Some(found) => {
                    let [open, close] = [self.say.of(["“", "„"]), self.say.of(["”", "“"])];
                    format!("  - {word} [{cite}]: {open}{}{close}", plain(&found))
                }
                None => format!("  - {word} [{cite}]"),
            };
            self.line(&line);
        }
        Ok(())
    }

    fn item(&mut self, one: &Judged) -> Result<(), String> {
        let (item, state) = (&one.item, self.say.of(one.state.told()));
        let lead = match item.kind.as_str() {
            "event" => item.facts.get("at").map(|at| format!("{} · ", plain(at))),
            _ => None,
        };
        let lead = lead.unwrap_or_default();
        self.line(&format!(
            "- **{}** {lead}{} *({state})*",
            item.id,
            plain(&item.text)
        ));
        // In the order of the table, which reads from what it is to what it rests on.
        let order = |name: &str| {
            let kind = KINDS.iter().find(|k| k.name == item.kind);
            kind.and_then(|k| k.facts.iter().position(|f| f.name == name))
        };
        let mut shown: Vec<_> = item
            .facts
            .iter()
            .filter(|(name, _)| item.kind != "event" || *name != "at")
            .collect();
        shown.sort_by_key(|(name, _)| order(name));
        let facts: Vec<_> = shown
            .into_iter()
            .map(|(name, value)| self.say.fact(&item.kind, name, value))
            .collect();
        if !facts.is_empty() {
            self.line(&format!("  - {}", facts.join("; ")));
        }
        self.places(["supported by", "dokládá"], &item.supports)?;
        self.places(["contradicted by", "je v rozporu s"], &item.contradicts)?;
        if let Some(last) = one.reviews.last() {
            let (by, why) = (plain(&last.review.by), plain(&last.review.why));
            let word = self.say.of(["reviewed by", "revidoval(a)"]);
            let eyes = self.say.of(match last.eyes {
                Eyes::Two => [
                    "verified as another person than the author",
                    "ověřeno jako jiná osoba než autor",
                ],
                Eyes::Same => ["verified as the author", "ověřeno jako autor"],
                Eyes::Unknown => ["the name is not verified", "jméno není ověřené"],
            });
            self.line(&format!("  - {word} {by} ({eyes}): {why}"));
            self.places(["shown by", "prokazuje"], &last.review.supports)?;
        }
        for sent in self.case.orders.iter().filter(|s| s.order.item == item.id) {
            let word = self
                .say
                .of(["sent to the system as", "odesláno systému jako"]);
            let stage = self.say.of(sent.stage().told());
            let (id, by) = (&sent.order.id, plain(&sent.order.by));
            let token = self.say.of(["token of", "token patří"]);
            let who = sent
                .who
                .as_ref()
                .map_or(String::new(), |w| format!(", {token} `{}`", w.id));
            let mark = self.say.of([", simulated", ", simulovaný"]);
            let simulated = ["", mark][usize::from(sent.order.simulated)];
            let system = format!("`{}`{simulated}", plain(&sent.order.system));
            self.line(&format!(
                "  - {word} {id}, {system}, {} ({by}{who}): {stage}",
                sent.at
            ));
            for heard in &sent.told {
                let (stage, why) = (self.say.of(heard.told.stage.told()), plain(&heard.told.why));
                let answer = heard
                    .told
                    .answer
                    .as_ref()
                    .map_or(String::new(), |a| format!(" ({a})"));
                self.line(&format!("    - {} {stage}{answer}: {why}", heard.at));
            }
        }
        Ok(())
    }

    fn write(&mut self) -> Result<(), String> {
        let (case, stood) = (self.case, pack::progress(self.case));
        let method = case
            .opened
            .pack
            .as_ref()
            .and_then(|m| pack::pack(&m.id).ok());
        self.line(&format!("# {}", plain(&case.opened.title)));
        if case.opened.synthetic {
            let word = self.say.of([
                "**A constructed example. No person, company or event in it is real.**",
                "**Vymyšlený příklad. Žádná osoba, firma ani událost v něm není skutečná.**",
            ]);
            self.line(&format!("\n{word}"));
        }
        let end = self.say.of(ends(stood.end));
        let words = [
            ["Question", "Otázka"],
            ["Client", "Klient"],
            ["Scope", "Rozsah"],
            ["State", "Stav"],
        ];
        let scope = match case.opened.scope.trim() {
            "" => self.say.of(["not stated", "neuveden"]).into(),
            scope => plain(scope),
        };
        let told = [
            plain(&case.opened.question),
            plain(&case.opened.client),
            scope,
            end.into(),
        ];
        self.line("");
        for (word, told) in words.into_iter().zip(told) {
            let word = self.say.of(word);
            self.line(&format!("- **{word}:** {told}"));
        }
        for (title, kinds) in PARTS {
            let all: Vec<_> = kinds.iter().flat_map(|k| case.of_kind(k)).collect();
            if all.is_empty() {
                continue;
            }
            self.head(*title);
            all.into_iter().try_for_each(|one| self.item(one))?;
        }
        let events = case.timeline();
        if !events.is_empty() {
            self.head(["Timeline", "Časová osa"]);
            events.into_iter().try_for_each(|one| self.item(one))?;
        }
        let sources = case.sources();
        if let Some(together) = case.together() {
            self.head(["Sources asked", "Dotázané zdroje"]);
            for run in &sources {
                let (word, by) = (
                    self.say.of(run.outcome.told()),
                    self.say.of(["asked by", "ptal(a) se"]),
                );
                let answers = match run.inputs.is_empty() {
                    true => String::new(),
                    false => format!(" [{}]", run.inputs.join(", ")),
                };
                let line = format!(
                    "- **{}** {}: {}. {word}{answers}; {by} {}, {}. {}",
                    run.id,
                    plain(&run.tool),
                    plain(&run.scope),
                    plain(run.by.as_deref().unwrap_or_default()),
                    plain(&run.ended),
                    plain(&run.limits)
                );
                self.line(line.trim_end());
            }
            let all = self.say.of(self::together(together));
            self.line(&format!("\n{all}"));
        }
        let open: Vec<_> = stood.steps.iter().filter(|s| !s.done).collect();
        let broken: Vec<_> = case
            .runs
            .iter()
            .filter(|r| r.by.is_none() && !r.outcome.is_whole())
            .collect();
        let unasked = |r: &&pack::Asked| !r.done && !r.optional;
        let unasked: Vec<_> = stood.registers.iter().filter(unasked).collect();
        if !open.is_empty() || !broken.is_empty() || !unasked.is_empty() {
            self.head(["What is missing", "Co chybí"]);
            for step in open {
                let about = self.say.text(step.about).to_string();
                self.line(&format!("- {about} ({}/{})", step.have, step.least));
            }
            for one in unasked {
                let word = self
                    .say
                    .of(["not asked for everyone", "dotaz nebyl na všechny"]);
                let name = self.say.text(one.name).to_string();
                self.line(&format!("- {name}: {word} ({}/{})", one.have, one.least));
            }
            for run in broken {
                let word = self.say.of(run.outcome.told());
                let (tool, scope, limits) =
                    (plain(&run.tool), plain(&run.scope), plain(&run.limits));
                let line = format!("- **{}** {tool} {scope}: {word}. {limits}", run.id);
                self.line(line.trim_end());
            }
        }
        let gone: Vec<_> = case
            .items
            .iter()
            .filter(|i| !case.standing().any(|s| s.item.id == i.item.id))
            .collect();
        if !gone.is_empty() {
            self.head(["Rejected or corrected", "Odmítnuto nebo opraveno"]);
            for one in gone {
                let state = self.say.of(one.state.told()).to_string();
                let to = one
                    .replaced_by
                    .as_ref()
                    .map_or(String::new(), |id| format!(" → {id}"));
                self.line(&format!(
                    "- **{}** {} *({state}{to})*",
                    one.item.id,
                    plain(&one.item.text)
                ));
            }
        }
        self.head(["Material", "Podklady"]);
        for one in &case.artifacts {
            let from = match &one.made {
                Some(made) => {
                    let word = self.say.of(["made from", "vzniklo z"]);
                    let run = case.run(&made.run)?;
                    format!(
                        "{word} {} ({} {})",
                        made.from.join(", "),
                        plain(&run.tool),
                        plain(&run.version)
                    )
                }
                None => format!(
                    "{} {}",
                    self.say.of(["original, from:", "originál, zdroj:"]),
                    plain(&one.source)
                ),
            };
            self.line(&format!(
                "- **{}** {}, {} B, {from}, SHA-256 `{}`",
                one.id,
                plain(&one.name),
                one.bytes,
                one.sha256
            ));
            if one.media == acquisition::MEDIA {
                let bytes = self.cases.bytes(case, &one.id)?;
                if let Some(taken) = acquisition::read(&one.media, &bytes) {
                    self.acquired(&taken);
                }
            }
        }
        self.head(["Method and its limits", "Metoda a její meze"]);
        if let (Some(pack), Some(used)) = (method, &case.opened.pack) {
            let (title, limits) = (
                self.say.text(&pack.title).to_string(),
                self.say.text(&pack.limits).to_string(),
            );
            let word = self.say.of(["version", "verze"]);
            self.line(&format!("- {title}, {word} {}. {limits}", used.version));
        }
        // A run that was whole has its limits too, such as the days that an export covers.
        for run in case
            .runs
            .iter()
            .filter(|r| r.by.is_none() && r.outcome.is_whole() && !r.limits.trim().is_empty())
        {
            let line = format!(
                "- **{}** {} {}: {}",
                run.id,
                plain(&run.tool),
                plain(&run.scope),
                plain(&run.limits)
            );
            self.line(&line);
        }
        let own = self.say.of([
            "- weapon checked that every cited place exists and that the material has not changed since it was handed over. It does not check that the material is true or that a cited place means what the statement says. The names of those who stated and reviewed are as given and were not verified.",
            "- weapon ověřil, že každé citované místo existuje a že se podklady od předání nezměnily. Neověřuje, že jsou pravdivé, ani že citované místo znamená to, co tvrzení říká. Jména těch, kdo tvrdili a revidovali, jsou uvedena, jak byla zadána, a nikdo je neověřil.",
        ]);
        self.line(own);
        let word = self.say.of(["State of the case", "Stav případu"]);
        self.line(&format!("- {word}: {} `{}`", case.lines, case.head));
        Ok(())
    }
}

impl Cases {
    /// Every place that is cited is read again here, so a report cannot stand on what is gone.
    pub fn report(&self, case: &Case, language: Language) -> Result<Report, String> {
        let mut writer = Writer {
            cases: self,
            case,
            say: Words(language),
            text: String::new(),
        };
        writer.write()?;
        for one in &case.artifacts {
            self.intact(case, &one.id)?;
        }
        let text = writer.text;
        let stood = pack::progress(case);
        let count = |kind: &str| case.of_kind(kind).count();
        let counts: serde_json::Map<_, _> = KINDS
            .iter()
            .map(|k| (k.name.to_string(), json!(count(k.name))))
            .collect();
        let mut clean = json!(case);
        clear(&mut clean);
        let manifest = json!({
            "form": "weapon-case-report", "version": VERSION, "language": language,
            "text_sha256": hash(text.as_bytes()), "head": case.head, "end": stood.end, "lacks": stood.lacks,
            "steps": stood.steps, "registers": stood.registers, "standing": counts, "case": clean,
        });
        Ok(Report { text, manifest })
    }
}

/// Take the secrets out of every text of a value.
pub fn clear(value: &mut Value) {
    match value {
        Value::String(text) => *text = redact(text),
        Value::Array(all) => all.iter_mut().for_each(clear),
        Value::Object(all) => all.values_mut().for_each(clear),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::custody::Act;
    use std::collections::BTreeSet;

    #[test]
    fn every_name_that_a_report_shows_has_its_words() {
        let facts = || KINDS.iter().flat_map(|k| k.facts);
        let values = facts().flat_map(|f| match f.holds {
            Holds::OneOf(all) => all,
            _ => &[],
        });
        let names: BTreeSet<_> = facts().map(|f| f.name).collect();
        let values: BTreeSet<_> = values.copied().collect();
        let told = |all: &'static BTreeMap<String, pack::Text>| -> BTreeSet<&str> {
            all.keys().map(String::as_str).collect()
        };
        assert_eq!((names, values), (told(&NAMED.fact), told(&NAMED.value)));
        let kinds: BTreeSet<_> = KINDS.iter().map(|k| k.name).collect();
        assert_eq!(kinds, told(&NAMED.kind));
        let words = NAMED.fact.values().chain(NAMED.value.values());
        let words = words.chain(NAMED.kind.values());
        assert!(words
            .into_iter()
            .all(|w| !w.en.is_empty() && !w.cs.is_empty()));
    }

    #[test]
    fn a_page_gets_every_word_and_every_way_of_a_review() {
        for (language, open) in [(Language::En, "not reviewed"), (Language::Cs, "bez revize")] {
            let words = words(language);
            assert_eq!(words["states"]["draft"], open);
            let ways = |kind: &str, state: &str| words["kinds"][kind]["ways"][state].clone();
            assert_eq!(ways("claim", "undecided"), json!(["confirmed", "rejected"]));
            assert_eq!(
                ways("action", "authorized"),
                json!(["performed", "failed", "cancelled"])
            );
            assert_eq!(ways("claim", "confirmed"), json!([]));
            // A form asks for the facts of one kind, and offers what each of them may hold.
            let facts = &words["kinds"]["relation"]["facts"];
            assert_eq!(facts[0]["holds"], "item");
            assert_eq!(facts[3]["holds"]["one_of"][2], "candidate");
            assert_eq!(words["outcomes"]["unavailable"]["whole"], false);
            let acquired = words["acquisitions"].as_object().unwrap();
            assert_eq!(acquired.len(), Kind::ALL.len());
            assert!(acquired
                .values()
                .all(|k| k["word"] != "" && k["admits"] != ""));
            // Every kind stands in one part; the events have the timeline.
            let parts = words["parts"].as_array().unwrap().iter();
            let kinds = parts.flat_map(|p| p["kinds"].as_array().unwrap());
            let mut kinds: BTreeSet<_> = kinds.filter_map(Value::as_str).collect();
            assert!(kinds.insert("event"));
            assert_eq!(kinds.len(), KINDS.len());
            let steps = words["steps"].as_object().unwrap();
            let entered = Act::ENTERED.iter().map(|a| a.word());
            for one in entered.chain(["exported", "received", "made", "processed"]) {
                assert!(steps.contains_key(one), "{one}");
            }
            assert_eq!(words["ends"].as_object().unwrap().len(), 3);
            assert_eq!(words["lacks"].as_object().unwrap().len(), LACKS.len());
        }
    }

    #[test]
    fn a_fact_is_told_in_the_language_of_the_report() {
        let (en, cs) = (Words(Language::En), Words(Language::Cs));
        assert_eq!(
            cs.fact("decision", "result", "cannot_decide"),
            "výsledek: nelze rozhodnout"
        );
        assert_eq!(
            en.fact("relation", "standing", "candidate"),
            "stands as: only a candidate"
        );
        // A free text is the client's own, also when it is a word that weapon has.
        assert_eq!(cs.fact("action", "owner", "company"), "odpovídá: company");
        assert_eq!(cs.fact("later", "colour", "a_b"), "colour: a\\_b");
    }
}
