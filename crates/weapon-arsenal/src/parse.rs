//! What a program's output says, as [`Finding`]s, line by line while it runs.
//!
//! Output is untrusted text. It is read and never run, and a line that is not understood gives
//! nothing; the line itself still reaches the caller.

use std::net::Ipv4Addr;

use serde::Serialize;
use weapon_core::Ipv4Range;

use crate::catalog::Plan;
use crate::target::Target;

/// One thing a program found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub kind: &'static str,
    /// What it is about: for a scan of a network, the one address.
    pub target: Target,
    pub title: String,
}

/// The most of an unfinished element that is kept. A list of all 65,535 ports has 382,104 bytes.
const LONGEST: usize = 1 << 19;

/// The elements of nmap that are read, by their whole names: `hostnames` is no `host`.
const ELEMENTS: [&str; 8] = [
    "host",
    "target",
    "address",
    "port",
    "extraports",
    "extrareasons",
    "finished",
    "hosts",
];

/// The most ranges of ports in one finding, so that no event gets long.
const MOST: usize = 500;

const OLD: &str = "this nmap does not say which ports gave no answer; nmap 7.92 and newer ones do";
const UNREAD: &str = "a part of the program's output could not be read";
const NO_END: &str = "the program did not say that it was done";
const NO_ANSWER: &str = "the name server did not answer the question, so nobody knows whether the name exists; the output holds its status";
const HOSTS: &str = "the program did not report every address it was given";

/// Reads the output of one program.
#[derive(Debug)]
pub struct Parser {
    tool: &'static str,
    /// nmap: the text after the last element that was read.
    rest: String,
    /// nmap: how much of it was searched for its end already, so that no byte is read twice.
    searched: usize,
    /// nmap: the host that the next ports belong to.
    host: Option<Target>,
    unanswered: u64,
    /// nmap: whether the ports that are told together next gave an answer.
    answered: bool,
    /// nmap: how many addresses it was given, where that is known.
    addresses: Option<u64>,
    /// nmap: whether it said that it is done.
    done: bool,
    /// nmap: the first reason to think that something is missing.
    lost: Option<&'static str>,
}

impl Parser {
    pub fn new(tool: &'static str) -> Self {
        Self {
            tool,
            rest: String::new(),
            searched: 0,
            host: None,
            unanswered: 0,
            answered: true,
            addresses: None,
            done: false,
            lost: None,
        }
    }

    /// The reader of a planned run, which also knows how many addresses there are.
    pub fn of(plan: &Plan) -> Self {
        let ranges = plan.networks.iter().flat_map(|n| Ipv4Range::parse(n));
        let addresses = ranges.map(|r| u64::from(r.end - r.start) + 1).sum();
        Self {
            addresses: Some(addresses),
            ..Self::new(plan.tool)
        }
    }

    /// How many ports gave no answer, so that nobody knows whether they are open.
    pub fn unanswered(&self) -> u64 {
        self.unanswered
    }

