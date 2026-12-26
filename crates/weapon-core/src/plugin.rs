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

/// The ABI version weapon speaks. A plugin reporting anything else is rejected.
pub const ABI_VERSION: u32 = 1;

/// Shared-library extensions weapon will try to load as plugins.
pub const PLUGIN_EXTENSIONS: &[&str] = &["so", "dll", "dylib"];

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
