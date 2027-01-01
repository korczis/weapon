//! The chain of the audit log. Each line carries a number and the hash of the line before it, as it
//! stands in the file, its line break included: `tail -n 1` of the log through `shasum -a 256` gives the
//! `prev` of the next line. Modelled in `lean/Weapon/Log.lean`.
//!
//! A line that cannot be read, such as one that a crash cut, belongs to the line before it: the next
//! `prev` covers both. So it holds nothing up, and nobody changes it unseen.
//!
//! After a break the chain is judged anew from that line on, so one break hides no other.
//!
//! Whoever can write the file can also write a new chain, change the last line, make it unreadable, cut the
//! end, delete the file, or strip every line of its number. Only a hash that was kept elsewhere shows that: [`LIMIT`].

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, BufReader, Read};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::audit::{After, Start};

/// The most bytes of one line, its break included. weapon writes no longer one, and takes a longer one
/// for one that cannot be read.
pub const MOST_LINE: usize = 16 << 20;

/// The text of [`LIMIT`], for the texts that are put together before weapon runs.
#[macro_export]
#[doc(hidden)]
macro_rules! limit_of_the_log {
    () => {
        "Without a hash that was noted elsewhere, a cut end, a deleted file, a rewritten file and a changed last line do not show."
    };
}

/// What every answer of the check says of itself.
pub const LIMIT: &str = limit_of_the_log!();

/// The most beginnings that are remembered while a log is read, and the most that are told.
const MOST_OPEN: usize = 100_000;
const MOST_TOLD: usize = 100;

/// Why a check ends before the log does.
pub(crate) const ALONE: &str = "nobody waits for the answer any more, or the time for it is over";

/// Asks at each piece that is read whether somebody still waits, however long a line is.
pub(crate) struct Awaited<'a, R>(pub R, pub &'a dyn Fn() -> bool);

impl<R: Read> Read for Awaited<'_, R> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        match (self.1)() {
            true => self.0.read(to),
            false => Err(io::Error::other(ALONE)),
        }
    }
}

/// What the chain needs of a line.
#[derive(Debug, Deserialize)]
pub(crate) struct Line {
    pub action: String,
    n: Option<u64>,
    of: Option<Value>,
    prev: Option<String>,
    salt: Option<String>,
    ts: Option<String>,
}

impl Line {
    /// Reads a line. None is one that a crash cut, or no line of a log at all.
    pub(crate) fn read(text: &[u8]) -> Option<Self> {
        let fits = text.len() <= MOST_LINE;
        fits.then(|| serde_json::from_slice(text).ok()).flatten()
    }
}

/// Where a line stands in the chain.
#[derive(Debug, PartialEq)]
pub(crate) struct Link {
    pub n: u64,
    /// The hash of the line before it; none for the first line of a log.
    pub prev: Option<String>,
}

/// The last line that can be read, with what follows it. Before the first one: what stands there.
#[derive(Clone, Default)]
pub(crate) struct Last {
    n: Option<u64>,
    hash: Option<Sha256>,
    /// The line holds something that nobody can guess.
    salted: bool,
}

impl Last {
    /// Goes on with a line that can be read.
    pub(crate) fn line(&mut self, line: &Line, text: &[u8]) {
        self.n = line.n;
        self.hash = Some(Sha256::new_with_prefix(text));
        // As long as weapon writes one: a short one could be tried out as well.
        self.salted = line.salt.as_ref().is_some_and(|s| s.len() >= 32);
    }

    /// Goes on with bytes that cannot be read, if there are any.
    pub(crate) fn cut(&mut self, text: &[u8]) {
        if !text.is_empty() {
            self.hash.get_or_insert_with(Sha256::new).update(text);
        }
    }

    /// The hash of the last line, which the next one has to carry. None where nothing stands before it.
    fn hash(&self) -> Option<String> {
        let hash = self.hash.clone()?.finalize();
        Some(hash.iter().map(|b| format!("{b:02x}")).collect())
    }

    /// What the next line has to carry. The writer and the check both ask here.
    pub(crate) fn next(&self) -> Link {
        Link {
            n: self.n.unwrap_or(0).saturating_add(1),
            prev: self.hash(),
        }
    }

