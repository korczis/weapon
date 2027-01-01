//! What a stored packet recording covers: its time, its packets, and the packets that were lost while it was made,
//! where the recording tells that.
//!
//! `capinfos` counts the packets and finds the times. It does not show what was lost, so weapon reads the
//! statistics of a pcapng itself. The older form, pcap, has no place for them, and then nobody knows.

use std::io::{self, Read};

use serde::Serialize;

use crate::outcome::Outcome;

/// What an interface lost, as the program that recorded wrote it down.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Lost {
    pub interface: u32,
    /// The packets that reached the interface, those that it lost itself, and those that the system lost.
    pub received: Option<u64>,
    pub by_interface: Option<u64>,
    pub by_system: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Told {
    pub form: Option<String>,
    pub packets: Option<u64>,
    /// In UTC.
    pub first: Option<String>,
    pub last: Option<String>,
    pub seconds: Option<String>,
    /// Whether the times of the packets never go back.
    pub in_order: Option<bool>,
    /// The most bytes of a packet that the recording was set to keep.
    pub limit: Option<String>,
    /// The bytes that are left of a packet, when some were cut.
    pub kept_of_a_packet: Option<String>,
    pub encapsulation: Option<String>,
    pub cut_short: bool,
    /// None when the recording does not tell it.
    pub lost: Option<Vec<Lost>>,
}

/// The largest block whose content is looked at. Packets are skipped.
const MOST_BLOCK: u32 = 1 << 20;

/// The statistics of a pcapng, in the order of its interfaces. None for another form, and for one that holds none.
pub fn lost(mut from: impl Read) -> Option<Vec<Lost>> {
    let mut all = Vec::new();
    // What cannot be read to its end still told what stood before.
    let _ = blocks(&mut from, &mut all);
    (!all.is_empty()).then_some(all)
}

