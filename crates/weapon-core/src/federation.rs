//! Federation: advertise external MCP servers (e.g. a running Majordomus) as
//! capabilities, so a single weapon surface fronts the whole mesh.
//!
//! v0.1 advertises endpoints; live request proxying is a later milestone.

use std::path::PathBuf;

use crate::capability::{slug, Capability, CapabilityKind, Danger};
use crate::config::RemoteMcp;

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

#[cfg(test)]
mod tests {
    use super::*;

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
