//! What two scans say together: which ports opened and closed between them, and which hosts of
//! the later one answered alike.
//!
//! weapon reads the records through the scanner's own tools and compares them here. Which hosts
//! belong together is a question about a graph, and a library answers it (algoglyph's connected
//! components). It gets numbers only: no address and no text of a scanned host reaches it. How
//! records are read and which library is asked is configuration ([`JobRecords`], [`Groups`]).

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};

use crate::config::{Groups, JobRecords, ScanTools};
use crate::library::hash;
use crate::remote::Caller;

/// The most records of one scan that are read, and the most pages they may come in.
const MOST_RECORDS: usize = 200_000;
const MOST_PAGES: usize = 1_000;
/// How long both scans may take to read. A page that was asked for is still waited for.
pub const MOST_TIME: Duration = Duration::from_secs(600);
/// The most ports that `opened` and `closed` tell, each.
const MOST_PORTS: usize = 10_000;
/// The most ranges of ports without an answer that are kept of one scan, 80 MB. No job of weapon's own nmap
/// can tell so many: it keeps 64 MiB of events. A host chooses what it answers, so a bound that a few
/// hosts could reach would let them stop the comparison of all.
const MOST_RANGES: usize = 20_000_000;
/// The longest name of a protocol.
const LONGEST_PROTO: usize = 16;
/// How much of a text of a scanned host is told.
const START: usize = 200;

/// A port of a host, with its protocol.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Port {
    pub ip: IpAddr,
    pub port: u16,
    pub proto: String,
}

/// A text that a scanned host sent: its hash, and how it starts.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Text {
    pub service: String,
    pub sha256: String,
    pub untrusted_text: String,
}

/// Something hosts can have in common.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trait {
    /// The same text of a service whose text stays the same from one connection to the next.
    Banner(Text),
    /// The same open ports and no other, among hosts that sent no such text.
    Ports(Vec<String>),
}

/// A port that is open in one scan and gave no answer in the other: nobody knows whether it changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unanswered {
    #[serde(flatten)]
    pub port: Port,
    /// The scan that saw it open.
    pub open_in: Side,
}

/// What a scan found, and what it asked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub open: BTreeSet<Port>,
    /// Whether the job tells the ports that gave no answer.
    pub tells_silence: bool,
    /// The ports without an answer by host and protocol, as ranges in order and apart. Only some
    /// scanners tell them.
    pub silent: BTreeMap<(IpAddr, String), Vec<(u16, u16)>>,
    pub texts: BTreeMap<IpAddr, BTreeSet<Text>>,
    pub ranges: Value,
    pub ports: Value,
    pub fingerprint: Value,
    /// When the job was made, on the scanner's clock.
    pub created: u64,
    /// Whether it ran to its end.
    pub done: bool,
    /// Whether it sent anything.
    pub transmits: bool,
    /// Records whose status the configuration does not name.
    pub unknown: usize,
    /// The protocols that say only that a host is up.
    pub presence: Vec<String>,
}

/// Hosts linked through what they have in common, directly or through one another.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    pub hosts: Vec<IpAddr>,
    pub shared: Vec<Trait>,
}

fn text<'a>(from: &'a Value, place: &str) -> &'a str {
    from.pointer(place).and_then(Value::as_str).unwrap_or("")
}

/// Read a job and all its records. An answer that leaves something out is an error: read on, it
/// would look like a scan that found less. `lean/Weapon/Findings.lean` proves on a model that a list
/// it returns is whole when the server gives the records in order.
pub fn read(
    caller: &mut dyn Caller,
    remote: &str,
    scan: &ScanTools,
    at: &JobRecords,
    job: &str,
    until: Instant,
) -> Result<Seen, String> {
    let told = caller.read(remote, &at.job_tool, &json!({ &at.job: job }))?;
    let part = |place: &str| {
        let value = told.pointer(place).filter(|v| !v.is_null()).cloned();
        value.ok_or_else(|| format!("{remote} does not tell `{place}` of {job}"))
    };
    let odd = |place: &str| format!("{remote} tells a `{place}` of {job} that makes no sense");
    let plan = |place: &str| part(&format!("{}{place}", scan.job_plan));
    let mut seen = Seen {
        ranges: plan(&scan.answer.ranges)?,
        ports: plan(&scan.answer.ports)?,
        fingerprint: plan(&scan.answer.fingerprint)?,
        transmits: plan(&scan.answer.transmits)?
            .as_bool()
            .ok_or_else(|| odd(&scan.answer.transmits))?,
        created: part(&at.created)?
            .as_u64()
            .ok_or_else(|| odd(&at.created))?,
        done: part(&at.state)? == at.done.as_str(),
        tells_silence: !at.unanswered.is_empty()
            && at
                .silent
                .as_ref()
                .is_none_or(|place| told.pointer(place).is_some_and(Value::is_u64)),
        presence: at.presence.clone(),
        ..Seen::default()
    };
    // The job tells how many records it has. Fewer in the list means that some were lost.
    let count = part(&at.count)?;
    let count = count.as_u64().unwrap_or(u64::MAX);
    let (mut offset, mut ranges) = (0, 0);
    for _ in 0..MOST_PAGES {
        if Instant::now() >= until {
            return Err(format!("reading the records of {job} took too long"));
        }
        let args = json!({ &at.job: job, &at.offset: offset, &at.limit: at.page });
        let page = caller.read(remote, &at.tool, &args)?;
        let records = page.pointer(&at.records).and_then(Value::as_array);
        let records = records.ok_or_else(|| format!("{remote} answered no records of {job}"))?;
        offset += records.len();
        if offset > MOST_RECORDS {
            return Err(format!("{job} has more than {MOST_RECORDS} records"));
        }
        for record in records {
            ranges += seen.take(at, record).ok_or_else(|| {
                format!("{remote} answered a record without address, port or readable list of ports, or status and \
                     banner, or with an overlong protocol")
            })?;
            if ranges > MOST_RANGES {
                return Err(format!(
                    "{job} has more than {MOST_RANGES} ranges of ports without an answer"
                ));
            }
        }
        let place = |place: &str| page.pointer(place).cloned();
        match (place(&at.next), place(&at.total)) {
            (Some(Value::Null), Some(total)) if total == offset && offset as u64 >= count => {
                seen.silent.values_mut().for_each(apart);
                return Ok(seen);
            }
            (Some(next), Some(_)) if next == offset && !records.is_empty() => {}
            _ => return Err(format!("{remote} left out records of {job} after {offset}")),
        }
    }
    Err(format!("{job} has more than {MOST_PAGES} pages of records"))
}

