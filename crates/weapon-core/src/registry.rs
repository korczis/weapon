//! The in-memory capability registry and the invocation entry point.

use std::collections::HashSet;

use serde_json::{json, Value};

use crate::audit::Programs;
use crate::capability::{execute, Capability, CapabilityKind, Extra, Invocation, InvokeResult};
use crate::config::{Config, Modes, ELEVATE};
use crate::definition::{is_hash, text_of};
use crate::discovery;
use crate::request::Invoke;
use crate::secret::Shell;
use crate::signs::UNREAD;
use crate::{plugin, plugin_ffi};

/// A filter for listing capabilities.
#[derive(Debug, Default, Clone)]
pub struct Filter {
    pub kind: Option<CapabilityKind>,
    pub tag: Option<String>,
    /// Case-insensitive substring over id, name, description and what the file says of itself.
    pub query: Option<String>,
}

impl Filter {
    /// The filter a caller asks for in words. A kind weapon does not know is an error, so a
    /// caller never takes the whole list for a filtered one.
    pub fn read<'a>(word: impl Fn(&str) -> Option<&'a str>) -> Result<Self, String> {
        Ok(Self {
            kind: word("kind").map(CapabilityKind::parse).transpose()?,
            tag: word("tag").map(String::from),
            query: word("query").map(String::from),
        })
    }
}

/// What anybody hears, on every surface, who asks for a capability that is not there.
pub fn unknown(id: &str) -> String {
    format!("unknown capability: {id}; `weapon list` shows those there are")
}

/// A call that was judged and may be made. Whoever has one writes the call to the audit log and then
/// makes it; what [`Registry::judge`] turns down is logged as refused and never as a call.
#[derive(Debug)]
pub enum Call<'a> {
    /// A program, for [`Program::run`].
    Program(Program<'a>),
    /// A saved script, for [`crate::rhai_engine::run_saved`].
    Script(Saved),
}

impl Call<'_> {
    /// What the log keeps of the call: the input, the operator's reason where the configuration set
    /// the danger, and the code that it starts and that weapon does not read.
    pub fn logged(&self, mut input: Value) -> Value {
        let (Self::Program(Program { cap, .. }) | Self::Script(Saved { cap, .. })) = self;
        if let Some(why) = &cap.ruled {
            input["danger"] = json!({ "level": cap.danger, "why": why });
        }
        if !cap.unread_code.is_empty() {
            input["unread_code"] = json!(cap.unread_code);
        }
        input
    }
}

/// A saved script as it was read when it was judged. That text runs, whatever the file holds later.
#[derive(Debug)]
pub struct Saved {
    pub cap: Capability,
    pub text: String,
}

/// A program with the arguments it gets. It reads its own files again when it starts.
#[derive(Debug)]
pub struct Program<'a> {
    cap: Capability,
    invocation: Invocation,
    extra: Extra,
    hidden: &'a [String],
}

impl Program<'_> {
    /// Start it and wait for its end. Blocking. This is where the library of a native plugin is
    /// opened, and nowhere else.
    pub fn run(&self, with: &Programs) -> anyhow::Result<InvokeResult> {
        let id = &self.cap.id;
        if self.cap.kind == CapabilityKind::Plugin {
            let program = &self.invocation.program;
            let told = plugin::opened(&self.cap.source, program, plugin_ffi::manifest);
            if let Some(description) =
                told.map_err(|e| anyhow::anyhow!("capability `{id}`: {e}"))?
            {
                return Ok(description);
            }
        }
        let ran = execute(&self.invocation, &self.extra, self.hidden, with);
        // The kind stays: the audit log tells it.
        Ok(ran.map_err(|e| std::io::Error::new(e.kind(), format!("capability `{id}`: {e}")))?)
    }
}

/// Holds every discovered capability plus the federated endpoints.
#[derive(Debug, Default, Clone)]
pub struct Registry {
    caps: Vec<Capability>,
    /// The variables no capability gets, `Config::secrets`.
    hidden: Vec<String>,
    /// How the files are read again before a call.
    cfg: Config,
    /// The files of joined programs, which run only for their server.
    joined: HashSet<String>,
}

