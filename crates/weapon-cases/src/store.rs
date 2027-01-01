//! The folders of the cases. One folder holds one case, its journal and its objects, and nothing of a case
//! is ever looked for in another. Only this user may enter them.

use std::fs::{DirBuilder, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{DateTime, SecondsFormat, Utc};

use crate::case::{Artifact, Case, Entry, Item, Opened, Review, Run};
use crate::cite::{Cite, Place};
use crate::custody::{Act, Handling};
use crate::journal::{hash, Journal};
use crate::who::By;

/// The most bytes of one artifact that is handed over as a whole. A larger one is taken over from a file
/// ([`Cases::take`]).
pub const MOST_BYTES: u64 = 64 << 20;

/// What was added, and whether it was there before.
#[derive(Debug, PartialEq)]
pub struct Added {
    pub id: String,
    pub again: bool,
}

/// The id of a case, with the case or the reason why it cannot be read.
pub type Listed = (String, Result<Case, String>);

#[derive(Clone, Debug)]
pub struct Cases(PathBuf);

pub fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true)
}

fn is_id(text: &str) -> bool {
    let number = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let parts = text
        .strip_prefix("c-")
        .and_then(|rest| rest.split_once('-'));
    parts.is_some_and(|(at, by)| number(at) && number(by))
}

/// Write a file that is there whole or not at all.
pub(crate) fn put(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    static PUT: AtomicU64 = AtomicU64::new(0);
    let n = PUT.fetch_add(1, Ordering::Relaxed);
    let unnamed = folder.join(format!(".{}-{n}", std::process::id()));
    let mut how = OpenOptions::new();
    let mut file = how
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&unnamed)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    let named = written.and_then(|()| std::fs::rename(&unnamed, folder.join(name)));
    named.inspect_err(|_| drop(std::fs::remove_file(&unnamed)))
}

