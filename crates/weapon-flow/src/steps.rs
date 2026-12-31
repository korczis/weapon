//! Which hosts one step of a flow hands to the next.
//!
//! What a scanner found is untrusted. It may name any host, any number of times, so a finding opens
//! nothing here: it picks a host among those that were asked for. `lean/Weapon/Flow.lean` proves for
//! every history that a batch stays inside the targets and outside the exclusions, that no host is
//! taken twice and that none is forgotten.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;

use weapon_core::Ipv4Range;

/// The hosts of one step.
#[derive(Debug)]
pub struct Line {
    targets: Vec<Ipv4Range>,
    excluded: Vec<Ipv4Range>,
    known: BTreeSet<u32>,
    waiting: Vec<u32>,
}

/// Whether a host was asked for and is not excluded.
pub(crate) fn allowed(targets: &[Ipv4Range], excluded: &[Ipv4Range], host: Ipv4Addr) -> bool {
    let host = u32::from(host);
    among(targets, host) && !among(excluded, host)
}

fn among(ranges: &[Ipv4Range], host: u32) -> bool {
    ranges.iter().any(|r| r.start <= host && host <= r.end)
}

impl Line {
    pub fn new(targets: Vec<Ipv4Range>, excluded: Vec<Ipv4Range>) -> Self {
        Self {
            targets,
            excluded,
            known: BTreeSet::new(),
            waiting: Vec::new(),
        }
    }

    /// The step before found a host. False when it was known, or was not asked for.
    pub fn found(&mut self, host: Ipv4Addr) -> bool {
        let allowed = allowed(&self.targets, &self.excluded, host);
        let host = u32::from(host);
        let new = allowed && self.known.insert(host);
        if new {
            self.waiting.push(host);
        }
        new
    }

    /// The hosts of the next job, those that waited longest and at most so many of them. Neighbours
    /// are told as one range. Nothing when none waits.
    pub fn next(&mut self, most: usize) -> Vec<Ipv4Range> {
        let mut hosts: Vec<_> = self.waiting.drain(..most.min(self.waiting.len())).collect();
        hosts.sort_unstable();
        let mut ranges: Vec<Ipv4Range> = Vec::new();
        for host in hosts {
            match ranges.last_mut() {
                Some(last) if last.end + 1 == host => last.end = host,
                _ => ranges.push(Ipv4Range {
                    start: host,
                    end: host,
                }),
            }
        }
        ranges
    }

    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    pub fn known(&self) -> usize {
        self.known.len()
    }
}

