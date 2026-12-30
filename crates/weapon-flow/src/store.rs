//! The runs that outlive whoever asked for them, each a folder of its own.
//!
//! Nothing about a job is kept in memory, so the command line, a server and a script see the same
//! jobs, and a server that starts again has lost none. A folder holds
//!
//! - `asked.json`: who asked for what, as it was asked;
//! - `events.jsonl`: every event of the run but the last, each on a line;
//! - `end`: the last event. It has a place of its own, since the events may have filled theirs;
//! - `lock`: held by the process that keeps the run, for as long as it lives;
//! - `stop`: made by whoever wants the run to end.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::turn::{self, is_own, own_folder};

/// The most events of one page, whatever is asked for, and about how many bytes it may have.
const MOST: usize = 500;
const LARGEST: u64 = 1 << 20;

/// What became of a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Running,
    /// The program ended by itself and without an error.
    Succeeded,
    /// It ended with an error, or its time was over.
    Failed,
    /// It was stopped because somebody asked for that.
    Cancelled,
    /// Its keeper is gone and left no end. The program of such a job may still run, if its guard was
    /// killed at the same moment.
    Lost,
}

/// Who asked for what.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub created: DateTime<Utc>,
    pub caller: String,
    pub asked: Value,
    /// The file of the engagement that it runs in.
    pub engagement: Option<PathBuf>,
    /// The name that the one who asked gave the run, to know it again.
    pub label: Option<String>,
    /// What the run will do, as its keeper judged it.
    pub plan: Value,
}

/// Events of a job after a cursor. The cursor is a place in the file: it only grows, and what is
/// behind it can be read again.
#[derive(Debug, PartialEq, Serialize)]
pub struct Page {
    pub events: Vec<Value>,
    pub cursor: u64,
    /// Nothing comes after this page.
    pub finished: bool,
    /// The end of the run, with the last page. A job that was lost has none.
    pub end: Option<Value>,
}

/// The folder of all jobs.
#[derive(Debug, Clone)]
pub struct Store(PathBuf);

/// One job.
#[derive(Debug, Clone)]
pub struct Job {
    pub id: String,
    folder: PathBuf,
}

/// A job with its lock, for the process that keeps the run. The job counts as running until this is
/// dropped or the process is gone.
#[derive(Debug)]
pub struct Kept {
    pub job: Job,
    /// Where the events go, each a whole line.
    pub events: File,
    pub(crate) _lock: File,
}

fn private(path: &Path) -> io::Result<File> {
    let mut how = OpenOptions::new();
    how.write(true).create_new(true).mode(0o600).open(path)
}

/// Whether a text has the form of the ids that [`Store::create`] gives.
fn is_id(text: &str) -> bool {
    let number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let parts = text
        .strip_prefix("n-")
        .and_then(|rest| rest.split_once('-'));
    parts.is_some_and(|(at, by)| number(at) && number(by))
}

