//! Compares the scope gate with a decision made on plain sets of addresses.
//!
//! Over five consecutive addresses: every engagement of two granted ranges and at most one
//! exclusion, every request for one range, and for each granted request every plan of two ranges.

use gate::engagement::{Action, Engagement, Planned};

const ADDRESSES: u32 = 5;

type Range = (u32, u32);

fn text(range: Range) -> String {
    format!("192.0.2.{}-192.0.2.{}", range.0, range.1)
}

/// The addresses of a range as a bit set.
fn set(range: Range) -> u32 {
    (range.0..=range.1).fold(0, |bits, address| bits | 1 << address)
}

#[test]
fn the_gate_agrees_with_sets_of_addresses() {
    let ranges: Vec<Range> = (0..ADDRESSES)
        .flat_map(|start| (start..ADDRESSES).map(move |end| (start, end)))
        .collect();
    let plans: Vec<(Planned, u32)> = ranges
        .iter()
        .flat_map(|a| ranges.iter().map(move |b| (*a, *b)))
        .map(|(a, b)| {
            let plan = Planned {
                ranges: vec![text(a), text(b)],
                ports: "80".into(),
                rate: 1.0,
                transmits: true,
                fingerprint: "f".into(),
                steps: vec![],
            };
            (plan, set(a) | set(b))
        })
        .collect();
    let exclusions: Vec<Option<Range>> = std::iter::once(None)
        .chain(ranges.iter().copied().map(Some))
        .collect();
    let now = "2030-01-01T00:00:00Z".parse().unwrap();

    let (mut requests, mut denied, mut compared, mut accepted, mut disagreements) = (0, 0, 0, 0, 0);
    for a in &ranges {
        for b in &ranges {
            for exclusion in &exclusions {
                let granted = set(*a) | set(*b);
                let excluded = exclusion.map_or(0, set);
                let engagement = Engagement {
                    reference: "constructed".into(),
                    targets: vec![text(*a), text(*b)],
                    exclude: exclusion.iter().map(|range| text(*range)).collect(),
                    ports: "80".into(),
                    rate: 1,
                    seconds: 1,
                    expires: "2031-01-01T00:00:00Z".parse().unwrap(),
                };
                for request in &ranges {
                    requests += 1;
                    let asked = set(*request);
                    let action = Action {
                        targets: vec![text(*request)],
                        exclude: vec![],
                        ports: "80".into(),
                        rate: 1,
                        seconds: 1,
                        offline: false,
                    };
                    let permit = engagement.permit(action, now);
                    if permit.is_ok() != (asked & !granted == 0) {
                        disagreements += 1;
                    }
                    let Ok(permit) = permit else {
                        denied += 1;
                        continue;
                    };
                    for (plan, planned) in &plans {
                        compared += 1;
                        let covered = permit.covers(plan).is_ok();
                        accepted += u32::from(covered);
                        if covered != (planned & !asked == 0 && planned & excluded == 0) {
                            disagreements += 1;
                        }
                    }
                }
            }
        }
    }
    println!(
        "requests={requests} denied={denied} granted={} plans={compared} accepted={accepted} \
         disagreements={disagreements}",
        requests - denied
    );
    assert_eq!(disagreements, 0);
}