    /// Why the output is not whole. nmap says when it is done, and dig whether the name server
    /// answered; an exit code of 0 alone says neither. The other programs have no such mark.
    pub fn missing(&self) -> Option<&'static str> {
        let end = (self.tool == "nmap" && !self.done).then_some(NO_END);
        self.lost.or(end)
    }

    fn lose(&mut self, why: &'static str) {
        self.lost.get_or_insert(why);
    }

    /// What this line completes.
    pub fn push(&mut self, line: &str) -> Vec<Finding> {
        let whole = line;
        let line = line.trim();
        let about = |kind, text: &str, title: String| {
            let target = Target::parse(text).ok()?;
            Some(Finding {
                kind,
                target,
                title,
            })
        };
        let found = match self.tool {
            // With its blanks: an element can go on in the next piece of a long line.
            "nmap" => return self.nmap(whole),
            "subfinder" => about("subdomain", line, line.into()),
            // The registry of web archives holds pages of the host and of its subdomains.
            "gau" if line.contains("://") => about("known-url", line, line.into()),
            // dig ends with 0 also when the name server failed or refused, and only its status tells.
            "dig" if line.contains("->>HEADER<<-") => {
                if !["NOERROR", "NXDOMAIN"]
                    .iter()
                    .any(|s| line.contains(&format!("status: {s},")))
                {
                    self.lose(NO_ANSWER);
                }
                None
            }
            // fuzzer,domain,dns_a,...; the name itself is the row `*original`.
            "dnstwist" => {
                let mut cells = line.split(',');
                match (cells.next(), cells.next()) {
                    (Some("fuzzer" | "*original"), _) => None,
                    (Some(how), Some(name)) => about("lookalike-domain", name, how.into()),
                    _ => None,
                }
            }
            _ => None,
        };
        found.into_iter().collect()
    }

    /// nmap writes XML. An address names the host that the ports after it belong to. The text is
    /// walked once, so that no output takes more time than its length.
    fn nmap(&mut self, line: &str) -> Vec<Finding> {
        self.rest.push_str(line);
        let mut text = std::mem::take(&mut self.rest);
        let mut searched = std::mem::take(&mut self.searched);
        let mut keep = None;
        let (mut rest, mut out) = (&*text, Vec::new());
        while let Some(start) = rest.find('<') {
            rest = &rest[start..];
            let after = &rest[1..];
            let Some(length) = after.find(|c: char| !c.is_ascii_alphanumeric()) else {
                // The name may go on in the next piece.
                if ELEMENTS.iter().any(|name| name.starts_with(after)) {
                    keep = Some(rest.len());
                }
                break;
            };
            let name = &after[..length];
            if !ELEMENTS.contains(&name) {
                rest = after;
                continue;
            }
            let closing = if name == "port" { "</port>" } else { ">" };
            let mut from = std::mem::take(&mut searched).saturating_sub(closing.len());
            while !rest.is_char_boundary(from) {
                from -= 1;
            }
            let Some(length) = rest[from..].find(closing).map(|at| from + at) else {
                if rest.len() <= LONGEST {
                    keep = Some(rest.len());
                    self.searched = rest.len();
                } else {
                    self.lose(UNREAD);
                }
                break;
            };
            let (element, after) = rest.split_at(length + closing.len());
            rest = after;
            match name {
                "host" => {
                    self.host = None;
                    if attribute(element, "timedout") == "true" {
                        self.lose(HOSTS);
                    }
                }
                "target" if attribute(element, "status") == "skipped" => self.lose(HOSTS),
                "target" => {}
                "hosts" => {
                    let total = attribute(element, "total").parse().ok();
                    if self.addresses.is_some_and(|given| total != Some(given)) {
                        self.lose(HOSTS);
                    }
                }
                "address" => {
                    // A host in the same network has a hardware address as well.
                    if let Ok(host) = attribute(element, "addr").parse::<Ipv4Addr>() {
                        let (start, end) = (host.into(), host.into());
                        self.host = Some(Target::Ranges(vec![Ipv4Range { start, end }]));
                    }
                }
                // Many ports of the same state are told together, and which they are in the reasons.
                "extraports" => {
                    self.answered = answered(attribute(element, "state"));
                    match attribute(element, "count").parse::<u64>() {
                        Ok(_) if self.answered => {}
                        Ok(count) => self.unanswered = self.unanswered.saturating_add(count),
                        Err(_) => self.lose(UNREAD),
                    }
                }
                "extrareasons" if self.answered => {}
                "extrareasons" if !element.contains(" ports=") => self.lose(OLD),
                "extrareasons" => {
                    let of = |key| attribute(element, key);
                    self.silent(of("ports"), of("proto"), &mut out);
                }
                "finished" => self.done = attribute(element, "exit") == "success",
                _ => self.port(element, &mut out),
            }
        }
        if let Some(length) = keep {
            text.drain(..text.len() - length);
            self.rest = text;
        }
        out
    }

    fn port(&mut self, element: &str, out: &mut Vec<Finding>) {
        let part = |name| element.split_once(name).map_or("", |(_, rest)| rest);
        let state = attribute(part("<state "), "state");
        let (port, protocol) = (attribute(element, "portid"), attribute(element, "protocol"));
        if state.is_empty() || port.parse::<u16>().is_err() || protocol.is_empty() {
            self.lose(UNREAD);
        } else if state == "open" {
            let service = attribute(part("<service "), "name");
            let title = format!("{port}/{protocol} {service}");
            self.tell("open-port", title.trim_end().into(), out);
        } else if !answered(state) {
            self.unanswered = self.unanswered.saturating_add(1);
            self.silent(port, protocol, out);
        }
    }

    /// Ports and ranges of ports that gave no answer. Nobody may take them for closed.
    fn silent(&mut self, ports: &str, protocol: &str, out: &mut Vec<Finding>) {
        let ranges: Vec<_> = ports.split(',').collect();
        let is_port = |p: &str| p.parse::<u16>().is_ok();
        let known = |r: &&str| {
            r.split_once('-')
                .map_or(is_port(r), |(a, b)| is_port(a) && is_port(b))
        };
        if protocol.is_empty() || !ranges.iter().all(known) {
            return self.lose(UNREAD);
        }
        for ranges in ranges.chunks(MOST) {
            self.tell("no-answer", format!("{}/{protocol}", ranges.join(",")), out);
        }
    }

    /// A port of nobody is not told as one of somebody.
    fn tell(&mut self, kind: &'static str, title: String, out: &mut Vec<Finding>) {
        match self.host.clone() {
            Some(target) => out.push(Finding {
                kind,
                target,
                title,
            }),
            None => self.lose(UNREAD),
        }
    }
}