    /// Why a line does not go on from here. Lines without a number stand only before the chain.
    fn refuses(&self, line: &Line) -> Option<String> {
        let due = self.next();
        match line.n {
            None => self.n.map(|_| "it carries no number".into()),
            Some(1) if self.n.is_some() || line.prev.is_none() && due.prev.is_some() => {
                Some("a new chain begins here".into())
            }
            Some(n) if n != due.n => Some(format!("its number is {n}, and {} is due", due.n)),
            Some(_) if line.prev != due.prev => {
                Some("the line before it is not the one it was written after".into())
            }
            Some(_) => None,
        }
    }
}

/// The hash of a line of a log. The line break may be left out.
pub(crate) fn hash_of(line: &str) -> String {
    crate::library::hash(format!("{}\n", line.trim_end_matches(['\r', '\n'])).as_bytes())
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Every line from the beginning of the chain on follows the one before it.
    Whole,
    Broken,
    /// No line of the log carries a number.
    None,
}

/// The lines that do not go on from the one before them.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Breaks {
    pub count: u64,
    pub first: Vec<Break>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Break {
    /// Its place in the file, from 1.
    pub line: u64,
    pub why: String,
}

/// Some lines, by their place in the file.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Places {
    pub count: u64,
    /// The first of them.
    pub lines: Vec<u64>,
}

impl Places {
    fn add(&mut self, line: u64) {
        self.count += 1;
        if self.lines.len() < MOST_TOLD {
            self.lines.push(line);
        }
    }
}

/// A line that says that something starts, and that no line says ended.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Beginning {
    pub line: u64,
    pub n: u64,
    pub action: &'static str,
    pub ts: Option<DateTime<Utc>>,
}

/// A line that says that something ended, and that belongs to no beginning.
#[derive(Debug, PartialEq, Serialize)]
pub struct Loose {
    pub line: u64,
    pub action: &'static str,
    pub why: &'static str,
}

/// Ends without a beginning. While [`Open::more`] is set, one whose beginning was not remembered is not
/// among them.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Stray {
    pub count: u64,
    pub first: Vec<Loose>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Open {
    pub count: usize,
    /// The first of them.
    pub first: Vec<Beginning>,
    /// There were too many at once to remember them all, so `count` is too low.
    pub more: bool,
}

/// The line that a reader notes elsewhere to prove later that nothing before it changed.
#[derive(Debug, PartialEq, Serialize)]
pub struct End {
    pub line: u64,
    /// None for a log from before the chain.
    pub n: Option<u64>,
    /// None for a line without a salt: who is told its hash could try out what stands in it.
    pub hash: Option<String>,
}

/// What became of a hash that somebody kept.
#[derive(Debug, PartialEq, Serialize)]
pub struct Noted {
    /// The line is there.
    pub held: bool,
    pub line: Option<u64>,
    /// No line from this one to that one has changed since the hash was noted. It is the last line before
    /// it at which the chain breaks, or the one it begins at.
    pub from: Option<u64>,
    pub why: Option<&'static str>,
}

/// What a log says of itself.
#[derive(Debug, PartialEq, Serialize)]
pub struct Told {
    pub state: State,
    pub lines: u64,
    /// How many stand before the chain. Nothing shows a change of them.
    pub before: u64,
    pub breaks: Breaks,
    /// Those that cannot be read.
    pub cut: Places,
    /// Those that are older than the line before them: the clock was set back, or somebody wrote them.
    pub back: Places,
    /// What began and has no end: it was killed, weapon was, or it still runs.
    pub open: Open,
    pub stray: Stray,
    pub last: Option<End>,
    /// Only when a hash was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noted: Option<Noted>,
    /// What a witness calls this log: the hash of the first line of its chain. A log that was begun anew is
    /// another one, and its witness does not say that it became shorter.
    #[serde(skip)]
    pub name: Option<String>,
    /// The hashes of the last line and of the lines that were asked for. They stay inside weapon.
    #[serde(skip)]
    pub hashes: BTreeMap<u64, String>,
    /// What the check cannot show.
    pub limit: String,
}

