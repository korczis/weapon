//! What a program is pointed at: ranges of IPv4 addresses or the name of a host. A target carries no
//! permission; whether it may be touched is decided in [`crate::gate`].

use std::fmt;
use std::net::Ipv4Addr;

use serde::{Serialize, Serializer};
use weapon_core::Ipv4Range;

/// One target. It is written, and serialized, the way it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// In order and no address twice, except as [`Target::parts`] gives them.
    Ranges(Vec<Ipv4Range>),
    /// A host name in lower case.
    Name(String),
}

/// The most ranges of one list. They end up on a command line, whose length is limited.
const MOST: usize = 256;
/// The longest name DNS knows.
const LONGEST: usize = 253;

/// Whether the text is a host name. It ends up on a command line, so one that starts like an
/// option is none, and neither is one that ends in a number: `192.0.2.0/33` and `192.0.2.1:80`
/// are mistaken addresses, not names.
fn is_name(text: &str) -> bool {
    let label = |l: &str| {
        let known = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
        !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && l.bytes().all(known)
    };
    let last = text.rsplit('.').next().unwrap_or_default();
    text.len() <= LONGEST
        && text.split('.').all(label)
        && !last.starts_with(|c: char| c.is_ascii_digit())
}

/// The host of `scheme://user@host:port/path`; any other text as it is.
fn host_of(text: &str) -> &str {
    let Some((_, rest)) = text.split_once("://") else {
        return text;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    host.split_once(':').map_or(host, |(h, _)| h)
}

impl Target {
    /// Read a network, a range, an address, a host name or a URL, of which the host is kept.
    pub fn parse(text: &str) -> Result<Self, String> {
        let host = host_of(text.trim());
        if let Ok(range) = Ipv4Range::parse(host) {
            return Ok(Self::Ranges(vec![range]));
        }
        if is_name(host) {
            return Ok(Self::Name(host.to_ascii_lowercase()));
        }
        Err(format!(
            "`{text}` is neither IPv4 addresses nor a host name"
        ))
    }

    /// Read one target, or addresses, networks and ranges with commas between them.
    pub fn list(text: &str) -> Result<Self, String> {
        Self::parts(text).map(Self::joined)
    }

    /// The same addresses in order, each once.
    pub fn joined(self) -> Self {
        match self {
            Self::Ranges(ranges) => Self::Ranges(joined(ranges)),
            name => name,
        }
    }

    /// The parts of a list as they were written: joined, an excluded one would hide in its neighbour.
    pub fn parts(text: &str) -> Result<Self, String> {
        // A URL is one target, and a comma in it is its own.
        if !text.contains(',')
            || text
                .trim_start()
                .split_once("://")
                .is_some_and(|(s, _)| !s.contains(','))
        {
            return Self::parse(text);
        }
        let mut all = Vec::new();
        for one in text.split(',') {
            if one.contains("://") {
                return Err(format!("`{one}` is a URL, and a list holds IPv4 addresses"));
            }
            match Self::parse(one)? {
                Self::Ranges(ranges) => all.extend(ranges),
                Self::Name(name) => {
                    return Err(format!(
                        "`{name}` is a name, and a list holds IPv4 addresses"
                    ))
                }
            }
            if all.len() > MOST {
                return Err(format!("a list holds at most {MOST} ranges"));
            }
        }
        Ok(Self::Ranges(all))
    }
}

/// The same addresses in order, each once: ranges that touch or overlap become one. Proven on a
/// model as `joined_exact` and `joined_apart`.
fn joined(mut ranges: Vec<Ipv4Range>) -> Vec<Ipv4Range> {
    ranges.sort_unstable_by_key(|r| r.start);
    let mut out: Vec<Ipv4Range> = Vec::new();
    for range in ranges {
        match out.last_mut() {
            Some(last) if range.start <= last.end.saturating_add(1) => {
                last.end = last.end.max(range.end);
            }
            _ => out.push(range),
        }
    }
    out
}

/// A range as a network where it is one, else as its first and last address.
pub fn written(range: &Ipv4Range) -> String {
    match blocks(range).as_slice() {
        [one] => one.clone(),
        _ => {
            let (first, last) = (Ipv4Addr::from(range.start), Ipv4Addr::from(range.end));
            format!("{first}-{last}")
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => f.write_str(name),
            Self::Ranges(ranges) => {
                let all: Vec<_> = ranges.iter().map(written).collect();
                f.write_str(&all.join(","))
            }
        }
    }
}

impl Serialize for Target {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(self)
    }
}

