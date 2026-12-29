//! What two scans say together: which ports opened and closed between them, and which hosts of
//! the later one answered alike.
//!
//! weapon reads the records through the scanner's own tools and compares them here. Which hosts
//! belong together is a question about a graph, and a library answers it (algoglyph's connected
//! components). It gets numbers only: no address and no text of a scanned host reaches it. How
//! records are read and which library is asked is configuration ([`JobRecords`], [`Groups`]).

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

use serde::Serialize;
use serde_json::{json, Value};

use crate::config::{Groups, JobRecords, ScanTools};
use crate::remote::Caller;

/// The most records of one scan that are read.
const MOST_RECORDS: usize = 200_000;

/// A port of a host, with its protocol.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Port {
    pub ip: IpAddr,
    pub port: u16,
    pub proto: String,
}

/// Something hosts can have in common.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trait {
    /// The same text, sent by the scanned hosts. Untrusted.
    Banner { service: String, text: String },
    /// The same open ports and no other, among hosts that sent no text.
    Ports(Vec<String>),
}

/// What a scan found, and what it asked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub open: BTreeSet<Port>,
    pub banners: BTreeMap<IpAddr, BTreeSet<(String, String)>>,
    pub ranges: Value,
    pub ports: Value,
    /// Whether it ran to its end.
    pub done: bool,
    /// Whether it sent anything.
    pub transmits: bool,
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

/// Read a job and all its records.
pub fn read(
    caller: &mut dyn Caller,
    remote: &str,
    scan: &ScanTools,
    at: &JobRecords,
    job: &str,
) -> Result<Seen, String> {
    let told = caller.call(remote, &at.job_tool, &json!({ &at.job: job }))?;
    let plan = told.pointer(&scan.job_plan).cloned().unwrap_or_default();
    let part = |place: &str| plan.pointer(place).cloned().unwrap_or_default();
    let mut seen = Seen {
        ranges: part(&scan.answer.ranges),
        ports: part(&scan.answer.ports),
        done: text(&told, &at.state) == at.done,
        transmits: part(&scan.answer.transmits) == true,
        ..Seen::default()
    };
    let (mut offset, mut count) = (0, 0);
    loop {
        let args = json!({ &at.job: job, &at.offset: offset, &at.limit: at.page });
        let page = caller.call(remote, &at.tool, &args)?;
        let records = page.pointer(&at.records).and_then(Value::as_array);
        let records = records.ok_or_else(|| format!("{remote} answered no records of {job}"))?;
        count += records.len();
        if count > MOST_RECORDS {
            return Err(format!("{job} has more than {MOST_RECORDS} records"));
        }
        for record in records {
            seen.take(at, record)
                .ok_or_else(|| format!("{remote} answered a record without address or port"))?;
        }
        match page.pointer(&at.next).and_then(Value::as_u64) {
            None => return Ok(seen),
            Some(next) if next > offset => offset = next,
            Some(_) => return Err(format!("{remote} moved the records of {job} backwards")),
        }
    }
}

impl Seen {
    fn take(&mut self, at: &JobRecords, record: &Value) -> Option<()> {
        let ip: IpAddr = text(record, &at.ip).parse().ok()?;
        let port = record.pointer(&at.port)?.as_u64()?.try_into().ok()?;
        if text(record, &at.status) == at.open {
            let proto = text(record, &at.proto).into();
            self.open.insert(Port { ip, port, proto });
        }
        if let Some(banner) = record.pointer(&at.banner).and_then(Value::as_str) {
            let known = self.banners.entry(ip).or_default();
            known.insert((text(record, &at.service).into(), banner.into()));
        }
        Some(())
    }

