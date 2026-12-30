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
            description: if r.description.is_empty() {
                format!("Federated MCP endpoint at {}", r.url)
            } else {
                r.description.clone()
            },
            source: PathBuf::from(&r.url),
            module: None,
            tags: vec!["mcp".into(), "federation".into()],
            danger: Danger::Low,
            invocation: None,
        })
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
    let inside = |cap: &&Capability| {
        let (mut places, end) = follow(&cap.source);
        places.push(end);
        let closed = |p: &PathBuf| sources.iter().any(|s| p.starts_with(s));
        places.iter().any(closed)
    };
    let closed = caps.iter().filter(inside);
    let closed: HashSet<String> = closed.map(|c| c.id.clone()).collect();
    for cap in caps.iter_mut().filter(|c| closed.contains(&c.id)) {
        cap.invocation = None;
        cap.tags.push("federated".into());
    }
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
        std::fs::remove_dir_all(&root).unwrap();
        let of = |dir: &str| {
            let at = |c: &&Capability| c.source.parent().is_some_and(|p| p.ends_with(dir));
            found.all().iter().find(at).unwrap()
        };
        assert!(of("scanner").tags.contains(&"federated".into()));
        let why = found
            .invoke(&cfg.modes, &of("scanner").id, &[])
            .unwrap_err();
        assert!(why.to_string().contains("cannot be invoked"));
        assert!(of("scanner-notes").invocation.is_some());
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