/// What began and what ended, as far as it has been read. An end names its beginning by the hash of that
/// line, since a number comes again after a break and in another file.
#[derive(Default)]
struct Runs {
    open: BTreeMap<String, Beginning>,
    more: bool,
    /// What had its end lately, in two halves of which the older is forgotten.
    over: [BTreeSet<String>; 2],
    stray: Stray,
}

impl Runs {
    fn begins(&mut self, ts: Option<DateTime<Utc>>, at: u64, n: u64, start: Start, text: &[u8]) {
        if self.open.len() >= MOST_OPEN {
            self.more = true;
            return;
        }
        let began = Beginning {
            line: at,
            n,
            action: start.action(),
            ts,
        };
        self.open.insert(crate::library::hash(text), began);
    }

    fn ends(&mut self, at: u64, end: After, of: Option<&str>) {
        let Some(why) = self.closes(end, of) else {
            return;
        };
        self.stray.count += 1;
        if self.stray.first.len() < MOST_TOLD {
            let action = end.action();
            self.stray.first.push(Loose {
                line: at,
                action,
                why,
            });
        }
    }

    /// Takes the beginning of an end away, or says why there is none.
    fn closes(&mut self, end: After, of: Option<&str>) -> Option<&'static str> {
        let Some(of) = of else {
            return Some(
                "it names no beginning: that line could not be written, or its hash was lost",
            );
        };
        let Some(began) = self.open.get(of) else {
            let over = self.over.iter().any(|over| over.contains(of));
            // While some are not remembered it may belong to one of those.
            let why = match over {
                true => "what it names had its end already",
                false => "no beginning before it is open under the hash it names",
            };
            return (over || !self.more).then_some(why);
        };
        if Start::named(began.action).map(Start::over) != Some(end) {
            return Some("what it names ends with a line of another action");
        }
        self.open.remove(of);
        if self.over[0].len() >= MOST_OPEN / 2 {
            self.over.swap(0, 1);
            self.over[0].clear();
        }
        self.over[0].insert(of.into());
        None
    }

    fn told(self) -> (Open, Stray) {
        let mut first: Vec<Beginning> = self.open.into_values().collect();
        first.sort_by_key(|began| began.line);
        let count = first.len();
        first.truncate(MOST_TOLD);
        let open = Open {
            count,
            first,
            more: self.more,
        };
        (open, self.stray)
    }
}