impl Cases {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self(root.into())
    }

    pub fn open<'a>(&self, opened: Opened, caller: impl Into<By<'a>>) -> Result<Case, String> {
        for (name, text) in [
            ("title", &opened.title),
            ("question", &opened.question),
            ("client", &opened.client),
        ] {
            if text.trim().is_empty() {
                return Err(format!("`{name}` is empty"));
            }
        }
        let failed = |e: io::Error| format!("no case in {}: {e}", self.0.display());
        let folder = |path: &Path| DirBuilder::new().mode(0o700).create(path);
        match folder(&self.0) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(failed(e)),
            _ => {}
        }
        static OPENED: AtomicU64 = AtomicU64::new(0);
        let n = OPENED.fetch_add(1, Ordering::Relaxed);
        let id = format!(
            "c-{:016}-{}{n:04}",
            Utc::now().timestamp_micros(),
            std::process::id()
        );
        // It gets its name once its first line stands.
        let unnamed = self.0.join(format!(".{id}"));
        folder(&unnamed)
            .and_then(|()| folder(&unnamed.join("objects")))
            .map_err(failed)?;
        let mut journal = Journal::create(&unnamed.join("journal.jsonl"))?;
        journal.append(now(), caller, Entry::Opened(opened))?;
        std::fs::rename(&unnamed, self.0.join(&id)).map_err(failed)?;
        Ok(Case::of(&id, &journal.lines, &journal.head))
    }

    /// The folder of a case. The id may come from anybody, so only the form that weapon gives is looked
    /// for, and a link in its place is not followed.
    pub(crate) fn folder(&self, id: &str) -> Result<PathBuf, String> {
        let folder = self.0.join(id);
        let there = is_id(id) && std::fs::symlink_metadata(&folder).is_ok_and(|f| f.is_dir());
        there.then_some(folder).ok_or_else(|| "no such case".into())
    }

    pub(crate) fn journal(&self, id: &str) -> Result<Journal, String> {
        Journal::open(&self.folder(id)?.join("journal.jsonl"))
    }

    pub fn read(&self, id: &str) -> Result<Case, String> {
        let journal = self.journal(id)?;
        Ok(Case::of(id, &journal.lines, &journal.head))
    }

    /// Every case, the newest first. One that cannot be read is told with the reason and hides no other.
    pub fn all(&self) -> Result<Vec<Listed>, String> {
        let entries = match std::fs::read_dir(&self.0) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.map_err(|e| format!("the cases in {}: {e}", self.0.display()))?,
        };
        let names = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok());
        let mut ids: Vec<_> = names.filter(|n| is_id(n)).collect();
        ids.sort_by(|a, b| b.cmp(a));
        Ok(ids
            .into_iter()
            .map(|id| {
                let case = self.read(&id);
                (id, case)
            })
            .collect())
    }

    /// Put bytes into a case. The bytes are on the disk before the line that names them.
    pub fn add<'a>(
        &self,
        id: &str,
        mut new: Artifact,
        bytes: &[u8],
        caller: impl Into<By<'a>>,
    ) -> Result<Added, String> {
        if bytes.is_empty() || bytes.len() as u64 > MOST_BYTES {
            return Err(format!(
                "an artifact has 1 to {MOST_BYTES} bytes, and this one has {}",
                bytes.len()
            ));
        }
        let objects = self.folder(id)?.join("objects");
        let mut journal = self.journal(id)?;
        (new.sha256, new.bytes) = (hash(bytes), bytes.len() as u64);
        match Case::of(id, &journal.lines, &journal.head).artifact_to_add(new)? {
            Err(id) => Ok(Added { id, again: true }),
            Ok(new) => {
                put(&objects, &new.sha256, bytes)
                    .map_err(|e| format!("the artifact was not written: {e}"))?;
                let id = new.id.clone();
                journal.append(now(), caller, Entry::Artifact(new))?;
                Ok(Added { id, again: false })
            }
        }
    }

    /// The bytes of an artifact, if they are still those that were put in.
    pub fn bytes(&self, case: &Case, artifact: &str) -> Result<Vec<u8>, String> {
        let known = case.artifact(artifact)?;
        if known.bytes > MOST_BYTES {
            return Err(format!(
                "the artifact `{artifact}` has {} bytes, and weapon holds {MOST_BYTES} at once; make a working copy of it",
                known.bytes
            ));
        }
        let path = self.folder(&case.id)?.join("objects").join(&known.sha256);
        let mut bytes = Vec::new();
        let read = || -> io::Result<()> {
            if !std::fs::symlink_metadata(&path)?.is_file() {
                return Err(io::Error::other("it is not a file"));
            }
            std::fs::File::open(&path)?
                .take(MOST_BYTES + 1)
                .read_to_end(&mut bytes)
                .map(drop)
        };
        let mut read = read;
        read().map_err(|e| format!("the artifact `{artifact}`: {e}"))?;
        match hash(&bytes) == known.sha256 {
            true => Ok(bytes),
            false => Err(format!(
                "the artifact `{artifact}` is not what was put in: its hash differs"
            )),
        }
    }

    /// What stands at a place of a case.
    pub fn excerpt(&self, case: &Case, cite: &Cite) -> Result<Option<String>, String> {
        if cite.place == Place::Whole {
            return self.intact(case, &cite.artifact).map(|()| None);
        }
        cite.excerpt(&self.bytes(case, &cite.artifact)?)
    }

    fn cited(&self, case: &Case, places: &[&[Cite]]) -> Result<(), String> {
        places
            .iter()
            .flat_map(|p| p.iter())
            .try_for_each(|cite| self.excerpt(case, cite).map(drop))
    }

    pub fn say<'a>(
        &self,
        id: &str,
        new: Item,
        caller: impl Into<By<'a>>,
    ) -> Result<String, String> {
        let mut journal = self.journal(id)?;
        let case = Case::of(id, &journal.lines, &journal.head);
        let new = case.item_to_add(new)?;
        self.cited(&case, &[&new.supports, &new.contradicts])?;
        let id = new.id.clone();
        journal.append(now(), caller, Entry::Item(new))?;
        Ok(id)
    }

    pub fn review<'a>(
        &self,
        id: &str,
        new: Review,
        caller: impl Into<By<'a>>,
    ) -> Result<(), String> {
        let mut journal = self.journal(id)?;
        let case = Case::of(id, &journal.lines, &journal.head);
        let new = case.review_to_add(new)?;
        self.cited(&case, &[&new.supports])?;
        journal.append(now(), caller, Entry::Review(new))
    }

    pub fn ran<'a>(&self, id: &str, new: Run, caller: impl Into<By<'a>>) -> Result<String, String> {
        let mut journal = self.journal(id)?;
        let new = Case::of(id, &journal.lines, &journal.head).run_to_add(new)?;
        let id = new.id.clone();
        journal.append(now(), caller, Entry::Run(new))?;
        Ok(id)
    }

    /// Enter what happened to the material. weapon reads the bytes again before it says that they were verified.
    pub fn handle<'a>(
        &self,
        id: &str,
        new: Handling,
        caller: impl Into<By<'a>>,
    ) -> Result<String, String> {
        let mut journal = self.journal(id)?;
        let case = Case::of(id, &journal.lines, &journal.head);
        let new = case.handling_to_add(new)?;
        if new.act == Act::Verified {
            let all = case.artifacts.iter();
            let named = all.filter(|a| new.artifacts.is_empty() || new.artifacts.contains(&a.id));
            for artifact in named {
                self.intact(&case, &artifact.id)?;
            }
        }
        let id = new.id.clone();
        journal.append(now(), caller, Entry::Handling(new))?;
        Ok(id)
    }

    /// Delete a case with all it holds. First it loses its name, so no half of it is taken for a case.
    /// What a disk or a backup keeps of deleted files is beyond weapon.
    pub fn forget(&self, id: &str) -> Result<(), String> {
        let folder = self.folder(id)?;
        let _held = self.journal(id)?;
        let unnamed = self.0.join(format!(".{id}"));
        let gone =
            std::fs::rename(&folder, &unnamed).and_then(|()| std::fs::remove_dir_all(&unnamed));
        gone.map_err(|e| format!("the case was not deleted whole: {e}"))
    }
}

/// Whether the days that a client gave a case are over.
pub fn is_due(case: &Case, now: DateTime<Utc>) -> bool {
    let since = DateTime::parse_from_rfc3339(&case.since).ok();
    let days = case
        .opened
        .keep_days
        .map(|d| chrono::Duration::days(d.into()));
    since
        .zip(days)
        .is_some_and(|(since, days)| since + days <= now)
}
