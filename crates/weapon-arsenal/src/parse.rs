//! What a program's output says, as [`Finding`]s, line by line while it runs.
//!
//! Output is untrusted text. It is read and never run, and a line that is not understood gives
//! nothing; the line itself still reaches the caller.

use std::net::Ipv4Addr;

use serde::Serialize;
use weapon_core::Ipv4Range;

use crate::target::Target;

/// One thing a program found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub kind: &'static str,
    /// What it is about: for a scan of a network, the one address.
    pub target: Target,
    pub title: String,
}

/// The most of an unfinished element that is kept. It is looked at again with every line, so it
/// is short; an element of a port has a few hundred bytes.
const LONGEST: usize = 1 << 14;

/// The elements of nmap that are read, each with its end.
const ELEMENTS: [(&str, &str); 6] = [
    // Not `<hostnames>`, which stands between the address of a host and its ports.
    ("<host ", ">"),
    ("<host>", ">"),
    ("<address ", "/>"),
    ("<port ", "</port>"),
    ("<extraports ", ">"),
    ("<finished ", "/>"),
];

/// Reads the output of one program.
#[derive(Debug)]
pub struct Parser {
    tool: &'static str,
    /// nmap: the text after the last element that was read.
    rest: String,
    /// nmap: the host that the next ports belong to.
    host: Option<Target>,
    unanswered: u64,
    /// nmap: whether it said that it is done, and whether a part before that was not understood.
    done: bool,
    lost: bool,
}

impl Parser {
    pub fn new(tool: &'static str) -> Self {
        Self {
            tool,
            rest: String::new(),
            host: None,
            unanswered: 0,
            done: false,
            lost: false,
        }
    }

    /// How many ports gave no answer, so that nobody knows whether they are open.
    pub fn unanswered(&self) -> u64 {
        self.unanswered
    }

    /// Whether the output has its end. nmap writes one; an exit code of 0 alone does not say that
    /// everything was written and read. The other programs have no such mark.
    pub fn whole(&self) -> bool {
        self.tool != "nmap" || (self.done && !self.lost)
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
        let text = std::mem::take(&mut self.rest);
        let (mut rest, mut out) = (&*text, Vec::new());
        while let Some(start) = rest.find('<') {
            rest = &rest[start..];
            let known = ELEMENTS.iter().find(|(name, _)| rest.starts_with(name));
            let Some((name, closing)) = known else {
                rest = &rest[1..];
                continue;
            };
            let Some(length) = rest.find(closing) else {
                if rest.len() <= LONGEST {
                    self.rest = rest.into();
                } else {
                    self.lost = true;
                }
                break;
            };
            let (element, after) = rest.split_at(length + closing.len());
            rest = after;
            match *name {
                "<host " | "<host>" => self.host = None,
                "<address " => {
                    // A host in the same network has a hardware address as well.
                    if let Ok(host) = attribute(element, "addr").parse::<Ipv4Addr>() {
                        let (start, end) = (host.into(), host.into());
                        self.host = Some(Target::Ranges(vec![Ipv4Range { start, end }]));
                    }
                }
                "<extraports " if answered(element) => {}
                // Ports of the same state are told as a number.
                "<extraports " => match attribute(element, "count").parse::<u64>() {
                    Ok(count) => self.unanswered = self.unanswered.saturating_add(count),
                    Err(_) => self.lost = true,
                },
                "<finished " => self.done = attribute(element, "exit") == "success",
                _ => out.extend(self.port(element)),
            }
        }
        out
    }

    fn port(&mut self, element: &str) -> Option<Finding> {
        let state = element.split_once("<state ").map_or("", |(_, s)| s);
        if !answered(state) {
            self.unanswered = self.unanswered.saturating_add(1);
        }
        if attribute(state, "state") != "open" {
            return None;
        }
        // An open port of nobody is not told as one of somebody.
        self.lost |= self.host.is_none();
        let service = element.split_once("<service ").map_or("", |(_, s)| s);
        let of = |key| attribute(element, key);
        let (port, protocol) = (of("portid"), of("protocol"));
        let title = format!("{port}/{protocol} {}", attribute(service, "name"));
        Some(Finding {
            kind: "open-port",
            target: self.host.clone()?,
            title: title.trim_end().into(),
        })
    }
}