/// One page of a job's records after `offset`, as the scanner tells them; the texts are untrusted
/// and a long one is cut.
pub fn page(
    caller: &mut dyn Caller,
    remote: &str,
    at: &JobRecords,
    job: &str,
    offset: u64,
) -> Result<Value, String> {
    let args = json!({ &at.job: job, &at.offset: offset, &at.limit: at.page });
    let told = caller.read(remote, &at.tool, &args)?;
    let records = told.pointer(&at.records).and_then(Value::as_array);
    let total = told.pointer(&at.total).filter(|n| n.is_u64());
    let next = told.pointer(&at.next).filter(|n| n.is_null() || n.is_u64());
    let (Some(records), Some(total), Some(next)) = (records, total, next) else {
        return Err(format!("{remote} answered no page of records of {job}"));
    };
    let record = |r: &Value| {
        let mut record = json!({
            "ip": short(r, &at.ip), "port": short(r, &at.port), "proto": short(r, &at.proto),
            "status": short(r, &at.status), "service": short(r, &at.service),
            "untrusted_text": short(r, &at.banner),
        });
        // Whole, and only where they are: a list that is cut would name fewer ports than were silent.
        let ports = at.ports.as_ref().and_then(|place| r.pointer(place));
        if let Some(ports) = ports.filter(|ports| ports.is_string()) {
            record["ports"] = ports.clone();
        }
        record
    };
    let records: Vec<Value> = records.iter().map(record).collect();
    // Null when the scanner does not say it here. The records of a job that failed look like all.
    let state = short(&told, &at.state);
    let partial = state.as_str().map(|state| state != at.done);
    Ok(
        json!({ "records": records, "total": total, "next": next, "state": state, "partial": partial }),
    )
}

/// The word or number at a place, cut when it is long; null when neither stands there.
pub fn short(from: &Value, place: &str) -> Value {
    match from.pointer(place) {
        Some(Value::String(text)) => text.chars().take(START).collect::<String>().into(),
        Some(other) if other.is_number() || other.is_boolean() => other.clone(),
        _ => Value::Null,
    }
}

fn port(record: &Value, at: &JobRecords) -> Option<u16> {
    record.pointer(&at.port)?.as_u64()?.try_into().ok()
}

/// Put ranges in order and join those that meet, so that one look finds the range of a port.
fn apart(ranges: &mut Vec<(u16, u16)>) {
    ranges.sort_unstable();
    ranges.dedup_by(|next, kept| {
        let meet = next.0 <= kept.1;
        if meet {
            kept.1 = kept.1.max(next.1);
        }
        meet
    });
}

/// A port, or a range of ports such as `23-60`.
fn range(text: &str) -> Option<(u16, u16)> {
    let (low, high) = text.split_once('-').unwrap_or((text, text));
    // A number may otherwise begin with a plus sign.
    let port = |text: &str| {
        let digits = text.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| text.parse().ok()).flatten()
    };
    let (low, high) = (port(low)?, port(high)?);
    (low <= high).then_some((low, high))
}

impl Seen {
    /// Take in one record, and tell how many ranges of silent ports it had.
    fn take(&mut self, at: &JobRecords, record: &Value) -> Option<usize> {
        let ip: IpAddr = text(record, &at.ip).parse().ok()?;
        let told = |place: &str| record.pointer(place).and_then(Value::as_str);
        let (status, banner) = (told(&at.status), told(&at.banner));
        status.or(banner)?;
        let proto = || Some(text(record, &at.proto)).filter(|p| p.len() <= LONGEST_PROTO);
        // Such a record can name many ports and then has none of its own.
        if status.is_some_and(|status| at.unanswered.iter().any(|s| s == status)) {
            let list = at.ports.as_ref().and_then(|place| told(place));
            let ranges = match list {
                Some(list) => list.split(',').map(range).collect::<Option<Vec<_>>>()?,
                None => {
                    let port = port(record, at)?;
                    vec![(port, port)]
                }
            };
            let many = ranges.len();

            let of_host = self.silent.entry((ip, proto()?.into())).or_default();
            of_host.extend(ranges);
            return Some(many);
        }
        let port = port(record, at)?;
        if let Some(status) = status {
            let is = |all: &[String]| all.iter().any(|s| s == status);
            if is(&at.open) {
                let proto = proto()?.into();
                self.open.insert(Port { ip, port, proto });
            } else if !is(&at.closed) {
                self.unknown += 1;
            }
        }
        let service = text(record, &at.service);
        let steady = at.steady.iter().any(|s| s == service);
        if let Some(banner) = banner.filter(|b| steady && !b.is_empty()) {
            self.texts.entry(ip).or_default().insert(Text {
                service: service.into(),
                sha256: hash(banner.as_bytes()),
                untrusted_text: banner.chars().take(START).collect(),
            });
        }
        Some(0)
    }

    /// Whether the scan asked this port and heard nothing.
    fn is_silent(&self, port: &Port) -> bool {
        let of_host = self.silent.get(&(port.ip, port.proto.clone()));
        of_host.is_some_and(|ranges| {
            let next = ranges.partition_point(|(low, _)| *low <= port.port);
            next > 0 && port.port <= ranges[next - 1].1
        })
    }

