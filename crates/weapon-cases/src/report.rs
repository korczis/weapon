//! The text for a client, in English or Czech, and the manifest that a machine reads. Both are made from the
//! same state and name the hash of its last line, so an old report can be told from a new one.
//!
//! Whatever is uncertain stands in the text: what nobody reviewed, what contradicts, which source did not
//! answer, and what the method cannot show.

use std::fmt::Write;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::case::{Case, Judged};
use crate::cite::Cite;
use crate::item::KINDS;
use crate::journal::hash;
use crate::outcome::Outcome;
use crate::pack::{self, End};
use crate::redact::redact;
use crate::store::Cases;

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

struct Words(Language);

impl Words {
    fn of<'a>(&self, both: [&'a str; 2]) -> &'a str {
        both[self.0 as usize]
    }

    fn text<'a>(&self, both: &'a pack::Text) -> &'a str {
        self.of([&both.en, &both.cs])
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

    fn places(&mut self, both: [&str; 2], places: &[Cite]) -> Result<(), String> {
        for cite in places {
            let word = self.say.of(both);
            let line = match self.cases.excerpt(self.case, cite)? {
                Some(found) => format!("  - {word} [{cite}]: “{}”", plain(&found)),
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
        let shown = item
            .facts
            .iter()
            .filter(|(name, _)| item.kind != "event" || *name != "at");
        let facts: Vec<_> = shown
            .map(|(name, value)| format!("`{name}` {}", plain(value)))
            .collect();
        if !facts.is_empty() {
            self.line(&format!("  - {}", facts.join("; ")));
        }
        self.places(["supported by", "dokládá"], &item.supports)?;
        self.places(["contradicted by", "je v rozporu s"], &item.contradicts)?;
        if let Some(last) = one.reviews.last() {
            let (by, why) = (plain(&last.review.by), plain(&last.review.why));
            let word = self.say.of(["reviewed by", "revidoval(a)"]);
            self.line(&format!("  - {word} {by}: {why}"));
            self.places(["shown by", "prokazuje"], &last.review.supports)?;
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
        let end = self.say.of(match stood.end {
            End::Open => [
                "The case is open. This is no final report.",
                "Případ je otevřený. Toto není závěrečná zpráva.",
            ],
            End::Answered => ["The question is answered.", "Otázka je zodpovězena."],
            End::CannotDecide => [
                "The available material does not allow an answer.",
                "Z dostupných podkladů nelze rozhodnout.",
            ],
        });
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
            let all = self.say.of(match together {
                Outcome::Found => ["Every source answered in full, and at least one has a record.", "Každý zdroj odpověděl úplně a aspoň jeden záznam má."],
                Outcome::Nothing => ["Every source answered in full, and none has a matching record.", "Každý zdroj odpověděl úplně a žádný odpovídající záznam nemá."],
                _ => ["Not every source answered in full. That no record was found there does not mean that there is none.", "Ne každý zdroj odpověděl úplně. Že se v něm záznam nenašel, neznamená, že tam není."],
            });
            self.line(&format!("\n{all}"));
        }
        let open: Vec<_> = stood.steps.iter().filter(|s| !s.done).collect();
        let broken: Vec<_> = case
            .runs
            .iter()
            .filter(|r| r.by.is_none() && !r.outcome.is_whole())
            .collect();
        if !open.is_empty() || !broken.is_empty() {
            self.head(["What is missing", "Co chybí"]);
            for step in open {
                let about = self.say.text(step.about).to_string();
                self.line(&format!("- {about} ({}/{})", step.have, step.least));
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
                    self.say.of(["original from", "originál od"]),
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
            self.bytes(case, &one.id)?;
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
            "steps": stood.steps, "standing": counts, "case": clean,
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
