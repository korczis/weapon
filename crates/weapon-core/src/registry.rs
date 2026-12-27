//! The in-memory capability registry and the invocation entry point.

use crate::capability::{execute, Capability, CapabilityKind, InvokeResult};
use crate::config::Config;
use crate::discovery;

/// A filter for listing capabilities.
#[derive(Debug, Default, Clone)]
pub struct Filter {
    pub kind: Option<CapabilityKind>,
    pub tag: Option<String>,
    /// Case-insensitive substring over id, name and description.
    pub query: Option<String>,
}

/// Holds every discovered capability plus the federated endpoints.
#[derive(Debug, Default, Clone)]
pub struct Registry {
    caps: Vec<Capability>,
}

impl Registry {
    pub fn new(caps: Vec<Capability>) -> Self {
        Self { caps }
    }

    /// Build a registry by discovering against `cfg` and appending federated
    /// MCP endpoints as informational capabilities.
    pub fn discover(cfg: &Config) -> Self {
        let mut caps = discovery::discover(cfg);
        crate::federation::close_sources(&cfg.federation, &mut caps);
        caps.extend(crate::federation::as_capabilities(&cfg.federation));
        Self { caps }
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
        use CapabilityKind::*;
        let kinds = [
            JustRecipe,
            CargoBin,
            Script,
            McpServer,
            RhaiPipeline,
            Plugin,
            Exec,
        ];
        kinds
            .into_iter()
            .map(|k| (k, self.caps.iter().filter(|c| c.kind == k).count()))
            .filter(|(_, n)| *n > 0)
            .collect()
    }

    /// Invoke a capability by id with extra arguments. Blocking.
    pub fn invoke(&self, id: &str, extra: &[String]) -> anyhow::Result<InvokeResult> {
        let cap = self
            .get(id)
            .ok_or_else(|| anyhow::anyhow!("unknown capability: {id}"))?;
        let inv = cap.invocation.as_ref().ok_or_else(|| {
            anyhow::anyhow!("capability `{id}` is descriptive only and cannot be invoked")
        })?;
        Ok(execute(inv, extra)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{Danger, Invocation};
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
    fn invoke_echo_capability() {
        let mut c = cap("echo", CapabilityKind::Script, "script");
        c.invocation = Some(Invocation {
            program: "/bin/echo".into(),
            args: vec!["weaponized".into()],
            cwd: std::env::temp_dir(),
        });
        let r = Registry::new(vec![c]);
        let out = r.invoke("echo", &[]).unwrap();
        assert_eq!(out.stdout.trim(), "weaponized");
    }

    #[test]
    fn invoke_descriptive_only_fails() {
        let r = registry();
        assert!(r.invoke("a-just", &[]).is_err());
        assert!(r.invoke("does-not-exist", &[]).is_err());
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
