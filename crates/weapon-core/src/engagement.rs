//! The engagement: the written authorization of a test, as a file the code can check.
//!
//! It is the only source of permission to emit. The operator writes it and the configuration
//! names it; no request can carry one, so no caller can authorise itself. [`Engagement::permit`]
//! judges one [`Action`] and gives a [`Permit`], which cannot be built elsewhere, cannot be
//! copied and is spent by one run. The decision on ranges, rate, duration and expiry is
//! [`crate::egress::authorize`], proven on a model in `lean/Weapon/Egress.lean`.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::Path;

use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

use crate::egress::{authorize, Denied, EgressPermit, Ipv4Range, Request, ScopeToken};

/// What the client agreed to. An unknown field is an error: a misspelt limit is no limit.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Engagement {
    /// Where the signed authorization is. It is written into every audit line.
    pub reference: String,
    /// IPv4 networks, ranges and addresses that may be scanned.
    pub targets: Vec<String>,
    /// Addresses inside them that may not.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Ports that may be probed: `80,443,8000-8099,U:53`.
    pub ports: String,
    /// Packets per second.
    pub rate: u64,
    /// The longest one run may last.
    pub seconds: u64,
    /// The end of the engagement, RFC 3339. A run may not outlast it.
    pub expires: DateTime<Utc>,
}

/// One scan, as it is asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub targets: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    pub ports: String,
    pub rate: u64,
    pub seconds: u64,
    /// Do everything except transmit.
    #[serde(default)]
    pub offline: bool,
}

/// What a scanner says it would do, or does.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Planned {
    pub ranges: Vec<String>,
    pub ports: String,
    pub rate: f64,
    /// Whether it will send anything.
    pub transmits: bool,
    pub fingerprint: String,
    /// What each scanner does, when this one hands the work to others.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<PlannedStep>,
}

/// The part of one scanner in a plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedStep {
    pub scanner: String,
    pub ports: String,
    /// The most that a job of it gets.
    pub rate: f64,
    /// The least that a job of it gets, when the rates are decided at each start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<f64>,
}

impl Planned {
    /// Whether a job that names this plan is the one that was planned. It need not repeat the steps.
    pub(crate) fn is(&self, planned: &Planned) -> bool {
        let steps = match self.steps.is_empty() {
            true => planned.steps.clone(),
            false => self.steps.clone(),
        };
        Planned {
            steps,
            ..self.clone()
        } == *planned
    }
}

/// The right to run one action once. Only [`Engagement::permit`] makes one, and a scan spends it:
///
/// ```no_run
/// use weapon_core::{engagement::Permit, remote::Hub};
/// fn scan(hub: &mut Hub, permit: Permit) {
///     let _ = hub.scan("masscan", permit);
/// }
/// ```
///
/// Neither a second scan with it, nor a copy, nor a home-made one compiles:
///
/// ```compile_fail,E0382
/// use weapon_core::{engagement::Permit, remote::Hub};
/// fn scan(hub: &mut Hub, permit: Permit) {
///     let _ = hub.scan("masscan", permit);
///     let _ = hub.scan("masscan", permit);
/// }
/// ```
///
/// ```compile_fail,E0277
/// use weapon_core::engagement::Permit;
/// fn copy(permit: &Permit) -> Permit {
///     Permit::clone(permit)
/// }
/// ```
///
/// ```compile_fail,E0451
/// use weapon_core::engagement::{Action, Permit};
/// fn own(action: Action, other: Permit) -> Permit {
///     Permit { action, ..other }
/// }
/// ```
#[derive(Debug)]
pub struct Permit {
    reference: String,
    action: Action,
    scope: EgressPermit,
    ports: Vec<Ports>,
    exclude: Vec<Ipv4Range>,
    expires: DateTime<Utc>,
}

/// The ports that a run was asked to look at. It gives no right to run.
#[derive(Debug, Clone)]
pub struct Looks(Vec<Ports>);