/// The rate of each step, so that all of them together stay inside the rate that was asked for.
pub fn share(rate: u64, steps: usize) -> Result<u64, String> {
    match rate.checked_div(steps as u64) {
        None => Err("a flow without steps does nothing".into()),
        // To a scanner it could mean that there is no limit.
        Some(0) => Err(format!(
            "a rate of {rate} is too low for {steps} steps, each needs at least 1"
        )),
        Some(share) => Ok(share),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    fn ranges(texts: &[&str]) -> Vec<Ipv4Range> {
        texts.iter().map(|t| Ipv4Range::parse(t).unwrap()).collect()
    }

    fn ip(last: u32) -> Ipv4Addr {
        (0xC000_0200 + last).into()
    }

    #[test]
    fn neighbours_are_one_range_and_the_rest_waits() {
        let mut line = Line::new(ranges(&["192.0.2.0/24"]), Vec::new());
        assert!(line.next(9).is_empty());
        for host in [3, 1, 2, 9, 1] {
            line.found(ip(host));
        }
        assert_eq!((line.known(), line.waiting()), (4, 4));
        assert!(line.next(0).is_empty());
        assert_eq!(line.next(3), ranges(&["192.0.2.1-192.0.2.3"]));
        assert!(line.found(ip(10)) && !line.found(ip(3)));
        assert_eq!(line.next(9), ranges(&["192.0.2.9-192.0.2.10"]));
        assert_eq!((line.known(), line.waiting()), (5, 0));
    }

    #[test]
    fn the_ends_of_the_address_space_are_hosts_like_any_other() {
        let mut line = Line::new(ranges(&["0.0.0.0/0"]), Vec::new());
        for host in [u32::MAX, 0, u32::MAX - 1] {
            assert!(line.found(host.into()));
        }
        let wanted = ranges(&["0.0.0.0", "255.255.255.254-255.255.255.255"]);
        assert_eq!(line.next(3), wanted);
    }

    /// The statements of `batch_stays_inside`, `no_host_twice` and `none_forgotten`, on random
    /// histories.
    #[test]
    fn every_history_keeps_what_is_proven() {
        let mut seed = 7u64;
        let mut random = |below: u32| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as u32 % below
        };
        for _ in 0..500 {
            let targets = ranges(&["192.0.2.8/29", "192.0.2.32-192.0.2.40"]);
            let excluded = ranges(&["192.0.2.10", "192.0.2.36/30"]);
            let allowed = |host: u32| among(&targets, host) && !among(&excluded, host);
            let mut line = Line::new(targets.clone(), excluded.clone());
            let (mut taken, mut wanted) = (Vec::new(), BTreeSet::new());
            let hosts = |batch: Vec<Ipv4Range>| batch.into_iter().flat_map(|r| r.start..=r.end);
            for _ in 0..random(120) {
                match random(4) {
                    0 => {
                        let most = random(5) as usize;
                        let batch: Vec<_> = hosts(line.next(most)).collect();
                        assert!(batch.len() <= most);
                        taken.extend(batch);
                    }
                    _ => {
                        let host = u32::from(ip(random(48)));
                        assert_eq!(
                            line.found(host.into()),
                            allowed(host) && wanted.insert(host)
                        );
                    }
                }
            }
            taken.extend(hosts(line.next(usize::MAX)));
            assert!(taken.iter().all(|host| allowed(*host)));
            let once: BTreeSet<_> = taken.iter().copied().collect();
            assert_eq!(once.len(), taken.len());
            assert_eq!(once, wanted);
        }
    }

    /// The histories of `lean/Check.lean` end as its model says.
    #[test]
    fn a_history_ends_as_in_the_model() {
        let all = include_str!("../../../tests/proof-cases.json");
        let all: Value = serde_json::from_str(all).unwrap();
        for case in all["flow"].as_array().unwrap() {
            let given = |name: &str| -> Vec<Ipv4Range> {
                let all: Vec<(u32, u32)> =
                    serde_json::from_value(case["in"][name].clone()).unwrap();
                all.into_iter()
                    .map(|(start, end)| Ipv4Range { start, end })
                    .collect()
            };
            let mut line = Line::new(given("of"), given("without"));
            let mut begun: Vec<Vec<u32>> = Vec::new();
            for one in case["in"]["all"].as_array().unwrap() {
                match one.as_u64() {
                    Some(host) => drop(line.found((host as u32).into())),
                    None => {
                        let batch = line.next(one[0].as_u64().unwrap() as usize);
                        let batch: Vec<u32> = batch.iter().flat_map(|r| r.start..=r.end).collect();
                        begun.extend((!batch.is_empty()).then_some(batch));
                    }
                }
            }
            let ended = json!({ "begun": begun, "waiting": line.waiting(), "known": line.known() });
            assert_eq!(ended, case["out"], "{case}");
        }
    }

    #[test]
    fn the_shares_stay_inside_the_rate_and_are_never_zero() {
        for rate in 0..50 {
            for steps in 1..8 {
                match share(rate, steps) {
                    Ok(share) => assert!(share > 0 && share * steps as u64 <= rate),
                    Err(why) => assert!(rate < steps as u64 && why.contains("too low"), "{why}"),
                }
            }
        }
        assert!(share(9, 0).unwrap_err().contains("without steps"));
    }
}