fn folder(path: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(path)
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self(root.into())
    }

    pub(crate) fn place(&self) -> &Path {
        &self.0
    }

    /// Make a job. The process that calls this keeps the run.
    pub fn create(&self, request: &Request) -> Result<Kept, String> {
        let failed = |e: io::Error| format!("no job in {}: {e}", self.0.display());
        own_folder(&self.0).map_err(failed)?;
        let created = request.created.timestamp_micros();
        let id = format!("n-{created:016}-{}", std::process::id());
        // It gets its name when it is complete and locked, so nobody takes it for a lost one.
        let unnamed = self.0.join(format!(".{id}"));
        let made = || -> io::Result<(File, File)> {
            folder(&unnamed)?;
            private(&unnamed.join("asked.json"))?.write_all(&serde_json::to_vec(request)?)?;
            let events = private(&unnamed.join("events.jsonl"))?;
            let lock = private(&unnamed.join("lock"))?;
            turn::lock(&lock)?;
            std::fs::rename(&unnamed, self.0.join(&id))?;
            Ok((events, lock))
        };
        let (events, _lock) = made().map_err(|e| {
            let _ = std::fs::remove_dir_all(&unnamed);
            failed(e)
        })?;
        let job = self.job(&id)?;
        Ok(Kept { job, events, _lock })
    }

    /// A job by its id. That may come from anybody, so only the form that weapon gives is looked
    /// for, and a link in its place is not followed.
    pub fn job(&self, id: &str) -> Result<Job, String> {
        let failed = |e| format!("the jobs in {}: {e}", self.0.display());
        let there = self.there().map_err(failed)?;
        let folder = self.0.join(id);
        if !there || !is_id(id) || !std::fs::symlink_metadata(&folder).is_ok_and(|f| f.is_dir()) {
            return Err(format!("no job `{id}`"));
        }
        Ok(Job {
            id: id.into(),
            folder,
        })
    }

    /// The jobs that were over before a time: their folders tell of somebody's network. One that is running
    /// is none of them, and neither is one whose state cannot be told or that is not `settled`: what it
    /// left may still run, and only its folder tells.
    pub fn old(
        &self,
        before: DateTime<Utc>,
        settled: impl Fn(&Job) -> bool,
    ) -> Result<Vec<Job>, String> {
        let mut old = Vec::new();
        // The id begins with the time, so a folder that cannot be read has one too.
        let limit = format!("n-{:016}", before.timestamp_micros());
        for name in self.names()? {
            let id = name.strip_prefix('.').unwrap_or(&name);
            let job = Job {
                id: id.into(),
                folder: self.0.join(&name),
            };
            // What is no folder, a link for example, is not weapon's.
            let folder = std::fs::symlink_metadata(&job.folder).ok();
            let Some(folder) = folder.filter(|f| f.is_dir() && is_id(id) && *id < *limit) else {
                continue;
            };
            // One with a dot was never finished, or deleted in part: a process ended in the middle of it.
            let half = name.starts_with('.');
            // The end was the last that was written into it.
            let long_over = || {
                folder
                    .modified()
                    .is_ok_and(|at| DateTime::<Utc>::from(at) < before)
            };
            let over = match job.state() {
                Ok(State::Running) => false,
                Ok(_) => half || (long_over() && settled(&job)),
                Err(_) => {
                    let lock = std::fs::symlink_metadata(job.folder.join("lock"));
                    half && lock.is_err_and(|e| e.kind() == ErrorKind::NotFound)
                }
            };
            if over {
                old.push(job);
            }
        }
        Ok(old)
    }

    /// Whether there is a folder of jobs. What somebody else could have put there is not read.
    fn there(&self) -> io::Result<bool> {
        match is_own(&self.0) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            own => own.map(|()| true),
        }
    }

    fn names(&self) -> Result<Vec<String>, String> {
        let names = || -> io::Result<Vec<String>> {
            if !self.there()? {
                return Ok(Vec::new());
            }
            let name = |e: io::Result<std::fs::DirEntry>| Ok(e?.file_name().into_string().ok());
            let entries = std::fs::read_dir(&self.0)?;
            entries.filter_map(|e| name(e).transpose()).collect()
        };
        names().map_err(|e| format!("the jobs in {}: {e}", self.0.display()))
    }

    /// Every job, the newest first.
    pub fn jobs(&self) -> Result<Vec<Job>, String> {
        let names = self.names()?;
        let mut jobs: Vec<_> = names.iter().filter_map(|id| self.job(id).ok()).collect();
        jobs.sort_by(|a, b| b.id.cmp(&a.id));
        Ok(jobs)
    }
}

impl Job {
    fn told<T>(&self, said: io::Result<T>) -> Result<T, String> {
        said.map_err(|e| format!("the job {}: {e}", self.id))
    }

    /// Delete all that is known of it. It gets the name of an unfinished one first, so that no half of it
    /// is taken for a job.
    pub fn forget(&self) -> Result<(), String> {
        let unnamed = self.place().join(format!(".{}", self.id));
        let gone = std::fs::rename(&self.folder, &unnamed);
        self.told(gone.and_then(|()| std::fs::remove_dir_all(unnamed)))
    }

    pub(crate) fn place(&self) -> &Path {
        self.folder.parent().unwrap_or(&self.folder)
    }

