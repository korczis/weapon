//! Federation: advertise external MCP servers (e.g. a running Majordomus) as
//! capabilities, so a single weapon surface fronts the whole mesh.
//!
//! Their tools are called by [`crate::remote`].

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::capability::{slug, Capability, CapabilityKind, Danger};
use crate::config::{expand_tilde, follow, RemoteMcp};

/// Turn configured remote MCP endpoints into informational capabilities.
pub fn as_capabilities(remotes: &[RemoteMcp]) -> Vec<Capability> {
    remotes
        .iter()
        .map(|r| Capability {
            id: slug(&["mcp", &r.name]),
            kind: CapabilityKind::McpServer,
            name: r.name.clone(),
            // The list is read without a token, so it does not say which program a server is.
            description: match r.command.is_empty() {
                _ if !r.description.is_empty() => r.description.clone(),
                false => "MCP server that is a program weapon starts".into(),
                true => format!("Federated MCP endpoint at {}", r.url),
            },
            says: None,
            source: PathBuf::from(if r.command.is_empty() {
                &r.url
            } else {
                "command"
            }),
            module: None,
            tags: vec!["mcp".into(), "federation".into()],
            danger: Danger::Low,
            why: vec![],
            definition: None,
            unread_code: vec![],
            ruled: None,
            invocation: None,
        })
        .collect()
}

/// What the file system itself calls a file or a folder. One folder can have two paths without a link:
/// on macOS all of `/Users` lies in `/System/Volumes/Data` too.
#[cfg(unix)]
fn number(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let about = std::fs::metadata(path).ok()?;
    Some((about.dev(), about.ino()))
}

#[cfg(not(unix))]
fn number(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok()
}

/// Whether a file lies in one of these places, or the way to it leads through one by a link. The
/// places are whole and without links. They are compared by their path and by their [`number`].
pub(crate) fn lies_in(file: &Path, places: &[PathBuf]) -> bool {
    let (mut way, end) = follow(file);
    way.push(end);
    let numbers: Vec<_> = places.iter().filter_map(|p| number(p)).collect();
    let known = |p: &Path| number(p).is_some_and(|n| numbers.contains(&n));
    let inside = |p: &PathBuf| places.iter().any(|s| p.starts_with(s)) || p.ancestors().any(known);
    way.iter().any(inside)
}

/// The files that a joined program is made of: the program, and each argument that is a file, such as
/// the script an interpreter is given.
fn files(remote: &RemoteMcp) -> Vec<PathBuf> {
    let Some((program, more)) = remote.command.split_first() else {
        return Vec::new();
    };
    let path = std::env::var("PATH").unwrap_or_default();
    let program = crate::program::find(program, &path).map(PathBuf::from);
    let more = more.iter().map(|word| remote.folder.join(word));
    program
        .into_iter()
        .chain(more)
        .filter(|f| f.is_file())
        .collect()
}

/// A program that has a federated server is reached through that server, where its calls are
/// judged. The same program found among the sources stays in the list and is not run: neither when
/// the way to it leads through a source and out again by a link, nor under the same id elsewhere.
pub fn close_sources(remotes: &[RemoteMcp], caps: &mut [Capability]) {
    let full = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let sources = remotes.iter().flat_map(|r| &r.sources);
    let sources: Vec<_> = sources.map(|s| full(&expand_tilde(s))).collect();
    if sources.is_empty() {
        return;
    }
    let closed = caps.iter().filter(|c| lies_in(&c.source, &sources));
    let closed: HashSet<String> = closed.map(|c| c.id.clone()).collect();
    for cap in caps.iter_mut().filter(|c| closed.contains(&c.id)) {
        cap.invocation = None;
        cap.tags.push("federated".into());
    }
}

