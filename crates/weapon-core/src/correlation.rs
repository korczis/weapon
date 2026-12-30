//! Cross-layer correlation: join a physical (RF) and a network Observation on
//! device identity through a time window, scored against chance. ADR 0001 §3.
//!
//! The join is almost never `code == ip`; it is a device identity resolved from
//! both sides (an RFID id → a reader vendor; an nmap banner → a controller
//! vendor) co-occurring in time. Because 433 MHz sensors repeat and scans run
//! long, a timed coincidence is cheap, so the discipline is hard-wired:
//!
//!  - a single vendor + time-window coincidence is **capped** at
//!    [`VENDOR_TIME_CAP`] — weak evidence stays weak; a higher score would need
//!    an identity key or repeated co-occurrence, which one window never gives;
//!  - **time proximity can only lower** the score, never raise it alone;
//!  - a join is **refused** (not merely scored low) on a same-layer pair, a
//!    sim-to-real mismatch, an unknown time (a replay), or a clock error wider
//!    than the window;
//!  - the join invents no link it cannot source: `basis` lists its evidence.
//!
//! A join never emits by itself — it produces a [`Correlation`], never an
//! [`crate::egress::EgressPermit`].
//!
//! The cap and the time-monotonicity are proven in `lean/Weapon/Correlation.lean`.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::audit::Audit;
use crate::observation::{Kind, Observation};

/// The most confidence a lone vendor + time-window coincidence may carry (percent).
pub const VENDOR_TIME_CAP: u8 = 25;

/// Why a join was refused outright, as opposed to simply finding no evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "reason")]
pub enum Refused {
    /// Both Observations are the same layer; a correlation is cross-layer.
    NotCrossLayer,
    /// One side is simulated and the other is not.
    SimRealMismatch,
    /// A side has no `observed_at` (e.g. a replay); a time join is impossible.
    UnknownTime,
    /// The combined clock error is wider than the window, so overlap is noise.
    ClockErrorTooWide { error_s: u64, window_s: u64 },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NotCrossLayer => write!(f, "both observations are the same layer"),
            Refused::SimRealMismatch => write!(f, "a simulated datum is not joined to a real one"),
            Refused::UnknownTime => write!(f, "a side has no observed time; no time join"),
            Refused::ClockErrorTooWide { error_s, window_s } => {
                write!(f, "clock error {error_s}s exceeds the {window_s}s window")
            }
        }
    }
}

/// A scored cross-layer link, with the evidence it rests on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Correlation {
    /// The JOIN's confidence (0..=100), always ≤ [`VENDOR_TIME_CAP`] here.
    pub confidence: u8,
    /// What supported the join, e.g. `vendor=acme`, `time_window`, `model=gate-9`.
    pub basis: Vec<String>,
    pub physical: Observation,
    pub network: Observation,
}

impl Correlation {
    /// Write the one audit record that spans both layers (append-only).
    pub fn audit(&self, audit: &Audit, caller: &str) {
        audit.record(
            "correlate",
            caller,
            json!({
                "confidence": self.confidence,
                "basis": self.basis,
                "physical": self.physical,
                "network": self.network,
            }),
        );
    }
}