/// Reads a log to its end and holds no more of it than one line. `noted` is a hash that somebody
/// kept; `lines` are those whose hashes the caller wants; `waited` says whether somebody still waits for the
/// answer.
pub(crate) fn check(
    from: impl Read,
    noted: Option<&str>,
    lines: &BTreeSet<u64>,
    waited: &dyn Fn() -> bool,
) -> io::Result<Told> {
    let (mut from, mut text) = (BufReader::new(Awaited(from, waited)), Vec::new());
    let (mut last, mut runs) = (Last::default(), Runs::default());
    let (mut at, mut begins, mut end_n) = (0, None, None);
    let (mut breaks, mut cut) = (Breaks::default(), Places::default());
    let (mut back, mut before) = (Places::default(), None);
    // The line from which on everything up to here is covered by the hash of the last one.
    let mut since = 1;
    let mut found: Option<Noted> = None;
    let (mut name, mut hashes) = (None, BTreeMap::new());
    loop {
        text.clear();
        if part(&mut from, &mut text)? == 0 {
            break;
        }
        at += 1;
        // What the next line would do to it, see `Audit::append`.
        if !text.ends_with(b"\n") && text.len() < MOST_LINE {
            text.push(b'\n');
        }
        match Line::read(&text).filter(|_| text.ends_with(b"\n")) {
            Some(line) => {
                let refused = last.refuses(&line);
                // A line without a number carries no hash, so it says nothing of the one before it.
                if refused.is_some() || line.n.is_none() {
                    since = at;
                }
                if let Some(why) = refused {
                    breaks.count += 1;
                    if breaks.first.len() < MOST_TOLD {
                        breaks.first.push(Break { line: at, why });
                    }
                }
                last.line(&line, &text);
                end_n = line.n;
                if let Some(n) = line.n {
                    begins.get_or_insert(at);
                    if last.salted && name.is_none() {
                        name = last.hash().map(|hash| format!("log-{hash}"));
                    }
                    let ts = line.ts.as_deref();
                    let ts: Option<DateTime<Utc>> = ts.and_then(|ts| ts.parse().ok());
                    if ts.is_some() && ts < before {
                        back.add(at);
                    }
                    before = ts;
                    if let Some(start) = Start::named(&line.action) {
                        runs.begins(ts, at, n, start, &text);
                    } else if let Some(end) = After::end(&line.action) {
                        runs.ends(at, end, line.of.as_ref().and_then(Value::as_str));
                    }
                }
            }
            None => {
                last.cut(&text);
                while !text.ends_with(b"\n") {
                    text.clear();
                    if part(&mut from, &mut text)? == 0 {
                        text.push(b'\n');
                    }
                    last.cut(&text);
                }
                cut.add(at);
            }
        }
        if lines.contains(&at) {
            hashes.extend(last.hash().map(|hash| (at, hash)));
        }
        if noted.is_some() && found.is_none() && last.hash().as_deref() == noted {
            let why = (since > 1).then_some("it says nothing of the lines before `from`");
            found = Some(Noted {
                held: true,
                line: Some(at),
                from: Some(since),
                why,
            });
        }
    }
    let gone = || Noted {
        held: false,
        line: None,
        from: None,
        why: Some("no line has this hash: the log was changed or cut, or it is another one"),
    };
    let hash = last.hash();
    hashes.extend(hash.clone().map(|hash| (at, hash)));
    let first = begins.map_or(at, |first: u64| first - 1);
    let mut limit = String::from(LIMIT);
    if first > 0 {
        limit += &format!(
            " Nothing shows a change of the lines up to {first}, which are from before the chain."
        );
    }
    let (open, stray) = runs.told();
    Ok(Told {
        state: match (breaks.count, begins) {
            (0, None) => State::None,
            (0, Some(_)) => State::Whole,
            _ => State::Broken,
        },
        lines: at,
        before: first,
        breaks,
        cut,
        back,
        open,
        stray,
        last: hash.map(|hash| End {
            line: at,
            n: end_n,
            hash: last.salted.then_some(hash),
        }),
        noted: noted.map(|_| found.unwrap_or_else(gone)),
        name,
        hashes,
        limit,
    })
}

