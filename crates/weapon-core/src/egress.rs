//! The egress chokepoint: no packet-emitting capability runs without a scope
//! grant checked on the *resolved* targets.
//!
//! ADR 0001 §4. The structural guarantee comes before the proof: an
//! [`EgressPermit`] is unforgeable outside this module — its field is private
//! and the one and only constructor is [`authorize`] — and the sole path that
//! invokes an emitting federated tool ([`crate::remote::Hub::emit`]) takes the
//! permit by value. The generic call path ([`crate::remote::Hub::call`])
//! refuses every tool [`is_egress_tool`] names, so "found a scan tool" never
//! means "may scan". Because [`authorize`] runs on the [`Request`] resolved
//! from the actual arguments (never the requested ones), an IP inferred from an
//! RF frame cannot smuggle itself past the scope — the confused-deputy closure.
//!
//! Scope here is IPv4 ranges, a packet-rate ceiling and a deadline, which is
//! what the masscan emit path needs today. RF bands (ADR 0001 §2) join the
//! token when the correlation path lands; they are deliberately absent now so
//! every field is exercised.
//!
//! The matching Lean model is `lean/Weapon/Egress.lean`: it proves the decision
//! total and that a contained, in-budget, unexpired, nonce-matching request is
//! granted. Lean proves the *predicate*, not that the I/O layer calls it; that
//! is what the type-level chokepoint and its negative tests guarantee.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The masscan tools that emit packets. Everything else on the masscan server
/// (planning, reading a job's events, parsing captures) is not egress.
const EGRESS_TOOLS: &[&str] = &[
    "masscan_scan_start",
    "masscan_scan_run",
    "masscan_scan_resume",
];

/// True when calling `tool` would put packets on the wire and therefore must go
/// through the scope gate rather than the generic call path.
pub fn is_egress_tool(tool: &str) -> bool {
    EGRESS_TOOLS.contains(&tool)
}

/// A closed, inclusive IPv4 range, as a pair of host-order `u32`s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ipv4Range {
    pub start: u32,
    pub end: u32,
}

impl Ipv4Range {
    /// `self` lies entirely within `other`.
    fn within(&self, other: &Ipv4Range) -> bool {
        other.start <= self.start && self.end <= other.end
    }

    /// Parse one target: a CIDR `a.b.c.d/n`, a range `a.b.c.d-e.f.g.h`, or a
    /// single address `a.b.c.d`. Fail-closed: anything unparseable is an error,
    /// never an empty or wildcard range.
    pub fn parse(text: &str) -> Result<Ipv4Range, String> {
        let text = text.trim();
        if let Some((base, bits)) = text.split_once('/') {
            let base = parse_ipv4(base)?;
            let bits: u32 = bits
                .trim()
                .parse()
                .map_err(|_| format!("bad prefix length in `{text}`"))?;
            if bits > 32 {
                return Err(format!("prefix length {bits} is over 32 in `{text}`"));
            }
            // A /0 mask is the whole space; shifting a u32 by 32 is undefined, so
            // build the mask without a 32-bit shift.
            let mask: u32 = if bits == 0 {
                0
            } else {
                u32::MAX << (32 - bits)
            };
            let start = base & mask;
            let end = start | !mask;
            return Ok(Ipv4Range { start, end });
        }
        if let Some((lo, hi)) = text.split_once('-') {
            let start = parse_ipv4(lo)?;
            let end = parse_ipv4(hi)?;
            if end < start {
                return Err(format!("range `{text}` ends before it starts"));
            }
            return Ok(Ipv4Range { start, end });
        }
        let ip = parse_ipv4(text)?;
        Ok(Ipv4Range { start: ip, end: ip })
    }
}

/// Parse a dotted-quad IPv4 address into a host-order `u32`.
fn parse_ipv4(text: &str) -> Result<u32, String> {
    let octets: Vec<&str> = text.trim().split('.').collect();
    if octets.len() != 4 {
        return Err(format!("`{text}` is not a dotted-quad IPv4 address"));
    }
    let mut value: u32 = 0;
    for octet in octets {
        let n: u8 = octet
            .parse()
            .map_err(|_| format!("`{octet}` is not a byte in `{text}`"))?;
        value = (value << 8) | u32::from(n);
    }
    Ok(value)
}

