//! Which hosts one step of a flow hands to the next, how much one job takes, and at which rate.
//!
//! What a scanner found is untrusted. It may name any host, any number of times, so a finding opens
//! nothing here: it picks a host among those that were asked for. `lean/Weapon/Flow.lean` proves for
//! every history that a batch stays inside the targets and outside the exclusions, that no host is
//! taken twice and that none is forgotten.
//!
//! The rate of a job cannot change while it runs, so it is decided at each start, by [`lent`]. The same
//! file proves that the open jobs together never get more than the rate that was asked for. So that a
//! later step gets its turn, a job takes about a minute of work, [`slice`], for as long as another step
//! may still need the rate.

use std::collections::{BTreeSet, VecDeque};
use std::net::Ipv4Addr;

use weapon_arsenal::target::{without, MOST};
use weapon_core::Ipv4Range;

/// The seconds of work in a slice. A scanner such as masscan waits some ten seconds at the end of each
/// job for late answers, so shorter slices would waste more of the time.
pub const SLICE: u64 = 60;

/// The addresses that the first step has not been given yet.
#[derive(Debug, Default)]
pub struct Ahead(VecDeque<Ipv4Range>);

fn size(range: &Ipv4Range) -> u64 {
    u64::from(range.end - range.start) + 1
}

impl Ahead {
    /// The targets without the excluded addresses. The targets of a permit do not overlap.
    pub fn new(targets: &[Ipv4Range], excluded: &[Ipv4Range]) -> Self {
        Self(without(targets, excluded).into())
    }

    /// The addresses of the next job, the first of those that are left and at most so many. A program
    /// takes no more ranges on its command line than [`MOST`].
    pub fn next(&mut self, mut most: u64) -> Vec<Ipv4Range> {
        let mut out = Vec::new();
        while most > 0 && out.len() < MOST {
            let Some(range) = self.0.pop_front() else {
                break;
            };
            let end = u64::from(range.start)
                .saturating_add(most - 1)
                .min(range.end.into()) as u32;
            let piece = Ipv4Range { end, ..range };
            if end < range.end {
                let start = end + 1;
                self.0.push_front(Ipv4Range { start, ..range });
            }
            most -= size(&piece);
            out.push(piece);
        }
        out
    }

    pub fn waiting(&self) -> u64 {
        self.0.iter().map(size).sum()
    }
}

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

/// The rate of a job that starts now, for steps that each have the rate of their open job, 0 without
/// one, and whether work waits for them. It is what is free, without the shares of the other steps that
/// could start as well, and at least a share. Nothing when less than a share is free.
pub fn lent(rate: u64, steps: &[(u64, bool)]) -> Option<u64> {
    let share = share(rate, steps.len()).ok()?;
    let used: u64 = steps.iter().map(|(uses, _)| uses).sum();
    let free = rate.saturating_sub(used);
    let could = steps.iter().filter(|(uses, waits)| *uses == 0 && *waits);
    let others = (could.count() as u64).saturating_sub(1);
    (free >= share).then(|| share.max(free.saturating_sub(share * others)))
}

