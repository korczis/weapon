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
//! The manifest declares capabilities weapon merges into its registry. Opening a library runs its
//! code, so a list never does: it reads the same JSON from the file beside the library, named after
//! it with `.json` at the end (`libscan.so.json`). A library without that file is listed as one
//! capability, whose call answers the text to save there. The library itself is opened only by a call
//! ([`opened`]), and only in elevated mode, because each of its capabilities is `high`.
//!
//! This module parses and validates manifests; the actual `dlopen` lives in `plugin_ffi.rs`, which
//! is isolated so the unsafe boundary is small and the logic here is fully testable.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::capability::{slug, Capability, CapabilityKind, Danger, Invocation, InvokeResult};
use crate::config::{expand_tilde, Config};
use crate::definition::{bytes_of, text_of, Definition, MOST_LIBRARY};

/// The ABI version weapon speaks. A plugin reporting anything else is rejected.
pub const ABI_VERSION: u32 = 1;

/// Shared-library extensions weapon will try to load as plugins.
pub const PLUGIN_EXTENSIONS: &[&str] = &["so", "dll", "dylib"];

/// The libraries that may be opened by a call, none unless the operator names a folder.
///
/// Opening a library runs its code, before weapon can ask it anything. A library from the tree
/// under examination could belong to whoever wrote that tree, so only a folder outside it
/// counts, named by an absolute path. Links are followed before the two are compared, those of
/// the folder, of each library in it and of each module that is read.
pub fn trusted(cfg: &Config) -> Result<Vec<PathBuf>, String> {
    if cfg.plugins_dir.as_os_str().is_empty() {
        return Ok(Vec::new());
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
    let linked = std::fs::read_dir(&modules).into_iter().flatten().flatten();
    // A tree that is not there holds no library.
    let trees: Vec<PathBuf> = [cfg.root.clone(), modules]
        .into_iter()
        .chain(linked.map(|module| module.path()))
        .filter_map(|tree| full(&tree).ok())
        .collect();
    let outside = |path: &Path| match trees.iter().find(|tree| path.starts_with(tree)) {
        Some(tree) => {
            let (path, tree) = (path.display(), tree.display());
            Err(format!("{path} lies inside {tree}, which is read"))
        }
        None => Ok(()),
    };
    outside(&dir).map_err(|why| format!("plugins_dir {shown}: {why}"))?;
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&dir)
        .map_err(|e| format!("{shown}: {e}"))?
        .flatten()
    {
        let path = entry.path();
        if is_plugin_file(&path) {
            let file = full(&path)?;
            outside(&file)?;
            // The system would wait at a pipe with such a name.
            files.extend(file.is_file().then_some(file));
        }
    }
    files.sort();
    Ok(files)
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
                why: vec!["it is a native plugin".into()],
                definition: None,
                unread_code: vec![],
                ruled: None,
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

/// The file beside a library that describes it.
fn beside(library: &Path) -> PathBuf {
    let mut name = library.as_os_str().to_os_string();
    name.push(".json");
    name.into()
}

/// What a library contributes, by the description beside it. The library is hashed and not opened.
pub fn described(library: &Path) -> Vec<Capability> {
    let text = text_of(&beside(library));
    let read = text.as_ref().map_err(|why| anyhow::anyhow!("{why}"));
    let read = read.and_then(|text| parse_manifest(text, library));
    // One that names nothing would be in no list, and its library still lies in the folder.
    let read = read.and_then(|caps| match caps.is_empty() {
        true => Err(anyhow::anyhow!("it names no capability")),
        false => Ok(caps),
    });
    let mut caps = read.unwrap_or_else(|why| vec![undescribed(library, &why.to_string())]);
    // A file that is there and was not read is a part that nothing is known of.
    let missed = text.is_err() && beside(library).symlink_metadata().is_ok();
    let description = text.unwrap_or_default();
    let bytes = bytes_of(library, MOST_LIBRARY);
    for cap in &mut caps {
        let of = |library| {
            Definition::of([
                ("description", description.as_bytes()),
                ("library", library),
            ])
        };
        cap.definition = bytes.as_deref().ok().map(of);
        if let Some(made) = cap.definition.as_mut().filter(|_| missed) {
            made.unread
                .push("the description beside its library".into());
        }
        cap.why
            .extend(bytes.as_ref().err().map(|why| format!("its library {why}")));
    }
    caps
}

/// A library that is not described. A call of it opens the library and answers its description.
fn undescribed(library: &Path, why: &str) -> Capability {
    let name = library.file_name().unwrap_or_default().to_string_lossy();
    let file = beside(library);
    let file = file.file_name().unwrap_or_default().to_string_lossy();
    Capability {
        id: slug(&["plugin", &name, "describe"]),
        kind: CapabilityKind::Plugin,
        name: format!("describe {name}"),
        description: format!("Open the library and answer its description, to be saved as {file}"),
        source: library.to_path_buf(),
        module: None,
        tags: vec!["plugin".into()],
        danger: Danger::High,
        why: vec![format!(
            "it is a native plugin, and {file} beside it was not read: {why}"
        )],
        definition: None,
        unread_code: vec![],
        ruled: None,
        invocation: Some(Invocation {
            program: String::new(),
            args: vec![],
            cwd: library.parent().unwrap_or(Path::new(".")).to_path_buf(),
            max_extra: Some(0),
        }),
    }
}

/// Open the library of a capability that is called. One without a program answers its description. For
/// any other the library has to tell the same as the file that the list was made from.
pub fn opened(
    library: &Path,
    program: &str,
    load: impl Fn(&Path) -> anyhow::Result<String>,
) -> anyhow::Result<Option<InvokeResult>> {
    let told = load(library)?;
    if program.is_empty() {
        return Ok(Some(InvokeResult {
            exit: Some(0),
            stdout: told,
            stderr: String::new(),
            duration_ms: 0,
        }));
    }
    let file = beside(library);
    let listed = text_of(&file).map_err(|why| anyhow::anyhow!("{} {why}", file.display()))?;
    let value = |text: &str| serde_json::from_str::<serde_json::Value>(text);
    anyhow::ensure!(
        value(&told)? == value(&listed)?,
        "the library tells another description than {}, so nothing was run",
        file.display()
    );
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_is_described_by_the_file_beside_it_and_is_not_opened() {
        let dir = std::env::temp_dir().join(format!("weapon-beside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let library = dir.join("libx.so");
        let _ = std::fs::remove_file(beside(&library));
        std::fs::write(&library, "no library").unwrap();
        let bare = described(&library).remove(0);
        assert_eq!(
            (bare.id.as_str(), bare.danger),
            ("plugin-libx-so-describe", Danger::High)
        );
        assert!(
            bare.why[0].contains("libx.so.json beside it was not read"),
            "{:?}",
            bare.why
        );
        let text = r#"{"name":"x","capabilities":[{"id":"a","name":"a","program":"true"}]}"#;
        assert_eq!(bare.definition.unwrap().unread, [""; 0]);
        std::fs::write(beside(&library), [0xff]).unwrap();
        let odd = described(&library).remove(0).definition.unwrap();
        assert_eq!(odd.unread, ["the description beside its library"]);
        std::fs::write(beside(&library), r#"{"name":"z"}"#).unwrap();
        let empty = described(&library).remove(0);
        assert_eq!(empty.id, "plugin-libx-so-describe");
        assert!(
            empty.why[0].contains("names no capability"),
            "{:?}",
            empty.why
        );
        std::fs::write(beside(&library), text).unwrap();
        let told = described(&library).remove(0);
        assert_eq!(told.id, "plugin-x-a");
        let first = told.definition.unwrap();
        assert_eq!(
            first.parts.keys().collect::<Vec<_>>(),
            ["description", "library"]
        );
        std::fs::write(&library, "another").unwrap();
        assert_ne!(described(&library)[0].definition.as_ref(), Some(&first));
        std::fs::remove_file(&library).unwrap();
        let gone = described(&library).remove(0);
        assert_eq!(gone.definition, None);
        assert!(gone.why[1].starts_with("its library "), "{:?}", gone.why);

        // A call: the same description in other words is the same, and another one stops it.
        let load = |told: &'static str| move |_: &Path| Ok(told.to_string());
        let same = r#"{ "capabilities": [{"program":"true","name":"a","id":"a"}], "name": "x" }"#;
        assert!(opened(&library, "true", load(same)).unwrap().is_none());
        let why = opened(&library, "true", load(r#"{"name":"y"}"#)).unwrap_err();
        assert!(why.to_string().contains("another description"), "{why}");
        assert!(opened(&library, "true", load("no json")).is_err());
        let told = opened(&library, "", load("text")).unwrap().unwrap();
        assert_eq!((told.exit, told.stdout.as_str()), (Some(0), "text"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(opened(&library, "true", load(same)).is_err());
        assert!(opened(&library, "true", |_| anyhow::bail!("no")).is_err());
    }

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
        assert_eq!(trusted(&cfg), Ok(vec![]));
        let mut asked = |dir: PathBuf| {
            cfg.plugins_dir = dir;
            trusted(&cfg)
        };
        for own in ["own", "tree-own"] {
            std::fs::write(base.join(own).join("notes.txt"), "").unwrap();
            let library = base.join(own).join("a.so");
            std::fs::write(&library, "").unwrap();
            assert_eq!(asked(base.join(own)), Ok(vec![library]));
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
        assert!(asked(base.join("own/a.so")).is_err(), "a file is no folder");
        #[cfg(unix)]
        {
            let link = base.join("link");
            std::os::unix::fs::symlink(base.join("tree/.weapon"), &link).unwrap();
            assert!(asked(link).unwrap_err().contains("lies inside"));
            // A library that is a link into the tree, and a module that is a link out of it.
            std::fs::create_dir(base.join("led")).unwrap();
            let library = base.join("tree/b.so");
            std::fs::write(&library, "").unwrap();
            std::os::unix::fs::symlink(library, base.join("led/b.so")).unwrap();
            assert!(asked(base.join("led")).unwrap_err().contains("lies inside"));
            std::fs::create_dir_all(base.join("elsewhere/plugins")).unwrap();
            assert!(asked(base.join("elsewhere/plugins")).is_ok());
            std::os::unix::fs::symlink(base.join("elsewhere"), base.join("modules/m")).unwrap();
            let why = asked(base.join("elsewhere/plugins")).unwrap_err();
            assert!(why.contains("lies inside"), "{why}");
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