/// Whether the state of a port is known: something answered for it.
fn answered(state: &str) -> bool {
    matches!(state, "open" | "closed")
}

/// The value of the first ` key="…"` of an element, or nothing.
fn attribute<'a>(element: &'a str, key: &str) -> &'a str {
    let opening = format!("{key}=\"");
    let value = element.split_once(&opening).map_or("", |(_, rest)| rest);
    value.split('"').next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(tool: &'static str, lines: &[&str]) -> Vec<String> {
        let mut parser = Parser::new(tool);
        let found = lines.iter().flat_map(|l| parser.push(l));
        found
            .map(|f| format!("{} {} {}", f.kind, f.target, f.title))
            .collect()
    }

    #[test]
    fn a_port_belongs_to_the_host_before_it() {
        let lines = [
            r#"<host><status state="up"/><address addr="192.0.2.1" addrtype="ipv4"/>"#,
            r#"<address addr="00:00:5E:00:53:01" addrtype="mac"/><ports>"#,
            r#"<port protocol="tcp" portid="22"><state state="open" reason="syn-ack"/><service name="ssh"/></port>"#,
            r#"<port protocol="tcp" portid="80"><state state="closed"/><service name="http"/></port>"#,
            r#"</ports></host><host><address addr="192.0.2.2" addrtype="ipv4"/><port protocol="tcp" portid="443">"#,
            r#"<state state="open"/></port></host>"#,
        ];
        assert_eq!(
            told("nmap", &lines),
            [
                "open-port 192.0.2.1 22/tcp ssh",
                "open-port 192.0.2.2 443/tcp"
            ]
        );
    }

    #[test]
    fn an_element_without_an_end_is_dropped() {
        let long = "x".repeat(LONGEST);
        let host = r#"<address addr="192.0.2.1"/>"#;
        let open = r#"<port protocol="tcp" portid="1"><state state="open"/></port>"#;
        let lines = [host, "<port ", &long, open, DONE];
        assert_eq!(told("nmap", &lines), ["open-port 192.0.2.1 1/tcp"]);
        // It could have told of a port.
        assert!(read(&lines).missing().is_some());
        assert_eq!(read(&[host, open, DONE]).missing(), None);
    }

    const DONE: &str = r#"<runstats><finished time="1" summary="x" exit="success"/></runstats>"#;

    fn read(lines: &[&str]) -> Parser {
        let mut parser = Parser::new("nmap");
        lines.iter().for_each(|l| drop(parser.push(l)));
        parser
    }

    #[test]
    fn a_scan_is_whole_when_nmap_says_that_it_is_done() {
        assert_eq!(read(&["<nmaprun>", DONE, "</nmaprun>"]).missing(), None);
        let failed = DONE.replace("success", "error");
        let cut = &DONE[..DONE.len() - 20];
        for lines in [&[] as &[&str], &["<nmaprun><host>"], &[&failed], &[cut]] {
            assert!(read(lines).missing().is_some(), "{lines:?}");
        }
        // The other programs do not say when they are done.
        assert_eq!(Parser::new("whois").missing(), None);
    }

    /// What dig 9.10 wrote about the five answers of a name server on this machine.
    #[test]
    fn a_name_server_that_fails_is_not_a_name_that_does_not_exist() {
        let told = |status: &str| {
            let mut parser = Parser::new("dig");
            let head = format!(";; ->>HEADER<<- opcode: QUERY, status: {status}, id: 32560");
            let flags = ";; flags: qr rd ra; QUERY: 1, ANSWER: 0, AUTHORITY: 0, ADDITIONAL: 0";
            for line in [";; Got answer:", &head, flags, ""] {
                assert_eq!(parser.push(line), []);
            }
            parser.missing()
        };
        assert_eq!((told("NOERROR"), told("NXDOMAIN")), (None, None));
        assert_eq!(
            (told("SERVFAIL"), told("REFUSED")),
            (Some(NO_ANSWER), Some(NO_ANSWER))
        );
    }

    /// The real nmap, asked for two addresses of this machine: `scripts/neighbours.sh` compares.
    #[test]
    fn the_words_of_the_real_nmap_are_read() {
        let lines: Vec<_> = include_str!("../tests/nmap.xml").lines().collect();
        let found = [
            "no-answer 127.0.0.0 9961-10000/tcp",
            "open-port 127.0.0.1 10000/tcp snet-sensor-mgmt",
        ];
        assert_eq!(told("nmap", &lines), found);
        let parser = read(&lines);
        assert_eq!((parser.unanswered(), parser.missing()), (40, None));
    }

    #[test]
    fn a_port_without_a_host_is_told_of_nobody() {
        let open = r#"<port protocol="tcp" portid="1"><state state="open"/></port>"#;
        let host = r#"<host><address addr="192.0.2.1"/>"#;
        assert!(told("nmap", &[open]).is_empty());
        assert!(read(&[open, DONE]).missing().is_some());
        // The one of the host before is not its host either.
        assert_eq!(told("nmap", &[host, open, "</host><host>", open]).len(), 1);
        assert!(read(&[host, open, "</host><host>", open, DONE])
            .missing()
            .is_some());
    }

    #[test]
    fn ports_that_gave_no_answer_are_counted() {
        let lines = [
            r#"<host><address addr="192.0.2.1"/><ports><extraports state="closed" count="7">"#,
            r#"</extraports><extraports state="filtered" count="90"><extrareasons reason="no-response""#,
            r#" count="90" proto="tcp" ports="1-21,23-79,82-93"/></extraports>"#,
            r#"<port protocol="tcp" portid="22"><state state="filtered"/></port>"#,
            r#"<port protocol="tcp" portid="80"><state state="open"/></port>"#,
            r#"<port protocol="tcp" portid="81"><state state="closed"/></port></ports></host>"#,
            DONE,
        ];
        let parser = read(&lines);
        assert_eq!((parser.unanswered(), parser.missing()), (91, None));
        let found = [
            "no-answer 192.0.2.1 1-21,23-79,82-93/tcp",
            "no-answer 192.0.2.1 22/tcp",
            "open-port 192.0.2.1 80/tcp",
        ];
        assert_eq!(told("nmap", &lines), found);
        // A number that cannot be read is not taken for none.
        let odd = read(&[r#"<extraports state="filtered" count="many">"#, DONE]);
        assert_eq!((odd.unanswered(), odd.missing()), (0, Some(UNREAD)));
    }

    #[test]
    fn many_silent_ports_come_in_several_findings() {
        let ports: Vec<_> = (1..=1001).map(|p| (2 * p).to_string()).collect();
        let host = r#"<address addr="192.0.2.1"/><extraports state="filtered" count="1001">"#;
        let which = format!(r#"<extrareasons proto="tcp" ports="{}"/>"#, ports.join(","));
        let found = told("nmap", &[host, &which]);
        assert_eq!(found.len(), 3);
        assert_eq!(found[2], "no-answer 192.0.2.1 2002/tcp");
    }

    /// Every second port, on one line, in the pieces in which long lines come.
    #[test]
    fn the_longest_list_of_ports_is_read() {
        let ports: Vec<_> = (1..=65_535).map(|p| p.to_string()).collect();
        let host = r#"<address addr="192.0.2.1"/><extraports state="filtered" count="65535">"#;
        let line = format!(
            r#"{host}<extrareasons reason="é" proto="tcp" ports="{}"/>"#,
            ports.join(",")
        );
        let started = std::time::Instant::now();
        for size in [1 << 16, 100] {
            let mut parser = Parser::new("nmap");
            let pieces = line.as_bytes().chunks(size);
            let found: usize = pieces
                .map(|piece| parser.push(&String::from_utf8_lossy(piece)).len())
                .sum();
            parser.push(DONE);
            assert_eq!((found, parser.missing()), (132, None));
        }
        assert!(started.elapsed().as_secs() < 10);
    }

    /// The search goes on a few bytes before the end of the last piece, here inside of the `é`.
    #[test]
    fn a_search_goes_on_at_a_whole_letter() {
        let pieces = [
            r#"<address addr="192.0.2.1"/>"#,
            r#"<port protocol="tcp" portid="1"><state state="open"/>é123456"#,
            "</port>",
        ];
        assert_eq!(told("nmap", &pieces), ["open-port 192.0.2.1 1/tcp"]);
    }

    #[test]
    fn what_is_missing_is_never_taken_for_nothing() {
        let host = r#"<host><address addr="192.0.2.1"/>"#;
        let silent = r#"<extraports state="filtered" count="2">"#;
        for odd in [
            r#"<port protocol="tcp" portid="1"><state state='open'/></port>"#,
            r#"<port protocol="tcp" portid="x"><state state="open"/></port>"#,
            r#"<port portid="1"><state state="open"/></port>"#,
            &format!(r#"{silent}<extrareasons proto="tcp" ports="1-x"/>"#),
            &format!(r#"{silent}<extrareasons ports="1-2"/>"#),
        ] {
            assert_eq!(read(&[host, odd, DONE]).missing(), Some(UNREAD), "{odd}");
        }
        let old = format!(r#"{silent}<extrareasons reason="no-responses" count="2"/>"#);
        assert_eq!(read(&[host, &old, DONE]).missing(), Some(OLD));
        for odd in [
            r#"<target specification="x" status="skipped" reason="invalid"/>"#,
            r#"<host timedout="true"><address addr="192.0.2.1"/></host>"#,
        ] {
            assert_eq!(read(&[odd, DONE]).missing(), Some(HOSTS), "{odd}");
        }
        assert_eq!(
            read(&[r#"<target specification="x"/>"#, DONE]).missing(),
            None
        );
    }

    #[test]
    fn every_address_has_to_be_reported() {
        let reads = |total: &str| {
            let mut parser = Parser {
                addresses: Some(3),
                ..Parser::new("nmap")
            };
            parser.push(&format!("{DONE}<hosts up=\"1\" down=\"0\" {total}/>"));
            parser.missing()
        };
        assert_eq!(reads(r#"total="3""#), None);
        for less in [r#"total="1""#, r#"total="x""#, ""] {
            assert_eq!(reads(less), Some(HOSTS), "{less}");
        }
    }

    /// Wherever a line is cut in two, the same is found.
    #[test]
    fn a_piece_may_end_anywhere() {
        let text = [
            r#"<hosthint><address addr="192.0.2.7"/></hosthint><host starttime="1"><address addr="192.0.2.1"/>"#,
            r#"<hostnames></hostnames><ports><extraports state="filtered" count="1"><extrareasons"#,
            r#" proto="tcp" ports="9"/></extraports><port protocol="tcp" portid="80">"#,
            r#"<state state="open"/></port></ports></host>"#,
            DONE,
        ]
        .concat();
        let found = ["no-answer 192.0.2.1 9/tcp", "open-port 192.0.2.1 80/tcp"];
        for at in 0..=text.len() {
            let lines = [&text[..at], &text[at..]];
            assert_eq!(told("nmap", &lines), found, "{at}");
            assert_eq!(read(&lines).missing(), None, "{at}");
        }
    }

    #[test]
    fn a_name_that_begins_like_another_is_not_the_other() {
        let host = r#"<host><address addr="192.0.2.1"/>"#;
        let open = r#"<port protocol="tcp" portid="1"><state state="open"/></port>"#;
        for other in [
            "<hostnames>",
            "<hosthint>",
            "<hostscript>",
            "<hosts total=\"9\"/>",
            "<ports>",
            "<portused state=\"x\"/>",
            "<addresses>",
            "<targets status=\"skipped\"/>",
            "<finishedx exit=\"error\"/>",
        ] {
            let lines = [host, other, open, DONE];
            let found = told("nmap", &lines);
            assert_eq!(found, ["open-port 192.0.2.1 1/tcp"], "{other}");
            assert_eq!(read(&lines).missing(), None, "{other}");
        }
    }

    #[test]
    fn a_long_line_is_read_in_a_time_that_fits_its_length() {
        let started = std::time::Instant::now();
        let flood = "<port </port>".repeat(1_000_000);
        assert!(told("nmap", &[&flood, &"<address ".repeat(1_000_000)]).is_empty());
        let took = started.elapsed().as_secs();
        assert!(took < 10, "{took} s");
    }

    #[test]
    fn each_program_is_read_in_its_own_words() {
        assert_eq!(
            told("subfinder", &["a.example.com", "", "no name"]),
            ["subdomain a.example.com a.example.com"]
        );
        assert_eq!(
            told("gau", &["https://example.com/a?b", "example.com"]),
            ["known-url example.com https://example.com/a?b"]
        );
        let rows = [
            "fuzzer,domain,dns_a",
            "*original,example.com,192.0.2.1",
            "homoglyph,examp1e.com,192.0.2.9",
            "",
        ];
        assert_eq!(
            told("dnstwist", &rows),
            ["lookalike-domain examp1e.com homoglyph"]
        );
        assert!(told("whois", &["Domain Name: EXAMPLE.COM"]).is_empty());
    }
}
