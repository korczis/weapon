//! What keeps a reaction from running away: a bound on how deep events may cause
//! events, one firing per key, and a rate per handler.
//!
//! `lean/Weapon/Guard.lean` proves the depth and rate bounds on a model of this code.

use std::collections::{HashSet, VecDeque};

/// The keys a handler remembers. The oldest is forgotten first.
const KEYS: usize = 10_000;

/// Why a handler ran, or did not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Run,
    TooDeep,
    Duplicate,
    RateLimited,
    /// One event had already led to as many firings as it may. The reactor says so, not the guard.
    TooMany,
}

/// One handler's memory.
#[derive(Debug)]
pub struct Guard {
    max_depth: u32,
    limit: usize,
    window_ms: u64,
    recent: VecDeque<u64>,
    seen: HashSet<String>,
    order: VecDeque<String>,
    /// How many keys it no longer knows. One that comes again runs again.
    pub forgotten: usize,
}

impl Guard {
    pub fn new(max_depth: u32, limit: usize, window_ms: u64) -> Self {
        Self {
            max_depth,
            limit,
            window_ms,
            recent: VecDeque::new(),
            seen: HashSet::new(),
            order: VecDeque::new(),
            forgotten: 0,
        }
    }

    /// Decide, and remember the firing only when it runs. A rate-limited key can
    /// therefore still run later.
    pub fn admit(&mut self, depth: u32, key: Option<String>, now_ms: u64) -> Verdict {
        if depth > self.max_depth {
            return Verdict::TooDeep;
        }
        if key.as_ref().is_some_and(|k| self.seen.contains(k)) {
            return Verdict::Duplicate;
        }
        let window = self.window_ms;
        self.recent.retain(|t| now_ms < t.saturating_add(window));
        if self.recent.len() >= self.limit {
            return Verdict::RateLimited;
        }
        self.recent.push_back(now_ms);
        if let Some(key) = key {
            self.seen.insert(key.clone());
            self.order.push_back(key);
            if self.order.len() > KEYS {
                let oldest = self.order.pop_front().unwrap_or_default();
                self.seen.remove(&oldest);
                self.forgotten += 1;
            }
        }
        Verdict::Run
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// lean/Check.lean puts the same cases to the model.
    #[test]
    fn the_guard_answers_as_its_model() {
        let all = include_str!("../../../tests/proof-cases.json");
        let all: serde_json::Value = serde_json::from_str(all).unwrap();
        for case in all["guard"].as_array().unwrap() {
            let of = |name: &str| case["in"][name].as_u64().unwrap();
            let mut guard = Guard::new(0, of("limit") as usize, of("window"));
            for (i, wanted) in case["out"].as_array().unwrap().iter().enumerate() {
                let verdict = guard.admit(0, None, i as u64 * of("every"));
                assert_eq!(verdict == Verdict::Run, *wanted, "{case} at {i}");
            }
        }
        for case in all["depth"].as_array().unwrap() {
            let of = |name: &str| case["in"][name].as_u64().unwrap() as u32;
            let verdict = Guard::new(of("most"), 1, 1).admit(of("depth"), None, 0);
            assert_eq!(verdict == Verdict::Run, case["out"], "{case}");
        }
    }

    /// The history and the chains that `firings_bounded` and `chain_bounded` speak of.
    #[test]
    fn firings_and_chains_are_those_of_the_model() {
        let all = include_str!("../../../tests/proof-cases.json");
        let all: serde_json::Value = serde_json::from_str(all).unwrap();
        for case in all["firings"].as_array().unwrap() {
            let of = |name: &str| case["in"][name].as_u64().unwrap();
            let events: Vec<(u32, u64)> =
                serde_json::from_value(case["in"]["events"].clone()).unwrap();
            let mut guard = Guard::new(of("most") as u32, of("limit") as usize, of("window"));
            let (mut now, mut log) = (0, Vec::new());
            for (depth, wait) in events {
                now += wait;
                if guard.admit(depth, None, now) == Verdict::Run {
                    log.push(now);
                }
            }
            let inside = guard.recent.iter().filter(|t| now < **t + of("window"));
            let told = serde_json::json!({ "log": log, "inside": inside.count() });
            assert_eq!(told, case["out"], "{case}");
        }
        for case in all["chain"].as_array().unwrap() {
            let of = |name: &str| case["in"][name].as_u64().unwrap();
            let mut guard = Guard::new(of("most") as u32, usize::MAX, 1);
            let mut length = 0;
            // The first event, then the tries: each is caused by the last one that ran.
            for _ in 0..=of("tries") {
                if guard.admit(length, None, 0) == Verdict::Run {
                    length += 1;
                }
            }
            assert_eq!(length, case["out"], "{case}");
        }
    }

    #[test]
    fn depth_is_bounded() {
        let mut guard = Guard::new(2, 10, 1000);
        assert_eq!(guard.admit(2, None, 0), Verdict::Run);
        assert_eq!(guard.admit(3, None, 0), Verdict::TooDeep);
    }

    #[test]
    fn a_key_fires_once_but_not_when_it_was_limited() {
        let mut guard = Guard::new(2, 1, 1000);
        assert_eq!(guard.admit(0, Some("a".into()), 0), Verdict::Run);
        assert_eq!(guard.admit(0, Some("b".into()), 999), Verdict::RateLimited);
        assert_eq!(guard.admit(0, Some("b".into()), 1000), Verdict::Run);
        assert_eq!(guard.admit(0, Some("a".into()), 9000), Verdict::Duplicate);
    }

    #[test]
    fn memory_is_bounded() {
        let mut guard = Guard::new(0, usize::MAX, 1);
        for i in 0..=KEYS {
            assert_eq!(guard.forgotten, 0);
            assert_eq!(guard.admit(0, Some(i.to_string()), 5), Verdict::Run);
        }
        assert_eq!(guard.forgotten, 1);
        assert_eq!(guard.seen.len(), KEYS);
        // The oldest key was forgotten.
        assert_eq!(guard.admit(0, Some("0".into()), 5), Verdict::Run);
        assert_eq!(guard.admit(0, Some("9".into()), 5), Verdict::Duplicate);
    }
}
