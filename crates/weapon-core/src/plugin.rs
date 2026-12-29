//! Native plugin contract (pure, host-independent part).
//!
//! A plugin is a shared library (`.so`/`.dll`/`.dylib`) exporting a tiny, stable
//! C ABI:
//!
//! ```c
//! uint32_t    weapon_plugin_abi_version(void);  // must equal ABI_VERSION
//! const char* weapon_plugin_manifest(void);     // a JSON manifest (NUL-terminated)
//! ```
//!
//! The manifest declares capabilities weapon merges into its registry. This
//! module parses and validates manifests; the actual `dlopen` lives in
//! `plugin_ffi.rs`, which is isolated so the unsafe boundary is small and the
//! parsing logic here is fully testable.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::capability::{slug, Capability, CapabilityKind, Danger, Invocation};
use crate::config::{expand_tilde, Config};

/// The ABI version weapon speaks. A plugin reporting anything else is rejected.
pub const ABI_VERSION: u32 = 1;

/// Shared-library extensions weapon will try to load as plugins.
pub const PLUGIN_EXTENSIONS: &[&str] = &["so", "dll", "dylib"];

/// The folder whose plugins may be loaded, if any.
///
/// Opening a library runs its code, before weapon can ask it anything. A library from the tree
/// under examination could belong to whoever wrote that tree, so only a folder outside it
/// counts, named by an absolute path. Links are followed before the two are compared.
pub fn trusted_dir(cfg: &Config) -> Result<Option<PathBuf>, String> {
    if cfg.plugins_dir.as_os_str().is_empty() {
        return Ok(None);
    }
    let asked = expand_tilde(&cfg.plugins_dir);
    let shown = asked.display();
    if !asked.is_absolute() {
        return Err(format!("plugins_dir {shown} is not an absolute path"));
    }
    let full = |p: &Path| {
        p.canonicalize()
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    let dir = full(&asked)?;
    let modules = cfg.root.join(&cfg.modules_dir);
    for tree in [&cfg.root, &modules] {
        // A tree that is not there holds no library.
        if full(tree).is_ok_and(|tree| dir.starts_with(tree)) {
            let tree = tree.display();
            return Err(format!(
                "plugins_dir {shown} lies inside {tree}, which is read"
            ));
        }
    }
    Ok(Some(dir))
}

/// A plugin's declared capability.
#[derive(Debug, Clone, Deserialize)]
pub struct PluginCapability {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Program to run when the capability is invoked.
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Working directory; defaults to the plugin's own directory.
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// A plugin manifest.
#[derive(Debug, Clone, Deserialize)]
pub struct PluginManifest {
    pub name: String,
    #[serde(default)]
    pub capabilities: Vec<PluginCapability>,
}

/// True when `version` is the ABI weapon supports.
pub fn abi_ok(version: u32) -> bool {
    version == ABI_VERSION
}

/// True when `path` looks like a loadable plugin by extension.
pub fn is_plugin_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| PLUGIN_EXTENSIONS.contains(&e))
        .unwrap_or(false)
}