/// The networks that make up a range exactly, the only notation every scanner reads alike. That they
/// do is proven on a model, `blocks_exact` in `lean/Weapon/Exclusion.lean`.
pub fn blocks(range: &Ipv4Range) -> Vec<String> {
    let (mut next, end) = (u64::from(range.start), u64::from(range.end));
    let mut out = Vec::new();
    while next <= end {
        // The largest network that starts here and does not reach past the end.
        let mut bits = next.trailing_zeros().min(32);
        while next + (1 << bits) - 1 > end {
            bits -= 1;
        }
        let first = Ipv4Addr::from(next as u32);
        out.push(match bits {
            0 => first.to_string(),
            _ => format!("{first}/{}", 32 - bits),
        });
        next += 1 << bits;
    }
    out
}

/// What is left of some ranges without the excluded ones, proven on a model as `without_exact`.
pub fn without(ranges: &[Ipv4Range], excluded: &[Ipv4Range]) -> Vec<Ipv4Range> {
    let mut left = ranges.to_vec();
    for hole in excluded {
        let mut next = Vec::new();
        for Ipv4Range { start, end } in left {
            if hole.end < start || end < hole.start {
                next.push(Ipv4Range { start, end });
                continue;
            }
            if start < hole.start {
                let end = hole.start - 1;
                next.push(Ipv4Range { start, end });
            }
            if hole.end < end {
                let start = hole.end + 1;
                next.push(Ipv4Range { start, end });
            }
        }
        left = next;
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(text: &str) -> Ipv4Range {
        Ipv4Range::parse(text).unwrap()
    }

    #[test]
    fn a_target_is_written_as_it_is_read() {
        for (text, wanted) in [
            ("192.0.2.1", "192.0.2.1"),
            ("192.0.2.0/24", "192.0.2.0/24"),
            ("192.0.2.0-192.0.2.255", "192.0.2.0/24"),
            ("192.0.2.1-192.0.2.9", "192.0.2.1-192.0.2.9"),
            ("0.0.0.0/0", "0.0.0.0/0"),
            (" Host.Example ", "host.example"),
            ("_dmarc.example.com", "_dmarc.example.com"),
            ("https://User@Example.com:8443/path?q#f", "example.com"),
            ("http://192.0.2.1:80/", "192.0.2.1"),
        ] {
            assert_eq!(Target::parse(text).unwrap().to_string(), wanted);
        }
        let told = serde_json::to_value(Target::parse("192.0.2.0/28").unwrap()).unwrap();
        assert_eq!(told, "192.0.2.0/28");
    }

    #[test]
    fn what_could_be_an_option_or_a_mistaken_address_is_refused() {
        let long = "a".repeat(64);
        let longer = ["a"; 128].join(".");
        for text in [
            "",
            "  ",
            "-oN",
            "--script=x",
            "a.-b",
            "@192.0.2.1",
            "a b",
            "a,b",
            "a..b",
            "192.0.2.0/33",
            "192.0.2.1:80",
            "192.0.2",
            "2001:db8::1",
            "fe80::a",
            "https://[::1]/",
            "https:///x",
            &long,
            &longer,
        ] {
            let why = Target::parse(text).unwrap_err();
            assert!(why.contains("neither"), "{text}: {why}");
        }
    }

    #[test]
    fn a_range_is_told_in_networks() {
        assert_eq!(blocks(&range("0.0.0.0/0")), ["0.0.0.0/0"]);
        assert_eq!(blocks(&range("255.255.255.255")), ["255.255.255.255"]);
        let odd = blocks(&range("192.0.2.1-192.0.2.9"));
        let wanted = ["192.0.2.1", "192.0.2.2/31", "192.0.2.4/30", "192.0.2.8/31"];
        assert_eq!(odd, wanted);
    }

    #[test]
    fn an_exclusion_is_cut_out() {
        let left = |holes: &[&str]| -> Vec<String> {
            let holes: Vec<_> = holes.iter().map(|h| range(h)).collect();
            let left = without(&[range("192.0.2.0/29")], &holes);
            left.iter().flat_map(blocks).collect()
        };
        assert_eq!(left(&[]), ["192.0.2.0/29"]);
        assert_eq!(left(&["198.51.100.1", "192.0.1.0/24"]), ["192.0.2.0/29"]);
        assert_eq!(left(&["192.0.2.0/30"]), ["192.0.2.4/30"]);
        assert_eq!(left(&["192.0.2.4/30"]), ["192.0.2.0/30"]);
        let inner = ["192.0.2.1", "192.0.2.4/30"];
        assert_eq!(left(&inner), ["192.0.2.0", "192.0.2.2/31"]);
        assert!(left(&["0.0.0.0/0"]).is_empty());
    }

    #[test]
    fn a_list_holds_addresses_in_order_and_each_once() {
        let list = |text: &str| Target::list(text).map(|t| t.to_string());
        for (text, wanted) in [
            ("example.com", "example.com"),
            ("192.0.2.6, 192.0.2.4", "192.0.2.4,192.0.2.6"),
            ("192.0.2.5,192.0.2.4,192.0.2.4", "192.0.2.4/31"),
            ("192.0.2.0/30,192.0.2.1-192.0.2.8", "192.0.2.0-192.0.2.8"),
            ("0.0.0.0/0,255.255.255.255", "0.0.0.0/0"),
            (" https://example.com/a,b", "example.com"),
            ("http://192.0.2.4/x,7", "192.0.2.4"),
        ] {
            assert_eq!(list(text).unwrap(), wanted);
        }
        assert!(list("192.0.2.1,example.com")
            .unwrap_err()
            .contains("is a name"));
        let why = list("192.0.2.1,http://192.0.2.4/x").unwrap_err();
        assert!(why.contains("is a URL"), "{why}");
        assert!(list("192.0.2.1,").unwrap_err().contains("neither"));
        assert!(list("192.0.2.1,-oN").unwrap_err().contains("neither"));
        let many = vec!["192.0.2.1"; MOST];
        assert_eq!(list(&many.join(",")).unwrap(), "192.0.2.1");
        let why = list(&[&many[..], &["192.0.2.1"]].concat().join(",")).unwrap_err();
        assert!(why.contains("at most 256"), "{why}");
    }

    /// What `joined_exact` and `joined_apart` prove of the model, asked of this code: for every
    /// three ranges of six addresses, at both ends of the address space.
    /// The cases of `lean/Check.lean` are answered as its models answer them.
    #[test]
    fn targets_are_cut_and_joined_as_in_the_model() {
        let all = include_str!("../../../tests/proof-cases.json");
        let all: serde_json::Value = serde_json::from_str(all).unwrap();
        let ranges = |all: &serde_json::Value| -> Vec<Ipv4Range> {
            let all: Vec<(u32, u32)> = serde_json::from_value(all.clone()).unwrap();
            all.into_iter()
                .map(|(start, end)| Ipv4Range { start, end })
                .collect()
        };
        for case in all["joined"].as_array().unwrap() {
            assert_eq!(
                joined(ranges(&case["in"]["of"])),
                ranges(&case["out"]),
                "{case}"
            );
        }
        for case in all["handed"].as_array().unwrap() {
            let left = without(&ranges(&case["in"]["of"]), &ranges(&case["in"]["without"]));
            let networks = left.iter().flat_map(blocks);
            let handed: Vec<_> = networks.map(|n| Ipv4Range::parse(&n).unwrap()).collect();
            assert_eq!(handed, ranges(&case["out"]), "{case}");
        }
    }

    #[test]
    fn joined_ranges_hold_the_same_addresses_and_do_not_touch() {
        for base in [0, u32::MAX - 5] {
            let every = (0..6).flat_map(|s| (s..6).map(move |e| (base + s, base + e)));
            let every: Vec<_> = every.map(|(start, end)| Ipv4Range { start, end }).collect();
            for one in &every {
                for two in &every {
                    for three in &every {
                        let all = [*one, *two, *three];
                        let out = joined(all.to_vec());
                        assert!(out.windows(2).all(|w| w[1].start - w[0].end > 1), "{all:?}");
                        for x in base..=base + 5 {
                            let holds = |r: &Ipv4Range| r.start <= x && x <= r.end;
                            let times = out.iter().filter(|r| holds(r)).count();
                            assert_eq!(times, usize::from(all.iter().any(holds)), "{x} {all:?}");
                        }
                    }
                }
            }
        }
    }

    /// What `handed_exact` and `blocks_aligned` prove of the model, asked of this code: for every
    /// target and every two exclusions of eight addresses, at both ends of the address space.
    #[test]
    fn a_program_gets_every_permitted_address_and_no_excluded_one() {
        for base in [0, u32::MAX - 7] {
            let at = |start, end| Ipv4Range {
                start: base + start,
                end: base + end,
            };
            let every = (0..8).flat_map(|s| (s..8).map(move |e| (s, e)));
            let every: Vec<_> = every.map(|(s, e)| at(s, e)).collect();
            for target in &every {
                for (n, one) in every.iter().enumerate() {
                    for two in &every[n..] {
                        let left = without(&[*target], &[*one, *two]);
                        let handed: Vec<_> = left.iter().flat_map(blocks).collect();
                        let handed: Vec<_> = handed.iter().map(|text| range(text)).collect();
                        for x in base..=base + 7 {
                            let holds = |r: &Ipv4Range| r.start <= x && x <= r.end;
                            let wanted = holds(target) && !holds(one) && !holds(two);
                            let times = handed.iter().filter(|r| holds(r)).count();
                            let all = [target, one, two];
                            assert_eq!(times, usize::from(wanted), "{x} {all:?}");
                        }
                        for network in &handed {
                            let size = network.end - network.start + 1;
                            assert!(size.is_power_of_two() && network.start % size == 0);
                        }
                    }
                }
            }
        }
    }
}
