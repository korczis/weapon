//! The in-memory capability registry and the invocation entry point.

use crate::capability::{execute, Capability, CapabilityKind, InvokeResult};
use crate::config::{Config, Modes};
use crate::discovery;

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

/// What anybody hears, on every surface, who asks for a capability that is not there.
pub fn unknown(id: &str) -> String {
    format!("unknown capability: {id}; `weapon list` shows those there are")
}

/// Holds every discovered capability plus the federated endpoints.
#[derive(Debug, Default, Clone)]
pub struct Registry {
    caps: Vec<Capability>,
    /// The variables no capability gets, `Config::secrets`.
    hidden: Vec<String>,
}

impl Registry {
    pub fn new(caps: Vec<Capability>) -> Self {
        let hidden = Config::default().secrets();
        Self { caps, hidden }
    }

    /// Build a registry by discovering against `cfg` and appending federated
    /// MCP endpoints as informational capabilities.
    pub fn discover(cfg: &Config) -> Self {
        let mut caps = discovery::discover(cfg);
        caps.extend(crate::federation::as_capabilities(&cfg.federation));
        let hidden = cfg.secrets();
        Self { caps, hidden }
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

    /// Why this capability may not be invoked, if it may not: one marked `high` needs
    /// `modes.elevated`, and one that `sources` closed runs only through its server. An unknown id
    /// is no refusal; invoking it fails.
    pub fn permitted(&self, modes: &Modes, id: &str) -> Result<(), String> {
        let Some(cap) = self.get(id) else {
            return Ok(());
        };
        modes.permit(id, cap.danger)?;
        match cap.tags.iter().any(|t| t == "federated") {
            true => Err(format!(
                "capability `{id}` belongs to a program with a federated server (`sources`) and cannot be invoked beside it"
            )),
            false => Ok(()),
        }
    }

    /// Invoke a capability by id with extra arguments. Blocking.
    pub fn invoke(
        &self,
        modes: &Modes,
        id: &str,
        extra: &[String],
    ) -> anyhow::Result<InvokeResult> {
        self.permitted(modes, id).map_err(anyhow::Error::msg)?;
        let cap = self
            .get(id)
            .ok_or_else(|| anyhow::Error::msg(unknown(id)))?;
        let inv = cap.invocation.as_ref().ok_or_else(|| {
            anyhow::anyhow!("capability `{id}` is descriptive only and cannot be invoked")
        })?;
        execute(inv, extra, &self.hidden).map_err(|e| anyhow::anyhow!("capability `{id}`: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::Danger;
    use crate::capability::Invocation;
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
        let out = r.invoke(&modes, "echo", &[]).unwrap();
        assert_eq!(out.stdout.trim(), "weaponized");
        // The same capability marked high runs only in elevated mode.
        c.danger = Danger::High;
        let r = Registry::new(vec![c]);
        let why = r.invoke(&modes, "echo", &[]).unwrap_err().to_string();
        assert_eq!(
            why,
            "capability `echo` is marked high danger and needs elevated mode; `elevated = true` under `[modes]` of the configuration or WEAPON_ELEVATED=1 turns it on"
        );
        let elevated = Modes {
            elevated: true,
            ..modes
        };
        assert!(r.invoke(&elevated, "echo", &[]).unwrap().success());
    }

    #[test]
    fn invoke_descriptive_only_fails() {
        let r = registry();
        assert!(r.invoke(&Modes::default(), "a-just", &[]).is_err());
        let gone = r.invoke(&Modes::default(), "gone", &[]).unwrap_err();
        assert_eq!(
            gone.to_string(),
            "unknown capability: gone; `weapon list` shows those there are"
        );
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