/// Parse a manifest JSON into capabilities, attributing them to `source`.
pub fn parse_manifest(json: &str, source: &Path) -> anyhow::Result<Vec<Capability>> {
    let manifest: PluginManifest = serde_json::from_str(json)?;
    let plugin_dir = source.parent().unwrap_or(Path::new(".")).to_path_buf();
    let caps = manifest
        .capabilities
        .into_iter()
        .map(|c| {
            let cwd = c
                .cwd
                .map(PathBuf::from)
                .unwrap_or_else(|| plugin_dir.clone());
            let mut tags = vec!["plugin".to_string(), manifest.name.clone()];
            tags.extend(c.tags);
            Capability {
                id: slug(&["plugin", &manifest.name, &c.id]),
                kind: CapabilityKind::Plugin,
                name: c.name,
                description: if c.description.is_empty() {
                    format!("plugin `{}` capability", manifest.name)
                } else {
                    c.description
                },
                source: source.to_path_buf(),
                module: Some(format!("plugin:{}", manifest.name)),
                tags,
                danger: Danger::High,
                invocation: Some(Invocation {
                    program: c.program,
                    args: c.args,
                    cwd,
                    max_extra: None,
                }),
            }
        })
        .collect();
    Ok(caps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_and_extension_checks() {
        assert!(abi_ok(ABI_VERSION));
        assert!(!abi_ok(ABI_VERSION + 1));
        assert!(is_plugin_file(Path::new("/x/libfoo.so")));
        assert!(is_plugin_file(Path::new("/x/foo.dll")));
        assert!(is_plugin_file(Path::new("/x/foo.dylib")));
        assert!(!is_plugin_file(Path::new("/x/foo.txt")));
        assert!(!is_plugin_file(Path::new("/x/noext")));
    }

    #[test]
    fn only_a_folder_outside_the_examined_tree_is_trusted() {
        let base = std::env::temp_dir().join(format!("weapon-trust-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        for dir in ["tree/.weapon/plugins", "modules/a", "own", "tree-own"] {
            std::fs::create_dir_all(base.join(dir)).unwrap();
        }
        let base = base.canonicalize().unwrap();
        let mut cfg = Config {
            root: base.join("tree"),
            modules_dir: base.join("modules"),
            ..Config::default()
        };
        assert_eq!(trusted_dir(&cfg), Ok(None));
        let mut asked = |dir: PathBuf| {
            cfg.plugins_dir = dir;
            trusted_dir(&cfg)
        };
        for own in ["own", "tree-own"] {
            assert_eq!(asked(base.join(own)), Ok(Some(base.join(own))));
        }
        for inside in [
            "tree",
            "tree/.weapon/plugins",
            "own/../tree/.weapon",
            "modules/a",
        ] {
            let why = asked(base.join(inside)).unwrap_err();
            assert!(why.contains("lies inside"), "{why}");
        }
        let why = asked(".weapon/plugins".into()).unwrap_err();
        assert!(why.contains("not an absolute path"), "{why}");
        assert!(asked(base.join("absent")).is_err());
        #[cfg(unix)]
        {
            let link = base.join("link");
            std::os::unix::fs::symlink(base.join("tree/.weapon"), &link).unwrap();
            assert!(asked(link).unwrap_err().contains("lies inside"));
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn parse_manifest_builds_capabilities() {
        let json = r#"{
            "name": "scan",
            "capabilities": [
                { "id": "sweep", "name": "sweep", "program": "echo", "args": ["hi"], "tags": ["net"] },
                { "id": "probe", "name": "probe", "description": "d", "program": "true", "cwd": "/tmp" }
            ]
        }"#;
        let caps = parse_manifest(json, Path::new("/plugins/libscan.so")).unwrap();
        assert_eq!(caps.len(), 2);
        assert_eq!(caps[0].id, "plugin-scan-sweep");
        assert_eq!(caps[0].kind, CapabilityKind::Plugin);
        assert_eq!(caps[0].danger, Danger::High);
        assert_eq!(caps[0].module.as_deref(), Some("plugin:scan"));
        assert!(caps[0].tags.contains(&"net".to_string()));
        // default cwd is the plugin's directory
        assert_eq!(
            caps[0].invocation.as_ref().unwrap().cwd,
            PathBuf::from("/plugins")
        );
        // explicit cwd honoured; empty description is filled
        assert_eq!(
            caps[1].invocation.as_ref().unwrap().cwd,
            PathBuf::from("/tmp")
        );
        assert!(!caps[1].description.is_empty());
    }

    #[test]
    fn empty_and_invalid_manifests() {
        let caps = parse_manifest(r#"{"name":"x"}"#, Path::new("/p/x.so")).unwrap();
        assert!(caps.is_empty());
        assert!(parse_manifest("not json", Path::new("/p/x.so")).is_err());
    }
}