impl Looks {
    /// The first port of a range that is none of them. A protocol that is not told may be any.
    pub fn beyond(&self, proto: Option<&str>, (low, high): (u64, u64)) -> Option<u64> {
        let of_this = |kind: &char| {
            let name = match kind {
                'U' => "udp",
                'S' => "sctp",
                _ => "tcp",
            };
            proto.is_none_or(|proto| proto == name)
        };
        let mut port = low;
        // From one range to the next, since a stranger can tell of many ports.
        while port <= high {
            let here = |(kind, from, to): &&Ports| {
                of_this(kind) && u64::from(*from) <= port && port <= u64::from(*to)
            };
            match self.0.iter().filter(here).map(|(_, _, to)| *to).max() {
                Some(to) => port = u64::from(to) + 1,
                None => return Some(port),
            }
        }
        None
    }
}

/// A closed range of ports of one protocol.
type Ports = (char, u32, u32);

fn ports(text: &str) -> Result<Vec<Ports>, String> {
    let one = |item: &str| {
        let (kind, range) = item.split_once(':').unwrap_or(("T", item));
        let (low, high) = range.split_once('-').unwrap_or((range, range));
        let port = |n: &str| n.parse::<u16>().ok().map(u32::from);
        match (kind, port(low), port(high)) {
            ("T" | "U" | "S", Some(low), Some(high)) if low <= high => {
                Ok((kind.as_bytes()[0] as char, low, high))
            }
            _ => Err(format!("`{item}` is not a port or a range of ports")),
        }
    };
    text.split(',').map(|item| one(item.trim())).collect()
}

/// Neighbouring and overlapping ranges as one, so that a split never looks like a gap.
fn merged<K: Ord + Copy>(mut ranges: Vec<(K, u32, u32)>) -> Vec<(K, u32, u32)> {
    ranges.sort_unstable();
    let mut out: Vec<(K, u32, u32)> = Vec::new();
    for (kind, low, high) in ranges {
        match out.last_mut() {
            Some(last) if last.0 == kind && low <= last.2.saturating_add(1) => {
                last.2 = last.2.max(high);
            }
            _ => out.push((kind, low, high)),
        }
    }
    out
}

fn inside<K: Ord + Copy>(inner: &[(K, u32, u32)], outer: &[(K, u32, u32)]) -> bool {
    inner.iter().all(|i| {
        let holds = |o: &(K, u32, u32)| o.0 == i.0 && o.1 <= i.1 && i.2 <= o.2;
        outer.iter().any(holds)
    })
}

fn ranges(texts: &[String]) -> Result<Vec<Ipv4Range>, String> {
    let parsed: Result<Vec<_>, _> = texts.iter().map(|t| Ipv4Range::parse(t)).collect();
    let flat = parsed?.iter().map(|r| ((), r.start, r.end)).collect();
    let whole = merged(flat).into_iter();
    Ok(whole
        .map(|((), start, end)| Ipv4Range { start, end })
        .collect())
}

/// A name for one run, so that a server can tell a repeated request from a new one.
fn nonce() -> String {
    let word = || RandomState::new().build_hasher().finish();
    format!("weapon-{:016x}{:016x}", word(), word())
}

impl Engagement {
    pub fn load(path: &Path) -> Result<Self, String> {
        if path.as_os_str().is_empty() {
            return Err("no engagement is configured, so no scan and no active program of the arsenal may start; copy engagement.example.toml, write what was agreed, and name the file as `engagement` in the configuration".into());
        }
        let named = |e: String| format!("engagement {}: {e}", path.display());
        let text = std::fs::read_to_string(path).map_err(|e| named(e.to_string()))?;
        toml::from_str(&text).map_err(|e| named(e.to_string()))
    }

    /// Whether its ranges and ports can be read. That permits nothing: `permit` judges every action.
    pub fn readable(&self) -> Result<(), String> {
        ports(&self.ports)?;
        ranges(&self.targets)?;
        ranges(&self.exclude).map(|_| ())
    }

    /// Why nothing starts after its end. The file is not named: a caller of the server may read this.
    fn ended(&self) -> String {
        format!(
            "{}: it ended {}; when the client agrees to a new end, write it as `expires`",
            Denied::Expired,
            self.expires
        )
    }

    /// The same with the file, for the operator at the command line. None while it is in force, and
    /// for another refusal.
    pub fn ended_in(path: &Path, why: &str) -> Option<String> {
        let same = |e: &Self| why == e.ended();
        let ended = Self::load(path).ok().filter(same);
        ended.map(|_| format!("{why}; the file is {}", path.display()))
    }

