//! Append-only JSONL audit log. Every invocation and raw exec is recorded.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::json;

/// A thin writer around the audit log path.
#[derive(Debug, Clone)]
pub struct Audit {
    path: PathBuf,
}

impl Audit {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Record an event. Failures to write are logged but never fatal.
    pub fn record(&self, action: &str, caller: &str, detail: serde_json::Value) {
        if let Err(e) = self.write(action, caller, detail) {
            tracing::warn!(error = %e, path = %self.path.display(), "audit write failed");
        }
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
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        // One write for the record and its line break: append mode keeps a single write whole, so
        // two records written at once never share a line.
        file.write_all(format!("{entry}\n").as_bytes())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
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
    fn a_failed_write_is_not_fatal() {
        // Neither the empty path nor a directory can be opened for appending.
        for path in ["", "src"] {
            let audit = Audit::new(path);
            assert!(audit.append(&json!({})).is_err());
            audit.record("invoke", "test", json!({}));
            assert_eq!(audit.path(), Path::new(path));
        }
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