/// Try to join two Observations within `window_s` seconds. `Ok(None)` means no
/// evidence to join (vendors differ, or the windows do not overlap); `Err` means
/// the join is refused by rule.
pub fn correlate(
    a: &Observation,
    b: &Observation,
    window_s: u64,
) -> Result<Option<Correlation>, Refused> {
    // Order into (physical, network); refuse a same-layer pair.
    let (phys, net) = match (a.kind, b.kind) {
        (Kind::Physical, Kind::Network) => (a, b),
        (Kind::Network, Kind::Physical) => (b, a),
        _ => return Err(Refused::NotCrossLayer),
    };
    // A simulated datum is never joined to a real one.
    if phys.source.simulated != net.source.simulated {
        return Err(Refused::SimRealMismatch);
    }
    // Both times must be known (a replay has none), and the combined clock error
    // must not swamp the window.
    let p_at = phys.time.observed_at.ok_or(Refused::UnknownTime)?;
    let n_at = net.time.observed_at.ok_or(Refused::UnknownTime)?;
    let error_s = phys
        .time
        .clock_error_s
        .saturating_add(net.time.clock_error_s);
    if error_s > window_s {
        return Err(Refused::ClockErrorTooWide { error_s, window_s });
    }
    // Co-occurrence: the observed times must fall within the window of each
    // other. The clock error only *gates* the join (above); it never widens the
    // window, because more uncertainty must not make a coincidence easier.
    if p_at.abs_diff(n_at) > window_s {
        return Ok(None);
    }
    // Identity: a vendor match is the only evidence available here.
    let vendor = match (&phys.vendor, &net.vendor) {
        (Some(pv), Some(nv)) if pv == nv => pv.clone(),
        _ => return Ok(None),
    };
    let model_match = matches!((&phys.model, &net.model), (Some(pm), Some(nm)) if pm == nm);
    let mut basis = vec![format!("vendor={vendor}"), "time_window".to_string()];
    if model_match {
        basis.push(format!(
            "model={}",
            phys.model.as_deref().unwrap_or_default()
        ));
    }
    let confidence = score(p_at, n_at, window_s, model_match);
    Ok(Some(Correlation {
        confidence,
        basis,
        physical: phys.clone(),
        network: net.clone(),
    }))
}

