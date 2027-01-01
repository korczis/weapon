//! What a page of each family is made of: its parts, in the order it shows them.
//!
//! The contents of every article come from this one list, and `check` compares them with the
//! sections that were built. So a part that a template forgets, or shows in another place, is
//! found, and none can stand on a page without a way to it.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::project::s;
use crate::relations::Family;

/// A part of a page that every page of the family has under the same name.
struct Named {
    /// The anchor of its section.
    id: &'static str,
    /// The pointer to its title in the words of the site.
    title: &'static str,
    /// The field of the record it shows. Without a value there, the page has no such part.
    field: &'static str,
    numbered: bool,
}

enum Part {
    Named(Named),
    /// The sections the record itself brings, numbered or not.
    Sections(bool),
}

/// One line for one part. A list is made when the program is built, so no function stands here
/// that a test could never run.
macro_rules! part {
    ($id:expr, $title:expr, $field:expr) => {
        part!($id, $title, $field, false)
    };
    ($id:expr, $title:expr, $field:expr, $numbered:expr) => {
        Part::Named(Named {
            id: $id,
            title: $title,
            field: $field,
            numbered: $numbered,
        })
    };
}

const TOPIC: [Part; 12] = [
    part!("abstract", "/topics/abstract", "abstract"),
    part!("question", "/paper/question", "question"),
    part!("lab", "/topics/lab", "lab"),
    part!("situation", "/paper/introduction", "situation", true),
    Part::Sections(true),
    part!("boundary", "/paper/limits", "boundary", true),
    part!("outcome", "/paper/conclusion", "outcome", true),
    part!("examples", "/labs/editor/examples", "examples"),
    part!("connections", "/paper/connections", "connections"),
    part!("sources", "/topics/sources", "sources"),
    part!("references", "/topics/references", "refs"),
    part!("cite", "/paper/cite", "id"),
];
const USE_CASE: [Part; 9] = [
    part!("abstract", "/topics/abstract", "abstract"),
    part!("question", "/paper/question", "question"),
    part!("situation", "/paper/introduction", "situation", true),
    Part::Sections(true),
    part!("boundary", "/paper/limits", "boundary", true),
    part!("outcome", "/paper/conclusion", "outcome", true),
    part!("connections", "/paper/connections", "connections"),
    part!("references", "/topics/references", "refs"),
    part!("cite", "/paper/cite", "id"),
];
const APPLICATION: [Part; 10] = [
    part!("abstract", "/topics/abstract", "abstract"),
    part!("question", "/paper/question", "question"),
    part!("context", "/applications/context", "context", true),
    part!("fits", "/applications/fits", "fits", true),
    Part::Sections(true),
    part!(
        "does-not-fit",
        "/applications/does_not_fit",
        "does_not_fit",
        true
    ),
    part!("outcome", "/paper/conclusion", "outcome", true),
    part!("connections", "/paper/connections", "connections"),
    part!("references", "/topics/references", "refs"),
    part!("cite", "/paper/cite", "id"),
];
const SERVICE: [Part; 14] = [
    part!("abstract", "/topics/abstract", "abstract"),
    part!("supplies", "/services/supplies", "supplies"),
    part!("deliverable", "/services/deliverable", "deliverable"),
    part!("registers", "/services/registers/title", "registers"),
    part!("question", "/paper/question", "question"),
    part!("context", "/services/context", "context", true),
    Part::Sections(true),
    part!("basis", "/services/basis", "basis", true),
    part!(
        "does-not-fit",
        "/services/does_not_fit",
        "does_not_fit",
        true
    ),
    part!("outcome", "/paper/conclusion", "outcome", true),
    part!("connections", "/paper/connections", "connections"),
    part!("references", "/topics/references", "refs"),
    part!("cite", "/paper/cite", "id"),
    part!("contact", "/services/contact/title", "id"),
];

fn of(family: Family) -> &'static [Part] {
    match family {
        Family::Topic => &TOPIC,
        Family::UseCase => &USE_CASE,
        Family::Application => &APPLICATION,
        Family::Service => &SERVICE,
    }
}

fn empty(value: &Value) -> bool {
    match value {
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        other => other.is_null(),
    }
}

