//! The file of a case. Each line carries its number, the version of its form and the hash of the line before
//! it, so a changed or a missing line in the middle shows. A line is on the disk before its writer hears so.
//!
//! Who can write the file can write a new chain. Only a hash that was noted elsewhere shows that: every
//! report carries the hash of the last line it was made from.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::case::Entry;
use crate::who::{By, Who};

/// The form of a line that this weapon writes. An older one is read by [`Line::read`]; a newer one is
/// refused, because what it says would be guessed. Form 1 did not know `who`.
pub const VERSION: u32 = 2;

/// What the first line names as the one before it.
pub const START: &str = "start";

/// How long a writer waits for another one.
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Line {
    pub n: usize,
    pub version: u32,
    pub prev: String,
    /// When weapon wrote it, in UTC.
    pub at: String,
    /// The door it came through, such as `cli` or `http`.
    pub caller: String,
    /// Who came through it, if they showed a token of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Who>,
    pub entry: Entry,
}

#[derive(Deserialize)]
struct Version {
    version: u32,
}

impl Line {
    fn read(text: &str) -> Result<Self, String> {
        let Version { version } = serde_json::from_str(text).map_err(|e| e.to_string())?;
        match version {
            1..=VERSION => serde_json::from_str(text).map_err(|e| e.to_string()),
            other => Err(format!(
                "it has the form {other}, and this weapon knows forms up to {VERSION}"
            )),
        }
    }
}

pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The lines of a case, held so that nobody else writes meanwhile.
#[derive(Debug)]
pub struct Journal {
    file: File,
    path: PathBuf,
    pub lines: Vec<Line>,
    /// The hash of the last line.
    pub head: String,
    /// Where the last whole line ends. What a crash left behind it was never confirmed to anybody.
    end: u64,
}

impl Journal {
    /// Open the journal and read it. A reader and a writer take the same lock. One that is gone is an error:
    /// a new one in its place would show a case that never held anything.
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::within(path, PATIENCE, false)
    }

    /// The journal of a new case.
    pub fn create(path: &Path) -> Result<Self, String> {
        Self::within(path, PATIENCE, true)
    }

    fn within(path: &Path, patience: Duration, new: bool) -> Result<Self, String> {
        let failed = |e: io::Error| format!("the journal {}: {e}", path.display());
        let mut how = OpenOptions::new();
        how.read(true)
            .write(true)
            .create_new(new)
            .truncate(false)
            .mode(0o600);
        // A link in its place would lead a line elsewhere.
        if std::fs::symlink_metadata(path).is_ok_and(|f| !f.is_file()) {
            return Err(format!("the journal {} is not a file", path.display()));
        }
        let mut file = how.open(path).map_err(failed)?;
        let until = Instant::now() + patience;
        while let Err(why) = file.try_lock() {
            match why {
                TryLockError::WouldBlock if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                why => return Err(failed(why.into())),
            }
        }
        let mut text = String::new();
        file.read_to_string(&mut text).map_err(failed)?;
        let end = text.rfind('\n').map_or(0, |at| at + 1);
        let (mut lines, mut head) = (Vec::new(), START.to_string());
        for (at, whole) in text[..end].split_inclusive('\n').enumerate() {
            let broken =
                |why: String| format!("the journal {}, line {}: {why}", path.display(), at + 1);
            let line = Line::read(whole).map_err(broken)?;
            if line.n != at + 1 || line.prev != head {
                return Err(broken("it does not follow the line before it".into()));
            }
            head = hash(whole.as_bytes());
            lines.push(line);
        }
        Ok(Self {
            file,
            path: path.into(),
            lines,
            head,
            end: end as u64,
        })
    }

    /// Write one more line and wait until it is on the disk.
    pub fn append<'a>(
        &mut self,
        at: String,
        by: impl Into<By<'a>>,
        entry: Entry,
    ) -> Result<(), String> {
        let by = by.into();
        let (n, prev) = (self.lines.len() + 1, self.head.clone());
        let line = Line {
            n,
            version: VERSION,
            prev,
            at,
            caller: by.door.into(),
            who: by.who.cloned(),
            entry,
        };
        let mut text = serde_json::to_string(&line).expect("a line holds only texts and numbers");
        text.push('\n');
        let written = || -> io::Result<()> {
            self.file.set_len(self.end)?;
            self.file.seek(SeekFrom::Start(self.end))?;
            self.file.write_all(text.as_bytes())?;
            self.file.sync_all()
        };
        let mut written = written;
        written().map_err(|e| format!("the journal {}: {e}", self.path.display()))?;
        self.end += text.len() as u64;
        self.head = hash(text.as_bytes());
        self.lines.push(line);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case::Opened;

    #[test]
    fn a_line_that_cannot_be_written_is_not_said() {
        let path = std::env::temp_dir().join(format!("weapon-journal-{}", std::process::id()));
        std::fs::write(&path, "").unwrap();
        let mut journal = Journal {
            file: File::open(&path).unwrap(),
            path: path.clone(),
            lines: Vec::new(),
            head: START.into(),
            end: 0,
        };
        let told = journal.append("now".into(), "test", Entry::Opened(Opened::default()));
        assert!(told.unwrap_err().starts_with("the journal "));
        assert!(journal.lines.is_empty() && journal.head == START);
        std::fs::remove_file(&path).unwrap();
    }
}