/// Whether the state of a port is known: something answered for it.
fn answered(state: &str) -> bool {
    matches!(attribute(state, "state"), "open" | "closed")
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
        assert!(!read(&lines).whole());
        assert!(read(&[host, open, DONE]).whole());
    }

    const DONE: &str = r#"<runstats><finished time="1" summary="x" exit="success"/></runstats>"#;

    fn read(lines: &[&str]) -> Parser {
        let mut parser = Parser::new("nmap");
        lines.iter().for_each(|l| drop(parser.push(l)));
        parser
    }

    #[test]
    fn a_scan_is_whole_when_nmap_says_that_it_is_done() {
        assert!(read(&["<nmaprun>", DONE, "</nmaprun>"]).whole());
        let failed = DONE.replace("success", "error");
        let cut = &DONE[..DONE.len() - 20];
        for lines in [&[] as &[&str], &["<nmaprun><host>"], &[&failed], &[cut]] {
            assert!(!read(lines).whole(), "{lines:?}");
        }
        // The other programs do not say when they are done.
        assert!(Parser::new("whois").whole());
    }

    /// Lines of nmap 7.993, asked for two addresses of this machine.
    #[test]
    fn the_words_of_the_real_nmap_are_read() {
        let lines = [
            r#"<scaninfo type="connect" protocol="tcp" numservices="2" services="22,80"/>"#,
            r#"<host starttime="1" endtime="2"><status state="up" reason="user-set" reason_ttl="0"/>"#,
            r#"<address addr="127.0.0.1" addrtype="ipv4"/>"#,
            "<hostnames>",
            "</hostnames>",
            r#"<ports><port protocol="tcp" portid="22"><state state="open" reason="syn-ack" reason_ttl="0"/><service name="ssh" method="table" conf="3"/></port>"#,
            r#"<port protocol="tcp" portid="80"><state state="closed" reason="conn-refused" reason_ttl="0"/><service name="http" method="table" conf="3"/></port>"#,
            "</ports>",
            r#"<times srtt="31" rttvar="2825" to="100000"/>"#,
            "</host>",
            r#"<host starttime="1" endtime="2"><status state="up" reason="user-set" reason_ttl="0"/>"#,
            r#"<address addr="127.0.0.2" addrtype="ipv4"/>"#,
            "<hostnames>",
            "</hostnames>",
            r#"<ports><port protocol="tcp" portid="22"><state state="filtered" reason="no-response" reason_ttl="0"/><service name="ssh" method="table" conf="3"/></port>"#,
            "</ports>",
            "</host>",
            r#"<runstats><finished time="2" timestr="now" summary="2 IP addresses (2 hosts up) scanned" elapsed="1.33" exit="success"/><hosts up="2" down="0" total="2"/>"#,
            "</runstats>",
            "</nmaprun>",
        ];
        assert_eq!(told("nmap", &lines), ["open-port 127.0.0.1 22/tcp ssh"]);
        let parser = read(&lines);
        assert_eq!((parser.unanswered(), parser.whole()), (1, true));
    }

    #[test]
    fn a_port_without_a_host_is_told_of_nobody() {
        let open = r#"<port protocol="tcp" portid="1"><state state="open"/></port>"#;
        let host = r#"<host><address addr="192.0.2.1"/>"#;
        assert!(told("nmap", &[open]).is_empty());
        assert!(!read(&[open, DONE]).whole());
        // The one of the host before is not its host either.
        assert_eq!(told("nmap", &[host, open, "</host><host>", open]).len(), 1);
        assert!(!read(&[host, open, "</host><host>", open, DONE]).whole());
    }

    #[test]
    fn ports_that_gave_no_answer_are_counted() {
        let lines = [
            r#"<host><address addr="192.0.2.1"/><ports><extraports state="closed" count="7">"#,
            r#"</extraports><extraports state="filtered" count="90"><extrareasons reason="no-response""#,
            r#" count="90"/></extraports><port protocol="tcp" portid="22"><state state="filtered"/></port>"#,
            r#"<port protocol="tcp" portid="80"><state state="open"/></port>"#,
            r#"<port protocol="tcp" portid="81"><state state="closed"/></port></ports></host>"#,
            DONE,
        ];
        let parser = read(&lines);
        assert_eq!((parser.unanswered(), parser.whole()), (91, true));
        // A number that cannot be read is not taken for none.
        let odd = read(&[r#"<extraports state="filtered" count="many">"#, DONE]);
        assert_eq!((odd.unanswered(), odd.whole()), (0, false));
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
