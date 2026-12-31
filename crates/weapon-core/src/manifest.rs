//! What a workspace offers, as a document that can be compared, and what differs between two of them.
//!
//! [`Manifest::of`] reads the tree as a list does and runs nothing. The same tree gives the same
//! bytes, wherever it lies and in whatever order the disk returns its files. The hash over the whole
//! shows a damaged copy. It is no signature: whoever changes a manifest can write a new hash, so keep
//! one where those who change the tree cannot write.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::capability::{Capability, CapabilityKind, Danger};
use crate::config::{expand_tilde, Config};
use crate::definition::hash;
use crate::discovery::{scan, SKIP_DIRS};
use crate::federation::as_capabilities;

/// What no manifest covers. It stands in each of them, so that no reader takes it for more.
pub const NOT_COVERED: [&str; 7] = [
    "the programs that a capability calls: just, bash, node, cargo and every command in its text",
    "the files that a program reads or runs, except its own source and the files of the workspace that a recipe or a shell script runs by their name",
    "the environment, the user's own settings of those programs, and what git keeps in .git, its hooks included",
    "what lies deeper than the depth, in a skipped folder, or in a file of another kind",
    "what the tools of a joined server do; only its entry in the configuration is here",
    "what the code in `unread_code` does: whoever can write a program into the workspace is not stopped by a danger of medium",
    "whether anything is safe: the danger is help for the operator, read from the text, and no boundary; medium says no listed sign in a text that weapon could follow, and that is no proof that it does no harm",
];

/// One capability in a manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: String,
    pub kind: CapabilityKind,
    pub danger: Danger,
    /// Why it has this danger.
    pub why: Vec<String>,
    /// Its file, from the root on.
    pub source: String,
    /// The hash of what defines it, which a call can expect. None when it could not be read.
    pub sha256: Option<String>,
    /// The hash of each part.
    pub parts: BTreeMap<String, String>,
    /// What belongs to it and was not read.
    pub unread: Vec<String>,
    /// The code of the workspace that it starts and that weapon does not read.
    pub unread_code: Vec<String>,
}

/// Where the manifest looked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Looked {
    pub depth: usize,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The version of weapon that read the tree.
    pub weapon: String,
    pub looked: Looked,
    pub capabilities: Vec<Entry>,
    /// What was found under an identifier that another one has already. No list shows it and no call
    /// reaches it.
    pub hidden: Vec<Entry>,
    /// Files that hold capabilities, and folders, that could not be read. What they hold is not here.
    pub unread_files: Vec<String>,
    pub not_covered: Vec<String>,
    /// The hash of all the rest, as JSON without spaces and with sorted keys.
    pub sha256: String,
}

/// The file of a capability without the folder that the tree lies in.
fn place(cfg: &Config, source: &Path) -> String {
    let plugins = expand_tilde(&cfg.plugins_dir);
    let folders: [(PathBuf, &str); 4] = [
        (cfg.root.clone(), ""),
        (cfg.root.join(&cfg.modules_dir), "modules_dir/"),
        (cfg.root.join(&cfg.rhai_dir), "rhai_dir/"),
        (plugins.canonicalize().unwrap_or(plugins), "plugins_dir/"),
    ];
    let inside = folders.iter().find_map(|(folder, name)| {
        let rest = source.strip_prefix(folder).ok()?;
        Some(format!("{name}{}", rest.display()))
    });
    // The address of a joined server lies in no folder.
    inside.unwrap_or_else(|| source.display().to_string())
}

fn entry(cfg: &Config, cap: Capability) -> Entry {
    let source = place(cfg, &cap.source);
    let made = cap.definition;
    let sha256 = made.as_ref().map(|d| d.sha256.clone());
    let made = made.unwrap_or_default();
    Entry {
        id: cap.id,
        kind: cap.kind,
        danger: cap.danger,
        why: cap.why,
        source,
        sha256,
        parts: made.parts,
        unread: made.unread,
        unread_code: cap.unread_code,
    }
}