/// Reads on to the end of a line, or as much as a line may hold.
pub(crate) fn part(from: &mut impl BufRead, text: &mut Vec<u8>) -> io::Result<usize> {
    from.take(MOST_LINE as u64).read_until(b'\n', text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SALT: &str = "0123456789abcdef0123456789abcdef";

    /// A log of these texts, each with its place and the hash before it.
    fn log(actions: &[&str]) -> Vec<String> {
        let (mut last, mut all) = (Last::default(), Vec::new());
        for action in actions {
            let Link { n, prev } = last.next();
            let line = serde_json::json!({ "action": action, "n": n, "prev": prev, "salt": SALT });
            let text = format!("{line}\n");
            last.line(&Line::read(text.as_bytes()).unwrap(), text.as_bytes());
            all.push(text);
        }
        all
    }

    fn told(log: &str, noted: Option<&str>) -> Told {
        check(log.as_bytes(), noted, &BTreeSet::from([1]), &|| true).unwrap()
    }

    /// The places of the breaks, and what became of the noted line.
    fn judged(log: &str, noted: &str) -> (Vec<u64>, Noted) {
        let all = told(log, Some(&hash_of(noted)));
        assert_eq!(all.breaks.count, all.breaks.first.len() as u64);
        let breaks = all.breaks.first.iter().map(|b| b.line).collect();
        (breaks, all.noted.unwrap())
    }

    #[test]
    fn each_line_that_breaks_the_chain_is_told_with_the_reason() {
        let whole = log(&["a", "b", "c"]);
        let (breaks, held) = judged(&whole.concat(), &whole[2]);
        assert_eq!((breaks.len(), held.held, held.line), (0, true, Some(3)));
        assert_eq!((held.from, held.why), (Some(1), None));
        let first = |at: usize, line: &str| {
            let mut log = whole.clone();
            log[at] = line.into();
            let first = told(&log.concat(), None).breaks.first.remove(0);
            (first.line, first.why)
        };
        let old = "{\"action\":\"old\"}\n";
        assert_eq!(first(1, old), (2, "it carries no number".into()));
        assert_eq!(first(1, ""), (2, "its number is 3, and 2 is due".into()));
        assert_eq!(first(0, ""), (1, "its number is 2, and 1 is due".into()));
        let new = &whole[0];
        assert_eq!(first(1, new), (2, "a new chain begins here".into()));
        let changed = whole[1].replace("\"b\"", "\"x\"");
        let (line, why) = first(1, &changed);
        assert_eq!((line, why.contains("not the one")), (3, true));
        // Only the number, and only the hash.
        let number = whole[1].replace("\"n\":2", "\"n\":7");
        assert_eq!(
            first(1, &number),
            (2, "its number is 7, and 2 is due".into())
        );
        let mut prev: Value = whole[1].parse().unwrap();
        prev["prev"] = "0".repeat(64).into();
        assert_eq!(first(1, &format!("{prev}\n")).0, 2);
        let gone = judged(&whole[..2].concat(), &whole[2]).1;
        assert!(!gone.held && gone.why.unwrap().contains("no line has this hash"));
    }

    /// A break that an older weapon made must not hide what somebody changed after it.
    #[test]
    fn a_break_hides_no_other_and_a_later_line_can_still_be_noted() {
        let mut text = log(&["a", "b"]);
        text.push("{\"action\":\"old\"}\n".repeat(2));
        let mut last = Last::default();
        for line in text.concat().split_inclusive('\n') {
            last.line(&Line::read(line.as_bytes()).unwrap(), line.as_bytes());
        }
        for action in ["c", "d", "e"] {
            let Link { n, prev } = last.next();
            let line = serde_json::json!({ "action": action, "n": n, "prev": prev, "salt": SALT });
            text.push(format!("{line}\n"));
            let line = text.last().unwrap();
            last.line(&Line::read(line.as_bytes()).unwrap(), line.as_bytes());
        }
        // The two old lines are one break. The hash covers the second one, which the next line names.
        let noted = text[5].clone();
        let (breaks, held) = judged(&text.concat(), &noted);
        assert_eq!((breaks, held.held, held.from), (vec![3], true, Some(4)));
        assert!(held.why.unwrap().contains("nothing of the lines before"));
        text[4] = text[4].replace("\"d\"", "\"x\"");
        let (breaks, held) = judged(&text.concat(), &noted);
        assert_eq!((breaks, held.held, held.from), (vec![3, 7], true, Some(7)));
        let many = log(&["a"]).concat().repeat(MOST_TOLD + 2);
        let breaks = told(&many, None).breaks;
        assert_eq!((breaks.count, breaks.first.len()), (101, MOST_TOLD));
    }

    #[test]
    fn a_clock_that_was_set_back_is_counted() {
        let at = |n: u64, ts: &str| format!("{{\"action\":\"a\",\"n\":{n},\"ts\":\"{ts}\"}}\n");
        let text = [
            at(1, "2026-12-30T00:00:02Z"),
            at(2, "2026-12-30T00:00:01Z"),
            at(3, "2026-12-30T00:00:01Z"),
            at(4, "no time"),
            at(5, "2026-12-30T01:00:00+02:00"),
            at(6, "2026-12-29T22:00:00Z"),
        ];
        let back = told(&text.concat(), None).back;
        assert_eq!((back.count, back.lines), (2, vec![2, 6]));
    }

    /// Who is told the hash of a line could try out what stands in it, unless it holds a salt.
    #[test]
    fn the_hash_of_a_line_without_a_salt_is_not_given_out() {
        let hash = |salt: &str| {
            let line = format!("{{\"action\":\"a\",\"n\":1,\"salt\":{salt}}}\n");
            told(&line, None).last.unwrap().hash.is_some()
        };
        assert!(!hash("null") && !hash("\"\"") && !hash("\"ab\""));
        assert!(hash(&format!("\"{SALT}\"")));
    }

    /// Whoever asked has gone while a line without an end is read.
    #[test]
    fn a_check_ends_inside_a_line_as_well() {
        let left = std::cell::Cell::new(3);
        let waited = || left.replace(left.get() - 1) > 0;
        let why = check(io::repeat(b'x'), None, &BTreeSet::new(), &waited).unwrap_err();
        assert_eq!(why.to_string(), ALONE);
    }

    #[test]
    fn a_line_from_before_the_chain_proves_only_itself() {
        let old = "{\"action\":\"old\"}\n";
        let all = told(&old.repeat(2), Some(&hash_of(old)));
        assert_eq!(
            (all.state, all.before, all.last.unwrap().n),
            (State::None, 2, None)
        );
        let noted = all.noted.unwrap();
        assert_eq!((noted.line, noted.from), (Some(1), Some(1)));
        assert_eq!(
            judged(
                &(old.repeat(2) + "{\"action\":\"new\"}\n"),
                "{\"action\":\"new\"}"
            )
            .1
            .from,
            Some(3)
        );
        let none = told("", None);
        assert_eq!((none.state, none.lines, none.last), (State::None, 0, None));
        assert_eq!(none.limit, LIMIT);
        assert!(LIMIT.contains("a cut end, a deleted file"));
        // The answer says how far back nothing is known.
        let mixed = told(&(old.repeat(2) + log(&["a"])[0].as_str()), None);
        assert_eq!(mixed.before, 2);
        assert!(mixed.limit.starts_with(LIMIT) && mixed.limit.contains("lines up to 2,"));
    }

    /// What stands before the first line that can be read is covered by it as well.
    #[test]
    fn unreadable_bytes_before_the_first_line_belong_to_the_chain() {
        let junk = "hello\n\n";
        let all = told(junk, Some(&crate::library::hash(junk.as_bytes())));
        assert_eq!((all.state, all.cut.count), (State::None, 2));
        assert!(all.noted.unwrap().held);
        let prev = crate::library::hash(junk.as_bytes());
        let first = serde_json::json!({ "action": "a", "n": 1, "prev": prev });
        let (breaks, held) = judged(&format!("{junk}{first}\n"), &first.to_string());
        assert_eq!((breaks.len(), held.from), (0, Some(1)));
        let (breaks, held) = judged(&format!("hallo\n\n{first}\n"), &first.to_string());
        assert_eq!((breaks, held.from), (vec![3], Some(3)));
        // One that says that nothing stood before it.
        let all = told(&format!("{junk}{}", log(&["a"])[0]), None);
        let first = &all.breaks.first[0];
        assert_eq!((all.state, first.line), (State::Broken, 3));
        assert_eq!(first.why, "a new chain begins here");
        // A line in the middle that became unreadable belongs to the one before it, whose hash is another then.
        let mut whole = log(&["a", "b", "c"]);
        whole[1] = "?\n".into();
        let all = told(&whole.concat(), None);
        assert_eq!((all.cut.lines, all.breaks.first[0].line), (vec![2], 3));
    }

    fn began(action: &str, n: usize) -> String {
        format!("{{\"action\":\"{action}\",\"n\":{n},\"ts\":\"2026-12-30T00:00:00Z\"}}\n")
    }

    fn ended(action: &str, of: &str) -> String {
        format!(
            "{{\"action\":\"{action}\",\"n\":9,\"of\":\"{}\"}}\n",
            hash_of(of)
        )
    }

    /// The number 1 comes twice in one log here, and only one of the two has ended.
    #[test]
    fn an_end_belongs_to_the_line_whose_hash_it_names_and_to_no_other() {
        let one = began("exec", 1);
        let two = began("exec", 1).replace("00Z", "01Z");
        let flow = began("flow.start", 3);
        let nobody = "{\"action\":\"end\",\"n\":9,\"of\":null}\n";
        let of_a_number = "{\"action\":\"end\",\"n\":9,\"of\":1}\n";
        let all = [
            &one,
            &two,
            &flow,
            &ended("end", &two),
            &ended("end", &two),
            &ended("end", "of another file"),
            &ended("end", &flow),
            nobody,
            of_a_number,
        ];
        let told = told(&all.map(AsRef::<str>::as_ref).concat(), None);
        let open: Vec<_> = told.open.first.iter().map(|o| (o.line, o.action)).collect();
        assert_eq!(open, [(1, "exec"), (3, "flow.start")]);
        let stray: Vec<_> = told.stray.first.iter().map(|s| (s.line, s.why)).collect();
        for (at, (line, why)) in [
            (5, "had its end already"),
            (6, "no beginning before it"),
            (7, "another action"),
            (8, "names no beginning"),
            (9, "names no beginning"),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(stray[at].0, line);
            assert!(stray[at].1.contains(why), "{}", stray[at].1);
        }
        assert_eq!((told.stray.count, told.stray.first[0].action), (5, "end"));
    }

    #[test]
    fn beginnings_without_an_end_are_listed_up_to_a_bound() {
        let begin = |n| began("exec", n);
        let mut text: String = (1..=MOST_OPEN + 1).map(begin).collect();
        text += &ended("end", &begin(1));
        // It has begun, and is not remembered.
        text += &ended("end", &begin(MOST_OPEN + 1));
        let all = told(&text, None);
        assert_eq!((all.open.count, all.open.more), (MOST_OPEN - 1, true));
        assert_eq!(all.stray.count, 0);
        let first = &all.open.first;
        assert_eq!((first.len(), first[0].line), (MOST_TOLD, 2));
        assert_eq!((first[0].action, first[0].ts.is_some()), ("exec", true));
        let gone = check(text.as_bytes(), None, &BTreeSet::new(), &|| false).unwrap_err();
        assert!(gone.to_string().contains(ALONE));
        // Of what ended long ago only the hash is forgotten.
        let pair = |n| begin(n) + ended("end", &begin(n)).as_str();
        let mut text: String = (1..=MOST_OPEN + 1).map(pair).collect();
        text += &ended("end", &begin(1)).repeat(MOST_TOLD + 1);
        text += &ended("end", &begin(MOST_OPEN));
        let all = told(&text, None);
        assert_eq!((all.open.count, all.open.more), (0, false));
        assert_eq!((all.stray.count, all.stray.first.len()), (102, MOST_TOLD));
        assert!(all.stray.first[0].why.contains("no beginning"));
    }

    /// Longer than a line may be, in pieces, whether or not its break is there.
    #[test]
    fn a_line_without_an_end_is_not_held_in_memory() {
        let whole = log(&["a", "b"]);
        for end in ["\n", ""] {
            let long = "x".repeat(MOST_LINE + 9) + end;
            let all = told(&(whole.concat() + long.as_str()), Some(&hash_of(&whole[1])));
            assert_eq!((all.lines, &all.cut.lines), (3, &vec![3]));
            assert_eq!((all.state, all.noted.unwrap().held), (State::Whole, true));
            let bytes = format!("{}{}\n", whole[1], long.trim_end());
            assert_eq!(
                all.last.unwrap().hash,
                Some(crate::library::hash(bytes.as_bytes()))
            );
        }
        // A whole last line without its break is read as the next writer would leave it.
        let text = whole.concat();
        let (with, without) = (told(&text, None), told(text.trim_end(), None));
        assert_eq!((without.state, without.lines), (State::Whole, 2));
        assert_eq!(without.last.unwrap().hash, with.last.unwrap().hash);
        let many = "?\n".repeat(MOST_TOLD + 1);
        let cut = told(&many, None).cut;
        assert_eq!((cut.count, cut.lines.len()), (101, MOST_TOLD));
    }

    /// A witness calls the log by its first line, which stays when lines are added, and a log that was begun
    /// anew has another name.
    #[test]
    fn a_log_has_the_name_of_its_first_line() {
        let whole = log(&["a", "b", "c"]);
        let one = told(&whole.concat(), None);
        let other = told(&log(&["d", "b", "c"]).concat(), None);
        assert_eq!(told(&whole[..2].concat(), None).name, one.name);
        assert_eq!(one.name, one.hashes.get(&1).map(|h| format!("log-{h}")));
        assert_eq!(one.hashes.keys().collect::<Vec<_>>(), [&1, &3]);
        assert!(one.name.is_some() && one.name != other.name);
    }
}
