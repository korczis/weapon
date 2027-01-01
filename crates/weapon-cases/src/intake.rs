//! Files that are too large to be held: an image or a recording is copied into a case, and out of it, piece by
//! piece while it is hashed. Under its name stands only what was written whole.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rustix::fs::{Mode, OFlags};
use rustix::process::{test_kill_process, Pid};
use sha2::{Digest, Sha256};

use crate::acquisition::{Acquisition, Segment, MEDIA};
use crate::case::{Artifact, Case, Entry};
use crate::journal::Journal;
use crate::store::{now, put, Cases};
use crate::who::By;

/// The most bytes of one image or recording with all its segments.
pub const MOST_TAKEN: u64 = 1 << 40;
/// What stays free on the disk. Without room weapon could not write its log any more.
pub const SPARE: u64 = 1 << 30;
/// How much is read at once, and after how much the free space is looked at again.
const PIECE: usize = 1 << 20;
const LOOK: u64 = 64 << 20;

/// Whether nobody waits any more.
pub type Stop<'a> = &'a dyn Fn() -> bool;

fn because<E: std::fmt::Display>(what: &str) -> impl Fn(E) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// Whether a name is that of a file in a folder, and leads nowhere else.
pub fn plain(name: &str) -> bool {
    let odd = |c: char| c == '/' || c.is_control();
    !name.is_empty() && !name.starts_with('.') && !name.contains(odd)
}

/// Whether `needs` more bytes fit and leave something free.
fn room(needs: u64, free: u64) -> Result<(), String> {
    match free.saturating_sub(SPARE) >= needs {
        true => Ok(()),
        false => Err(format!(
            "it needs {needs} bytes, {free} are free and {SPARE} of them stay free"
        )),
    }
}

fn free(folder: &Path) -> io::Result<u64> {
    let told = rustix::fs::statvfs(folder)?;
    Ok(told.f_bavail.saturating_mul(told.f_frsize))
}

/// The folder whose files may be taken over.
pub struct Folder {
    dir: OwnedFd,
    path: PathBuf,
}

/// A file of it that is open, as it was when it was opened.
pub struct Found {
    pub name: String,
    pub bytes: u64,
    file: File,
    changed: (i64, i64),
}

impl Folder {
    pub fn open(path: &Path) -> Result<Self, String> {
        let how = OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::RDONLY;
        let dir =
            rustix::fs::open(path, how, Mode::empty()).map_err(because("the intake folder"))?;
        let path = path.into();
        Ok(Self { dir, path })
    }

    pub fn names(&self) -> Result<Vec<String>, String> {
        let all = std::fs::read_dir(&self.path).map_err(because("the intake folder"))?;
        let names = all
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok());
        Ok(names.filter(|n| plain(n)).collect())
    }

    /// Open a file by its plain name. A link is not followed, and a pipe or a device is no file.
    pub fn file(&self, name: &str) -> Result<Found, String> {
        if !plain(name) {
            return Err(
                "`name` is the plain name of a file in the intake folder, without a path".into(),
            );
        }
        let how = OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::RDONLY;
        let what = format!("`{name}` in the intake folder");
        let file = rustix::fs::openat(&self.dir, name, how, Mode::empty());
        let file = File::from(file.map_err(because(&what))?);
        let is = file.metadata().map_err(because(&what))?;
        if !is.is_file() || is.len() == 0 {
            return Err(format!("{what}: it is no file, or an empty one"));
        }
        Ok(Found {
            name: name.into(),
            bytes: is.len(),
            changed: (is.mtime(), is.mtime_nsec()),
            file,
        })
    }
}

impl Found {
    /// The first bytes, and the last `most`.
    pub fn edges(&self, first: usize, most: u64) -> io::Result<(Vec<u8>, Vec<u8>)> {
        edges(&self.file, self.bytes, first, most)
    }

    /// Whether it is still as long and as old as when it was opened.
    fn same(&self) -> io::Result<()> {
        let is = self.file.metadata()?;
        let same = is.len() == self.bytes && (is.mtime(), is.mtime_nsec()) == self.changed;
        same.then_some(())
            .ok_or_else(|| io::Error::other("it was changed while it was copied"))
    }
}

fn edges(file: &File, bytes: u64, first: usize, most: u64) -> io::Result<(Vec<u8>, Vec<u8>)> {
    use std::os::unix::fs::FileExt;
    let mut head = vec![0; first.min(bytes as usize)];
    file.read_exact_at(&mut head, 0)?;
    let mut tail = vec![0; most.min(bytes) as usize];
    let at = bytes - tail.len() as u64;
    file.read_exact_at(&mut tail, at)?;
    Ok((head, tail))
}

/// What was written while it was hashed.
pub struct Poured {
    to: File,
    sha: Sha256,
    bytes: u64,
    looked: u64,
    folder: PathBuf,
}

