//! The in-memory capability registry and the invocation entry point.

use std::collections::HashSet;

use crate::audit::Programs;
use crate::capability::{execute, Capability, CapabilityKind, Extra, Invocation, InvokeResult};
use crate::config::{Config, Modes};
use crate::discovery;
use crate::secret::Shell;

/// A filter for listing capabilities.
#[derive(Debug, Default, Clone)]
pub struct Filter {
    pub kind: Option<CapabilityKind>,
    pub tag: Option<String>,
    /// Case-insensitive substring over id, name and description.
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

/// A call that was judged and may be made. Whoever has one writes the call to the audit log and then
/// makes it; what [`Registry::judge`] turns down is logged as refused and never as a call.
#[derive(Debug)]
pub enum Call<'a> {
    /// A program, for [`Program::run`].
    Program(Program<'a>),
    /// A saved script, for [`crate::rhai_engine::run_saved`].
    Script(&'a Capability),
}

/// A program with the arguments it gets.
#[derive(Debug)]
pub struct Program<'a> {
    id: &'a str,
    invocation: &'a Invocation,
    extra: Extra,
    hidden: &'a [String],
}

impl Program<'_> {
    /// Start it and wait for its end. Blocking.
    pub fn run(&self, with: &Programs) -> anyhow::Result<InvokeResult> {
        let ran = execute(self.invocation, &self.extra, self.hidden, with);
        // The kind stays: the audit log tells it.
        Ok(ran
            .map_err(|e| std::io::Error::new(e.kind(), format!("capability `{}`: {e}", self.id)))?)
    }
}

/// Holds every discovered capability plus the federated endpoints.
#[derive(Debug, Default, Clone)]
pub struct Registry {
    caps: Vec<Capability>,
    /// The variables no capability gets, `Config::secrets`.
    hidden: Vec<String>,
    /// The files of joined programs, which run only for their server.
    joined: HashSet<String>,
}

impl Registry {
    pub fn new(caps: Vec<Capability>) -> Self {
        let hidden = Config::default().secrets();
        Self {
            caps,
            hidden,
            joined: HashSet::new(),
        }
    }

    /// Build a registry by discovering against `cfg` and appending federated
    /// MCP endpoints as informational capabilities.
    pub fn discover(cfg: &Config) -> Self {
        let mut caps = discovery::discover(cfg);
        caps.extend(crate::federation::as_capabilities(&cfg.federation));
        let hidden = cfg.secrets();
        let joined = crate::federation::joined(&cfg.federation, &caps);
        Self {
            caps,
            hidden,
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

    /// The one gate of every door that runs a capability: the call, or why it is not made. One
    /// marked `high` needs `modes.elevated`, one that `sources` closed runs only through its server,
    /// one without a way to run it is only described, and the arguments are judged for its runner
    /// ([`Extra::judged`]). `shell` is the caller's right to a shell.
    pub fn judge(
        &self,
        modes: &Modes,
        id: &str,
        args: &[String],
        shell: Option<&Shell>,
    ) -> Result<Call<'_>, String> {
        let cap = self.get(id);
        let cap = cap.ok_or_else(|| format!("unknown capability: {id}"))?;
        modes.permit(id, cap.danger)?;
        if cap.tags.iter().any(|t| t == "federated") {
            return Err(format!(
                "capability `{id}` belongs to a program with a federated server (`sources`) and cannot be invoked beside it"
            ));
        }
        if self.joined.contains(id) {
            return Err(format!(
                "capability `{id}` is a file of a joined server and cannot be invoked beside it"
            ));
        }
        if cap.kind == CapabilityKind::RhaiPipeline {
            let bare = args.is_empty().then_some(Call::Script(cap));
            return bare.ok_or_else(|| format!("`{id}` is a script and takes no arguments"));
        }
        let invocation = cap.invocation.as_ref().ok_or_else(|| {
            format!("capability `{id}` is descriptive only and cannot be invoked")
        })?;
        let extra = Extra::judged(cap.kind, invocation.max_extra, args, shell);
        Ok(Call::Program(Program {
            id: &cap.id,
            invocation,
            extra: extra.map_err(|why| format!("capability `{id}`: {why}"))?,
            hidden: &self.hidden,
        }))
    }
}

/// What a test runs: judged, and then made.
#[cfg(test)]
pub(crate) fn invoke(reg: &Registry, modes: &Modes, id: &str) -> Result<InvokeResult, String> {
    match reg.judge(modes, id, &[], None)? {
        Call::Program(program) => program.run(&Programs::default()).map_err(|e| e.to_string()),
        Call::Script(saved) => Err(format!("{} is a script", saved.id)),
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
            source: PathBuf::from("/x"),
            module: None,
            tags: vec![tag.into()],
            danger: Danger::Low,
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
        let saved = cap("saved", CapabilityKind::RhaiPipeline, "rhai");
        let r = Registry::new([registry().caps, vec![saved]].concat());
        let modes = Modes::default();
        for (id, wanted) in [
            ("a-just", "descriptive only"),
            ("does-not-exist", "unknown capability: does-not-exist"),
            ("saved", "saved is a script"),
        ] {
            let why = invoke(&r, &modes, id).unwrap_err();
            assert!(why.contains(wanted), "{id}: {why}");
        }
        let why = r.judge(&modes, "saved", &["x".into()], None).unwrap_err();
        assert_eq!(why, "`saved` is a script and takes no arguments");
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