/// Everything wrong with the sections of a record: each needs a title, a text and an anchor that
/// nothing else on its page has.
pub fn faults(family: Family, id: &str, record: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let named = of(family).iter().filter_map(|part| match part {
        Part::Named(named) => Some(named.id),
        Part::Sections(_) => None,
    });
    let mut taken: BTreeSet<&str> = named.collect();
    let sections = record["sections"].as_array().into_iter().flatten();
    for (i, section) in sections.enumerate() {
        let at = format!("{}/{id}, section {}", family.path(), i + 1);
        for key in ["id", "title", "text"] {
            if empty(&section[key]) {
                out.push(format!("{at}: no {key}"));
            }
        }
        let anchor = s(section, "id");
        if !anchor.is_empty() && !taken.insert(anchor) {
            out.push(format!("{at}: another part of the page is `{anchor}` too"));
        }
    }
    out
}

/// The contents of a rendered page: the anchor, number and title of each part, and whether a list
/// of tests stands below it.
pub fn contents(family: Family, page: &Value, words: &Value) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    let mut last = 0;
    let mut add = |id: &Value, title: &Value, counts: bool, rests: bool| {
        last += usize::from(counts);
        let number = if counts {
            format!("{last}. ")
        } else {
            String::new()
        };
        out.push(json!({ "id": id, "number": number, "title": title, "rests": rests }));
    };
    for part in of(family) {
        match part {
            Part::Named(named) if empty(&page[named.field]) => {}
            Part::Named(named) => {
                let title = words.pointer(named.title).filter(|t| t.is_string());
                let title = title.ok_or_else(|| format!("i18n/site.toml: no {}", named.title))?;
                add(&json!(named.id), title, named.numbered, false);
            }
            Part::Sections(counts) => {
                for section in page["sections"].as_array().into_iter().flatten() {
                    let rests = !empty(&section["rests"]);
                    add(&section["id"], &section["title"], *counts, rests);
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contents_follow_the_parts_and_number_what_counts() {
        let words = json!({ "topics": { "abstract": "Abstract", "references": "References" },
            "paper": { "introduction": "Introduction", "limits": "Limits", "cite": "Cite" },
            "services": { "contact": { "title": "Write to us" } } });
        let page = json!({ "id": "x", "abstract": "a", "question": " ", "situation": "s",
            "boundary": "b", "refs": [], "sections": [
                { "id": "one", "title": "One", "rests": [{ "id": "t" }] },
                { "id": "two", "title": "Two", "rests": [] } ] });
        let told = |family| -> Vec<String> {
            let parts = contents(family, &page, &words).unwrap();
            let line = |p: &Value| {
                let (id, number, title) = (s(p, "id"), s(p, "number"), s(p, "title"));
                format!(
                    "{id}: {number}{title}{}",
                    if p["rests"] == true { " +" } else { "" }
                )
            };
            parts.iter().map(line).collect()
        };
        assert_eq!(
            told(Family::UseCase),
            [
                "abstract: Abstract",
                "situation: 1. Introduction",
                "one: 2. One +",
                "two: 3. Two",
                "boundary: 4. Limits",
                "cite: Cite"
            ]
        );
        assert_eq!(
            told(Family::Service),
            [
                "abstract: Abstract",
                "one: 1. One +",
                "two: 2. Two",
                "cite: Cite",
                "contact: Write to us"
            ]
        );
        assert_eq!(told(Family::Topic).len(), 6);
        let said = contents(Family::Topic, &json!({ "examples": [1] }), &words).unwrap_err();
        assert_eq!(said, "i18n/site.toml: no /labs/editor/examples");
        assert_eq!(
            told(Family::Application),
            [
                "abstract: Abstract",
                "one: 1. One +",
                "two: 2. Two",
                "cite: Cite"
            ]
        );
    }

    #[test]
    fn a_section_without_its_text_or_with_a_taken_anchor_is_refused() {
        let record = json!({ "sections": [
            { "id": "one", "title": "One", "text": "Text" },
            { "id": "one", "title": "Again", "text": " " },
            { "id": "sources", "title": "", "text": "Text" },
            { "title": "No anchor", "text": "Text" } ] });
        assert_eq!(
            faults(Family::Topic, "x", &record),
            [
                "topics/x, section 2: no text",
                "topics/x, section 2: another part of the page is `one` too",
                "topics/x, section 3: no title",
                "topics/x, section 3: another part of the page is `sources` too",
                "topics/x, section 4: no id"
            ]
        );
    }
}