impl Registry {
    pub fn new(caps: Vec<Capability>) -> Self {
        let cfg = Config::default();
        let hidden = cfg.secrets();
        Self {
            caps,
            hidden,
            cfg,
            joined: HashSet::new(),
        }
    }

    /// Build a registry by discovering against `cfg` and appending federated
    /// MCP endpoints as informational capabilities.
    pub fn discover(cfg: &Config) -> Self {
        Self::of(discovery::discover(cfg), cfg)
    }

    /// The same capabilities without a judgement of their danger, see [`discovery::names`].
    pub fn names(cfg: &Config) -> Self {
        Self::of(discovery::names(cfg), cfg)
    }

    fn of(mut caps: Vec<Capability>, cfg: &Config) -> Self {
        caps.extend(crate::federation::as_capabilities(&cfg.federation));
        for id in cfg.danger.rules.keys() {
            if !caps.iter().any(|c| c.id == *id) {
                tracing::warn!("[danger.\"{id}\"] names no capability that was found");
            }
        }
        let joined = crate::federation::joined(&cfg.federation, &caps);
        Self {
            caps,
            hidden: cfg.secrets(),
            cfg: cfg.clone(),
            joined,
        }
    }

    pub fn all(&self) -> &[Capability] {
        &self.caps
    }

    pub fn len(&self) -> usize {
        self.caps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.caps.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&Capability> {
        self.caps.iter().find(|c| c.id == id)
    }

    /// List capabilities matching `filter`.
    pub fn list(&self, filter: &Filter) -> Vec<&Capability> {
        let q = filter.query.as_deref().map(str::to_lowercase);
        self.caps
            .iter()
            .filter(|c| filter.kind.is_none_or(|k| c.kind == k))
            .filter(|c| {
                filter
                    .tag
                    .as_ref()
                    .is_none_or(|t| c.tags.iter().any(|x| x == t))
            })
            .filter(|c| {
                q.as_deref().is_none_or(|needle| {
                    c.id.to_lowercase().contains(needle)
                        || c.name.to_lowercase().contains(needle)
                        || c.description.to_lowercase().contains(needle)
                        || c.says.iter().any(|t| t.to_lowercase().contains(needle))
                })
            })
            .collect()
    }

    /// Count capabilities per kind, for dashboards and summaries.
    pub fn kind_counts(&self) -> Vec<(CapabilityKind, usize)> {
        // A kind has short words too; it is counted under its own.
        let own = |(word, kind): &(&str, CapabilityKind)| *word == kind.word();
        let kinds = CapabilityKind::WORDS.into_iter().filter(own);
        kinds
            .map(|(_, k)| k)
            .map(|k| (k, self.caps.iter().filter(|c| c.kind == k).count()))
            .filter(|(_, n)| *n > 0)
            .collect()
    }

    /// The one gate of every door that runs a capability: the call, or why it is not made. Its files
    /// are read again, so that the danger, the arguments and the hash are those of now. One whose
    /// hash is not the one that the caller expects is not made. One
    /// marked `high` needs `modes.elevated`, one that `sources` closed runs only through its server,
    /// one without a way to run it is only described, and the arguments are judged for its runner
    /// ([`Extra::judged`]). `shell` is the caller's right to a shell.
    pub fn judge(
        &self,
        modes: &Modes,
        asked: &Invoke,
        shell: Option<&Shell>,
    ) -> Result<Call<'_>, String> {
        let Invoke { id, args, expect } = asked;
        let known = self.get(id);
        let known = known.ok_or_else(|| unknown(id))?;
        let (cap, text) = discovery::again(&self.cfg, known)?;
        if let Some(wanted) = expect {
            expected(&cap, wanted)?;
        }
        // Another file under the same identifier may have closed it, which one file read again does not
        // show, so what the list says counts too.
        if [known, &cap]
            .iter()
            .any(|c| c.tags.iter().any(|t| t == "federated"))
        {
            return Err(format!(
                "capability `{id}` belongs to a program with a federated server (`sources`) and cannot be invoked beside it"
            ));
        }
        if self.joined.contains(id) {
            return Err(format!(
                "capability `{id}` is a file of a joined server and cannot be invoked beside it"
            ));
        }
        modes
            .permit(id, cap.danger)
            .map_err(|why| closed(&cap, &why))?;
        if cap.kind == CapabilityKind::RhaiPipeline {
            if !args.is_empty() {
                return Err(format!("`{id}` is a script and takes no arguments"));
            }
            let text = text.map_or_else(|| text_of(&cap.source), Ok);
            let text = text.map_err(|why| format!("the script `{id}` {why}"))?;
            return Ok(Call::Script(Saved { cap, text }));
        }
        let invocation = cap.invocation.clone().ok_or_else(|| {
            format!("capability `{id}` is descriptive only and cannot be invoked")
        })?;
        let extra = Extra::judged(cap.kind, invocation.max_extra, args, shell);
        Ok(Call::Program(Program {
            invocation,
            extra: extra.map_err(|why| format!("capability `{id}`: {why}"))?,
            hidden: &self.hidden,
            cap,
        }))
    }
}