/// What an operator has been granted for one run: where it may emit, how fast,
/// for how long, until when, and bound to exactly one request by `nonce`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeToken {
    /// Permitted IPv4 ranges. A request range must lie inside one of these.
    pub ranges: Vec<Ipv4Range>,
    /// Packet-rate ceiling (packets per second). Spatial scope is not enough.
    pub rate_pps: u64,
    /// The longest the run may last, in seconds.
    pub deadline_s: u64,
    /// Unix time (seconds) after which the token is dead.
    pub expires_at_s: u64,
    /// Binds the token to one request so it cannot be replayed on another.
    pub nonce: String,
}

/// The emit a caller actually asks for, resolved from the tool's real arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub ranges: Vec<Ipv4Range>,
    pub rate_pps: u64,
    pub deadline_s: u64,
    pub nonce: String,
}

/// Why an emit was refused. Shown; never silently downgraded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "reason")]
pub enum Denied {
    /// The token's expiry is at or before now.
    Expired,
    /// The request's nonce is not the token's.
    NonceMismatch,
    /// A requested range lies outside every permitted range.
    OutOfScope { range: Ipv4Range },
    /// The requested packet rate is above the ceiling.
    RateExceeded { requested: u64, ceiling: u64 },
    /// The requested deadline is longer than the token allows.
    DeadlineExceeded { requested: u64, ceiling: u64 },
    /// The request names no target at all (fail-closed).
    NoTargets,
}

impl std::fmt::Display for Denied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Denied::Expired => write!(f, "the scope token has expired"),
            Denied::NonceMismatch => write!(f, "the scope token is for a different request"),
            Denied::OutOfScope { range } => {
                write!(
                    f,
                    "range {}-{} is outside the granted scope",
                    range.start, range.end
                )
            }
            Denied::RateExceeded { requested, ceiling } => {
                write!(f, "rate {requested} pps is over the ceiling of {ceiling}")
            }
            Denied::DeadlineExceeded { requested, ceiling } => {
                write!(f, "deadline {requested}s is over the ceiling of {ceiling}")
            }
            Denied::NoTargets => write!(f, "the request names no target"),
        }
    }
}

/// Proof that a scope check passed. Unforgeable outside this module: the field
/// is private and [`authorize`] is the only constructor, so a value of this
/// type cannot exist unless the check below ran on the resolved request.
#[derive(Debug, PartialEq, Eq)]
pub struct EgressPermit {
    request: Request,
}

impl EgressPermit {
    /// The request this permit authorizes, for the audit record.
    pub fn request(&self) -> &Request {
        &self.request
    }
}

/// The one gate. A request is granted only when every one of its ranges lies
/// inside a permitted range, its rate and deadline are within budget, the token
/// has not expired, and the nonce matches. Total: every input yields a decision.
pub fn authorize(
    token: &ScopeToken,
    request: &Request,
    now_s: u64,
) -> Result<EgressPermit, Denied> {
    if now_s >= token.expires_at_s {
        return Err(Denied::Expired);
    }
    if request.nonce != token.nonce {
        return Err(Denied::NonceMismatch);
    }
    if request.ranges.is_empty() {
        return Err(Denied::NoTargets);
    }
    if request.rate_pps > token.rate_pps {
        return Err(Denied::RateExceeded {
            requested: request.rate_pps,
            ceiling: token.rate_pps,
        });
    }
    if request.deadline_s > token.deadline_s {
        return Err(Denied::DeadlineExceeded {
            requested: request.deadline_s,
            ceiling: token.deadline_s,
        });
    }
    for range in &request.ranges {
        if !token.ranges.iter().any(|granted| range.within(granted)) {
            return Err(Denied::OutOfScope { range: *range });
        }
    }
    Ok(EgressPermit {
        request: request.clone(),
    })
}