fn blocks(from: &mut impl Read, all: &mut Vec<Lost>) -> io::Result<()> {
    let mut big = false;
    let mut first = true;
    loop {
        let mut head = [0; 8];
        from.read_exact(&mut head)?;
        let section = head[..4] == [0x0a, 0x0d, 0x0d, 0x0a];
        if first && !section {
            return Ok(());
        }
        first = false;
        let mut read = 8;
        if section {
            let mut order = [0; 4];
            from.read_exact(&mut order)?;
            big = order == [0x1a, 0x2b, 0x3c, 0x4d];
            read = 12;
        }
        let (kind, length) = (word(&head[..4], big), word(&head[4..], big));
        let rest = length.checked_sub(read).ok_or(io::ErrorKind::InvalidData)?;
        if kind == 5 && rest <= MOST_BLOCK {
            let mut body = vec![0; rest as usize];
            from.read_exact(&mut body)?;
            all.extend(statistics(&body, big));
        } else {
            let gone = io::copy(&mut from.by_ref().take(rest.into()), &mut io::sink())?;
            if gone < u64::from(rest) {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
    }
}

fn word(b: &[u8], big: bool) -> u32 {
    let four = b.iter().take(4);
    match big {
        true => four.fold(0, |n, b| n << 8 | u32::from(*b)),
        false => four.rev().fold(0, |n, b| n << 8 | u32::from(*b)),
    }
}

/// The interface, two halves of a time, and then options: a code, a length, a value, filled up to four bytes.
fn statistics(body: &[u8], big: bool) -> Option<Lost> {
    let mut lost = Lost {
        interface: word(body.get(..4)?, big),
        ..Lost::default()
    };
    let mut rest = body.get(12..)?;
    while let Some((head, after)) = rest.split_at_checked(4) {
        let pair = word(head, big);
        let (code, length) = match big {
            true => (pair >> 16, (pair & 0xffff) as usize),
            false => (pair & 0xffff, (pair >> 16) as usize),
        };
        let Some(value) = after.get(..length).filter(|_| code != 0) else {
            break;
        };
        let number = || {
            let (a, b) = (word(&value[..4], big), word(&value[4..], big));
            let (high, low) = if big { (a, b) } else { (b, a) };
            u64::from(high) << 32 | u64::from(low)
        };
        if length == 8 {
            match code {
                4 => lost.received = Some(number()),
                5 => lost.by_interface = Some(number()),
                7 => lost.by_system = Some(number()),
                _ => {}
            }
        }
        rest = after.get(length.next_multiple_of(4)..).unwrap_or_default();
    }
    Some(lost)
}

/// Read what `capinfos -M -A` answered, with what stood on its stderr. None when it is no recording.
pub fn told(out: &str, err: &str, lost: Option<Vec<Lost>>) -> Option<Told> {
    let fact = |name: &str| {
        let line = out
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'));
        line.map(|v| v.trim().to_string()).filter(|v| v != "n/a")
    };
    // The times come without a zone, and the program is started with UTC.
    let time = |name: &str| fact(name).map(|t| format!("{}Z", t.replacen(' ', "T", 1)));
    let packets = fact("Number of packets")?.parse().ok()?;
    let bound = |of: &str| {
        let all = out
            .lines()
            .filter_map(|l| l.strip_prefix("Packet size limit:"));
        let own = all.filter_map(|l| l.trim().strip_prefix(of)).map(str::trim);
        own.filter(|l| *l != "(not set)").map(Into::into).next()
    };
    Some(Told {
        form: fact("File type"),
        packets: Some(packets),
        first: time("Earliest packet time"),
        last: time("Latest packet time"),
        seconds: fact("Capture duration").map(|t| t.trim_end_matches(" seconds").into()),
        in_order: fact("Strict time order").map(|t| t == "True"),
        limit: bound("file hdr:"),
        kept_of_a_packet: bound("inferred:"),
        encapsulation: fact("File encapsulation"),
        cut_short: err.contains("cut short"),
        lost,
    })
}

impl Told {
    /// How the run ended, and what the answer leaves out.
    pub fn outcome(&self) -> (Outcome, String) {
        let gone: u64 = self
            .lost
            .iter()
            .flatten()
            .map(|l| l.by_interface.unwrap_or(0) + l.by_system.unwrap_or(0))
            .sum();
        let silent = self.lost.as_ref().is_none_or(|all| {
            all.iter()
                .any(|l| l.by_interface.is_none() && l.by_system.is_none())
        });
        let losses = match (gone, silent) {
            (0, true) => "The recording does not tell whether packets were lost.".into(),
            (0, false) => "The program that recorded noted no lost packet.".into(),
            (n, _) => format!("{n} packets were lost while it was recorded."),
        };
        let cut = if self.cut_short {
            "The recording is cut short in the middle of a packet. "
        } else {
            ""
        };
        let short = self.kept_of_a_packet.as_ref();
        let short = short.map_or_else(String::new, |n| {
            format!("Of longer packets only the first part was kept ({n}). ")
        });
        let outcome = match (
            self.cut_short || gone > 0 || !short.is_empty(),
            self.packets,
        ) {
            (true, _) => Outcome::Partial,
            (false, Some(0)) => Outcome::Nothing,
            (false, _) => Outcome::Found,
        };
        let end = "What happened before its first packet, after its last one or on another interface is not in it.";
        (outcome, format!("{cut}{short}{losses} {end}"))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const LOSSY: &str = include_str!("../tests/images/recording-lossy.txt");
    const PLAIN: &str = include_str!("../tests/images/recording-plain.txt");
    const CUT: &str = include_str!("../tests/images/recording-cut.txt");
    const CUT_ERR: &str = include_str!("../tests/images/recording-cut.err.txt");
    const EMPTY: &str = include_str!("../tests/images/recording-empty.txt");

    /// A section, a packet, statistics with a comment before the numbers, and a second interface without any.
    pub(crate) fn constructed(big: bool) -> Vec<u8> {
        let four = |n: u32| {
            if big {
                n.to_be_bytes()
            } else {
                n.to_le_bytes()
            }
        };
        let pair = |a: u16, b: u16| match big {
            true => [a.to_be_bytes(), b.to_be_bytes()].concat(),
            false => [a.to_le_bytes(), b.to_le_bytes()].concat(),
        };
        let eight = |n: u64| {
            if big {
                n.to_be_bytes()
            } else {
                n.to_le_bytes()
            }
        };
        let block = |kind: u32, body: &[u8]| {
            let length = four(body.len() as u32 + 12);
            [&four(kind)[..], &length, body, &length].concat()
        };
        let head = [&four(0x1a2b_3c4d)[..], &pair(1, 0), &[0xff; 8]].concat();
        let mut told = [four(0), four(1), four(2)].concat();
        told.extend([pair(1, 3), b"abc\0".to_vec()].concat());
        for (code, n) in [(4, 1 << 33), (5, 5), (7, 2), (9, 1)] {
            told.extend([&pair(code, 8)[..], &eight(n)].concat());
        }
        told.extend(pair(0, 0));
        let none = [four(1), four(1), four(2)].concat();
        [
            block(0x0a0d_0d0a, &head),
            block(6, &[7; 40]),
            block(5, &told),
            block(5, &none),
        ]
        .concat()
    }

    #[test]
    fn what_was_lost_is_read_in_both_orders_of_bytes() {
        let first = Lost {
            interface: 0,
            received: Some(1 << 33),
            by_interface: Some(5),
            by_system: Some(2),
        };
        for big in [false, true] {
            let bytes = constructed(big);
            let all = lost(&bytes[..]).unwrap();
            assert_eq!(
                all,
                [
                    first.clone(),
                    Lost {
                        interface: 1,
                        ..Lost::default()
                    }
                ]
            );
            // What stood before a cut is still told.
            assert_eq!(
                lost(&bytes[..bytes.len() - 5]).unwrap(),
                std::slice::from_ref(&first)
            );
            assert_eq!(lost(&bytes[..40]), None);
        }
    }

    #[test]
    fn a_form_without_a_place_for_it_tells_no_loss() {
        for odd in [
            &b"\xd4\xc3\xb2\xa1 and more"[..],
            b"",
            b"\x0a\x0d\x0d\x0a\x01\0\0\0\x4d\x3c\x2b\x1a",
        ] {
            assert_eq!(lost(odd), None);
        }
        assert_eq!(statistics(&[0; 11], false), None);
        assert_eq!(statistics(&[0; 2], false), None);
    }

    #[test]
    fn a_recording_tells_its_time_and_what_is_not_in_it() {
        let lossy = told(
            LOSSY,
            "",
            Some(vec![Lost {
                by_interface: Some(5),
                by_system: Some(2),
                ..Lost::default()
            }]),
        )
        .unwrap();
        assert_eq!(lossy.first.as_deref(), Some("2026-01-01T00:00:00.000000Z"));
        assert_eq!(
            (lossy.packets, lossy.seconds.as_deref()),
            (Some(2), Some("60.000000"))
        );
        assert_eq!(lossy.kept_of_a_packet.as_deref(), Some("60 bytes"));
        let (outcome, limits) = lossy.outcome();
        assert_eq!(outcome, Outcome::Partial);
        assert!(limits.contains("7 packets were lost"));
        assert!(limits.contains("only the first part"));

        let plain = told(PLAIN, "", None).unwrap();
        assert_eq!(
            (plain.in_order, plain.limit.as_deref()),
            (Some(false), Some("65535 bytes"))
        );
        let (outcome, limits) = plain.outcome();
        assert_eq!(outcome, Outcome::Found);
        assert!(limits.starts_with("The recording does not tell whether packets were lost."));

        let quiet = Lost {
            by_interface: Some(0),
            by_system: Some(0),
            ..Lost::default()
        };
        let quiet = told(PLAIN, "", Some(vec![quiet])).unwrap();
        assert!(quiet
            .outcome()
            .1
            .starts_with("The program that recorded noted no lost packet."));

        // One count is enough to know it; an interface with neither leaves the question open.
        for (by_system, says) in [(Some(0), "noted no lost"), (None, "does not tell whether")] {
            let one = Lost {
                by_system,
                ..Lost::default()
            };
            let told = told(PLAIN, "", Some(vec![one])).unwrap();
            assert!(told.outcome().1.contains(says));
        }

        let cut = told(CUT, CUT_ERR, None).unwrap();
        assert!(cut.cut_short && cut.outcome().0 == Outcome::Partial);
        let empty = told(EMPTY, "", None).unwrap();
        assert_eq!(
            (empty.first.clone(), empty.outcome().0),
            (None, Outcome::Nothing)
        );
        assert_eq!(told("", "capinfos: it isn't a capture file", None), None);
    }
}