    /// Whether the file names an engagement that can be read and is not over. It permits nothing.
    pub fn usable(path: &Path, now: DateTime<Utc>) -> Result<(), String> {
        let read = Self::load(path).and_then(|e| e.readable().map(|()| e));
        match read? {
            e if e.expires <= now => Err(format!("it ended {}", e.expires)),
            _ => Ok(()),
        }
    }

    /// Judge one action. Every limit of the engagement is asked before anything is sent.
    pub fn permit(&self, action: Action, now: DateTime<Utc>) -> Result<Permit, String> {
        let asked = ports(&action.ports)?;
        if !inside(&merged(asked.clone()), &merged(ports(&self.ports)?)) {
            let (asked, granted) = (&action.ports, &self.ports);
            return Err(format!("ports {asked} are not all within {granted}"));
        }
        let nonce = nonce();
        let second = |t: DateTime<Utc>| u64::try_from(t.timestamp()).unwrap_or(0);
        let token = ScopeToken {
            ranges: ranges(&self.targets)?,
            rate_pps: self.rate,
            deadline_s: self.seconds,
            expires_at_s: second(self.expires),
            nonce: nonce.clone(),
        };
        let request = Request {
            ranges: ranges(&action.targets)?,
            rate_pps: action.rate,
            deadline_s: action.seconds,
            nonce,
        };
        let scope = authorize(&token, &request, second(now)).map_err(|e| match e {
            Denied::Expired => self.ended(),
            other => other.to_string(),
        })?;
        let mut excluded = self.exclude.clone();
        // A flow was given those of the engagement already.
        let more = action.exclude.iter().filter(|e| !self.exclude.contains(e));
        excluded.extend(more.cloned());
        let permit = Permit {
            reference: self.reference.clone(),
            exclude: ranges(&excluded)?,
            action: Action {
                exclude: excluded,
                ..action
            },
            scope,
            ports: merged(asked),
            expires: self.expires,
        };
        permit.in_time(now)?;
        Ok(permit)
    }
}

impl Permit {
    pub fn action(&self) -> &Action {
        &self.action
    }

    pub fn reference(&self) -> &str {
        &self.reference
    }

    /// The addresses that were asked for, and those among them that stay out.
    pub fn addresses(&self) -> (&[Ipv4Range], &[Ipv4Range]) {
        (&self.scope.request().ranges, &self.exclude)
    }

    /// How many ports of one host the run looks at.
    pub fn ports_of_a_host(&self) -> u64 {
        self.ports
            .iter()
            .map(|(_, low, high)| u64::from(high - low) + 1)
            .sum()
    }

    /// The ports the run was asked to look at.
    pub fn looks(&self) -> Looks {
        Looks(self.ports.clone())
    }

    /// The run's own name.
    pub fn key(&self) -> &str {
        &self.scope.request().nonce
    }

    /// Whether a run started now would end before the engagement does.
    pub fn in_time(&self, now: DateTime<Utc>) -> Result<(), String> {
        let length = i64::try_from(self.action.seconds).ok();
        let end = length
            .and_then(TimeDelta::try_seconds)
            .and_then(|s| now.checked_add_signed(s));
        match end {
            Some(end) if end <= self.expires => Ok(()),
            _ => Err(format!(
                "the run could outlast the engagement, which ends {}",
                self.expires
            )),
        }
    }

