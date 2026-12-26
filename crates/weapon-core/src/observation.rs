//! The Observation model: a physical (RF) or network datum with a time interval,
//! provenance and an identity to join on. ADR 0001 §2.
//!
//! weapon never decodes IQ; a physical Observation is ingested from a decoded
//! frame (waveglass' domain) and a network Observation from a scan result. This
//! module models only what the cross-layer join needs, and keeps the ADR's
//! disciplines first-class so correlation cannot quietly cheat them:
//!
//!  - time is an **interval** with both clocks and their error, not one stamp;
//!    `observed_at` may be unknown (a replay), which forbids a time join;
//!  - provenance keys on the **radio** (`bridge_id`, `frame_seq`), self-asserted,
//!    and carries `simulated` so a sim datum can never be joined to a real one;
//!  - the decoder's own certainty (`quality`) is kept apart from the join's
//!    confidence, which lives on the [`crate::correlation::Correlation`], not here.
//!
//! The full ADR envelope (receiver block, coverage, dBFS power, measured vs
//! nominal frequency) is deliberately not modelled yet: this is the offline,
//! synthetic slice, and every field here is exercised.

use serde::{Deserialize, Serialize};

/// Which attack surface an Observation came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A radio emission decoded into a frame (ingested, never decoded here).
    Physical,
    /// An IP host/port/service seen by a scan.
    Network,
}

/// When an Observation happened, carrying both clocks and the error between
/// them. ADR 0001 §2: join on interval overlap widened by error, never on a
/// single instant, and refuse the time join when `observed_at` is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeSpan {
    /// The source machine's wall clock for the event, in seconds. `None` when
    /// it cannot be known (an IQ/`.sub` replay), which forbids a time join.
    pub observed_at: Option<u64>,
    /// weapon's own clock when it received the datum, in seconds.
    pub received_at: u64,
    /// A bound on the offset + latency between the two clocks, in seconds.
    pub clock_error_s: u64,
}

impl TimeSpan {
    /// The closed interval this Observation covers once widened by the clock
    /// error: `[observed_at - error, observed_at + error]`. `None` when
    /// `observed_at` is unknown.
    pub fn interval(&self) -> Option<(u64, u64)> {
        let at = self.observed_at?;
        Some((
            at.saturating_sub(self.clock_error_s),
            at.saturating_add(self.clock_error_s),
        ))
    }
}

/// Where an Observation came from — the radio or tool, not an authenticated
/// identity. `bridge_id` is a self-asserted label (ADR 0001 §2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    /// The capability or server that produced it (e.g. `waveglass`, `masscan`).
    pub capability_id: String,
    /// The radio's self-asserted bridge id, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridge_id: Option<String>,
    /// The frame's sequence number, for deduplication.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_seq: Option<u64>,
    /// True when the datum came from a simulator; a sim datum is never joined
    /// to a real one.
    pub simulated: bool,
}

/// One physical or network datum, with the identity the cross-layer join uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub kind: Kind,
    pub time: TimeSpan,
    pub source: Provenance,
    /// The device vendor inferred from the datum (an EM4100 id → a reader
    /// vendor; an nmap banner → a controller vendor), when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor: Option<String>,
    /// The device model, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// How sure the *decode/scan* is (0..=100). Kept apart from the join's
    /// confidence. Physical: checksum/row agreement; network: service certainty.
    pub quality: u8,
}

impl Observation {
    /// A physical (RF) Observation.
    pub fn physical(time: TimeSpan, source: Provenance) -> Self {
        Self {
            kind: Kind::Physical,
            time,
            source,
            vendor: None,
            model: None,
            quality: 0,
        }
    }

    /// A network Observation.
    pub fn network(time: TimeSpan, source: Provenance) -> Self {
        Self {
            kind: Kind::Network,
            time,
            source,
            vendor: None,
            model: None,
            quality: 0,
        }
    }

    /// Builder: set the inferred vendor.
    pub fn with_vendor(mut self, vendor: impl Into<String>) -> Self {
        self.vendor = Some(vendor.into());
        self
    }

    /// Builder: set the inferred model.
    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// Builder: set the decode/scan quality (clamped to 0..=100).
    pub fn with_quality(mut self, quality: u8) -> Self {
        self.quality = quality.min(100);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(observed_at: Option<u64>, error: u64) -> TimeSpan {
        TimeSpan {
            observed_at,
            received_at: 100,
            clock_error_s: error,
        }
    }

    #[test]
    fn interval_widens_by_the_clock_error_and_is_none_when_unknown() {
        assert_eq!(span(Some(50), 5).interval(), Some((45, 55)));
        // Saturating: never underflows below zero.
        assert_eq!(span(Some(2), 5).interval(), Some((0, 7)));
        assert_eq!(span(None, 5).interval(), None);
    }

    #[test]
    fn builders_set_identity_and_clamp_quality() {
        let prov = Provenance {
            capability_id: "waveglass".into(),
            bridge_id: Some("b-1".into()),
            frame_seq: Some(7),
            simulated: true,
        };
        let obs = Observation::physical(span(Some(50), 1), prov.clone())
            .with_vendor("acme")
            .with_model("gate-9")
            .with_quality(250);
        assert_eq!(obs.kind, Kind::Physical);
        assert_eq!(obs.vendor.as_deref(), Some("acme"));
        assert_eq!(obs.model.as_deref(), Some("gate-9"));
        assert_eq!(obs.quality, 100, "quality clamps to 100");
        assert_eq!(obs.source, prov);

        let net = Observation::network(span(Some(50), 0), prov).with_quality(80);
        assert_eq!(net.kind, Kind::Network);
        assert_eq!(net.quality, 80);
        assert!(net.vendor.is_none() && net.model.is_none());
    }

    #[test]
    fn serde_round_trips_and_omits_empty_identity() {
        let obs = Observation::network(
            span(Some(10), 2),
            Provenance {
                capability_id: "masscan".into(),
                bridge_id: None,
                frame_seq: None,
                simulated: false,
            },
        );
        let json = serde_json::to_string(&obs).unwrap();
        assert!(!json.contains("vendor") && !json.contains("bridge_id"));
        let back: Observation = serde_json::from_str(&json).unwrap();
        assert_eq!(back, obs);
    }
}