/// The capabilities that are a file of a joined program. The list is read without a token, so it does
/// not say which they are; whoever may run one hears it.
pub(crate) fn joined(remotes: &[RemoteMcp], caps: &[Capability]) -> HashSet<String> {
    let files: Vec<_> = remotes.iter().flat_map(files).collect();
    let files: Vec<_> = files.iter().filter_map(|f| f.canonicalize().ok()).collect();
    let closed = caps
        .iter()
        .filter(|c| !files.is_empty() && lies_in(&c.source, &files));
    closed.map(|c| c.id.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_federated_program_is_listed_and_not_run() {
        let root = std::env::temp_dir().join(format!("weapon-sources-{}", std::process::id()));
        for dir in ["scanner", "scanner-notes"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            std::fs::write(root.join(dir).join("justfile"), "go:\n\techo hi\n").unwrap();
        }
        let cfg = crate::Config {
            root: root.clone(),
            federation: vec![RemoteMcp {
                name: "scanner".into(),
                sources: vec![root.join("scanner"), "~/nowhere".into()],
                ..RemoteMcp::default()
            }],
            ..crate::Config::default()
        };
        let found = crate::Registry::discover(&cfg);
        let of = |dir: &str| {
            let at = |c: &&Capability| c.source.parent().is_some_and(|p| p.ends_with(dir));
            found.all().iter().find(at).unwrap()
        };
        assert!(of("scanner").tags.contains(&"federated".into()));
        let why = crate::registry::invoke(&found, &cfg.modes, &of("scanner").id).unwrap_err();
        assert!(why.contains("cannot be invoked"));
        assert!(of("scanner-notes").invocation.is_some());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The script of a joined program could else be invoked with any words, past the checks of its
    /// server.
    #[test]
    fn the_files_of_a_joined_program_are_not_run_as_capabilities() {
        let root = std::env::temp_dir().join(format!("weapon-joined-{}", std::process::id()));
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        for name in ["server.sh", "other.sh"] {
            std::fs::write(root.join("scripts").join(name), "echo hi\n").unwrap();
        }
        let cfg = crate::Config {
            root: root.clone(),
            federation: vec![RemoteMcp {
                command: ["/bin/sh", "scripts/server.sh", "--serve"]
                    .map(String::from)
                    .into(),
                folder: root.clone(),
                ..RemoteMcp::default()
            }],
            ..crate::Config::default()
        };
        let found = crate::Registry::discover(&cfg);
        let judged = |id: &str| {
            let asked = crate::request::Invoke {
                id: id.into(),
                ..Default::default()
            };
            found.judge(&cfg.modes, &asked, None).map(drop)
        };
        let why = judged("local-server-sh").unwrap_err();
        assert!(why.contains("is a file of a joined server"), "{why}");
        judged("local-other-sh").unwrap();
        // The list, which needs no token, shows both alike.
        let shown = |id: &str| {
            let cap = found.get(id).unwrap();
            (cap.tags.clone(), cap.invocation.is_some())
        };
        assert_eq!(shown("local-server-sh"), shown("local-other-sh"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// One folder under two paths that each system has: both ways it is the same folder.
    #[cfg(unix)]
    #[test]
    fn a_second_path_to_a_place_is_the_same_place() {
        let one = std::env::temp_dir().join(format!("weapon-twice-{}", std::process::id()));
        std::fs::create_dir_all(one.join("bin")).unwrap();
        let one = one.canonicalize().unwrap();
        let bare = one.strip_prefix("/").unwrap();
        // The first is on macOS, the second on Linux.
        let all = ["/System/Volumes/Data", "/proc/self/root"].map(|all| Path::new(all).join(bare));
        let two = all.into_iter().find(|two| two.is_dir()).unwrap();
        assert!(!two.starts_with(&one));
        assert!(lies_in(&two.join("bin"), std::slice::from_ref(&one)));
        assert!(lies_in(&one.join("bin/none"), std::slice::from_ref(&two)));
        assert!(!lies_in(one.parent().unwrap(), &[one.clone(), two]));
        std::fs::remove_dir_all(one).unwrap();
    }

    /// The same on every system: a second name of one file.
    #[cfg(unix)]
    #[test]
    fn a_second_name_of_a_file_is_the_same_file() {
        let dir = std::env::temp_dir().join(format!("weapon-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (one, two, other) = (dir.join("one"), dir.join("two"), dir.join("other"));
        std::fs::write(&one, "").unwrap();
        std::fs::write(&other, "").unwrap();
        std::fs::hard_link(&one, &two).unwrap();
        let places = [one.canonicalize().unwrap()];
        assert!(lies_in(&two, &places) && !lies_in(&other, &places));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A link in the source that leads out of it, and a second copy of the program.
    #[cfg(unix)]
    #[test]
    fn a_link_or_a_copy_does_not_open_a_closed_program() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let root = std::env::temp_dir().join(format!("weapon-copies-{}", std::process::id()));
        for dir in ["a/tool", "z/tool/scripts", "shared", "mine/scripts"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for dir in ["a/tool", "z/tool"] {
            std::fs::write(root.join(dir).join("justfile"), "go:\n\techo hi\n").unwrap();
        }
        let script = root.join("shared/impl");
        std::fs::write(&script, "#!/bin/sh\necho out\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = root.join("z/tool/scripts/out.sh");
        symlink(&script, &out).unwrap();
        symlink(&out, root.join("mine/scripts/quick.sh")).unwrap();
        for source in ["a/tool", "z/tool"] {
            let cfg = crate::Config {
                root: root.clone(),
                federation: vec![RemoteMcp {
                    sources: vec![root.join(source)],
                    ..RemoteMcp::default()
                }],
                ..crate::Config::default()
            };
            let found = crate::Registry::discover(&cfg);
            let runs = |name: &str| {
                let named = |c: &&Capability| c.id.contains(name) && !c.id.starts_with("mcp-");
                found.all().iter().find(named).unwrap().invocation.is_some()
            };
            assert!(!runs("go"), "{source}");
            // The files are read again before a call, and the copy outside the source stays closed.
            let go = found.all().iter().find(|c| c.id.contains("go")).unwrap();
            let why = crate::registry::invoke(&found, &cfg.modes, &go.id).unwrap_err();
            assert!(why.contains("cannot be invoked"), "{source}: {why}");
            assert_eq!(runs("out"), source == "a/tool");
            assert_eq!(runs("quick"), source == "a/tool");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn remotes_become_mcp_capabilities() {
        let remotes = vec![RemoteMcp {
            name: "majordomus".into(),
            url: "http://127.0.0.1:51572/mcp".into(),
            ..RemoteMcp::default()
        }];
        let caps = as_capabilities(&remotes);
        assert_eq!(caps.len(), 1);
        assert_eq!(caps[0].kind, CapabilityKind::McpServer);
        assert_eq!(caps[0].id, "mcp-majordomus");
        assert!(caps[0].invocation.is_none());
    }

    /// What people put among the arguments is not told.
    #[test]
    fn a_server_by_command_is_listed_by_its_program_alone() {
        let caps = as_capabilities(&[RemoteMcp {
            name: "own".into(),
            command: vec!["/opt/server".into(), "--key=s3cret".into()],
            ..Default::default()
        }]);
        let told = format!("{caps:?}");
        assert!(told.contains("a program weapon starts"), "{told}");
        assert!(!told.contains("s3cret") && !told.contains("/opt"), "{told}");
        assert!(caps[0].invocation.is_none());
    }

    #[test]
    fn a_configured_description_is_kept() {
        let caps = as_capabilities(&[RemoteMcp {
            name: "masscan".into(),
            url: "http://127.0.0.1:8642/mcp".into(),
            description: "Port scans".into(),
            ..Default::default()
        }]);
        assert_eq!(caps[0].description, "Port scans");
    }
}