    /// The hosts, and what each one could share with another.
    fn traits(&self) -> BTreeMap<IpAddr, BTreeSet<Trait>> {
        let mut ports: BTreeMap<IpAddr, Vec<String>> = BTreeMap::new();
        // An answer that says only that a host is up links nobody.
        let service = |p: &&Port| !self.presence.contains(&p.proto);
        for p in self.open.iter().filter(service) {
            let name = format!("{}/{}", p.proto, p.port);
            ports.entry(p.ip).or_default().push(name);
        }
        let ports = ports.into_iter();
        let mut all: BTreeMap<_, _> = ports
            .map(|(ip, ports)| (ip, BTreeSet::from([Trait::Ports(ports)])))
            .collect();
        for (ip, texts) in &self.texts {
            all.insert(*ip, texts.iter().cloned().map(Trait::Banner).collect());
        }
        all
    }
}

/// What opened and what closed: `after` without `before`, and the other way round.
/// `lean/Weapon/Findings.lean` proves that the two turn `before` into `after`.
pub fn changes(before: &Seen, after: &Seen) -> (Vec<Port>, Vec<Port>) {
    let without = |a: &Seen, b: &Seen| a.open.difference(&b.open).cloned().collect();
    (without(after, before), without(before, after))
}

/// Which of the two compared jobs, by its name in the question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Before,
    After,
}

/// Which of the lists of ports, by its name in the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum List {
    Opened,
    Closed,
    Unanswered,
}

/// Why a difference may say less than it seems to: a code and its values. Whoever shows it has the
/// words; [`Caveat`] adds the English ones for those who have none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", content = "values", rename_all = "snake_case")]
pub enum Reason {
    Unfinished {
        job: Side,
    },
    SentNothing {
        job: Side,
    },
    NoOpenPort {
        job: Side,
    },
    /// None open, and at least one that gave no answer: lost packets look the same.
    NoOpenPortSomeSilent {
        job: Side,
    },
    UnknownStatus {
        job: Side,
        records: usize,
    },
    Swapped {},
    OtherTargets {},
    /// A resumed scan and another shard have the same plan. The other way round it says too much:
    /// masscan names a file of the job in the plan, so two equal scans can differ here.
    OtherOptions {},
    /// The scanner has no word for a silent port, and the other scan has a port that this one lacks.
    SilenceUntold {
        job: Side,
    },
    Cut {
        list: List,
        told: usize,
        all: usize,
        hosts: usize,
        all_hosts: usize,
    },
}

impl Reason {
    /// One of each, for the test of a surface that has words of its own.
    pub fn every() -> [Self; 10] {
        let job = Side::Before;
        [
            Self::Unfinished { job },
            Self::SentNothing { job },
            Self::NoOpenPort { job },
            Self::NoOpenPortSomeSilent { job },
            Self::UnknownStatus { job, records: 1 },
            Self::Swapped {},
            Self::OtherTargets {},
            Self::OtherOptions {},
            Self::SilenceUntold { job },
            Self::Cut {
                list: List::Opened,
                told: 1,
                all: 2,
                hosts: 1,
                all_hosts: 2,
            },
        ]
    }
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let called = |job: &Side| match job {
            Side::Before => "the earlier job",
            Side::After => "the later job",
        };
        match self {
            Self::Unfinished { job } => write!(f, "{} did not run to its end", called(job)),
            Self::SentNothing { job } => {
                write!(f, "{} sent nothing, so it found nothing", called(job))
            }
            Self::NoOpenPort { job } => write!(
                f,
                "{} tells no open port: none was open, or its results went elsewhere",
                called(job)
            ),
            Self::NoOpenPortSomeSilent { job } => write!(
                f,
                "{} tells no open port, and some ports gave no answer",
                called(job)
            ),
            Self::UnknownStatus { job, records } => write!(
                f,
                "{} has records of an unknown status, left out: {records}",
                called(job)
            ),
            Self::Swapped {} => f.write_str(
                "the earlier job was made after the later one: opened and closed are swapped",
            ),
            Self::OtherTargets {} => f.write_str("the scans asked different addresses or ports"),
            Self::OtherOptions {} => f.write_str(
                "the scans may have run with different options, so one may cover only a part",
            ),
            Self::SilenceUntold { job } => write!(
                f,
                "{} does not tell which ports gave no answer, so a port that it lacks may only be a \
                 lost packet",
                called(job)
            ),
            Self::Cut {
                list,
                told,
                all,
                hosts,
                all_hosts,
            } => {
                let list = match list {
                    List::Opened => "opened",
                    List::Closed => "closed",
                    List::Unanswered => "unanswered",
                };
                write!(
                    f,
                    "{list} tells {told} of {all} ports, on {hosts} of {all_hosts} hosts"
                )
            }
        }
    }
}

/// A reason as it is answered: `{ code, values, says }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Caveat {
    #[serde(flatten)]
    pub reason: Reason,
    /// The same in English, for the command line, a script or an agent.
    pub says: String,
}

impl From<Reason> for Caveat {
    fn from(reason: Reason) -> Self {
        let says = reason.to_string();
        Self { reason, says }
    }
}

/// Take out of both lists the ports that the other scan heard nothing from. A filter that drops the
/// packets, or a lost packet, is no closed port. `lean/Weapon/Findings.lean` proves that every
/// difference stands in exactly one of the three lists.
pub fn unanswered(
    before: &Seen,
    after: &Seen,
    opened: &mut Vec<Port>,
    closed: &mut Vec<Port>,
) -> Vec<Port> {
    let mut all = Vec::new();
    for (ports, other) in [(opened, before), (closed, after)] {
        ports.retain(|port| {
            let silent = other.is_silent(port);
            if silent {
                all.push(port.clone());
            }
            !silent
        });
    }
    all.sort_unstable();
    all
}