/// Refuses a definition other than the one that the caller looked at.
fn expected(cap: &Capability, wanted: &str) -> Result<(), String> {
    let id = &cap.id;
    if !is_hash(wanted) {
        return Err("`expect` takes a SHA-256 in 64 small hexadecimal digits".into());
    }
    match cap.definition.as_ref().map(|d| (&d.sha256, &d.unread[..])) {
        // The hash says nothing of the parts that were not read.
        Some((_, [first, ..])) => Err(format!(
            "capability `{id}` cannot be compared with what you expect: {first} {UNREAD}"
        )),
        Some((now, _)) if now == wanted => Ok(()),
        Some((now, _)) => Err(format!(
            "capability `{id}` is not the one you expect: its definition is {now} and not {wanted}"
        )),
        None => Err(format!("capability `{id}` has no definition to compare")),
    }
}

/// Why a dangerous one is closed, and the short ways to open it.
fn closed(cap: &Capability, why: &str) -> String {
    let signs = cap.why.join("; ");
    let read = cap.definition.as_ref().filter(|d| d.unread.is_empty());
    let one = match read.filter(|_| cap.kind != CapabilityKind::Plugin) {
        None => String::new(),
        Some(made) => format!(
            " To open this one alone, as it is now, give it a `level`, a `why` and `sha256 = \"{}\"` under `[danger.\"{}\"]` in the configuration.",
            made.sha256, cap.id
        ),
    };
    format!("{why}: {signs}. {ELEVATE}{one}")
}