    /// The hosts, and what each one could share with another.
    fn traits(&self) -> BTreeMap<IpAddr, BTreeSet<Trait>> {
        let mut ports: BTreeMap<IpAddr, Vec<String>> = BTreeMap::new();
        for p in &self.open {
            let name = format!("{}/{}", p.proto, p.port);
            ports.entry(p.ip).or_default().push(name);
        }
        let ports = ports.into_iter();
        let mut all: BTreeMap<_, _> = ports
            .map(|(ip, ports)| (ip, BTreeSet::from([Trait::Ports(ports)])))
            .collect();
        for (ip, banners) in &self.banners {
            let banners = banners.iter().cloned();
            let said = banners.map(|(service, text)| Trait::Banner { service, text });
            all.insert(*ip, said.collect());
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

/// Why the difference may say less than it seems to.
pub fn caveats(before: &Seen, after: &Seen) -> Vec<String> {
    let mut all = Vec::new();
    for (name, scan) in [("before", before), ("after", after)] {
        if !scan.done {
            all.push(format!("`{name}` did not run to its end"));
        }
        if !scan.transmits {
            all.push(format!("`{name}` sent nothing, so it found nothing"));
        }
    }
    if (&before.ranges, &before.ports) != (&after.ranges, &after.ports) {
        all.push("the scans asked different addresses or ports".into());
    }
    all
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

    struct Pages(Vec<Value>, Vec<Value>);

    impl Caller for Pages {
        fn check(&mut self, _: &str, _: &str) -> Result<Danger, String> {
            Ok(Danger::Low)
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
        Groups {
            library: "lib".into(),
            capability: "components".into(),
            most_vertices: 400,
            most_edges: 4000,
        }
    }

    fn job(state: &str) -> Value {
        json!({ "state": state, "plan": { "ranges": ["192.0.2.0/28"], "ports": "80",
            "transmits": true } })
    }

    fn open(ip: &str, port: u16) -> Value {
        json!({ "ip": ip, "port": port, "proto": "tcp", "kind": "status", "status": "open" })
    }

    fn banner(ip: &str, service: &str, text: &str) -> Value {
        json!({ "ip": ip, "port": 22, "proto": "tcp", "kind": "banner", "service": service,
            "banner": text })
    }

    fn all(pages: Vec<Value>) -> (Result<Seen, String>, Vec<Value>) {
        let mut pages = Pages(pages, Vec::new());
        let scan = table();
        let at = scan.records.clone().unwrap();
        (read(&mut pages, "masscan", &scan, &at, "j"), pages.1)
    }

    fn seen(records: Vec<Value>) -> Seen {
        let page = json!({ "records": records, "next": null });
        all(vec![job("succeeded"), page]).0.unwrap()
    }

    #[test]
    fn every_page_of_a_job_is_read_and_a_closed_port_is_not_open() {
        let mut closed = open("192.0.2.2", 80);
        closed["status"] = "closed".into();
        let (seen, asked) = all(vec![
            job("cancelled"),
            json!({ "records": [open("192.0.2.1", 80), closed], "next": 2 }),
            json!({ "records": [banner("192.0.2.1", "ssh", "x")], "next": null }),
        ]);
        let seen = seen.unwrap();
        assert_eq!((seen.open.len(), seen.banners.len()), (1, 1));
        assert_eq!((seen.done, seen.transmits), (false, true));
        assert_eq!(
            (&asked[1]["offset"], &asked[2]["offset"]),
            (&json!(0), &json!(2))
        );
    }

    #[test]
    fn an_answer_that_makes_no_sense_is_an_error() {
        let page = |records: Value, next: Value| json!({ "records": records, "next": next });
        let many = vec![open("192.0.2.1", 80); MOST_RECORDS + 1];
        for (answer, wanted) in [
            (json!({}), "no records"),
            (
                page(json!([{ "ip": "a", "port": 1 }]), Value::Null),
                "without address",
            ),
            (
                page(json!([open("::1", 80), { "ip": "::1" }]), Value::Null),
                "without address",
            ),
            (
                page(json!([{ "ip": "::1", "port": 65536 }]), Value::Null),
                "without address",
            ),
            (page(json!([]), json!(0)), "backwards"),
            (page(json!(many), Value::Null), "more than"),
        ] {
            let why = all(vec![job("succeeded"), answer]).0.unwrap_err();
            assert!(why.contains(wanted), "{why}");
        }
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
        assert!(caveats(&before, &after).is_empty());
        after.ports = "443".into();
        (after.done, after.transmits) = (false, false);
        let told = caveats(&before, &after);
        assert_eq!(told.len(), 3, "{told:?}");
        assert!(told[0].contains("`after`") && told[2].contains("different"));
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
            banner("192.0.2.1", "ssh", "key A"),
            banner("192.0.2.2", "ssh", "key A"),
            banner("192.0.2.2", "ssl", "cert B"),
            banner("192.0.2.3", "ssl", "cert B"),
            // It has a banner of its own, so its port links it to nobody.
            open("192.0.2.4", 80),
            banner("192.0.2.4", "ssh", "key C"),
            open("192.0.2.5", 80),
            open("192.0.2.6", 80),
            open("192.0.2.7", 80),
            open("192.0.2.7", 81),
        ]);
        let ask = |question: Value| {
            let text = question.to_string();
            assert!(!text.contains("192.0") && !text.contains("key"), "{text}");
            components(question)
        };
        let told = json!(groups(&seen, &by(), &mut { ask }).unwrap());
        assert_eq!(
            told,
            json!([
                { "hosts": ["192.0.2.1", "192.0.2.2", "192.0.2.3"], "shared": [
                    { "banner": { "service": "ssh", "text": "key A" } },
                    { "banner": { "service": "ssl", "text": "cert B" } } ] },
                { "hosts": ["192.0.2.5", "192.0.2.6"], "shared": [{ "ports": ["tcp/80"] }] },
            ])
        );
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
        let lost = groups(&two, &by(), &mut |_| Err("trap".into()));
        assert_eq!(lost, Err("trap".into()));
        for (vertices, edges) in [(2, 4000), (400, 1)] {
            let small = Groups {
                most_vertices: vertices,
                most_edges: edges,
                ..by()
            };
            assert!(why(&small, Value::Null).contains("more than lib takes"));
        }
        let alone = seen(vec![open("192.0.2.1", 80)]);
        assert_eq!(groups(&alone, &by(), &mut components), Ok(vec![]));
    }
}
