//! What a program's output says, as [`Finding`]s, line by line while it runs.
//!
//! Output is untrusted text. It is read and never run, and a line that is not understood gives
//! nothing; the line itself still reaches the caller.

use serde::Serialize;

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

/// Reads the output of one program.
#[derive(Debug)]
pub struct Parser {
    tool: &'static str,
    /// What the program was pointed at, and for nmap the host it speaks about now.
    target: Target,
    /// nmap: the text after the last element that was read.
    rest: String,
}

impl Parser {
    pub fn new(tool: &'static str, target: Target) -> Self {
        let rest = String::new();
        Self { tool, target, rest }
    }

    /// What this line completes.
    pub fn push(&mut self, line: &str) -> Vec<Finding> {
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
            "nmap" => return self.nmap(line),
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
            let closing = match rest {
                _ if rest.starts_with("<address ") => "/>",
                _ if rest.starts_with("<port ") => "</port>",
                _ => {
                    rest = &rest[1..];
                    continue;
                }
            };
            let Some(length) = rest.find(closing) else {
                if rest.len() <= LONGEST {
                    self.rest = rest.into();
                }
                break;
            };
            let (element, after) = rest.split_at(length + closing.len());
            rest = after;
            if closing == "/>" {
                if let Ok(host @ Target::Range(_)) = Target::parse(attribute(element, "addr")) {
                    self.target = host;
                }
                continue;
            }
            let state = element.split_once("<state ").map_or("", |(_, s)| s);
            if attribute(state, "state") == "open" {
                let service = element.split_once("<service ").map_or("", |(_, s)| s);
                let of = |key| attribute(element, key);
                let (port, protocol) = (of("portid"), of("protocol"));
                let title = format!("{port}/{protocol} {}", attribute(service, "name"));
                out.push(Finding {
                    kind: "open-port",
                    target: self.target.clone(),
                    title: title.trim_end().into(),
                });
            }
        }
        out
    }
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
        let mut parser = Parser::new(tool, Target::parse("192.0.2.0/28").unwrap());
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
        let open = r#"<port protocol="tcp" portid="1"><state state="open"/></port>"#;
        let lines = ["<port ", &long, open];
        assert_eq!(told("nmap", &lines), ["open-port 192.0.2.0/28 1/tcp"]);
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
