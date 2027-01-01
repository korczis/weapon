//! An export: the journal, the artifacts and the statements of witnesses in a folder that can be verified
//! without weapon. Nothing in it is changed or left out silently, so it holds secrets and personal data as they are.

use std::collections::BTreeMap;
use std::fs::{DirBuilder, File};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::case::Case;
use crate::journal::hash;
use crate::store::{now, put, Cases};

/// The form of the manifest. `weapon-verify` reads it.
pub const FORM: &str = "weapon-evidence/1";

const README: &str = include_str!("../export.txt");

/// The words of a witness and its signature.
#[derive(Clone, Debug, PartialEq)]
pub struct Signed {
    pub words: String,
    pub signature: String,
}

const UNWRITTEN: &str = "the export was not written";
const UNKEPT: &str = "the statement was not kept";

/// What went wrong, with what it means here.
fn because<T, E: std::fmt::Display>(what: &str, told: Result<T, E>) -> Result<T, String> {
    told.map_err(|e| format!("{what}: {e}"))
}

/// The statements of witnesses that a folder holds, the oldest first. Without the folder there are none.
pub fn statements_in(folder: &Path) -> Result<Vec<Signed>, String> {
    let read = |n: usize, end: &str| std::fs::read_to_string(folder.join(format!("{n}.{end}")));
    let each = (1..).map_while(|n| {
        let words = read(n, "txt").ok()?;
        Some(read(n, "txt.sig").map(|signature| Signed { words, signature }))
    });
    let all: io::Result<_> = each.collect();
    because("a statement of a witness", all)
}

/// Keep a statement whose signature was checked. The same one is kept once. Gives its number.
pub fn keep_in(folder: &Path, new: &Signed) -> Result<usize, String> {
    // Two at once would take the same number.
    let held = make(folder)
        .and_then(|()| File::open(folder))
        .and_then(|f| f.lock().map(|()| f));
    let _held = because(UNKEPT, held)?;
    let kept = statements_in(folder)?;
    if let Some(at) = kept.iter().position(|s| s == new) {
        return Ok(at + 1);
    }
    let n = kept.len() + 1;
    let written = put(folder, &format!("{n}.txt.sig"), new.signature.as_bytes())
        // The words make it a statement, so they come last.
        .and_then(|()| put(folder, &format!("{n}.txt"), new.words.as_bytes()));
    because(UNKEPT, written)?;
    Ok(n)
}

impl Cases {
    /// The statements of witnesses that the case keeps, the oldest first.
    pub fn statements(&self, id: &str) -> Result<Vec<Signed>, String> {
        statements_in(&self.folder(id)?.join("statements"))
    }

    /// Keep a statement about a case, see [`keep_in`].
    pub fn keep(&self, id: &str, new: &Signed) -> Result<usize, String> {
        keep_in(&self.folder(id)?.join("statements"), new)
    }

    /// Write the case as it stood at `case.head` to a folder of its own. `left_out` says why an artifact is not
    /// in it.
    pub fn export(
        &self,
        case: &Case,
        left_out: &BTreeMap<String, String>,
    ) -> Result<PathBuf, String> {
        for id in left_out.keys() {
            case.artifact(id)?;
        }
        let own = self.folder(&case.id)?;
        let journal = because("the journal", std::fs::read(own.join("journal.jsonl")))?;
        // Somebody may have added a line meanwhile.
        let whole: Vec<_> = journal
            .split_inclusive(|b| *b == b'\n')
            .take(case.lines)
            .collect();
        let last = whole.last().copied().unwrap_or_default();
        if hash(last) != case.head {
            return Err("the journal is not the one that was read".into());
        }
        let statements = self.statements(&case.id)?;
        let (exports, to) = (
            own.join("exports"),
            format!("{}-{}", case.lines, &case.head[..12]),
        );
        let unnamed = exports.join(format!(".{to}"));
        let write = || -> io::Result<()> {
            make(&exports)?;
            if unnamed.exists() {
                std::fs::remove_dir_all(&unnamed)?;
            }
            for folder in ["", "objects", "statements"] {
                make(&unnamed.join(folder))?;
            }
            put(&unnamed, "journal.jsonl", &whole.concat())?;
            put(&unnamed, "README.txt", README.as_bytes())?;
            for (at, one) in statements.iter().enumerate() {
                let folder = unnamed.join("statements");
                for (end, text) in [("txt", &one.words), ("txt.sig", &one.signature)] {
                    put(&folder, &format!("{}.{end}", at + 1), text.as_bytes())?;
                }
            }
            Ok(())
        };
        because(UNWRITTEN, write())?;
        let mut out = Vec::new();
        for artifact in &case.artifacts {
            if let Some(why) = left_out.get(&artifact.id) {
                out.push(json!({ "id": artifact.id, "sha256": artifact.sha256, "why": why }));
                continue;
            }
            // The same bytes may have come from two places.
            let to = unnamed.join("objects").join(&artifact.sha256);
            if !to.exists() {
                because(UNWRITTEN, self.copy(case, &artifact.id, &to, &|| false))?;
            }
        }
        let manifest = json!({ "form": FORM, "case": case.id, "lines": case.lines, "head": case.head, "made": now(),
            "statements": (1..=statements.len()).collect::<Vec<_>>(), "left_out": out });
        let named = put(
            &unnamed,
            "manifest.json",
            format!("{manifest:#}\n").as_bytes(),
        )
        .and_then(|()| std::fs::rename(&unnamed, exports.join(&to)));
        because(UNWRITTEN, named)?;
        Ok(exports.join(to))
    }
}

fn make(folder: &std::path::Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
}
