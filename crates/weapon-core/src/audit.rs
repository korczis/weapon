//! Append-only JSONL audit log. Every invocation, raw exec and refusal is recorded.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::json;

/// Names each kind of line once: a new one has its name and stands in `ALL`, or it does not compile.
macro_rules! after {
    ($($(#[$about:meta])* $kind:ident = $action:literal,)+) => {
        /// A line that tells what became of something the log already holds. The topic of the site
        /// about the log names every one, and a test compares the two (`tests/docs.rs`).
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub enum After { $($(#[$about])* $kind,)+ }

        impl After {
            pub const ALL: &'static [Self] = &[$(Self::$kind,)+];

            /// The action of the line.
            pub fn action(self) -> &'static str {
                match self { $(Self::$kind => $action,)+ }
            }
        }
    };
}

after! {
    /// A program of the arsenal ended.
    Arsenal = "arsenal.end",
    /// A joined server that is a program starts. This one stands before the start.
    ServerStart = "remote.start",
    /// It ended or could not be started, and whether something of its process group was left.
    ServerEnd = "remote.end",
    /// A follow of a job over `/live` ended.
    Follow = "follow.end",
    /// A handler of `weapon react` ran, with its error.
    Reaction = "reaction",
    /// A scan has its job.
    ScanStarted = "remote.emit.started",
    /// The job is not what was planned.
    ScanDiffers = "remote.emit.differs",
    /// The answer was lost, and the job was found by its label.
    ScanFound = "remote.emit.found",
    /// The answer was lost, and no job was found.
    ScanLost = "remote.emit.lost",
}

/// A thin writer around the audit log path.
#[derive(Debug, Clone)]
pub struct Audit {
    path: PathBuf,
    /// Where the path led when the log was named. Lines go only there: a link that somebody plants
    /// on the way later is refused and not followed.
    place: PathBuf,
    /// It was a device or a pipe when it was named, such as /dev/null or /dev/stderr. On Linux the
    /// second leads to `pipe:[7]`, which only the system can open, so it is opened by its name.
    device: bool,
}

impl Audit {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let known = std::fs::metadata(&path);
        let device = known.is_ok_and(|m| !m.is_file() && !m.is_dir());
        let (_, place) = crate::config::follow(&path);
        Self {
            path,
            place,
            device,
        }
    }

    /// Record an event. Failures to write are logged but never fatal.
    pub fn record(&self, action: &str, caller: &str, detail: serde_json::Value) {
        if let Err(e) = self.write(action, caller, detail) {
            tracing::warn!(error = %e, path = %self.path.display(), "audit write failed");
        }
    }

    /// Record what became of something that is in the log already.
    pub fn after(&self, what: After, caller: &str, detail: serde_json::Value) {
        self.record(what.action(), caller, detail);
    }

    /// Record a request that weapon turned down, and give back the reason for the caller. It is
    /// refused whether or not the line can be written.
    pub fn refuse(
        &self,
        asked: &str,
        caller: &str,
        detail: serde_json::Value,
        why: impl Into<String>,
    ) -> String {
        let why = why.into();
        let detail = json!({ "asked": asked, "why": why, "request": detail });
        self.record("refused", caller, detail);
        why
    }

    /// Record an event that must not happen unrecorded: the caller stops on an error.
    pub fn write(
        &self,
        action: &str,
        caller: &str,
        detail: serde_json::Value,
    ) -> std::io::Result<()> {
        let entry = json!({
            "ts": chrono::Utc::now().to_rfc3339(),
            "action": action,
            "caller": caller,
            "detail": detail,
        });
        self.append(&entry)
    }

    fn append(&self, entry: &serde_json::Value) -> std::io::Result<()> {
        let line = format!("{entry}\n");
        if self.device {
            return open_device(&self.path)?.write_all(line.as_bytes());
        }
        self.stays()?;
        // The place is a whole path, so only the root of the system has no folder above it.
        std::fs::create_dir_all(self.place.parent().unwrap_or(&self.place))?;
        let mut file = open(&self.place)?;
        // Once more, for a link that was planted between the first look and the opening.
        self.stays()?;
        // One write for the record and its line break: append mode keeps a single write whole, so
        // two records written at once never share a line.
        file.write_all(line.as_bytes())
    }

    /// Refuses a link on the way to the log. There was none when it was named.
    fn stays(&self) -> std::io::Result<()> {
        match crate::config::follow(&self.place).0.first() {
            None => Ok(()),
            Some(link) => Err(std::io::Error::other(format!(
                "a link was put on the way of the audit log: {}",
                link.display()
            ))),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Open the log for its owner alone, and not through a link. An older log that others may read is
/// closed to them, and refused where that cannot be done.
#[cfg(unix)]
fn open(place: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true).mode(0o600);
    options.custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32);
    let file = options.open(place)?;
    let known = file.metadata()?;
    if known.is_file() && known.permissions().mode() & 0o077 != 0 {
        let shut = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        closed(place, known.permissions().mode(), shut)?;
    }
    Ok(file)
}

/// Why a log is not written that stays open to others.
#[cfg(unix)]
fn closed(place: &Path, mode: u32, shut: std::io::Result<()>) -> std::io::Result<()> {
    shut.map_err(|e| {
        let why = format!(
            "the audit log {} is open to other users (mode {:o}), and weapon may not close it to \
            them, because it belongs to somebody else ({e}). Make it your own, or name another \
            file in `audit_log`",
            place.display(),
            mode & 0o777
        );
        std::io::Error::new(e.kind(), why)
    })
}

/// Open a device or a pipe as it is. A file that somebody put in its place is refused.
fn open_device(path: &Path) -> std::io::Result<File> {
    let file = std::fs::OpenOptions::new().append(true).open(path)?;
    if file.metadata()?.is_file() {
        let why = format!(
            "the audit log {} was a device and is a file now",
            path.display()
        );
        return Err(std::io::Error::other(why));
    }
    Ok(file)
}

#[cfg(not(unix))]
fn open(place: &Path) -> std::io::Result<File> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_jsonl_lines() {
        let path = std::env::temp_dir().join(format!("weapon-audit-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let audit = Audit::new(&path);
        audit.record("invoke", "test", json!({"id": "x"}));
        audit.record("exec", "test", json!({"command": "ls"}));
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["action"], "invoke");
        assert_eq!(first["detail"]["id"], "x");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_refusal_says_what_was_asked_and_why() {
        let path = std::env::temp_dir().join(format!("weapon-audit-no-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let why = Audit::new(&path).refuse("exec", "test", json!({ "command": "ls" }), "closed");
        assert_eq!(why, "closed");
        let line: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(line["action"], "refused");
        let detail = json!({ "asked": "exec", "why": "closed", "request": { "command": "ls" } });
        assert_eq!(line["detail"], detail);
        std::fs::remove_file(&path).unwrap();
        // Without a log the answer is the same.
        assert_eq!(
            Audit::new("src").refuse("exec", "test", json!({}), "closed"),
            "closed"
        );
    }

    #[test]
    fn a_failed_write_is_not_fatal() {
        // Neither the empty path nor a directory can be opened for appending.
        for path in ["", "src"] {
            let audit = Audit::new(path);
            assert!(audit.append(&json!({})).is_err());
            audit.record("invoke", "test", json!({}));
            assert_eq!(audit.path(), Path::new(path));
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_log_is_its_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("weapon-audit-own-{}", std::process::id()));
        let mode = || std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let _ = std::fs::remove_file(&path);
        Audit::new(&path).record("invoke", "test", json!({}));
        assert_eq!(mode(), 0o600);
        // One of an older weapon is closed with the next line, and keeps what it holds.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        Audit::new(&path).record("invoke", "test", json!({}));
        assert_eq!(mode(), 0o600);
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 2);
        std::fs::remove_file(&path).unwrap();
        // What is no file keeps its mode; weapon would not be allowed to change it.
        Audit::new("/dev/null").append(&json!({})).unwrap();
    }

    /// On Linux the name of a pipe leads to `pipe:[7]`, which is no place in the file system.
    #[cfg(unix)]
    #[test]
    fn a_pipe_is_a_log_for_as_long_as_it_is_one() {
        use std::io::{BufRead, BufReader};
        use std::os::fd::AsRawFd;
        let (reads, writes) = std::io::pipe().unwrap();
        let audit = Audit::new(format!("/dev/fd/{}", writes.as_raw_fd()));
        audit.append(&json!({ "a": 1 })).unwrap();
        drop(writes);
        let line = BufReader::new(reads).lines().next().unwrap().unwrap();
        assert_eq!(line, r#"{"a":1}"#);
        // A file in its place is not written.
        let path = std::env::temp_dir().join(format!("weapon-audit-pipe-{}", std::process::id()));
        std::fs::write(&path, "").unwrap();
        let why = open_device(&path).unwrap_err().to_string();
        assert!(why.contains("was a device and is a file now"), "{why}");
        std::fs::remove_file(&path).unwrap();
    }

    /// Only its owner may close a file, so a test cannot make one that weapon may not.
    #[cfg(unix)]
    #[test]
    fn a_log_that_stays_open_to_others_is_refused_with_the_reason() {
        let no = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        let why = closed(Path::new("/var/log/weapon"), 0o100_660, Err(no)).unwrap_err();
        assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied);
        let why = why.to_string();
        for part in ["/var/log/weapon", "mode 660", "somebody else", "audit_log"] {
            assert!(why.contains(part), "{part}: {why}");
        }
    }

    /// The operator's own link leads to the log for as long as it was there first.
    #[cfg(unix)]
    #[test]
    fn a_link_planted_after_the_start_is_not_followed() {
        use std::os::unix::fs::symlink;
        let top = std::env::temp_dir().join(format!("weapon-audit-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        for dir in ["logs/deep", "loot/deep"] {
            std::fs::create_dir_all(top.join(dir)).unwrap();
        }
        symlink(top.join("logs"), top.join("mine")).unwrap();
        let audit = Audit::new(top.join("mine/deep/audit.jsonl"));
        let write = || audit.write("invoke", "test", json!({}));
        write().unwrap();
        let real = top.join("logs/deep/audit.jsonl");
        assert_eq!(std::fs::read_to_string(&real).unwrap().lines().count(), 1);
        // The file itself, to one that is there and to one that is not, and then its folder.
        std::fs::remove_file(&real).unwrap();
        for (kept, to) in [
            ("logs/deep/audit.jsonl", "loot/victim"),
            ("logs/deep/audit.jsonl", "loot/none"),
            ("logs/deep", "loot/deep"),
        ] {
            std::fs::write(top.join("loot/victim"), "").unwrap();
            let at = top.join(kept);
            let _ = std::fs::remove_dir(&at);
            symlink(top.join(to), &at).unwrap();
            let why = write().unwrap_err().to_string();
            assert!(why.contains("a link was put on the way"), "{why}");
            // The system refuses the last step by itself too.
            assert!(open(&at).is_err(), "{kept}");
            std::fs::remove_file(&at).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(top.join("loot/victim")).unwrap(),
            ""
        );
        assert!(!top.join("loot/none").exists());
        assert_eq!(std::fs::read_dir(top.join("loot/deep")).unwrap().count(), 0);
        // Without the link the log goes on, in a folder that is made again.
        write().unwrap();
        assert!(real.exists());
        std::fs::remove_dir_all(&top).unwrap();
    }

    #[test]
    fn records_written_at_once_never_share_a_line() {
        let path = std::env::temp_dir().join(format!("weapon-audit-many-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let audit = Audit::new(&path);
        std::thread::scope(|all| {
            for _ in 0..16 {
                all.spawn(|| (0..100).for_each(|i| audit.record("invoke", "test", json!(i))));
            }
        });
        let text = std::fs::read_to_string(&path).unwrap();
        let whole = |l: &str| serde_json::from_str::<serde_json::Value>(l).is_ok();
        assert_eq!(text.lines().filter(|l| whole(l)).count(), 1600);
        assert_eq!(text.lines().count(), 1600);
        std::fs::remove_file(&path).unwrap();
    }
}