/// The ports of a list, and a caveat when there are too many: then every host tells one port before
/// any host tells a second one, so a host that answers on every port hides nobody.
pub fn first(list: List, ports: Vec<Port>, caveats: &mut Vec<Caveat>) -> Vec<Port> {
    let all = ports.len();
    if all <= MOST_PORTS {
        return ports;
    }
    let mut of_host: BTreeMap<IpAddr, usize> = BTreeMap::new();
    let mut in_turn: Vec<(usize, Port)> = Vec::with_capacity(all);
    for port in ports {
        let nth = of_host.entry(port.ip).or_default();
        *nth += 1;
        in_turn.push((*nth, port));
    }
    in_turn.sort_unstable();
    in_turn.truncate(MOST_PORTS);
    let mut told: Vec<Port> = in_turn.into_iter().map(|(_, port)| port).collect();
    told.sort_unstable();
    let hosts = told.iter().map(|p| p.ip).collect::<BTreeSet<_>>().len();
    let cut = Reason::Cut {
        list,
        told: told.len(),
        all,
        hosts,
        all_hosts: of_host.len(),
    };
    caveats.push(cut.into());
    told
}

/// Why the difference may say less than it seems to.
pub fn caveats(before: &Seen, after: &Seen) -> Vec<Caveat> {
    let mut all = Vec::new();
    for (job, scan) in [(Side::Before, before), (Side::After, after)] {
        if !scan.done {
            all.push(Reason::Unfinished { job });
        }
        if !scan.transmits {
            all.push(Reason::SentNothing { job });
        } else if scan.open.is_empty() && !scan.silent.is_empty() {
            all.push(Reason::NoOpenPortSomeSilent { job });
        } else if scan.open.is_empty() {
            all.push(Reason::NoOpenPort { job });
        }
        if scan.unknown > 0 {
            let records = scan.unknown;
            all.push(Reason::UnknownStatus { job, records });
        }
    }
    if before.created > after.created {
        all.push(Reason::Swapped {});
    }
    if (&before.ranges, &before.ports) != (&after.ranges, &after.ports) {
        all.push(Reason::OtherTargets {});
    } else if before.fingerprint != after.fingerprint {
        all.push(Reason::OtherOptions {});
    }
    let sides = [(Side::Before, before, after), (Side::After, after, before)];
    for (job, scan, other) in sides {
        if !scan.tells_silence && !other.open.is_subset(&scan.open) {
            all.push(Reason::SilenceUntold { job });
        }
    }
    all.into_iter().map(Caveat::from).collect()
}

/// Whether the labels are the connected components: the ends of each edge have one label, so no
/// component is split, and there are as many labels as components, so none are joined.
fn are_components(edges: &[(usize, usize)], labels: &[u64]) -> bool {
    let mut parent: Vec<usize> = (0..labels.len()).collect();
    let mut components = labels.len();
    for &(a, b) in edges {
        let mut root = |mut at: usize| {
            while parent[at] != at {
                parent[at] = parent[parent[at]];
                at = parent[at];
            }
            at
        };
        let (a, b) = (root(a), root(b));
        if a != b {
            parent[a] = b;
            components -= 1;
        }
    }
    let kinds: BTreeSet<u64> = labels.iter().copied().collect();
    edges.iter().all(|&(a, b)| labels[a] == labels[b]) && kinds.len() == components
}

