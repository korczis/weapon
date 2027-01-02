//! Two judges of the guard of reactions, put beside its own unit tests by `run.mjs`: the cases that the model in
//! Lean answered, and what the theorems state, asked of the code itself on every small history.

use super::*;

/// One firing after another under one guard: the times that ran, and how many of them are still inside.
fn history(guard: &mut Guard, window: u64, events: &[(u32, u64)]) -> (Vec<u64>, usize) {
    let (mut now, mut log) = (0, Vec::new());
    for (depth, wait) in events {
        now += wait;
        if guard.admit(*depth, None, now) == Verdict::Run {
            log.push(now);
        }
    }
    let inside = log.iter().filter(|t| now < **t + window).count();
    (log, inside)
}

/// How long a chain gets when each event causes the next.
fn chain(most: u32, tries: u64) -> u32 {
    let mut guard = Guard::new(most, usize::MAX, 1);
    let mut length = 0;
    for _ in 0..=tries {
        if guard.admit(length, None, 0) == Verdict::Run {
            length += 1;
        }
    }
    length
}

#[test]
fn shared_cases() {
    for (limit, window, every, wanted) in GUARD {
        let mut guard = Guard::new(0, *limit, *window);
        for (i, wanted) in wanted.iter().enumerate() {
            assert_eq!(guard.admit(0, None, i as u64 * every) == Verdict::Run, *wanted);
        }
    }
    for (most, depth, wanted) in DEPTH {
        assert_eq!(Guard::new(*most, 1, 1).admit(*depth, None, 0) == Verdict::Run, *wanted);
    }
    for (most, limit, window, events, log, inside) in FIRINGS {
        let mut guard = Guard::new(*most, *limit, *window);
        assert_eq!(history(&mut guard, *window, events), (log.to_vec(), *inside));
        // The memory holds them as well.
        let now: u64 = events.iter().map(|(_, wait)| wait).sum();
        let kept = guard.recent.iter().filter(|t| now < **t + *window).count();
        assert_eq!(kept, *inside);
    }
    for (most, tries, wanted) in CHAIN {
        assert_eq!(chain(*most, *tries), *wanted);
    }
}

/// `firings_bounded`: never more firings inside the window than the limit. `chain_bounded`: no chain longer
/// than the bound and one. Every guard with three numbers up to 2, and every history of five events.
#[test]
fn statements() {
    let small: Vec<(u32, u64)> = (0..3).flat_map(|d| (0..3).map(move |w| (d, w))).collect();
    for most in 0..3 {
        assert!(chain(most, 9) <= most + 1);
        for limit in 0..3 {
            for window in 0..3 {
                for n in 0..small.len().pow(5) {
                    let pick = |i: u32| small[n / small.len().pow(i) % small.len()];
                    let events = [0, 1, 2, 3, 4].map(pick);
                    for end in 1..=events.len() {
                        let mut guard = Guard::new(most, limit, window);
                        assert!(history(&mut guard, window, &events[..end]).1 <= limit);
                    }
                }
            }
        }
    }
}