impl Poured {
    /// A new file for this user alone.
    fn new(path: &Path) -> io::Result<Self> {
        let to = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        Ok(Self {
            to,
            sha: Sha256::new(),
            bytes: 0,
            looked: 0,
            folder: path.parent().unwrap_or(path).into(),
        })
    }

    fn piece(&mut self, piece: &[u8]) -> io::Result<()> {
        if self.bytes >= self.looked {
            self.looked += LOOK;
            room(LOOK, free(&self.folder)?).map_err(io::Error::other)?;
        }
        self.bytes += piece.len() as u64;
        self.sha.update(piece);
        self.to.write_all(piece)
    }

    fn all(&mut self, mut from: impl Read, stop: Stop) -> io::Result<()> {
        let mut piece = vec![0; PIECE];
        loop {
            if stop() {
                return Err(io::Error::other(
                    "stopped, because nobody waited for it any more",
                ));
            }
            match from.read(&mut piece)? {
                0 => return Ok(()),
                n => self.piece(&piece[..n])?,
            }
        }
    }

    /// The hash, once it is on the disk.
    fn end(self) -> io::Result<(String, u64)> {
        self.to.sync_all()?;
        Ok((hex(self.sha), self.bytes))
    }
}

fn hex(sha: Sha256) -> String {
    sha.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The content of an image as a program writes it, which ends with words of that program. They are held back.
pub struct Raw {
    to: Poured,
    last: Vec<u8>,
    words: &'static str,
}

impl Raw {
    pub fn new(path: &Path, words: &'static str) -> io::Result<Self> {
        let (to, last) = (Poured::new(path)?, Vec::new());
        Ok(Self { to, last, words })
    }

    /// The hash and the length of the content. Whether that is all of it, only the hash can tell.
    pub fn end(mut self) -> io::Result<(String, u64)> {
        if self.last != self.words.as_bytes() {
            self.to.piece(&self.last)?;
        }
        self.to.end()
    }
}

impl Write for Raw {
    fn write(&mut self, piece: &[u8]) -> io::Result<usize> {
        self.last.extend(piece);
        let content = self.last.len().saturating_sub(self.words.len());
        self.to.piece(&self.last[..content])?;
        self.last.drain(..content);
        Ok(piece.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.to.to.flush()
    }
}

fn unnamed() -> String {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let n = MADE.fetch_add(1, Ordering::Relaxed);
    format!(".{}-take{n}", std::process::id())
}

/// Delete what a weapon that is gone left without a name.
fn sweep(folder: &Path) {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
    for left in all {
        let name = left.file_name().into_string().unwrap_or_default();
        let by = name.strip_prefix('.').and_then(|n| n.split_once("-take"));
        let by = by.and_then(|(pid, _)| Pid::from_raw(pid.parse().ok()?));
        if by.is_some_and(|pid| test_kill_process(pid) == Err(rustix::io::Errno::SRCH)) {
            let path = left.path();
            let _ = std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir_all(&path));
        }
    }
}

/// Files without a name that go with their use.
struct Hidden(Vec<PathBuf>);

impl Drop for Hidden {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// A folder of this user alone. It goes with its use, unless it gets a name.
pub struct Aside(PathBuf);

impl Aside {
    pub fn new(root: &Path) -> Result<Self, String> {
        let what = "a folder for the copy";
        let folder = |path: &Path| DirBuilder::new().mode(0o700).create(path);
        match folder(root) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(because(what)(e)),
            _ => sweep(root),
        }
        let path = root.join(unnamed());
        folder(&path).map_err(because(what))?;
        // A program tells where a file lies without links.
        path.canonicalize().map(Self).map_err(because(what))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn named(mut self, name: &str) -> Result<PathBuf, String> {
        let to = self.0.with_file_name(name);
        std::fs::rename(&self.0, &to).map_err(because("the copy got no name"))?;
        // Nothing lies at the old place, so nothing is deleted.
        self.0 = PathBuf::new();
        Ok(to)
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// An acquisition in a case.
pub struct Taken {
    pub id: String,
    pub sha256: String,
    pub record: Acquisition,
}

impl Cases {
    /// Copy files into a case and then the record that makes one acquisition of them. The record comes last: files
    /// without it are never told as an image.
    pub fn take<'a>(
        &self,
        id: &str,
        files: &[Found],
        from: (&str, Option<String>),
        record: impl FnOnce(Vec<Segment>) -> Acquisition,
        caller: impl Into<By<'a>>,
        stop: Stop,
    ) -> Result<Taken, String> {
        let (source, acquired) = from;
        let caller = caller.into();
        let objects = self.folder(id)?.join("objects");
        sweep(&objects);
        let needs: u64 = files.iter().map(|f| f.bytes).sum();
        if needs > MOST_TAKEN {
            return Err(format!(
                "it has {needs} bytes, and weapon takes over {MOST_TAKEN} at most"
            ));
        }
        room(needs, free(&objects).map_err(because("the free space"))?)?;
        let mut hidden = Hidden(Vec::new());
        let mut copied = Vec::new();
        for found in files {
            let path = objects.join(unnamed());
            hidden.0.push(path.clone());
            let copy = || -> io::Result<String> {
                let mut to = Poured::new(&path)?;
                to.all(&found.file, stop)?;
                found.same()?;
                Ok(to.end()?.0)
            };
            let what = format!("`{}` was not taken over", found.name);
            copied.push((path.clone(), copy().map_err(because(&what))?));
        }
        let mut journal = self.journal(id)?;
        let mut case = Case::of(id, &journal.lines, &journal.head);
        let new = |name: &str, media: &str| Artifact {
            id: String::new(),
            sha256: String::new(),
            bytes: 0,
            name: name.into(),
            media: media.into(),
            source: source.into(),
            acquired: acquired.clone(),
            made: None,
        };
        let mut segments = Vec::new();
        for (found, (path, sha256)) in files.iter().zip(copied) {
            let mut new = new(&found.name, "application/octet-stream");
            (new.sha256, new.bytes) = (sha256.clone(), found.bytes);
            let to = objects.join(&sha256);
            let id = enter(&mut journal, &mut case, new, caller, || {
                std::fs::rename(&path, to)
            })?;
            segments.push(Segment {
                artifact: id,
                name: found.name.clone(),
                sha256,
                bytes: found.bytes,
            });
        }
        let record = record(segments);
        let text = serde_json::to_string_pretty(&record).expect("a record holds only texts") + "\n";
        let mut new = new(&format!("{}.acquisition.json", files[0].name), MEDIA);
        (new.sha256, new.bytes) = (crate::journal::hash(text.as_bytes()), text.len() as u64);
        let sha256 = new.sha256.clone();
        let keep = || put(&objects, &sha256, text.as_bytes());
        let id = enter(&mut journal, &mut case, new, caller, keep)?;
        Ok(Taken { id, sha256, record })
    }

    fn object(&self, case: &Case, artifact: &str) -> Result<(File, Artifact), String> {
        let known = case.artifact(artifact)?;
        let path = self.folder(&case.id)?.join("objects").join(&known.sha256);
        let open = || -> io::Result<File> {
            if !std::fs::symlink_metadata(&path)?.is_file() {
                return Err(io::Error::other("it is not a file"));
            }
            File::open(&path)
        };
        let file = open().map_err(because(&format!("the artifact `{artifact}`")))?;
        Ok((file, known.clone()))
    }

    /// Read an artifact of any size once more, and compare its hash.
    pub fn intact(&self, case: &Case, artifact: &str) -> Result<(), String> {
        let (file, known) = self.object(case, artifact)?;
        let (mut file, mut sha) = (file, Sha256::new());
        io::copy(&mut file, &mut sha).map_err(because(&format!("the artifact `{artifact}`")))?;
        is(&known, &hex(sha))
    }

    /// Copy an artifact of any size into a new file. Nothing stays there when its hash differs.
    pub fn copy(&self, case: &Case, artifact: &str, to: &Path, stop: Stop) -> Result<(), String> {
        let (file, known) = self.object(case, artifact)?;
        let copy = || -> io::Result<String> {
            let mut to = Poured::new(to)?;
            to.all(file, stop)?;
            Ok(to.end()?.0)
        };
        let copied = copy().map_err(because(&format!(
            "the artifact `{artifact}` was not copied"
        )));
        copied
            .and_then(|sha256| is(&known, &sha256))
            .inspect_err(|_| drop(std::fs::remove_file(to)))
    }

    /// The first bytes of an artifact, and the last `most`.
    pub fn edges(
        &self,
        case: &Case,
        artifact: &str,
        first: usize,
        most: u64,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        let (file, known) = self.object(case, artifact)?;
        edges(&file, known.bytes, first, most)
            .map_err(because(&format!("the artifact `{artifact}`")))
    }
}

fn is(known: &Artifact, sha256: &str) -> Result<(), String> {
    match sha256 == known.sha256 {
        true => Ok(()),
        false => Err(format!(
            "the artifact `{}` is not what was put in: its hash differs",
            known.id
        )),
    }
}

/// Write the line of an artifact after its bytes. The same bytes from the same place are entered once.
fn enter(
    journal: &mut Journal,
    case: &mut Case,
    new: Artifact,
    caller: By,
    keep: impl FnOnce() -> io::Result<()>,
) -> Result<String, String> {
    match case.artifact_to_add(new)? {
        Err(id) => Ok(id),
        Ok(new) => {
            keep().map_err(because("the artifact was not written"))?;
            journal.append(now(), caller, Entry::Artifact(new.clone()))?;
            case.artifacts.push(new);
            Ok(case.artifacts[case.artifacts.len() - 1].id.clone())
        }
    }
}