impl Manifest {
    /// Read the tree of a configuration.
    pub fn of(cfg: &Config) -> Result<Self, String> {
        cfg.has_root()?;
        let found = scan(cfg);
        let mut caps = found.caps;
        caps.extend(as_capabilities(&cfg.federation));
        let entries = |caps: Vec<Capability>| {
            let mut all: Vec<_> = caps.into_iter().map(|c| entry(cfg, c)).collect();
            all.sort_by(|a, b| (&a.id, &a.source).cmp(&(&b.id, &b.source)));
            all
        };
        let mut missed: Vec<_> = found.missed.iter().map(|p| place(cfg, p)).collect();
        missed.sort();
        Ok(Self::sealed(
            cfg.max_depth,
            entries(caps),
            entries(found.twins),
            missed,
        ))
    }

    fn sealed(
        depth: usize,
        capabilities: Vec<Entry>,
        hidden: Vec<Entry>,
        unread_files: Vec<String>,
    ) -> Self {
        let mut made = Self {
            weapon: env!("CARGO_PKG_VERSION").into(),
            looked: Looked {
                depth,
                skipped: SKIP_DIRS.iter().map(|s| s.to_string()).collect(),
            },
            capabilities,
            hidden,
            unread_files,
            not_covered: NOT_COVERED.iter().map(|s| s.to_string()).collect(),
            sha256: String::new(),
        };
        made.sha256 = made.seal();
        made
    }

    /// One of an empty tree, for the documents.
    pub(crate) fn empty() -> Self {
        Self::sealed(Config::default().max_depth, vec![], vec![], vec![])
    }

    /// The hash of all but the hash itself.
    fn seal(&self) -> String {
        let mut all = json!(self);
        all.as_object_mut().map(|all| all.remove("sha256"));
        hash(all.to_string())
    }

    /// Refuses a manifest that is not whole, before anything is compared with it.
    fn whole(&self) -> Result<(), String> {
        if self.seal() != self.sha256 {
            return Err(
                "the manifest was changed after it was made: its sha256 is of another".into(),
            );
        }
        let ids: BTreeSet<_> = self.capabilities.iter().map(|e| &e.id).collect();
        match ids.len() == self.capabilities.len() {
            true => Ok(()),
            false => Err("the manifest names one capability twice".into()),
        }
    }
}

/// What differs between two readings of one capability, by the names of its parts.
fn changed(before: &Entry, after: &Entry) -> Vec<String> {
    let parts: BTreeSet<_> = before.parts.keys().chain(after.parts.keys()).collect();
    let parts = parts
        .into_iter()
        .filter(|p| before.parts.get(*p) != after.parts.get(*p));
    let mut names: Vec<String> = parts.cloned().collect();
    let other = [
        (
            "definition",
            names.is_empty() && before.sha256 != after.sha256,
        ),
        ("danger", before.danger != after.danger),
        ("why", before.why != after.why),
        ("kind", before.kind != after.kind),
        ("source", before.source != after.source),
        ("unread", before.unread != after.unread),
        ("unread_code", before.unread_code != after.unread_code),
    ];
    names.extend(
        other
            .iter()
            .filter(|(_, differs)| *differs)
            .map(|(name, _)| name.to_string()),
    );
    names
}

impl Entry {
    /// Whether all that belongs to it was read, so that an equal hash means an equal capability.
    fn whole(&self) -> bool {
        self.sha256.is_some() && self.unread.is_empty()
    }
}

