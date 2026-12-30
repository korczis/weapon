//! The local token: what a caller of the HTTP server shows for anything but a read.
//!
//! Loopback says which machine a request comes from, not which program or user sent it. The
//! server therefore makes a token at each start and leaves it where only its own user can read
//! it. Whoever can read that file could start weapon as well.

use std::io::Write;
use std::path::{Path, PathBuf};

use weapon_core::Config;

/// Why a caller without the token is refused, and where the token is.
pub const NEEDED: &str = "this needs the server's local token: \
    `Authorization: Bearer <token>` over HTTP, the field `local` on /live. \
    `weapon serve` says at its start where the token is";

/// Are the two the same token? The time does not depend on where they differ, and an empty
/// token opens nothing.
pub fn same(shown: &str, kept: &str) -> bool {
    let differ = shown
        .bytes()
        .zip(kept.bytes())
        .fold(0, |d, (a, b)| d | (a ^ b));
    !kept.is_empty() && shown.len() == kept.len() && differ == 0
}

/// The file of the token, beside the audit log.
fn file(cfg: &Config) -> PathBuf {
    cfg.audit_log.with_file_name("local-token")
}

/// Give the server its token. One the operator set is kept and written nowhere; otherwise a new
/// one is made, and the answer is the file it was written to.
pub fn prepare(cfg: &mut Config) -> anyhow::Result<Option<PathBuf>> {
    if !cfg.local_token.is_empty() {
        return Ok(None);
    }
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(anyhow::Error::msg)?;
    cfg.local_token = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let path = file(cfg);
    keep(&path, &cfg.base, &cfg.local_token)?;
    Ok(Some(path))
}

/// Write the token to a new file of this user alone. What was there is replaced, never written
/// through: a link would lead the token elsewhere.
fn keep(path: &Path, base: &Path, token: &str) -> std::io::Result<()> {
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
    let folder = folder.unwrap_or(Path::new("."));
    // A folder that is relative, or lies below the configuration's, can be in the examined tree,
    // which may have put a link there. What is above it is the operator's.
    let named = !base.as_os_str().is_empty() && folder.starts_with(base);
    let inside = folder.ancestors().take_while(|a| !named || *a != base);
    if (named || folder.is_relative()) && inside.into_iter().any(Path::is_symlink) {
        let why = "the folder of the audit log is a link; name another in `audit_log`";
        return Err(std::io::Error::other(why));
    }
    std::fs::create_dir_all(folder)?;
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut how = std::fs::OpenOptions::new();
    how.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    how.open(path)?.write_all(token.as_bytes())
}

/// What `serve` says about the token it made. The address with the token goes to a terminal
/// only: an output kept in a file would keep the token too.
pub fn told(addr: &str, path: &Path, token: &str, terminal: bool) -> String {
    let file = format!("local token: {}", path.display());
    if !terminal {
        return file;
    }
    // The part after `#` stays in the browser: it is sent to no server and to no log.
    format!("{file}\neditor: http://{addr}/editor#local={token}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_itself_is_shown_on_a_terminal_only() {
        let told = |terminal| told("h:1", Path::new("p/local-token"), "s3", terminal);
        assert_eq!(told(false), "local token: p/local-token");
        assert!(told(true).ends_with("\neditor: http://h:1/editor#local=s3"));
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_folder_in_the_tree_gets_no_token() {
        let to = std::env::temp_dir();
        let link = std::path::PathBuf::from(format!("linked-{}", std::process::id()));
        std::os::unix::fs::symlink(&to, &link).unwrap();
        let none = Path::new("");
        let kept = keep(&link.join("local-token"), none, "t");
        // The same link, met by the whole path a configuration file gives.
        let here = std::env::current_dir().unwrap();
        let below = keep(&here.join(&link).join("local-token"), &here, "t");
        std::fs::remove_file(&link).unwrap();
        for kept in [kept, below] {
            assert!(kept.unwrap_err().to_string().contains("is a link"));
        }
        assert!(!to.join("local-token").exists());
    }

    #[test]
    fn only_the_whole_token_is_the_same() {
        assert!(same("abc", "abc"));
        for (shown, kept) in [
            ("", ""),
            ("a", ""),
            ("", "abc"),
            ("ab", "abc"),
            ("abd", "abc"),
        ] {
            assert!(!same(shown, kept), "{shown} {kept}");
        }
    }

    #[test]
    fn a_new_token_is_made_at_each_start_for_this_user_alone() {
        let dir = std::env::temp_dir().join(format!("weapon-token-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let start = || {
            let mut cfg = Config {
                audit_log: dir.join("audit.jsonl"),
                ..Config::default()
            };
            let path = prepare(&mut cfg).unwrap().unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), cfg.local_token);
            assert_eq!(cfg.local_token.len(), 64);
            (path, cfg.local_token)
        };
        let (path, first) = start();
        // A link in its place is replaced, and the file it named is left alone.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
            std::fs::remove_file(&path).unwrap();
            std::fs::write(dir.join("other"), "mine").unwrap();
            std::os::unix::fs::symlink(dir.join("other"), &path).unwrap();
        }
        let (_, second) = start();
        assert_ne!(first, second);
        assert_eq!(std::fs::read_to_string(dir.join("other")).unwrap(), "mine");
        // A folder in its place stops the server.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(keep(&path, &dir, "t").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_token_the_operator_set_is_kept_and_not_written() {
        let mut cfg = Config {
            local_token: "mine".into(),
            ..Config::default()
        };
        assert_eq!(prepare(&mut cfg).unwrap(), None);
        assert_eq!(cfg.local_token, "mine");
    }
}