/// How many of the waiting hosts a job takes that looks at so many ports of each: at least a minute of
/// work at its rate. What would leave less than that is taken whole.
pub fn slice(waiting: u64, ports: u64, rate: u64) -> u64 {
    let minute = rate.saturating_mul(SLICE).div_ceil(ports.max(1)).max(1);
    if waiting / 2 < minute {
        waiting
    } else {
        minute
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
    fn the_slices_hold_every_address_once_and_no_excluded_one() {
        let all = |ranges: &[Ipv4Range]| -> Vec<u32> {
            ranges.iter().flat_map(|r| r.start..=r.end).collect()
        };
        let targets = ranges(&["192.0.2.0/25", "192.0.2.200-192.0.2.220"]);
        let excluded = ranges(&["192.0.2.9", "192.0.2.64/28", "192.0.2.215-192.0.2.255"]);
        let allowed = |host: &u32| among(&targets, *host) && !among(&excluded, *host);
        let wanted: Vec<u32> = all(&targets).into_iter().filter(allowed).collect();
        for most in 1..140 {
            let mut ahead = Ahead::new(&targets, &excluded);
            let mut taken = Vec::new();
            while ahead.waiting() > 0 {
                let left = ahead.waiting();
                let slice = all(&ahead.next(most));
                assert_eq!(slice.len() as u64, most.min(left));
                taken.extend(slice);
                assert_eq!(ahead.waiting(), (wanted.len() - taken.len()) as u64);
            }
            assert_eq!(taken, wanted);
            assert!(ahead.next(most).is_empty());
        }
        // The whole address space is in it, and no excluded range is left.
        let whole = ranges(&["0.0.0.0/0"]);
        let mut ahead = Ahead::new(&whole, &[]);
        assert_eq!(ahead.waiting(), 1 << 32);
        assert_eq!(ahead.next(u64::MAX), whole);
        assert_eq!(Ahead::new(&whole, &whole).waiting(), 0);
        // One program takes so many ranges at most.
        let odd = (0..600).map(|n| Ipv4Range {
            start: 2 * n,
            end: 2 * n,
        });
        let mut ahead = Ahead::new(&odd.collect::<Vec<_>>(), &[]);
        assert_eq!((ahead.next(600).len(), ahead.waiting()), (MOST, 344));
    }

    #[test]
    fn a_slice_is_a_minute_of_work_or_all_that_is_left() {
        for (waiting, ports, rate, wanted) in [
            (0, 2, 100, 0),
            (1, 1000, 1, 1),
            // Two slices, or one that is a little longer.
            (6000, 2, 100, 3000),
            (5999, 2, 100, 5999),
            (100, 1000, 50, 3),
            (5, 1000, 50, 5),
            // One host of all ports takes longer than that, and is not divided.
            (9, 65535, 10, 1),
            (1 << 32, 1, u64::MAX, 1 << 32),
        ] {
            assert_eq!(slice(waiting, ports, rate), wanted, "{waiting}");
            assert!(wanted == waiting || wanted * ports >= rate * SLICE);
        }
    }

    #[test]
    fn a_step_without_work_lends_its_share() {
        for (steps, wanted) in [
            (vec![(0, true), (0, false)], Some(100)),
            // Both could start, so the first of them leaves the other its share.
            (vec![(0, true), (0, true)], Some(50)),
            (vec![(50, true), (0, true)], Some(50)),
            (vec![(100, true), (0, true)], None),
            (vec![(0, true), (0, true), (0, true)], Some(34)),
            (vec![(0, true), (34, false), (0, false)], Some(66)),
            // Not enough for both that wait, and enough for one.
            (vec![(0, true), (66, false), (0, true)], Some(33)),
        ] {
            assert_eq!(lent(100, &steps), wanted, "{steps:?}");
        }
        assert_eq!(lent(1, &[(0, true), (0, false)]), None);
    }

    /// The questions of `lean/Check.lean` on rates and slices, answered as its models do.
    #[test]
    fn rates_and_slices_are_those_of_the_model() {
        let all = include_str!("../../../tests/proof-cases.json");
        let all: Value = serde_json::from_str(all).unwrap();
        for case in all["lent"].as_array().unwrap() {
            let rate = case["in"]["rate"].as_u64().unwrap();
            let many = case["in"]["steps"].as_u64().unwrap() as usize;
            let mut steps = vec![(0, false); many];
            let mut told = Vec::new();
            for one in case["in"]["all"].as_array().unwrap() {
                let (what, n): (String, usize) = serde_json::from_value(one.clone()).unwrap();
                match &*what {
                    "work" => steps[n].1 = true,
                    "rest" => steps[n].1 = false,
                    "end" => steps[n].0 = 0,
                    _ if steps[n] == (0, true) => steps[n].0 = lent(rate, &steps).unwrap_or(0),
                    _ => {}
                }
                told.push(steps.iter().map(|(uses, _)| *uses).collect::<Vec<_>>());
            }
            assert_eq!(json!(told), case["out"], "{case}");
        }
        for case in all["slices"].as_array().unwrap() {
            let given = |name: &str| -> Vec<Ipv4Range> {
                let all: Vec<(u32, u32)> =
                    serde_json::from_value(case["in"][name].clone()).unwrap();
                let all = all.into_iter();
                all.map(|(start, end)| Ipv4Range { start, end }).collect()
            };
            let mut ahead = Ahead::new(&given("of"), &given("without"));
            let ports = case["in"]["ports"].as_u64().unwrap();
            let rates = case["in"]["rates"].as_array().unwrap().iter();
            let jobs: Vec<Vec<(u32, u32)>> = rates
                .map(|rate| {
                    let most = slice(ahead.waiting(), ports, rate.as_u64().unwrap());
                    let job = ahead.next(most).into_iter();
                    job.map(|r| (r.start, r.end)).collect()
                })
                .collect();
            let told = json!({ "jobs": jobs, "waiting": ahead.waiting() });
            assert_eq!(told, case["out"], "{case}");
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