    pub fn request(&self) -> Result<Request, String> {
        let text = self.told(std::fs::read(self.folder.join("asked.json")))?;
        serde_json::from_slice(&text).map_err(|e| format!("the job {}: {e}", self.id))
    }

    /// The cursor behind the last event.
    pub fn length(&self) -> Result<u64, String> {
        let events = std::fs::metadata(self.folder.join("events.jsonl"));
        self.told(events.map(|f| f.len()))
    }

    /// Ask for its end. A job that is over is left as it is.
    pub fn stop(&self) -> Result<(), String> {
        if self.end()?.is_some() {
            return Ok(());
        }
        match private(&self.folder.join("stop")) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(()),
            made => self.told(made.map(drop)),
        }
    }

    /// Whether somebody asked for its end. Without its folder nobody could, so that asks for it too.
    pub fn asked_to_stop(&self) -> bool {
        !self.is_there() || self.folder.join("stop").exists()
    }

    /// Whether nobody removed it.
    pub(crate) fn is_there(&self) -> bool {
        self.folder.is_dir()
    }

    /// Write the last event. It appears whole or not at all.
    pub fn finish(&self, end: &Value) -> Result<(), String> {
        // Of its own: two can write an end at once, and one that was killed left a part.
        static ENDS: AtomicU64 = AtomicU64::new(0);
        let (process, n) = (std::process::id(), ENDS.fetch_add(1, Ordering::Relaxed));
        let unnamed = self.folder.join(format!(".end-{process}-{n}"));
        let written = private(&unnamed).and_then(|mut file| {
            file.write_all(end.to_string().as_bytes())?;
            // Or the name could be there after a crash and the text not.
            file.sync_all()
        });
        self.told(written.and_then(|()| std::fs::rename(&unnamed, self.folder.join("end"))))
    }

    /// Remember that nothing the job started runs any more.
    pub(crate) fn settle(&self) {
        // Without the mark it is only asked for again.
        let _ = private(&self.folder.join("settled"));
    }

    pub(crate) fn is_settled(&self) -> bool {
        self.folder.join("settled").exists()
    }

    /// The last event, once the run is over.
    pub fn end(&self) -> Result<Option<Value>, String> {
        match std::fs::read(self.folder.join("end")) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            read => {
                let end = serde_json::from_slice(&self.told(read)?);
                Ok(Some(self.told(end.map_err(io::Error::from))?))
            }
        }
    }

    pub fn state(&self) -> Result<State, String> {
        // The lock is asked first: a keeper writes the end before it lets go.
        let lock = self.told(File::open(self.folder.join("lock")))?;
        let free = self.told(turn::is_free(&lock).map_err(io::Error::from))?;
        Ok(match self.end()? {
            Some(end) if end["code"] == 0 => State::Succeeded,
            Some(end) if end["event"] == "failed" && self.folder.join("stop").exists() => {
                State::Cancelled
            }
            Some(_) => State::Failed,
            None if free => State::Lost,
            None => State::Running,
        })
    }

    /// Events after the cursor, `limit` of them or fewer: a page has bounds of its own. A line that is still being written waits.
    pub fn page(&self, after: u64, limit: usize) -> Result<Page, String> {
        // Asked before the reading, so that an end that is written meanwhile is not missed.
        let limit = limit.clamp(1, MOST);
        let (state, end) = (self.state()?, self.end()?);
        let read = || -> io::Result<Page> {
            let mut file = File::open(self.folder.join("events.jsonl"))?;
            if after > file.metadata()?.len() {
                return Err(io::Error::other("the cursor is past the last event"));
            }
            if after > 0 {
                let mut before = [0];
                file.seek(SeekFrom::Start(after - 1))?;
                file.read_exact(&mut before)?;
                if before != *b"\n" {
                    return Err(io::Error::other("the cursor is inside an event"));
                }
            }
            let (mut from, mut events, mut cursor) = (BufReader::new(file), Vec::new(), after);
            let mut line = Vec::new();
            let mut more = false;
            while from.read_until(b'\n', &mut line)? > 0 && line.ends_with(b"\n") {
                if events.len() == limit || cursor - after >= LARGEST {
                    more = true;
                    break;
                }
                events.push(serde_json::from_slice(&line)?);
                cursor += line.len() as u64;
                line.clear();
            }
            let finished = !more && (end.is_some() || state == State::Lost);
            let end = end.filter(|_| finished);
            Ok(Page {
                events,
                cursor,
                finished,
                end,
            })
        };
        self.told(read())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    struct Desk(PathBuf);

    impl Desk {
        fn new(name: &str) -> (Self, Store) {
            let name = format!("weapon-jobs-{name}-{}", std::process::id());
            let root = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&root);
            (Self(root.clone()), Store::new(root))
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn request() -> Request {
        Request {
            created: Utc::now(),
            caller: "test".into(),
            asked: json!({ "tool": "nmap" }),
            engagement: None,
            label: None,
            plan: Value::Null,
        }
    }

    /// End the keeping of a job, and wait until that shows: a process that another test starts holds
    /// the lock too, until it becomes its program.
    fn lose(kept: Kept) {
        let job = kept.job.clone();
        drop(kept);
        let free = |_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            job.state() != Ok(State::Running)
        };
        assert!((0..100).any(free));
    }

    fn write(job: &Job, text: &str) {
        let file = OpenOptions::new()
            .append(true)
            .open(job.folder.join("events.jsonl"));
        file.unwrap().write_all(text.as_bytes()).unwrap();
    }

    #[test]
    fn a_job_runs_as_long_as_it_is_kept() {
        let (desk, store) = Desk::new("states");
        assert!(store.jobs().unwrap().is_empty());
        let wanted = request();
        let kept = store.create(&wanted).unwrap();
        let job = kept.job.clone();
        assert_eq!(job.request().unwrap(), wanted);
        assert_eq!(job.state(), Ok(State::Running));
        // Reading the state of one job at once from many sides changes nothing.
        let ask = |job: Job| std::thread::spawn(move || (0..200).map(|_| job.state()).collect());
        let asked: Vec<_> = (0..4).map(|_| ask(job.clone())).collect();
        let told: Vec<Vec<_>> = asked.into_iter().map(|t| t.join().unwrap()).collect();
        assert!(told.iter().flatten().all(|s| *s == Ok(State::Running)));
        lose(kept);
        let asked: Vec<_> = (0..4).map(|_| ask(job.clone())).collect();
        let told: Vec<Vec<_>> = asked.into_iter().map(|t| t.join().unwrap()).collect();
        assert!(told.iter().flatten().all(|s| *s == Ok(State::Lost)));
        // What a program prints is a line and no end, whatever it says.
        write(&job, "{\"event\":\"exited\",\"code\":0}\n");
        assert_eq!(job.state(), Ok(State::Lost));
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&desk.0), mode(&job.folder)), (0o700, 0o700));
        assert_eq!(mode(&job.folder.join("events.jsonl")), 0o600);
    }

    #[test]
    fn the_end_says_what_became_of_it() {
        let (_desk, store) = Desk::new("ends");
        for (end, wanted) in [
            (json!({ "event": "exited", "code": 0 }), State::Succeeded),
            (json!({ "event": "exited", "code": 1 }), State::Failed),
            (json!({ "event": "exited", "code": null }), State::Failed),
            (json!({ "event": "failed", "why": "x" }), State::Failed),
        ] {
            let kept = store.create(&request()).unwrap();
            assert_eq!(kept.job.end(), Ok(None));
            kept.job.finish(&end).unwrap();
            assert_eq!(kept.job.state(), Ok(wanted));
            assert_eq!(kept.job.end(), Ok(Some(end)));
        }
    }

    #[test]
    fn events_are_read_in_pages_and_again() {
        let (_desk, store) = Desk::new("pages");
        let kept = store.create(&request()).unwrap();
        let job = &kept.job;
        let empty = job.page(0, 2).unwrap();
        assert_eq!(
            (empty.events.len(), empty.cursor, empty.finished),
            (0, 0, false)
        );
        write(job, "{\"n\":1}\n{\"n\":2}\n{\"n\":3}\n{\"n\":");
        let first = job.page(0, 2).unwrap();
        assert_eq!(first.events, [json!({ "n": 1 }), json!({ "n": 2 })]);
        let second = job.page(first.cursor, 2).unwrap();
        assert_eq!((second.events.len(), second.finished), (1, false));
        assert_eq!(job.page(0, 2).unwrap(), first);
        write(job, "4}\n{\"n\":5}\n");
        let end = json!({ "event": "exited", "code": 0 });
        job.finish(&end).unwrap();
        let more = job.page(second.cursor, 1).unwrap();
        assert_eq!((more.finished, more.end), (false, None));
        let last = job.page(second.cursor, 2).unwrap();
        assert_eq!((last.events.len(), last.finished), (2, true));
        assert_eq!(last.end, Some(end));
        let after = job.page(last.cursor, 2).unwrap();
        assert_eq!((after.events.len(), after.finished), (0, true));
        assert!(job.page(3, 2).unwrap_err().contains("inside an event"));
        let past = job.page(last.cursor + 9, 2).unwrap_err();
        assert!(past.contains("past the last event"));
    }

    #[test]
    fn a_page_has_bounds_whatever_is_asked_for() {
        let (_desk, store) = Desk::new("bounds");
        let kept = store.create(&request()).unwrap();
        write(&kept.job, &"{}\n".repeat(MOST + 1));
        assert_eq!(kept.job.page(0, 0).unwrap().events.len(), 1);
        let page = kept.job.page(0, usize::MAX).unwrap();
        assert_eq!(page.events.len(), MOST);
        let long = format!("\"{}\"\n", "x".repeat(LARGEST as usize));
        write(&kept.job, &long.repeat(2));
        assert_eq!(kept.job.page(page.cursor, MOST).unwrap().events.len(), 2);
    }

    #[test]
    fn a_lost_job_has_a_last_page_without_an_end() {
        let (_desk, store) = Desk::new("lost");
        let kept = store.create(&request()).unwrap();
        let job = kept.job.clone();
        lose(kept);
        write(&job, "{\"n\":1}\n{\"n\":");
        let page = job.page(0, 9).unwrap();
        assert_eq!(
            (page.events.len(), page.finished, page.end),
            (1, true, None)
        );
    }

    #[test]
    fn a_stop_is_asked_once_or_twice() {
        let (_desk, store) = Desk::new("stop");
        let kept = store.create(&request()).unwrap();
        assert!(!kept.job.asked_to_stop());
        assert_eq!((kept.job.stop(), kept.job.stop()), (Ok(()), Ok(())));
        assert!(kept.job.asked_to_stop());
        let end = json!({ "event": "failed", "why": "stopped" });
        kept.job.finish(&end).unwrap();
        assert_eq!(kept.job.state(), Ok(State::Cancelled));
        // One that is over is not made a stopped one.
        let over = store.create(&request()).unwrap();
        over.job.finish(&end).unwrap();
        assert_eq!(
            (over.job.stop(), over.job.state()),
            (Ok(()), Ok(State::Failed))
        );
    }

    #[test]
    fn old_jobs_are_forgotten_and_a_running_one_is_not() {
        let (desk, store) = Desk::new("forget");
        let ago = |hours| Request {
            created: Utc::now() - TimeDelta::hours(hours),
            ..request()
        };
        let old = store.create(&ago(48)).unwrap().job;
        let running = store.create(&ago(47)).unwrap();
        let new = store.create(&ago(1)).unwrap().job;
        std::fs::write(old.folder.join("asked.json"), "{").unwrap();
        // One that was never finished, one whose state cannot be told and something that is no job.
        let half = format!(".n-{:016}-7", ago(46).created.timestamp_micros());
        std::fs::create_dir(desk.0.join(&half)).unwrap();
        let odd = store.create(&ago(45)).unwrap().job;
        std::fs::write(odd.folder.join("end"), "{").unwrap();
        std::fs::create_dir(desk.0.join("mine")).unwrap();
        // One that lost its lock and a link are none of those that may go.
        let bare = store.create(&ago(44)).unwrap().job;
        std::fs::remove_file(bare.folder.join("lock")).unwrap();
        let link = desk
            .0
            .join(format!("n-{:016}-7", ago(43).created.timestamp_micros()));
        std::os::unix::fs::symlink(desk.0.join("mine"), &link).unwrap();
        let day = Utc::now() - TimeDelta::hours(24);
        // It ran for a long time and is over only now.
        assert_eq!(store.old(day, |_| true).unwrap().len(), 1);
        for job in [&old, &odd, &bare, &running.job] {
            let folder = File::open(&job.folder).unwrap();
            folder.set_modified(ago(30).created.into()).unwrap();
        }
        // This one is being made right now by another process.
        let made = format!(".n-{:016}-7", Utc::now().timestamp_micros());
        std::fs::create_dir(desk.0.join(&made)).unwrap();
        // What a job may have left running keeps it.
        let none = store.old(day, |_| false).unwrap();
        assert_eq!(none.len(), 1, "only the one that never began");
        let mut gone = store.old(day, |_| true).unwrap();
        gone.sort_by(|a, b| a.id.cmp(&b.id));
        for job in &gone {
            job.forget().unwrap();
        }
        assert!(gone[0].forget().is_err(), "it is gone");
        let gone: Vec<_> = gone.into_iter().map(|j| j.id).collect();
        assert_eq!(gone, [old.id, half[1..].to_string()]);
        assert!(desk.0.join("mine").exists() && desk.0.join(made).exists() && link.is_symlink());
        let left: Vec<_> = store.jobs().unwrap().into_iter().map(|j| j.id).collect();
        assert_eq!(left, [new.id, bare.id, odd.id, running.job.id.clone()]);
    }

    #[test]
    fn an_id_is_no_path_and_a_broken_folder_is_named() {
        let (desk, store) = Desk::new("ids");
        let kept = store.create(&request()).unwrap();
        let job = &kept.job;
        std::os::unix::fs::symlink(&job.folder, desk.0.join("n-1-2")).unwrap();
        for id in [
            "", ".", "..", "../x", "/etc", "n-", "n--", "n-1", "n-1-", "n-1-2", "n-1-3",
            "n-1-2/..", "n\0",
        ] {
            assert!(store.job(id).unwrap_err().contains("no job"), "{id}");
        }
        assert_eq!(store.jobs().unwrap().len(), 1);
        // The same name again is no second job, and nothing half made is left.
        let again = job.request().unwrap();
        assert!(store.create(&again).is_err());
        let names = std::fs::read_dir(&desk.0).unwrap().count();
        assert_eq!(names, 2);
        std::fs::write(job.folder.join("asked.json"), "{").unwrap();
        std::fs::write(job.folder.join("end"), "{").unwrap();
        assert!(job.request().unwrap_err().contains(&job.id));
        assert!(job.end().unwrap_err().contains(&job.id));
        std::fs::set_permissions(&desk.0, PermissionsExt::from_mode(0o770)).unwrap();
        let why = store.create(&request()).unwrap_err();
        assert!(why.contains("only you may write"), "{why}");
        // What is not made there is not read there either, nor through a link.
        let linked = Store::new(desk.0.with_extension("link"));
        std::os::unix::fs::symlink(&desk.0, &linked.0).unwrap();
        for store in [&store, &linked] {
            assert!(store.jobs().unwrap_err().contains("only you may write"));
            assert!(store
                .job(&job.id)
                .unwrap_err()
                .contains("only you may write"));
        }
        std::fs::remove_file(&linked.0).unwrap();
        std::fs::remove_dir_all(&desk.0).unwrap();
        assert!(job.stop().is_err() && job.state().is_err());
        assert!(job.asked_to_stop() && job.finish(&json!(1)).is_err());
        std::fs::write(&desk.0, "").unwrap();
        assert!(store.jobs().is_err() && store.create(&request()).is_err());
        std::fs::remove_file(&desk.0).unwrap();
        assert!(Store::new(desk.0.join("a/b")).create(&request()).is_err());
    }
}