    /// Whether what the scanner says it will do is what was permitted. The scanner's own words
    /// are read, so a target that is understood differently there is found here.
    pub fn covers(&self, plan: &Planned) -> Result<(), String> {
        if self.action.offline && plan.transmits {
            return Err("the scanner would transmit, and `offline` was asked for".into());
        }
        let scope = &self.scope.request().ranges;
        let planned = ranges(&plan.ranges)?;
        let flat =
            |all: &[Ipv4Range]| -> Vec<_> { all.iter().map(|r| ((), r.start, r.end)).collect() };
        if planned.is_empty() {
            return Err("the scanner plans no target".into());
        }
        if !inside(&flat(&planned), &flat(scope)) {
            return Err(format!(
                "the scanner plans {:?}, more than was asked for",
                plan.ranges
            ));
        }
        let meets = |a: &Ipv4Range, b: &Ipv4Range| a.start <= b.end && b.start <= a.end;
        if planned
            .iter()
            .any(|p| self.exclude.iter().any(|e| meets(p, e)))
        {
            return Err("the scanner plans an excluded address".into());
        }
        if !inside(&merged(ports(&plan.ports)?), &self.ports) {
            return Err(format!(
                "the scanner plans ports {}, more than was asked for",
                plan.ports
            ));
        }
        // A rate that is no number compares as false and is refused.
        if plan.rate > 0.0 && plan.rate <= self.action.rate as f64 {
            Ok(())
        } else {
            Err(format!("the scanner plans a rate of {}", plan.rate))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn engagement() -> Engagement {
        toml::from_str(
            r#"
            reference = "letter 7"
            targets = ["192.0.2.0/25", "192.0.2.128/25"]
            exclude = ["192.0.2.1"]
            ports = "80,443,8000-8099,U:53"
            rate = 100
            seconds = 60
            expires = "2030-01-02T00:00:00Z"
            "#,
        )
        .unwrap()
    }

    fn action() -> Action {
        Action {
            targets: vec!["192.0.2.0/24".into()],
            exclude: vec!["192.0.2.8/29".into()],
            ports: "443,80".into(),
            rate: 100,
            seconds: 60,
            offline: false,
        }
    }

    const NOW: &str = "2030-01-01T00:00:00Z";

    fn refused(change: impl Fn(&mut Action)) -> String {
        let mut asked = action();
        change(&mut asked);
        engagement().permit(asked, at(NOW)).unwrap_err()
    }

    #[test]
    fn an_action_inside_is_permitted_with_every_exclusion() {
        let permit = engagement().permit(action(), at(NOW)).unwrap();
        // Two neighbouring networks of the grant hold a target that spans both.
        assert_eq!(permit.action().exclude, ["192.0.2.1", "192.0.2.8/29"]);
        assert_eq!(permit.reference(), "letter 7");
        let other = engagement().permit(action(), at(NOW)).unwrap();
        assert_ne!(permit.key(), other.key());
    }

    #[test]
    fn every_limit_is_asked() {
        for (said, wanted) in [
            (
                refused(|a| a.targets.push("198.51.100.1".into())),
                "outside",
            ),
            (refused(|a| a.targets.clear()), "no target"),
            (
                refused(|a| a.targets = vec!["2001:db8::1".into()]),
                "not a dotted-quad",
            ),
            (refused(|a| a.exclude = vec!["x".into()]), "not a dotted"),
            (refused(|a| a.ports = "22".into()), "not all within"),
            (refused(|a| a.ports = "53".into()), "not all within"),
            (refused(|a| a.ports = "7999-8001".into()), "not all within"),
            (refused(|a| a.ports = "9-1".into()), "not a port"),
            (refused(|a| a.ports = "I:1".into()), "not a port"),
            (refused(|a| a.ports = String::new()), "not a port"),
            (refused(|a| a.rate = 101), "rate"),
            (refused(|a| a.seconds = 61), "deadline"),
        ] {
            assert!(said.contains(wanted), "{said} / {wanted}");
        }
        assert_eq!(
            engagement()
                .permit(action(), at("2030-01-02T00:00:00Z"))
                .unwrap_err(),
            "the engagement has expired: it ended 2030-01-02 00:00:00 UTC; when the client agrees to a new end, write it as `expires`"
        );
        assert!(engagement()
            .permit(action(), at("2030-01-01T23:59:01Z"))
            .unwrap_err()
            .contains("outlast"));
    }

    #[test]
    fn a_length_no_clock_can_hold_is_refused() {
        let mut wide = engagement();
        wide.seconds = u64::MAX;
        for seconds in [u64::MAX, i64::MAX as u64, 9_000_000_000_000] {
            let asked = Action {
                seconds,
                ..action()
            };
            assert!(wide.permit(asked, at(NOW)).unwrap_err().contains("outlast"));
        }
    }

    #[test]
    fn a_plan_is_judged_by_what_the_scanner_says() {
        let permit = engagement().permit(action(), at(NOW)).unwrap();
        let plan = |ranges: &[&str], ports: &str, rate: f64| Planned {
            ranges: ranges.iter().map(|r| r.to_string()).collect(),
            ports: ports.into(),
            rate,
            transmits: true,
            fingerprint: "f".into(),
            steps: vec![],
        };
        let good = ["192.0.2.2-192.0.2.7", "192.0.2.16/28"];
        permit.covers(&plan(&good, "80,443", 100.0)).unwrap();
        let quiet = Action {
            offline: true,
            ..action()
        };
        let quiet = engagement().permit(quiet, at(NOW)).unwrap();
        let mut said = plan(&good, "80,443", 100.0);
        assert!(quiet.covers(&said).unwrap_err().contains("would transmit"));
        said.transmits = false;
        quiet.covers(&said).unwrap();
        for (plan, wanted) in [
            (plan(&[], "80", 1.0), "no target"),
            (plan(&["192.0.2.0/23"], "80", 1.0), "more than was asked"),
            (plan(&["192.0.2.1"], "80", 1.0), "excluded"),
            (plan(&["192.0.2.12"], "80", 1.0), "excluded"),
            (plan(&good, "80,U:53", 1.0), "ports"),
            (plan(&good, "80", 100.5), "rate"),
            (plan(&good, "80", 0.0), "rate"),
            (plan(&good, "80", f64::NAN), "rate"),
            (plan(&["::1"], "80", 1.0), "dotted"),
            (plan(&good, "", 1.0), "not a port"),
        ] {
            let said = permit.covers(&plan).unwrap_err();
            assert!(said.contains(wanted), "{said} / {wanted}");
        }
    }

    #[test]
    fn the_file_is_read_strictly() {
        assert!(Engagement::load(Path::new(""))
            .unwrap_err()
            .contains("no engagement"));
        assert!(Engagement::load(Path::new("/nowhere/e.toml"))
            .unwrap_err()
            .contains("/nowhere/e.toml"));
        let path = std::env::temp_dir().join(format!("weapon-eng-{}.toml", std::process::id()));
        std::fs::write(&path, "reference = 'x'\nrates = 5\n").unwrap();
        assert!(Engagement::load(&path)
            .unwrap_err()
            .contains("unknown field"));
        std::fs::remove_file(path).unwrap();
    }

    /// A reader copies the example and tries the first scan, so it has to be in force for a while yet.
    #[test]
    fn the_example_does_not_end_soon() {
        let example = concat!(env!("CARGO_MANIFEST_DIR"), "/../../engagement.example.toml");
        let expires = Engagement::load(Path::new(example)).unwrap().expires;
        let left = expires - Utc::now();
        // When this fails, write a later `expires` into engagement.example.toml.
        assert!(left > TimeDelta::days(90), "the example ends {expires}");
    }

    #[test]
    fn only_the_command_line_hears_which_file_has_ended() {
        let path = std::env::temp_dir().join(format!("weapon-ended-{}.toml", std::process::id()));
        std::fs::write(&path, toml::to_string(&engagement()).unwrap()).unwrap();
        let ended = engagement()
            .permit(action(), at("2031-01-01T00:00:00Z"))
            .unwrap_err();
        assert!(!ended.contains(".toml"), "{ended}");
        assert_eq!(
            Engagement::ended_in(&path, &ended),
            Some(format!("{ended}; the file is {}", path.display()))
        );
        assert_eq!(Engagement::ended_in(&path, "another reason"), None);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(Engagement::ended_in(&path, &ended), None);
    }

    #[test]
    fn a_run_looks_only_at_the_ports_it_was_asked_for() {
        let looks = Looks(ports("80-81,82-90,U:53,S:9").unwrap());
        for (proto, ports, beyond) in [
            (Some("tcp"), (80, 80), None),
            (Some("tcp"), (80, 90), None),
            (Some("tcp"), (81, 65535), Some(91)),
            (Some("tcp"), (79, 80), Some(79)),
            (Some("tcp"), (53, 53), Some(53)),
            (Some("tcp"), (70000, 70000), Some(70000)),
            (Some("udp"), (53, 53), None),
            (Some("sctp"), (9, 9), None),
            (None, (9, 9), None),
            (None, (10, 10), Some(10)),
        ] {
            assert_eq!(looks.beyond(proto, ports), beyond, "{proto:?} {ports:?}");
        }
    }
}