/// Group the hosts of a scan. `ask` puts one question to the library.
pub fn groups(
    seen: &Seen,
    by: &Groups,
    ask: &mut dyn FnMut(Value) -> Result<Value, String>,
) -> Result<Vec<Group>, String> {
    let hosts = seen.traits();
    let mut holders: BTreeMap<&Trait, Vec<IpAddr>> = BTreeMap::new();
    for (ip, traits) in &hosts {
        for one in traits {
            holders.entry(one).or_default().push(*ip);
        }
    }
    holders.retain(|_, ips| ips.len() > 1);
    let linked: BTreeSet<IpAddr> = holders.values().flatten().copied().collect();
    if linked.is_empty() {
        return Ok(Vec::new());
    }
    // The hosts are the first vertices, what they share the ones after them.
    let place: BTreeMap<IpAddr, usize> = linked.iter().copied().zip(0..).collect();
    let mut edges = Vec::new();
    for (trait_at, ips) in (linked.len()..).zip(holders.values()) {
        edges.extend(ips.iter().map(|ip| (place[ip], trait_at)));
    }
    let vertices = linked.len() + holders.len();
    if vertices > by.most_vertices || edges.len() > by.most_edges {
        return Err(format!(
            "{vertices} vertices and {} edges are more than {} takes ({} and {})",
            edges.len(),
            by.library,
            by.most_vertices,
            by.most_edges
        ));
    }
    let input = json!({ "vertices": vertices, "edges": edges });
    let told = ask(json!({ "op": "invoke", "id": by.capability, "input": input }))?;
    if told["check"] != true {
        return Err(format!("{} did not confirm its own answer", by.library));
    }
    let labels: Option<Vec<u64>> = serde_json::from_value(told["output"]["comp"].clone()).ok();
    let labels = labels.filter(|l| l.len() == vertices);
    let labels = labels.ok_or_else(|| format!("{} answered no components", by.library))?;
    if !are_components(&edges, &labels) {
        return Err(format!(
            "{} answered other groups than the links make",
            by.library
        ));
    }
    let mut all: BTreeMap<u64, Group> = BTreeMap::new();
    let empty = || Group {
        hosts: Vec::new(),
        shared: Vec::new(),
    };
    for (ip, label) in linked.iter().zip(&labels) {
        all.entry(*label).or_insert_with(empty).hosts.push(*ip);
    }
    for (one, label) in holders.keys().zip(&labels[linked.len()..]) {
        let group = all.entry(*label).or_insert_with(empty);
        group.shared.push((*one).clone());
    }
    Ok(all.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::Danger;
    use crate::remote::Effect;

    struct Pages(Vec<Value>, Vec<Value>);

    impl Caller for Pages {
        fn check(&mut self, _: &str, _: &str) -> Result<(Effect, Danger), String> {
            Ok((Effect::Read, Danger::Low))
        }
        fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
            self.check(remote, tool)?;
            self.1.push(args.clone());
            Ok(self.0.remove(0))
        }
    }

    fn table() -> ScanTools {
        toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap()
    }

    fn by() -> Groups {
        toml::from_str(include_str!("../../../federation/algoglyph.toml")).unwrap()
    }

    fn job(state: &str) -> Value {
        json!({ "state": state, "created": 5, "records": 0, "plan": { "ranges": ["192.0.2.0/28"],
            "ports": "80", "transmits": true, "fingerprint": "f" } })
    }

    fn open(ip: &str, port: u16) -> Value {
        json!({ "ip": ip, "port": port, "proto": "tcp", "kind": "status", "status": "open" })
    }

    fn banner(ip: &str, service: &str, text: &str) -> Value {
        json!({ "ip": ip, "port": 22, "proto": "tcp", "kind": "banner", "service": service,
            "banner": text })
    }

    fn page(records: Value, next: Value, total: usize) -> Value {
        json!({ "records": records, "next": next, "total": total })
    }

    fn all(pages: Vec<Value>) -> (Result<Seen, String>, Vec<Value>) {
        let mut pages = Pages(pages, Vec::new());
        let scan = table();
        let at = scan.records.clone().unwrap();
        let until = Instant::now() + MOST_TIME;
        (read(&mut pages, "masscan", &scan, &at, "j", until), pages.1)
    }

    fn seen(records: Vec<Value>) -> Seen {
        let page = page(json!(records), Value::Null, records.len());
        all(vec![job("succeeded"), page]).0.unwrap()
    }

    #[test]
    fn every_page_of_a_job_is_read_and_a_closed_port_is_not_open() {
        let mut closed = open("192.0.2.2", 80);
        closed["status"] = "closed".into();
        let first = json!([open("192.0.2.1", 80), closed]);
        let (seen, asked) = all(vec![
            job("cancelled"),
            page(first, json!(2), 3),
            page(json!([banner("192.0.2.1", "X509", "x")]), Value::Null, 3),
        ]);
        let seen = seen.unwrap();
        assert_eq!((seen.open.len(), seen.texts.len()), (1, 1));
        assert_eq!((seen.done, seen.transmits, seen.unknown), (false, true, 0));
        assert_eq!(
            (&asked[1]["offset"], &asked[2]["offset"]),
            (&json!(0), &json!(2))
        );
    }

    /// A record of nmap: many ports of one host that gave no answer.
    fn silent(ports: &str) -> Value {
        json!({ "ip": "192.0.2.1", "port": null, "ports": ports, "proto": "tcp", "status": "filtered" })
    }

    fn of_nmap(records: Vec<Value>) -> Result<Seen, String> {
        let scan: ScanTools =
            toml::from_str(include_str!("../../../federation/nmap.toml")).unwrap();
        let at = scan.records.clone().unwrap();
        let page = page(json!(records), Value::Null, records.len());
        let mut job = job("succeeded");
        job["unanswered"] = 0.into();
        let mut pages = Pages(vec![job, page], Vec::new());
        read(
            &mut pages,
            "nmap",
            &scan,
            &at,
            "j",
            Instant::now() + MOST_TIME,
        )
    }

    #[test]
    fn a_port_without_an_answer_did_neither_open_nor_close() {
        let all = [22, 23, 60, 61, 80].map(|port| open("192.0.2.1", port));
        let mut one = open("192.0.2.1", 80);
        one["status"] = "filtered".into();
        let whole = of_nmap(all.to_vec()).unwrap();
        // The other host was silent as well, and its ports are not those of the first.
        let mut other = silent("61");
        other["ip"] = "192.0.2.2".into();
        let part = of_nmap(vec![silent("1-21,23-60"), one, other]).unwrap();
        let told = caveats(&whole, &part);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].says.contains("some ports gave no answer"));
        let told = |before: &Seen, after: &Seen| {
            let (mut opened, mut closed) = changes(before, after);
            let unknown = unanswered(before, after, &mut opened, &mut closed);
            [opened, closed, unknown].map(|l| l.iter().map(|p| p.port).collect::<Vec<_>>())
        };
        assert_eq!(
            told(&whole, &part),
            [vec![], vec![22, 61], vec![23, 60, 80]]
        );
        assert_eq!(
            told(&part, &whole),
            [vec![22, 61], vec![], vec![23, 60, 80]]
        );
        // Told in any order and over one another, they are the same ports.
        let mixed = of_nmap(vec![silent("50-60,23-55,30"), silent("80,1-21")]).unwrap();
        let ranges: Vec<_> = mixed.silent.into_values().flatten().collect();
        assert_eq!(ranges, [(1, 21), (23, 60), (80, 80)]);
        // A flow with a scanner that does not tell them has no count, and says so.
        let scan: ScanTools =
            toml::from_str(include_str!("../../../federation/nmap.toml")).unwrap();
        for (count, wanted) in [(json!(3), true), (Value::Null, false)] {
            let mut job = job("succeeded");
            job["unanswered"] = count;
            let mut pages = Pages(vec![job, page(json!([]), Value::Null, 0)], Vec::new());
            let at = scan.records.clone().unwrap();
            let until = Instant::now() + MOST_TIME;
            let got = read(&mut pages, "nmap", &scan, &at, "j", until).unwrap();
            assert_eq!(got.tells_silence, wanted);
            let told = caveats(&whole, &got);
            let warned = told.iter().any(|c| c.says.contains("lost packet"));
            assert_ne!(warned, wanted, "{told:?}");
        }
        // Of another protocol it says nothing.
        let mut udp = silent("1-65535");
        udp["proto"] = "udp".into();
        let udp = of_nmap(vec![udp]).unwrap();
        assert_eq!(told(&whole, &udp)[2], Vec::<u16>::new());
    }

    #[test]
    fn a_list_of_silent_ports_that_cannot_be_read_is_an_error() {
        for ports in ["", "1-", "60-23", "65536", "1,,2", "a", "+80", "1-+5"] {
            let why = of_nmap(vec![silent(ports)]).unwrap_err();
            assert!(why.contains("readable list of ports"), "{ports}: {why}");
        }
        let mut none = silent("");
        none["ports"] = Value::Null;
        assert!(of_nmap(vec![none]).is_err());
        let mut long = silent("1");
        long["proto"] = "x".repeat(17).into();
        assert!(of_nmap(vec![long]).is_err());
        // The bound holds also when it is the last record that goes over it.
        let many = vec!["1"; MOST_RANGES / 4].join(",");
        assert!(of_nmap(vec![silent(&many); 4]).is_ok());
        let mut all = vec![silent(&many); 4];
        all.push(silent("1"));
        let why = of_nmap(all).unwrap_err();
        assert!(why.contains("ranges of ports without an answer"), "{why}");
    }

    /// Read as 0 or false, they would only add a caveat to a difference that means nothing.
    #[test]
    fn a_job_that_tells_no_time_or_not_whether_it_sent_is_an_error() {
        let mut late = job("succeeded");
        late["created"] = "yesterday".into();
        let mut vague = job("succeeded");
        vague["plan"]["transmits"] = "perhaps".into();
        for (job, place) in [(late, "/created"), (vague, "/transmits")] {
            let why = all(vec![job]).0.unwrap_err();
            assert!(why.contains(place) && why.contains("no sense"), "{why}");
        }
    }

    #[test]
    fn an_answer_that_makes_no_sense_is_an_error() {
        let many = json!(vec![open("192.0.2.1", 80); MOST_RECORDS + 1]);
        let last = |records: Value| page(records, Value::Null, 1);
        for (answer, wanted) in [
            (json!({}), "no records"),
            (last(json!([{ "ip": "a", "port": 1 }])), "without address"),
            (last(json!([{ "ip": "::1" }])), "without address"),
            (
                last(json!([{ "ip": "::1", "port": 65536 }])),
                "without address",
            ),
            // Neither a status nor a banner where the configuration says: not a closed port.
            (
                last(json!([{ "ip": "::1", "port": 80 }])),
                "status and banner",
            ),
            (
                last(
                    json!([{ "ip": "::1", "port": 1, "status": "open", "proto": "x".repeat(17) }]),
                ),
                "overlong",
            ),
            (last(many), "more than"),
        ] {
            let why = all(vec![job("succeeded"), answer]).0.unwrap_err();
            assert!(why.contains(wanted), "{why}");
        }
    }

    #[test]
    fn a_list_that_was_cut_is_never_taken_for_a_whole_one() {
        let one = || json!([open("192.0.2.1", 80)]);
        for answer in [
            json!({ "records": one(), "total": 1 }),
            json!({ "records": one(), "next": null }),
            page(one(), json!("1"), 3),
            page(one(), json!(900), 3),
            page(one(), json!(0), 3),
            page(one(), Value::Null, 3),
            // An empty page that names itself as the next one would be followed for ever.
            page(json!([]), json!(0), 3),
        ] {
            let why = all(vec![job("succeeded"), answer]).0.unwrap_err();
            assert!(why.contains("left out records"), "{why}");
        }
        for place in [
            "/records",
            "/state",
            "/created",
            "/plan/ranges",
            "/plan/ports",
            "/plan/transmits",
        ] {
            let mut told = job("succeeded");
            *told.pointer_mut(place).unwrap() = Value::Null;
            let why = all(vec![told]).0.unwrap_err();
            assert!(why.contains(place), "{why}");
        }
    }

    #[test]
    fn a_job_that_tells_more_records_than_its_list_is_an_error() {
        let mut told = job("succeeded");
        told["records"] = 2.into();
        let why = all(vec![told, page(json!([]), Value::Null, 0)]).0;
        assert!(why.unwrap_err().contains("left out records"));
    }

    #[test]
    fn two_scans_without_an_open_port_are_not_told_as_unchanged_in_silence() {
        // So do two jobs look that wrote binary files: succeeded, the same plan, no records.
        let told = caveats(&seen(vec![]), &seen(vec![]));
        assert_eq!(told.len(), 2, "{told:?}");
        assert!(told[0].says.contains("results went elsewhere"));
    }

    #[test]
    fn reading_ends_after_so_many_pages_and_so_much_time() {
        let mut pages = vec![job("succeeded")];
        for n in 1..=MOST_PAGES {
            pages.push(page(json!([open("192.0.2.1", 80)]), json!(n), 9999));
        }
        assert!(all(pages).0.unwrap_err().contains("pages of records"));
        let mut one = Pages(vec![job("succeeded")], Vec::new());
        let scan = table();
        let at = scan.records.clone().unwrap();
        let why = read(&mut one, "masscan", &scan, &at, "j", Instant::now()).unwrap_err();
        assert!(why.contains("too long"), "{why}");
    }

    #[test]
    fn what_opened_and_closed_is_told_with_its_caveats() {
        let before = seen(vec![open("192.0.2.9", 80), open("192.0.2.10", 80)]);
        let mut after = seen(vec![open("192.0.2.10", 80), open("192.0.2.10", 443)]);
        let (opened, closed) = changes(&before, &after);
        assert_eq!(
            json!(opened),
            json!([{ "ip": "192.0.2.10", "port": 443, "proto": "tcp" }])
        );
        assert_eq!(
            json!(closed),
            json!([{ "ip": "192.0.2.9", "port": 80, "proto": "tcp" }])
        );
        // masscan does not say which ports were silent, and each scan lacks a port of the other.
        let told = caveats(&before, &after);
        assert_eq!(told.len(), 2, "{told:?}");
        let untold = |job| Reason::SilenceUntold { job };
        assert_eq!(told[0].reason, untold(Side::Before));
        assert_eq!(told[1].reason, untold(Side::After));
        assert!(caveats(&before, &before).is_empty());
        // Resumed, or written elsewhere: the same plan with another fingerprint.
        after.fingerprint = "g".into();
        assert!(caveats(&before, &after)[0].says.contains("only a part"));
        after.ports = "443".into();
        (after.done, after.transmits, after.created) = (false, false, 1);
        let told = caveats(&before, &after);
        assert_eq!(told.len(), 6, "{told:?}");
        assert_eq!(
            json!(told[0]),
            json!({ "code": "unfinished", "values": { "job": "after" }, "says": "the later job did not run to its end" })
        );
        assert_eq!(told[2].reason, Reason::Swapped {});
        assert!(told[2]
            .says
            .contains("earlier job was made after the later one"));
        assert!(told[3].says.contains("different addresses"));
    }

    #[test]
    fn a_host_that_answered_arp_is_seen_and_an_unknown_status_is_told() {
        let arp = |ip: &str, status: &str| json!({ "ip": ip, "port": 0, "proto": "arp", "status": status });
        let before = seen(vec![arp("192.0.2.1", "up"), arp("192.0.2.2", "up")]);
        let after = seen(vec![arp("192.0.2.2", "up"), arp("192.0.2.3", "odd")]);
        let (opened, closed) = changes(&before, &after);
        assert_eq!((opened.len(), closed.len()), (0, 1));
        assert_eq!(groups(&before, &by(), &mut components), Ok(vec![]));
        let odd = Reason::UnknownStatus {
            job: Side::After,
            records: 1,
        };
        assert_eq!(caveats(&before, &after)[0].reason, odd);
        assert!(odd.to_string().ends_with("unknown status, left out: 1"));
    }

    #[test]
    fn every_reason_is_listed_once_and_has_a_sentence() {
        // A new reason does not compile here until it has a place, and then the list lacks it.
        let place = |reason: &Reason| match reason {
            Reason::Unfinished { .. } => 0,
            Reason::SentNothing { .. } => 1,
            Reason::NoOpenPort { .. } => 2,
            Reason::NoOpenPortSomeSilent { .. } => 3,
            Reason::UnknownStatus { .. } => 4,
            Reason::Swapped {} => 5,
            Reason::OtherTargets {} => 6,
            Reason::OtherOptions {} => 7,
            Reason::SilenceUntold { .. } => 8,
            Reason::Cut { .. } => 9,
        };
        let every = Reason::every();
        assert!(every.iter().map(place).eq(0..every.len()));
        for reason in every {
            let told = json!(Caveat::from(reason));
            assert!(told["says"].as_str().is_some_and(|says| says.len() > 20));
            assert!(told["code"].is_string(), "{told}");
            assert!(told["values"].is_object(), "{told}");
        }
        // Each list that can be cut has a name of its own.
        for (list, name) in [
            (List::Opened, "opened"),
            (List::Closed, "closed"),
            (List::Unanswered, "unanswered"),
        ] {
            let (told, all, hosts, all_hosts) = (1, 2, 1, 2);
            let cut = Reason::Cut {
                list,
                told,
                all,
                hosts,
                all_hosts,
            };
            assert!(cut.to_string().starts_with(&format!("{name} tells 1 of 2")));
        }
    }

    #[test]
    fn a_long_list_of_ports_is_cut_and_says_so() {
        let port = Port {
            ip: "192.0.2.1".parse().unwrap(),
            port: 80,
            proto: "tcp".into(),
        };
        let hosts = |n: usize| -> Vec<Port> {
            let host = |i: usize| Port {
                ip: std::net::Ipv4Addr::from(0xc000_0200 + i as u32).into(),
                ..port.clone()
            };
            (0..n).map(host).collect()
        };
        let mut told = Vec::new();
        assert_eq!(first(List::Opened, vec![port.clone()], &mut told).len(), 1);
        assert!(told.is_empty());
        let many = first(List::Closed, hosts(MOST_PORTS + 1), &mut told);
        assert_eq!(many.len(), MOST_PORTS);
        let says = "closed tells 10000 of 10001 ports, on 10000 of 10001 hosts";
        assert_eq!(told[0].says, says);
        assert_eq!(json!(told[0])["values"]["list"], "closed");
        // Hosts that answer on many ports come first, and the one after them is still told.
        let on = |ip: &str, port: u16| Port {
            ip: ip.parse().unwrap(),
            port,
            proto: "tcp".into(),
        };
        let noisy = (0..100).flat_map(|h| (1..=101).map(move |p| (h, p)));
        let mut ports: Vec<Port> = noisy.map(|(h, p)| on(&format!("192.0.2.{h}"), p)).collect();
        ports.push(on("192.0.2.200", 22));
        ports.sort();
        let mut cut = Vec::new();
        let told = first(List::Opened, ports, &mut cut);
        assert!(cut[0].says.starts_with("opened tells 10000 of 10101 ports"));
        assert!(told.is_sorted());
        assert_eq!((told.len(), told[MOST_PORTS - 1].port), (MOST_PORTS, 22));
        // TCP has a port 0, and a host that answers there differs from one that does not.
        let alike = seen(vec![
            open("192.0.2.1", 80),
            open("192.0.2.2", 80),
            open("192.0.2.2", 0),
        ]);
        assert_eq!(groups(&alike, &by(), &mut components), Ok(vec![]));
    }

    #[test]
    fn only_a_steady_text_links_hosts_and_a_long_one_is_told_by_its_start() {
        // An SSH text holds the whole key exchange, so it differs at every connection. An empty
        // one says nothing. Both hosts are compared by their ports then.
        let told = seen(vec![
            open("192.0.2.1", 22),
            banner("192.0.2.1", "ssh", "SSH-2.0-x cookie 1"),
            open("192.0.2.2", 22),
            banner("192.0.2.2", "ssh", "SSH-2.0-x cookie 2"),
            open("192.0.2.3", 9999),
            banner("192.0.2.3", "X509", ""),
            open("192.0.2.4", 7),
            banner("192.0.2.4", "X509", ""),
        ]);
        let told = groups(&told, &by(), &mut components).unwrap();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].shared, [Trait::Ports(vec!["tcp/22".into()])]);
        let long = "č".repeat(5000);
        let told = seen(vec![
            banner("192.0.2.1", "X509", &long),
            banner("192.0.2.2", "X509", &long),
        ]);
        let told = json!(groups(&told, &by(), &mut components).unwrap());
        let text = &told[0]["shared"][0]["banner"];
        assert_eq!(text["untrusted_text"], "č".repeat(START));
        assert_eq!(text["sha256"], hash(long.as_bytes()));
    }

    /// A stand-in for the library: smallest label first, by repeated passes.
    fn components(question: Value) -> Result<Value, String> {
        let input = &question["input"];
        let mut comp: Vec<u64> = (0..input["vertices"].as_u64().unwrap()).collect();
        let edges: Vec<(usize, usize)> = serde_json::from_value(input["edges"].clone()).unwrap();
        for _ in 0..comp.len() {
            for (a, b) in &edges {
                let least = comp[*a].min(comp[*b]);
                (comp[*a], comp[*b]) = (least, least);
            }
        }
        Ok(json!({ "output": { "comp": comp }, "check": true }))
    }

    #[test]
    fn hosts_are_linked_through_one_another_and_the_library_sees_numbers_only() {
        let seen = seen(vec![
            banner("192.0.2.1", "X509", "cert A"),
            banner("192.0.2.2", "X509", "cert A"),
            banner("192.0.2.2", "X509", "cert B"),
            banner("192.0.2.3", "X509", "cert B"),
            // It has a certificate of its own, so its port links it to nobody.
            open("192.0.2.4", 80),
            banner("192.0.2.4", "X509", "cert C"),
            open("192.0.2.5", 80),
            open("192.0.2.6", 80),
            open("192.0.2.7", 80),
            open("192.0.2.7", 81),
        ]);
        let ask = |question: Value| {
            let text = question.to_string();
            assert!(!text.contains("192.0") && !text.contains("cert"), "{text}");
            components(question)
        };
        let told = json!(groups(&seen, &by(), &mut { ask }).unwrap());
        let cert = |text: &str| {
            json!({ "banner": { "service": "X509", "sha256": hash(text.as_bytes()),
                "untrusted_text": text } })
        };
        let hosts = json!(["192.0.2.1", "192.0.2.2", "192.0.2.3"]);
        assert_eq!(told[0]["hosts"], hosts);
        let shared = told[0]["shared"].as_array().unwrap();
        assert_eq!(shared.len(), 2);
        assert!(shared.contains(&cert("cert A")) && shared.contains(&cert("cert B")));
        let ports =
            json!({ "hosts": ["192.0.2.5", "192.0.2.6"], "shared": [{ "ports": ["tcp/80"] }] });
        assert_eq!((&told[1], told.as_array().unwrap().len()), (&ports, 2));
    }

    /// Every graph of four vertices with every labelling: accepted exactly when the labels split the
    /// vertices as the reference does.
    #[test]
    fn only_the_components_themselves_are_accepted() {
        let pairs = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];
        let mut accepted = 0;
        for graph in 0..64 {
            let chosen = pairs
                .iter()
                .enumerate()
                .filter(|(i, _)| graph >> i & 1 == 1);
            let edges: Vec<(usize, usize)> = chosen.map(|(_, e)| *e).collect();
            let told = components(json!({ "input": { "vertices": 4, "edges": edges } })).unwrap();
            let right: Vec<u64> = serde_json::from_value(told["output"]["comp"].clone()).unwrap();
            for n in 0..256_u64 {
                let labels = [n & 3, n >> 2 & 3, n >> 4 & 3, n >> 6];
                let same = pairs
                    .iter()
                    .all(|&(a, b)| (labels[a] == labels[b]) == (right[a] == right[b]));
                assert_eq!(are_components(&edges, &labels), same);
                accepted += usize::from(same);
            }
        }
        assert!(accepted > 0);
    }

    #[test]
    fn an_answer_the_library_does_not_confirm_is_not_used() {
        let two = seen(vec![open("192.0.2.1", 80), open("192.0.2.2", 80)]);
        let why =
            |by: &Groups, told: Value| groups(&two, by, &mut |_| Ok(told.clone())).unwrap_err();
        let doubt = json!({ "output": { "comp": [0, 0, 0] }, "check": null });
        assert!(why(&by(), doubt).contains("did not confirm"));
        let short = json!({ "output": { "comp": [0] }, "check": true });
        assert!(why(&by(), short).contains("no components"));
        for wrong in [json!([0, 1, 2]), json!([0, 0, 1])] {
            let told = json!({ "output": { "comp": wrong }, "check": true });
            assert!(why(&by(), told).contains("other groups"));
        }
        let lost = groups(&two, &by(), &mut |_| Err("trap".into()));
        assert_eq!(lost, Err("trap".into()));
        for (vertices, edges) in [(2, 4000), (400, 1)] {
            let small = Groups {
                most_vertices: vertices,
                most_edges: edges,
                ..by()
            };
            assert!(why(&small, Value::Null).contains("more than algoglyph takes"));
        }
        let alone = seen(vec![open("192.0.2.1", 80)]);
        assert_eq!(groups(&alone, &by(), &mut components), Ok(vec![]));
    }
}