/// Resolve the request from an emitting tool's *actual* arguments. Reads the
/// targets from `ranges`/`targets` (an array of CIDR/range/address strings),
/// the rate from `rate`/`rate_pps`, the deadline from `deadline_s`/`deadline`,
/// and the `nonce`. Fail-closed: a target that will not parse is an error, so an
/// emit never proceeds on a silently empty scope.
pub fn resolve_request(args: &Value) -> Result<Request, String> {
    let targets = args
        .get("ranges")
        .or_else(|| args.get("targets"))
        .and_then(Value::as_array)
        .ok_or("no `ranges`/`targets` array in the emit arguments")?;
    let mut ranges = Vec::with_capacity(targets.len());
    for target in targets {
        let text = target.as_str().ok_or("a target is not a string")?;
        ranges.push(Ipv4Range::parse(text)?);
    }
    let rate_pps = args
        .get("rate")
        .or_else(|| args.get("rate_pps"))
        .and_then(Value::as_u64)
        .ok_or("no `rate` in the emit arguments")?;
    let deadline_s = args
        .get("deadline_s")
        .or_else(|| args.get("deadline"))
        .and_then(Value::as_u64)
        .ok_or("no `deadline_s` in the emit arguments")?;
    let nonce = args
        .get("nonce")
        .and_then(Value::as_str)
        .ok_or("no `nonce` in the emit arguments")?
        .to_string();
    Ok(Request {
        ranges,
        rate_pps,
        deadline_s,
        nonce,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn token() -> ScopeToken {
        ScopeToken {
            // 192.0.2.0/24 and 198.51.100.128/25 (TEST-NET-2/3).
            ranges: vec![
                Ipv4Range::parse("192.0.2.0/24").unwrap(),
                Ipv4Range::parse("198.51.100.128/25").unwrap(),
            ],
            rate_pps: 1000,
            deadline_s: 60,
            expires_at_s: 1_000,
            nonce: "n-1".into(),
        }
    }

    fn request() -> Request {
        Request {
            ranges: vec![Ipv4Range::parse("192.0.2.0/25").unwrap()],
            rate_pps: 500,
            deadline_s: 30,
            nonce: "n-1".into(),
        }
    }

    #[test]
    fn parses_cidr_range_and_single() {
        assert_eq!(
            Ipv4Range::parse("192.0.2.0/24").unwrap(),
            Ipv4Range {
                start: 0xC000_0200,
                end: 0xC000_02FF
            }
        );
        assert_eq!(
            Ipv4Range::parse(" 10.0.0.1 - 10.0.0.3 ").unwrap(),
            Ipv4Range {
                start: 0x0A00_0001,
                end: 0x0A00_0003
            }
        );
        let one = Ipv4Range::parse("203.0.113.7").unwrap();
        assert_eq!(
            one,
            Ipv4Range {
                start: 0xCB00_7107,
                end: 0xCB00_7107
            }
        );
        // /0 is the whole space; /32 is a single host.
        assert_eq!(
            Ipv4Range::parse("0.0.0.0/0").unwrap(),
            Ipv4Range {
                start: 0,
                end: u32::MAX
            }
        );
        let host = Ipv4Range::parse("1.2.3.4/32").unwrap();
        assert_eq!(host.start, host.end);
    }

    #[test]
    fn rejects_malformed_targets() {
        for bad in [
            "192.0.2.0/33",
            "192.0.2.0/x",
            "1.2.3",
            "1.2.3.4.5",
            "999.0.0.1",
            "ten.0.0.1",
            "10.0.0.9-10.0.0.1",
        ] {
            assert!(Ipv4Range::parse(bad).is_err(), "{bad} should not parse");
        }
    }

    #[test]
    fn names_the_egress_tools_only() {
        assert!(is_egress_tool("masscan_scan_start"));
        assert!(is_egress_tool("masscan_scan_run"));
        assert!(is_egress_tool("masscan_scan_resume"));
        assert!(!is_egress_tool("masscan_scan_plan"));
        assert!(!is_egress_tool("masscan_jobs_events"));
    }

    #[test]
    fn grants_a_contained_in_budget_request() {
        let permit = authorize(&token(), &request(), 0).unwrap();
        assert_eq!(permit.request(), &request());
    }

    #[test]
    fn refuses_each_way_a_request_can_be_out_of_bounds() {
        let t = token();
        assert_eq!(authorize(&t, &request(), 1_000), Err(Denied::Expired));
        assert_eq!(authorize(&t, &request(), 1_001), Err(Denied::Expired));
        let mut wrong_nonce = request();
        wrong_nonce.nonce = "n-2".into();
        assert_eq!(authorize(&t, &wrong_nonce, 0), Err(Denied::NonceMismatch));
        let mut empty = request();
        empty.ranges.clear();
        assert_eq!(authorize(&t, &empty, 0), Err(Denied::NoTargets));
        let mut fast = request();
        fast.rate_pps = 2000;
        assert_eq!(
            authorize(&t, &fast, 0),
            Err(Denied::RateExceeded {
                requested: 2000,
                ceiling: 1000
            })
        );
        let mut slow = request();
        slow.deadline_s = 120;
        assert_eq!(
            authorize(&t, &slow, 0),
            Err(Denied::DeadlineExceeded {
                requested: 120,
                ceiling: 60
            })
        );
        let mut outside = request();
        let stray = Ipv4Range::parse("203.0.113.0/24").unwrap();
        outside.ranges.push(stray);
        assert_eq!(
            authorize(&t, &outside, 0),
            Err(Denied::OutOfScope { range: stray })
        );
    }

    #[test]
    fn resolves_a_request_from_tool_arguments() {
        let args = json!({
            "ranges": ["192.0.2.0/25", "198.51.100.200"],
            "rate": 500,
            "deadline_s": 30,
            "nonce": "n-1"
        });
        let resolved = resolve_request(&args).unwrap();
        assert_eq!(resolved.ranges.len(), 2);
        assert_eq!(resolved.rate_pps, 500);
        assert_eq!(resolved.deadline_s, 30);
        assert_eq!(resolved.nonce, "n-1");
        // The aliases are accepted too.
        let aliased =
            json!({ "targets": ["10.0.0.0/8"], "rate_pps": 1, "deadline": 1, "nonce": "x" });
        assert_eq!(resolve_request(&aliased).unwrap().rate_pps, 1);
    }

    #[test]
    fn resolution_fails_closed() {
        for bad in [
            json!({ "rate": 1, "deadline_s": 1, "nonce": "x" }),
            json!({ "ranges": [1], "rate": 1, "deadline_s": 1, "nonce": "x" }),
            json!({ "ranges": ["bad"], "rate": 1, "deadline_s": 1, "nonce": "x" }),
            json!({ "ranges": ["10.0.0.0/8"], "deadline_s": 1, "nonce": "x" }),
            json!({ "ranges": ["10.0.0.0/8"], "rate": 1, "nonce": "x" }),
            json!({ "ranges": ["10.0.0.0/8"], "rate": 1, "deadline_s": 1 }),
        ] {
            assert!(resolve_request(&bad).is_err(), "{bad} should not resolve");
        }
    }

    #[test]
    fn denied_messages_name_the_cause() {
        let stray = Ipv4Range { start: 1, end: 2 };
        for (d, needle) in [
            (Denied::Expired, "expired"),
            (Denied::NonceMismatch, "different request"),
            (
                Denied::OutOfScope { range: stray },
                "outside the granted scope",
            ),
            (
                Denied::RateExceeded {
                    requested: 9,
                    ceiling: 1,
                },
                "over the ceiling",
            ),
            (
                Denied::DeadlineExceeded {
                    requested: 9,
                    ceiling: 1,
                },
                "over the ceiling",
            ),
            (Denied::NoTargets, "no target"),
        ] {
            assert!(d.to_string().contains(needle), "{d:?} -> {}", d);
        }
    }
}