/// Score a vendor + time (+ maybe model) coincidence. Capped at
/// [`VENDOR_TIME_CAP`]: the base is at most the cap, and the temporal gap only
/// subtracts, so the result is always ≤ the cap and never rises with distance.
fn score(p_at: u64, n_at: u64, window_s: u64, model_match: bool) -> u8 {
    let base: u64 = if model_match {
        VENDOR_TIME_CAP as u64
    } else {
        (VENDOR_TIME_CAP as u64) / 2
    };
    let gap = p_at.abs_diff(n_at);
    // Penalty grows with the gap, reaching the whole base at gap == window. The product of the largest
    // gap and the base needs more than 64 bits.
    let penalty = u128::from(gap) * u128::from(base) / u128::from(window_s.max(1));
    u128::from(base).saturating_sub(penalty) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observation::{Provenance, TimeSpan};

    /// lean/Check.lean puts the same cases to the model, so the cap is one number on both sides.
    #[test]
    fn the_score_is_the_one_of_its_model() {
        let all = include_str!("../../../tests/proof-cases.json");
        let all: serde_json::Value = serde_json::from_str(all).unwrap();
        for case in all["score"].as_array().unwrap() {
            let of = |name: &str| case["in"][name].as_u64().unwrap();
            let model = case["in"]["model"].as_bool().unwrap();
            let told = score(1_000, 1_000 + of("gap"), of("window"), model);
            assert_eq!(case["out"], told, "{case}");
        }
    }

    fn prov(cap: &str, simulated: bool) -> Provenance {
        Provenance {
            capability_id: cap.into(),
            bridge_id: Some("b-1".into()),
            frame_seq: Some(1),
            simulated,
        }
    }

    fn span(at: Option<u64>, error: u64) -> TimeSpan {
        TimeSpan {
            observed_at: at,
            received_at: 1000,
            clock_error_s: error,
        }
    }

    /// A synthetic EV1527 badge decode (physical), both sim.
    fn badge(at: u64, vendor: &str, model: Option<&str>) -> Observation {
        let mut o = Observation::physical(span(Some(at), 1), prov("waveglass", true))
            .with_vendor(vendor)
            .with_quality(90);
        if let Some(m) = model {
            o = o.with_model(m);
        }
        o
    }

    /// A synthetic masscan door-controller result (network), both sim.
    fn controller(at: u64, vendor: &str, model: Option<&str>) -> Observation {
        let mut o = Observation::network(span(Some(at), 1), prov("masscan", true))
            .with_vendor(vendor)
            .with_quality(70);
        if let Some(m) = model {
            o = o.with_model(m);
        }
        o
    }

    #[test]
    fn the_smallest_slice_joins_an_ev1527_badge_to_a_scan_at_the_cap() {
        // EV1527 badge and a masscan controller, same vendor + model, same time.
        let c = correlate(
            &badge(50, "acme", Some("gate-9")),
            &controller(50, "acme", Some("gate-9")),
            30,
        )
        .unwrap()
        .expect("a vendor+model+time coincidence joins");
        // A tight model+vendor match at the same instant hits the cap exactly.
        assert_eq!(c.confidence, VENDOR_TIME_CAP);
        assert_eq!(c.basis, ["vendor=acme", "time_window", "model=gate-9"]);
        // Order of arguments does not matter.
        let flipped = correlate(&controller(50, "acme", None), &badge(50, "acme", None), 30)
            .unwrap()
            .unwrap();
        assert!(flipped.confidence <= VENDOR_TIME_CAP);
    }

    #[test]
    fn an_unrelated_sensor_overlapping_the_scan_never_beats_the_cap() {
        // The negative fixture: a periodic sensor whose window overlaps the scan.
        // Same vendor (worst case) + a temporal gap near the window edge: it may
        // join, but its confidence must stay at or below the low cap.
        let c = correlate(&badge(10, "acme", None), &controller(35, "acme", None), 30)
            .unwrap()
            .expect("vendor + overlapping window still joins");
        // Weak evidence stays weak: at or below the low cap, never above.
        assert!(c.confidence <= VENDOR_TIME_CAP);
        // A larger gap gives a strictly lower (or equal) confidence — time only lowers.
        let near = correlate(&badge(10, "acme", None), &controller(12, "acme", None), 30)
            .unwrap()
            .unwrap();
        let far = correlate(&badge(10, "acme", None), &controller(30, "acme", None), 30)
            .unwrap()
            .unwrap();
        // A wider gap never raises confidence.
        assert!(far.confidence <= near.confidence);
    }

    #[test]
    fn no_vendor_match_or_no_overlap_is_no_join() {
        // Different vendors: no evidence.
        assert!(correlate(
            &badge(50, "acme", None),
            &controller(50, "globex", None),
            30
        )
        .unwrap()
        .is_none());
        // The observed times are far further apart than the window.
        assert!(
            correlate(&badge(10, "acme", None), &controller(500, "acme", None), 30)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn refusals_are_by_rule_not_a_low_score() {
        // Same layer.
        assert_eq!(
            correlate(&badge(50, "acme", None), &badge(50, "acme", None), 30),
            Err(Refused::NotCrossLayer)
        );
        // Sim joined to real.
        let real =
            Observation::network(span(Some(50), 1), prov("masscan", false)).with_vendor("acme");
        assert_eq!(
            correlate(&badge(50, "acme", None), &real, 30),
            Err(Refused::SimRealMismatch)
        );
        // Unknown time (a replay).
        let replay =
            Observation::physical(span(None, 1), prov("waveglass", true)).with_vendor("acme");
        assert_eq!(
            correlate(&replay, &controller(50, "acme", None), 30),
            Err(Refused::UnknownTime)
        );
        // Clock error wider than the window.
        let noisy =
            Observation::physical(span(Some(50), 40), prov("waveglass", true)).with_vendor("acme");
        assert_eq!(
            correlate(&noisy, &controller(50, "acme", None), 30),
            Err(Refused::ClockErrorTooWide {
                error_s: 41,
                window_s: 30
            })
        );
    }

    #[test]
    fn a_correlation_writes_one_audit_record_over_both_layers() {
        let path = std::env::temp_dir().join(format!("weapon-corr-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let audit = Audit::new(&path);
        let c = correlate(
            &badge(50, "acme", Some("gate-9")),
            &controller(50, "acme", Some("gate-9")),
            30,
        )
        .unwrap()
        .unwrap();
        c.audit(&audit, "test");
        let log = std::fs::read_to_string(&path).unwrap();
        assert!(log.contains("correlate") && log.contains("acme") && log.contains("confidence"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn refused_messages_name_the_cause() {
        for (r, needle) in [
            (Refused::NotCrossLayer, "same layer"),
            (Refused::SimRealMismatch, "simulated"),
            (Refused::UnknownTime, "no observed time"),
            (
                Refused::ClockErrorTooWide {
                    error_s: 9,
                    window_s: 1,
                },
                "exceeds",
            ),
        ] {
            assert!(r.to_string().contains(needle), "{r:?}");
        }
    }
}