/// Compare two manifests: what came, what went, what is another now and what is the same. One that
/// was not read whole is never called the same: it stands in a list of its own.
pub fn drift(before: &Manifest, after: &Manifest) -> Result<Value, String> {
    before.whole().map_err(|why| format!("before: {why}"))?;
    after.whole().map_err(|why| format!("after: {why}"))?;
    let by = |m: &Manifest| -> BTreeMap<String, Entry> {
        let all = m.capabilities.iter();
        all.map(|e| (e.id.clone(), e.clone())).collect()
    };
    let (old, new) = (by(before), by(after));
    let short = |e: &Entry| json!({ "id": e.id, "kind": e.kind, "danger": e.danger, "source": e.source, "unread_code": e.unread_code });
    let missing = |from: &BTreeMap<String, Entry>, in_: &BTreeMap<String, Entry>| -> Vec<Value> {
        let gone = from.values().filter(|e| !in_.contains_key(&e.id));
        gone.map(short).collect()
    };
    let (added, removed) = (missing(&new, &old), missing(&old, &new));
    let (mut other, mut same, mut unread) = (Vec::new(), Vec::new(), Vec::new());
    for (id, was) in &old {
        let Some(now) = new.get(id) else { continue };
        let names = changed(was, now);
        if names.is_empty() {
            match now.whole() {
                true => same.push(id),
                false => unread.push(json!({ "id": id, "unread": now.unread })),
            }
            continue;
        }
        other.push(json!({
            "id": id, "changed": names,
            "before": { "danger": was.danger, "sha256": was.sha256 },
            "after": { "danger": now.danger, "sha256": now.sha256 },
        }));
    }
    // Without a difference that is seen there may still be one in what was not read.
    let open = !unread.is_empty()
        || !after.hidden.iter().all(Entry::whole)
        || !after.unread_files.is_empty();
    let drifted = match before.sha256 != after.sha256 {
        true => Some(true),
        false => (!open).then_some(false),
    };
    let head = |m: &Manifest| json!({ "weapon": m.weapon, "looked": m.looked, "sha256": m.sha256 });
    Ok(json!({
        "drifted": drifted,
        "before": head(before), "after": head(after),
        "added": added, "removed": removed, "changed": other, "same": same, "unread": unread,
        "hidden_changed": before.hidden != after.hidden,
        "unread_files": after.unread_files,
        "not_covered": NOT_COVERED,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A tree with one capability of most kinds, at a place of its own.
    fn tree(name: &str) -> Config {
        let dir =
            std::env::temp_dir().join(format!("weapon-manifest-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let root = dir.join("tree");
        for (file, text) in [
            ("justfile", "x := \"1\"\n\nbuild: lint\n\techo {{x}}\n\nlint:\n\techo lint\n\nserve port=\"80\":\n\techo {{port}}\n"),
            ("scripts/a.sh", "echo a\n"),
            ("other/scripts/a.sh", "echo another\n"),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            ("app/src/main.rs", "fn main() {}\n"),
            (".weapon/scripts/count.rhai", "count()\n"),
            ("external/tool/justfile", "scan:\n\techo scan\n"),
        ] {
            let file = root.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        fs::create_dir(dir.join("plugins")).unwrap();
        fs::write(dir.join("plugins/libx.so"), "library").unwrap();
        Config {
            root,
            plugins_dir: dir.join("plugins"),
            federation: vec![crate::config::RemoteMcp {
                name: "far".into(),
                url: "http://127.0.0.1:1/mcp".into(),
                ..Default::default()
            }],
            ..Config::default()
        }
    }

    fn gone(cfg: &Config) {
        fs::remove_dir_all(cfg.root.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_same_tree_gives_the_same_bytes_wherever_it_lies() {
        let (a, b) = (tree("a"), tree("b"));
        let (one, two) = (Manifest::of(&a).unwrap(), Manifest::of(&b).unwrap());
        assert_eq!(json!(one).to_string(), json!(two).to_string());
        let ids: Vec<_> = one.capabilities.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "local-a-sh",
                "local-app-cargo-app",
                "local-root-just-build",
                "local-root-just-lint",
                "local-root-just-serve",
                "mcp-far",
                "plugin-libx-so-describe",
                "rhai-count",
                "tool-tool-just-scan",
            ]
        );
        let places: Vec<_> = one.capabilities.iter().map(|e| e.source.as_str()).collect();
        assert_eq!(
            places,
            [
                "other/scripts/a.sh",
                "app/Cargo.toml",
                "justfile",
                "justfile",
                "justfile",
                "http://127.0.0.1:1/mcp",
                "plugins_dir/libx.so",
                ".weapon/scripts/count.rhai",
                "external/tool/justfile",
            ]
        );
        let hidden: Vec<_> = one.hidden.iter().map(|e| e.source.as_str()).collect();
        assert_eq!(hidden, ["scripts/a.sh"]);
        assert!(!json!(one)
            .to_string()
            .contains(a.root.parent().unwrap().to_str().unwrap()));
        // The hash of a script is the one that any tool tells of its file.
        assert_eq!(one.capabilities[0].sha256, Some(hash("echo another\n")));
        let nowhere = Config {
            root: a.root.join("absent"),
            ..Config::default()
        };
        assert!(Manifest::of(&nowhere).unwrap_err().contains("not a folder"));
        gone(&a);
        gone(&b);
    }

    #[test]
    fn a_drift_names_what_came_what_went_and_what_became_another() {
        let cfg = tree("drift");
        let before = Manifest::of(&cfg).unwrap();
        // Of a joined server only the entry in the configuration is known.
        let none = drift(&before, &before).unwrap();
        let ids = |list: &str| none[list].as_array().unwrap().len();
        assert_eq!(
            (&none["drifted"], ids("same"), ids("unread")),
            (&Value::Null, 8, 1)
        );
        assert_eq!(none["unread"][0]["id"], "mcp-far");
        let read = Manifest::sealed(4, vec![before.capabilities[0].clone()], vec![], vec![]);
        assert_eq!(drift(&read, &read).unwrap()["drifted"], false);

        let write = |file: &str, text: &str| fs::write(cfg.root.join(file), text).unwrap();
        write("justfile", "x := \"1\"\n\nbuild: lint\n\techo {{x}}\n\nlint:\n\tgit push\n\nserve port=\"81\":\n\techo {{port}}\n\nnew a=\"b\":\n\techo {{a}}\n");
        fs::remove_file(cfg.root.join(".weapon/scripts/count.rhai")).unwrap();
        write("scripts/a.sh", "echo else\n");
        let told = drift(&before, &Manifest::of(&cfg).unwrap()).unwrap();
        assert_eq!(told["drifted"], true);
        assert_eq!(told["added"][0]["id"], "local-root-just-new");
        assert_eq!(told["removed"][0]["id"], "rhai-count");
        assert_eq!(told["hidden_changed"], true);
        let changed: Vec<_> = told["changed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| (c["id"].as_str().unwrap(), c["changed"].clone()))
            .collect();
        assert_eq!(
            changed,
            [
                (
                    "local-root-just-build",
                    json!(["dependencies", "danger", "why"])
                ),
                ("local-root-just-lint", json!(["text", "danger", "why"])),
                ("local-root-just-serve", json!(["parameters"])),
            ]
        );
        assert_eq!(told["changed"][0]["after"]["danger"], "high");

        // A variable of the file belongs to each of its recipes.
        write("justfile", "x := \"2\"\n\nbuild: lint\n\techo {{x}}\n\nlint:\n\techo lint\n\nserve port=\"80\":\n\techo {{port}}\n");
        let told = drift(&before, &Manifest::of(&cfg).unwrap()).unwrap();
        let all = told["changed"].as_array().unwrap();
        assert_eq!(all.len(), 3);
        assert!(
            all.iter().all(|c| c["changed"] == json!(["settings"])),
            "{all:?}"
        );
        gone(&cfg);
    }

    /// A file that holds capabilities and cannot be read is named, so that nothing disappears in silence.
    #[test]
    fn a_file_that_cannot_be_read_is_named() {
        let cfg = tree("gone");
        let before = Manifest::of(&cfg).unwrap();
        fs::create_dir_all(cfg.root.join("big/bad")).unwrap();
        fs::write(cfg.root.join("big/justfile"), "#".repeat(5 << 20)).unwrap();
        fs::write(cfg.root.join("big/Cargo.toml"), "no toml").unwrap();
        fs::write(cfg.root.join(&cfg.rhai_dir).join("odd.rhai"), b"\xff").unwrap();
        let after = Manifest::of(&cfg).unwrap();
        assert_eq!(
            (before.unread_files.len(), after.unread_files.len()),
            (0, 3)
        );
        assert_eq!(after.unread_files[1..], ["big/Cargo.toml", "big/justfile"]);
        assert_eq!(drift(&before, &after).unwrap()["drifted"], true);
        let same = drift(&after, &after).unwrap();
        assert_eq!(
            (
                &same["drifted"],
                same["unread_files"].as_array().unwrap().len()
            ),
            (&Value::Null, 3)
        );
        gone(&cfg);
    }

    /// What was too large to be read is not called the same when it changes, and no call can expect it.
    #[cfg(unix)]
    #[test]
    fn what_was_not_read_is_never_the_same() {
        let cfg = tree("unread");
        let far = cfg.root.join("../far");
        let hidden = "a line of another folder\n";
        fs::write(&far, hidden).unwrap();
        std::os::unix::fs::symlink(&far, cfg.root.join("scripts/far.sh")).unwrap();
        let write = |line: &str| {
            let more = "x".repeat(5 << 20);
            let big = |name: &str, text: String| fs::write(cfg.root.join(name), text).unwrap();
            big("scripts/big.sh", format!("{line}\n# {more}\n"));
            big("big.just", format!("b:\n\t{line}\n# {more}\n"));
            big("app/build.rs", format!("// {line}{more}\n"));
        };
        write("echo one");
        fs::write(cfg.root.join("justfile"), "import 'big.just'\na: b\n").unwrap();
        let before = Manifest::of(&cfg).unwrap();
        assert!(!json!(before).to_string().contains(&hash(hidden)));
        let reg = crate::registry::Registry::discover(&cfg);
        write("git push");
        let told = drift(&before, &Manifest::of(&cfg).unwrap()).unwrap();
        assert_eq!(told["drifted"], Value::Null);
        let unread = told["unread"].as_array().unwrap();
        let wanted = [
            "local-app-cargo-app",
            "local-big-sh",
            "local-far-sh",
            "local-root-just-a",
        ];
        for id in wanted {
            assert!(unread.iter().any(|e| e["id"] == id), "{id}: {told}");
            let old = before.capabilities.iter().find(|e| e.id == id).unwrap();
            // Its code is not read either way, which the entry says.
            let level = match id {
                "local-app-cargo-app" => Danger::Medium,
                _ => Danger::High,
            };
            assert_eq!(
                (old.danger, old.unread_code.len()),
                (level, usize::from(level < Danger::High))
            );
            let asked = crate::request::Invoke {
                id: id.into(),
                args: vec![],
                expect: Some(old.sha256.clone().unwrap_or(hash("x"))),
            };
            let open = crate::config::Modes {
                elevated: true,
                ..Default::default()
            };
            assert!(reg.judge(&open, &asked, None).is_err(), "{id}");
        }
        gone(&cfg);
    }

    /// Each case of the model: a capability that neither, one or both manifests name.
    #[test]
    fn every_capability_stands_in_the_list_that_the_model_says() {
        let all = include_str!("../../../tests/proof-cases.json");
        let all: Value = serde_json::from_str(all).unwrap();
        for case in all["drift"].as_array().unwrap() {
            let made = |name: &str| {
                let n = case["in"][name].as_u64().unwrap();
                let read = case["in"]["read"] == true;
                let one = Entry {
                    id: "one".into(),
                    kind: CapabilityKind::Script,
                    danger: Danger::Medium,
                    why: vec![],
                    source: "a.sh".into(),
                    sha256: Some(hash(n.to_string())),
                    parts: BTreeMap::new(),
                    unread: if read { vec![] } else { vec!["x".into()] },
                    unread_code: vec![],
                };
                Manifest::sealed(
                    4,
                    (n > 0).then_some(one).into_iter().collect(),
                    vec![],
                    vec![],
                )
            };
            let told = drift(&made("before"), &made("after")).unwrap();
            let lists = ["added", "removed", "changed", "same", "unread"];
            let filled = |list: &&str| !told[*list].as_array().unwrap().is_empty();
            let stands: Vec<_> = lists.into_iter().filter(filled).collect();
            assert_eq!(json!(stands.first()), case["out"], "{case}");
            assert!(stands.len() < 2, "{case}");
        }
    }

    #[test]
    fn every_other_difference_has_a_name_and_a_changed_manifest_is_refused() {
        let cfg = tree("whole");
        let whole = Manifest::of(&cfg).unwrap();
        gone(&cfg);
        let one = whole.capabilities[0].clone();
        let kind = CapabilityKind::Plugin;
        for (other, wanted) in [
            (
                Entry {
                    sha256: None,
                    ..one.clone()
                },
                "definition",
            ),
            (
                Entry {
                    kind,
                    ..one.clone()
                },
                "kind",
            ),
            (
                Entry {
                    source: "x".into(),
                    ..one.clone()
                },
                "source",
            ),
            (
                Entry {
                    unread: vec!["x".into()],
                    unread_code: vec![],
                    ..one.clone()
                },
                "unread",
            ),
        ] {
            assert_eq!(changed(&one, &other), [wanted]);
        }
        let mut altered = whole.clone();
        altered.capabilities[0].danger = Danger::Low;
        assert!(drift(&altered, &whole)
            .unwrap_err()
            .starts_with("before: the manifest was changed"));
        assert!(drift(&whole, &altered)
            .unwrap_err()
            .starts_with("after: the manifest was changed"));
        let twice = Manifest::sealed(4, vec![one.clone(), one], vec![], vec![]);
        assert!(drift(&twice, &whole).unwrap_err().contains("twice"));
    }
}