/// What a test runs: judged, and then made.
#[cfg(test)]
pub(crate) fn invoke(reg: &Registry, modes: &Modes, id: &str) -> Result<InvokeResult, String> {
    let asked = Invoke {
        id: id.into(),
        ..Invoke::default()
    };
    match reg.judge(modes, &asked, None)? {
        Call::Program(program) => program.run(&Programs::default()).map_err(|e| e.to_string()),
        Call::Script(saved) => Err(format!("{} is a script", saved.cap.id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::Danger;
    use std::path::PathBuf;

    fn cap(id: &str, kind: CapabilityKind, tag: &str) -> Capability {
        Capability {
            id: id.into(),
            kind,
            name: id.into(),
            description: format!("desc for {id}"),
            says: None,
            source: PathBuf::from("/x"),
            module: None,
            tags: vec![tag.into()],
            danger: Danger::Low,
            why: vec![],
            definition: None,
            unread_code: vec![],
            ruled: None,
            invocation: None,
        }
    }

    fn registry() -> Registry {
        Registry::new(vec![
            cap("a-just", CapabilityKind::JustRecipe, "just"),
            cap("b-cargo", CapabilityKind::CargoBin, "rust"),
            cap("c-script", CapabilityKind::Script, "just"),
        ])
    }

    #[test]
    fn filter_by_kind_and_tag_and_query() {
        let r = registry();
        assert_eq!(
            r.list(&Filter {
                kind: Some(CapabilityKind::JustRecipe),
                ..Default::default()
            })
            .len(),
            1
        );
        assert_eq!(
            r.list(&Filter {
                tag: Some("just".into()),
                ..Default::default()
            })
            .len(),
            2
        );
        assert_eq!(
            r.list(&Filter {
                query: Some("CARGO".into()),
                ..Default::default()
            })
            .len(),
            1
        );
    }

    #[test]
    fn a_filter_is_read_from_words() {
        let asked = |kind| Filter::read(|key| (key == "kind").then_some(kind));
        assert_eq!(registry().list(&asked("just").unwrap()).len(), 1);
        assert!(asked("nonsense").is_err());
        let all = Filter::read(|key| (key == "tag").then_some("just")).unwrap();
        assert_eq!(registry().list(&all).len(), 2);
    }

    #[test]
    fn invoke_echo_capability() {
        let mut c = cap("echo", CapabilityKind::Script, "script");
        c.invocation = Some(Invocation {
            program: "/bin/echo".into(),
            args: vec!["weaponized".into()],
            cwd: std::env::temp_dir(),
            max_extra: None,
        });
        let modes = Modes::default();
        let r = Registry::new(vec![c.clone()]);
        let out = invoke(&r, &modes, "echo").unwrap();
        assert_eq!(out.stdout.trim(), "weaponized");
        // The same capability marked high runs only in elevated mode.
        c.danger = Danger::High;
        let r = Registry::new(vec![c]);
        let why = invoke(&r, &modes, "echo").unwrap_err();
        assert!(why.contains("elevated mode"), "{why}");
        let elevated = Modes {
            elevated: true,
            ..modes
        };
        assert!(invoke(&r, &elevated, "echo").unwrap().success());
    }

    #[test]
    fn a_program_that_is_not_there_is_named() {
        let mut gone = cap("gone", CapabilityKind::Script, "script");
        gone.invocation = Some(Invocation {
            program: "/no/such/program".into(),
            args: vec![],
            cwd: std::env::temp_dir(),
            max_extra: None,
        });
        let why = invoke(&Registry::new(vec![gone]), &Modes::default(), "gone").unwrap_err();
        assert!(why.starts_with("capability `gone`: "), "{why}");
    }

    #[test]
    fn a_call_that_cannot_be_made_is_turned_down_before_it_is_one() {
        let mut saved = cap("saved", CapabilityKind::RhaiPipeline, "rhai");
        let absent = Registry::new(vec![saved.clone()]);
        let why = invoke(&absent, &Modes::default(), "saved").unwrap_err();
        assert_eq!(why, "the script `saved` entity not found");
        saved.source = std::env::temp_dir().join(format!("weapon-reg-{}.rhai", std::process::id()));
        std::fs::write(&saved.source, "1").unwrap();
        let r = Registry::new([registry().caps, vec![saved]].concat());
        let modes = Modes::default();
        for (id, wanted) in [
            ("a-just", "descriptive only"),
            (
                "does-not-exist",
                "unknown capability: does-not-exist; `weapon list` shows those there are",
            ),
            ("saved", "saved is a script"),
        ] {
            let why = invoke(&r, &modes, id).unwrap_err();
            assert!(why.contains(wanted), "{id}: {why}");
        }
        let (id, args) = ("saved".into(), vec!["x".into()]);
        let asked = Invoke {
            id,
            args,
            expect: None,
        };
        let why = r.judge(&modes, &asked, None).unwrap_err();
        assert_eq!(why, "`saved` is a script and takes no arguments");
        std::fs::remove_file(&r.get("saved").unwrap().source).unwrap();
    }

    /// A tree whose files change after a server listed it.
    struct Tree(Config);

    impl Tree {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("weapon-again-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("scripts")).unwrap();
            std::fs::create_dir_all(root.join(".weapon/scripts")).unwrap();
            let tree = Self(Config {
                root,
                ..Config::default()
            });
            tree.write("scripts/a.sh", "echo one\n");
            tree.write("justfile", "a:\n\t@echo one\n");
            tree.write(
                "Cargo.toml",
                "[package]\nname = \"c\"\n[[bin]]\nname = \"c\"\n",
            );
            std::fs::create_dir(tree.0.root.join("src")).unwrap();
            tree.write("src/main.rs", "fn main() {}\n");
            tree.write(".weapon/scripts/p.rhai", "1\n");
            tree
        }

        fn write(&self, file: &str, text: &str) {
            std::fs::write(self.0.root.join(file), text).unwrap();
        }

        fn rule(&mut self, id: &str, level: Danger) {
            let made = Registry::discover(&self.0);
            let now = made.get(id).and_then(|c| c.definition.clone());
            let (why, sha256) = ("I know it".into(), now.map(|d| d.sha256));
            self.0
                .danger
                .rules
                .insert(id.into(), crate::risk::Rule { level, why, sha256 });
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0.root).unwrap();
        }
    }

    fn sha(reg: &Registry, id: &str) -> String {
        reg.get(id)
            .unwrap()
            .definition
            .as_ref()
            .unwrap()
            .sha256
            .clone()
    }

    fn expecting(id: &str, expect: String) -> Invoke {
        Invoke {
            id: id.into(),
            args: vec![],
            expect: Some(expect),
        }
    }

    #[test]
    fn a_call_runs_only_the_definition_that_its_caller_expects() {
        let tree = Tree::new("expect");
        let modes = Modes {
            elevated: true,
            ..Modes::default()
        };
        let reg = Registry::discover(&tree.0);
        for (id, file, other) in [
            ("local-a-sh", "scripts/a.sh", "echo two\n"),
            ("local-root-just-a", "justfile", "a:\n\t@echo two\n"),
            (
                "local-root-cargo-c",
                "Cargo.toml",
                "[package]\nname = \"c\"\nversion = \"2.0.0\"\n[[bin]]\nname = \"c\"\n",
            ),
            ("rhai-p", ".weapon/scripts/p.rhai", "2\n"),
        ] {
            let asked = expecting(id, sha(&reg, id));
            assert!(reg.judge(&modes, &asked, None).is_ok(), "{id}");
            // The list is as old as before, and the file is not.
            tree.write(file, other);
            let why = reg.judge(&modes, &asked, None).unwrap_err();
            let (one, other) = (
                "is not the one you expect: its definition is ",
                sha(&reg, id),
            );
            assert!(why.contains(one), "{why}");
            assert!(why.ends_with(&format!("and not {other}")), "{why}");
            let now = sha(&Registry::discover(&tree.0), id);
            assert!(reg.judge(&modes, &expecting(id, now), None).is_ok(), "{id}");
        }
        let id = "local-a-sh";
        for short in [
            "",
            "abc",
            &sha(&reg, id).to_uppercase(),
            &format!(" {}", sha(&reg, id)),
        ] {
            let why = reg
                .judge(&modes, &expecting(id, short.into()), None)
                .unwrap_err();
            assert!(why.contains("takes a SHA-256"), "{why}");
        }
        let made = Registry::new(vec![cap("made", CapabilityKind::Script, "x")]);
        let why = made
            .judge(&modes, &expecting("made", sha(&reg, id)), None)
            .unwrap_err();
        assert_eq!(why, "capability `made` has no definition to compare");
    }

    #[test]
    fn a_script_runs_as_it_was_read_when_it_was_judged() {
        let tree = Tree::new("read-once");
        let reg = Registry::discover(&tree.0);
        let asked = expecting("rhai-p", sha(&reg, "rhai-p"));
        let call = reg.judge(&Modes::default(), &asked, None).unwrap();
        tree.write(".weapon/scripts/p.rhai", "2\n");
        assert!(matches!(call, Call::Script(saved) if saved.text == "1\n"));
    }

    #[test]
    fn a_call_is_judged_by_the_file_of_now() {
        let tree = Tree::new("now");
        let (reg, modes) = (Registry::discover(&tree.0), Modes::default());
        assert_eq!(invoke(&reg, &modes, "local-a-sh").unwrap().stdout, "one\n");
        tree.write("scripts/a.sh", "sudo true\n");
        tree.write("justfile", "a:\n\tgit push\n");
        let why = invoke(&reg, &modes, "local-root-just-a").unwrap_err();
        let now = sha(&Registry::discover(&tree.0), "local-root-just-a");
        let one = format!("To open this one alone, as it is now, give it a `level`, a `why` and `sha256 = \"{now}\"` under `[danger.\"local-root-just-a\"]` in the configuration.");
        let why = why.strip_suffix(&one).expect("the whole rule");
        assert_eq!(why, "capability `local-root-just-a` is marked high danger and needs elevated mode: line 2: `git push` changes something on another machine. To open all that is high for one start, set WEAPON_ELEVATED=1; for every start, write `elevated = true` under `[modes]` of the configuration, which WEAPON_ELEVATED=0 overrules. ");
        let why = invoke(&reg, &modes, "local-a-sh").unwrap_err();
        assert!(why.contains("line 1: `sudo`"), "{why}");
        std::fs::remove_file(tree.0.root.join("scripts/a.sh")).unwrap();
        let why = invoke(&reg, &modes, "local-a-sh").unwrap_err();
        assert!(why.contains("it was not read: entity not found"), "{why}");
        tree.write("justfile", "b:\n");
        std::fs::remove_file(tree.0.root.join(".weapon/scripts/p.rhai")).unwrap();
        for gone in ["local-root-just-a", "rhai-p"] {
            let why = invoke(&reg, &modes, gone).unwrap_err();
            assert_eq!(why, format!("capability `{gone}` is no longer there"));
        }
    }

    #[test]
    fn the_configuration_opens_one_capability_and_the_log_keeps_the_reason() {
        let mut tree = Tree::new("rule");
        tree.write("scripts/a.sh", "true || sudo true\n");
        tree.rule("local-a-sh", Danger::Medium);
        tree.rule("local-root-just-a", Danger::High);
        tree.rule("nobody", Danger::High);
        let (reg, modes) = (Registry::discover(&tree.0), Modes::default());
        assert!(invoke(&reg, &modes, "local-a-sh").unwrap().success());
        let why = invoke(&reg, &modes, "local-root-just-a").unwrap_err();
        let wanted = "the configuration says high: I know it";
        assert!(why.contains(wanted), "{why}");
        let logged = |id: &str| {
            let asked = Invoke {
                id: id.into(),
                ..Invoke::default()
            };
            let call = reg.judge(&modes, &asked, None).unwrap();
            call.logged(json!({ "id": id }))
        };
        let wanted =
            json!({ "id": "local-a-sh", "danger": { "level": "medium", "why": "I know it" } });
        assert_eq!(logged("local-a-sh"), wanted);
        assert_eq!(logged("rhai-p"), json!({ "id": "rhai-p" }));
    }

    #[cfg(unix)]
    #[test]
    fn a_plugin_that_cannot_be_opened_runs_nothing() {
        let mut tree = Tree::new("plugin");
        let own = tree.0.root.with_extension("plugins");
        let _ = std::fs::remove_dir_all(&own);
        std::fs::create_dir_all(&own).unwrap();
        let library = own.join("x.so");
        std::fs::write(&library, "no library").unwrap();
        let text = r#"{"name":"x","capabilities":[{"id":"a","name":"a","program":"true"}]}"#;
        std::fs::write(own.join("x.so.json"), text).unwrap();
        tree.0.plugins_dir = own.clone();
        let r = Registry::discover(&tree.0);
        let why = invoke(&r, &Modes::default(), "plugin-x-a").unwrap_err();
        assert!(why.contains("WEAPON_ELEVATED=1"), "{why}");
        assert!(!why.contains("[danger"), "{why}");
        let elevated = Modes {
            elevated: true,
            ..Modes::default()
        };
        let call = || invoke(&r, &elevated, "plugin-x-a").unwrap_err();
        assert!(call().starts_with("capability `plugin-x-a`: "));
        // The list is as old as before, and the library now lies in the tree that is read.
        std::fs::remove_file(&library).unwrap();
        tree.write("planted.so", "no library");
        std::os::unix::fs::symlink(tree.0.root.join("planted.so"), &library).unwrap();
        assert!(call().contains("lies inside"), "{}", call());
        std::fs::remove_file(&library).unwrap();
        assert!(call().contains("no longer there"), "{}", call());
        std::fs::remove_dir_all(&own).unwrap();
    }

    #[test]
    fn size_and_order_are_reported() {
        let r = registry();
        assert!(!r.is_empty());
        assert_eq!(r.all().len(), r.len());
        assert_eq!(r.all()[0].id, "a-just");
        assert!(Registry::new(vec![]).is_empty());
    }
}
