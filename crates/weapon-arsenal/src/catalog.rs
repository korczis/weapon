//! The programs of the arsenal, as data. One engine runs them all, so a new one is an entry
//! here and, when its output is worth reading, a line in [`crate::parse`].
//!
//! An active entry has to hand its program every limit an engagement sets: a test refuses one
//! that does not. That is why httpx, nuclei, katana and nikto are absent. They count requests
//! and not packets, or open connections to ports and hosts nobody named.

use serde::Serialize;
use weapon_core::engagement::Action;
use weapon_core::{Danger, Ipv4Range};

use crate::target::{blocks, without, Target};

/// Whether a program sends anything to its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// It asks registries, archives or the configured name server, never the target.
    Passive,
    /// It sends packets to the target.
    Active,
}

/// One piece of a command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arg {
    /// A word as it stands.
    Fixed(&'static str),
    /// The target as it was given: a name, or addresses.
    Any,
    /// The target, which has to be a host name.
    Name,
    /// The permitted networks, one word each.
    Networks,
    /// The permitted networks as one word, with commas.
    NetworkList,
    /// The permitted ports.
    Ports,
    /// The permitted packets per second.
    Rate,
}

/// One program.
#[derive(Debug)]
pub struct Tool {
    pub id: &'static str,
    /// Looked up on `PATH`.
    pub program: &'static str,
    pub mode: Mode,
    pub about: &'static str,
    pub args: &'static [Arg],
}

/// The command line that would run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub tool: &'static str,
    pub mode: Mode,
    pub target: Target,
    /// What an active program may touch, the excluded addresses left out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub networks: Vec<String>,
    pub program: &'static str,
    pub argv: Vec<String>,
}

use Arg::{Any, Fixed, Name, NetworkList, Networks, Ports, Rate};

pub const TOOLS: [Tool; 7] = [
    Tool {
        id: "whois",
        program: "whois",
        mode: Mode::Passive,
        about: "Who registered a domain or an address, from the registry",
        args: &[Any],
    },
    Tool {
        id: "dig",
        program: "dig",
        mode: Mode::Passive,
        about: "The addresses of a name, from the configured name server",
        args: &[Fixed("+short"), Name],
    },
    Tool {
        id: "subfinder",
        program: "subfinder",
        mode: Mode::Passive,
        about: "Subdomains that public sources know",
        args: &[Fixed("-silent"), Fixed("-duc"), Fixed("-d"), Name],
    },
    Tool {
        id: "gau",
        program: "gau",
        mode: Mode::Passive,
        about: "Addresses of pages that web archives know",
        args: &[Name],
    },
    Tool {
        id: "dnstwist",
        program: "dnstwist",
        mode: Mode::Passive,
        about: "Registered domains that look like a name",
        args: &[Fixed("--registered"), Fixed("--format"), Fixed("csv"), Name],
    },
    Tool {
        id: "nmap",
        program: "nmap",
        mode: Mode::Active,
        about: "Open TCP ports, by connecting to them",
        // No ping, no name lookups and no version probes: `--max-rate` does not hold for the last.
        args: &[
            Fixed("-sT"),
            Fixed("-n"),
            Fixed("-Pn"),
            Fixed("-p"),
            Ports,
            Fixed("--max-rate"),
            Rate,
            Fixed("-oX"),
            Fixed("-"),
            Networks,
        ],
    },
    Tool {
        id: "naabu",
        program: "naabu",
        mode: Mode::Active,
        about: "Open TCP ports, by connecting to them",
        // An empty configuration, because naabu's own file can add ports and programs.
        args: &[
            Fixed("-silent"),
            Fixed("-duc"),
            Fixed("-no-stdin"),
            Fixed("-config"),
            Fixed("/dev/null"),
            Fixed("-Pn"),
            Fixed("-s"),
            Fixed("c"),
            Fixed("-p"),
            Ports,
            Fixed("-rate"),
            Rate,
            Fixed("-host"),
            NetworkList,
        ],
    },
];

pub fn get(id: &str) -> Result<&'static Tool, String> {
    let known = TOOLS.iter().find(|t| t.id == id);
    known.ok_or_else(|| format!("the arsenal has no `{id}`"))
}

impl Tool {
    /// An active program is `high`, so it also waits for elevated mode.
    pub fn danger(&self) -> Danger {
        match self.mode {
            Mode::Passive => Danger::Medium,
            Mode::Active => Danger::High,
        }
    }

    /// The command line for a target. An active program gets what was permitted, without the
    /// excluded addresses.
    pub fn plan(&self, target: &Target, permitted: Option<&Action>) -> Result<Plan, String> {
        let networks = match (target, permitted) {
            (Target::Range(range), Some(action)) => networks(*range, action)?,
            _ => Vec::new(),
        };
        let limit = |read: fn(&Action) -> String| {
            let read = permitted.map(read);
            read.ok_or_else(|| format!("`{}` needs what was permitted", self.id))
        };
        let mut argv = Vec::new();
        for arg in self.args {
            match arg {
                Fixed(word) => argv.push(word.to_string()),
                Any => argv.push(target.to_string()),
                Name if matches!(target, Target::Name(_)) => argv.push(target.to_string()),
                Name => return Err(format!("`{}` takes a host name", self.id)),
                Networks => argv.extend(networks.iter().cloned()),
                NetworkList => argv.push(networks.join(",")),
                Ports => argv.push(limit(|a| a.ports.clone())?),
                Rate => argv.push(limit(|a| a.rate.to_string())?),
            }
        }
        Ok(Plan {
            tool: self.id,
            mode: self.mode,
            target: target.clone(),
            networks,
            program: self.program,
            argv,
        })
    }

    /// The command line with its blanks, for a reader.
    fn template(&self) -> String {
        let word = |arg: &Arg| match arg {
            Fixed(word) => *word,
            Any => "TARGET",
            Name => "NAME",
            Networks | NetworkList => "NETWORKS",
            Ports => "PORTS",
            Rate => "RATE",
        };
        let words: Vec<_> = self.args.iter().map(word).collect();
        format!("{} {}", self.program, words.join(" "))
    }
}

/// The networks an action leaves of its target.
fn networks(range: Ipv4Range, action: &Action) -> Result<Vec<String>, String> {
    let excluded: Result<Vec<_>, _> = action.exclude.iter().map(|e| Ipv4Range::parse(e)).collect();
    let left = without(range, &excluded?);
    if left.is_empty() {
        return Err("every address of the target is excluded".into());
    }
    Ok(left.iter().flat_map(blocks).collect())
}

/// Every program as a Markdown table, the one in `docs/arsenal.md`.
pub fn table() -> String {
    let mut out =
        String::from("| Tool | Mode | What it tells | Command |\n| --- | --- | --- | --- |\n");
    for tool in &TOOLS {
        let mode = match tool.mode {
            Mode::Passive => "passive",
            Mode::Active => "active",
        };
        let (id, about) = (tool.id, tool.about);
        out += &format!("| `{id}` | {mode} | {about} | `{}` |\n", tool.template());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action() -> Action {
        Action {
            targets: vec!["192.0.2.0/29".into()],
            exclude: vec!["192.0.2.0/30".into(), "192.0.2.5".into()],
            ports: "80,443".into(),
            rate: 50,
            seconds: 10,
            offline: false,
        }
    }

    #[test]
    fn an_active_program_is_handed_every_limit() {
        for tool in &TOOLS {
            let has = |arg: Arg| tool.args.contains(&arg);
            let held = has(Ports) && has(Rate) && (has(Networks) || has(NetworkList));
            assert_eq!(held, tool.mode == Mode::Active, "{}", tool.id);
            assert_eq!(held, tool.danger() == Danger::High, "{}", tool.id);
            assert_eq!(get(tool.id).unwrap().id, tool.id);
        }
        assert!(get("nope").unwrap_err().contains("no `nope`"));
    }

    #[test]
    fn a_scan_names_only_what_was_permitted() {
        let target = Target::parse("192.0.2.0/29").unwrap();
        let line = |id: &str| {
            get(id)
                .unwrap()
                .plan(&target, Some(&action()))
                .unwrap()
                .argv
        };
        assert_eq!(
            line("nmap").join(" "),
            "-sT -n -Pn -p 80,443 --max-rate 50 -oX - 192.0.2.4 192.0.2.6/31"
        );
        let naabu = line("naabu").join(" ");
        let end = "-p 80,443 -rate 50 -host 192.0.2.4,192.0.2.6/31";
        assert!(naabu.ends_with(end), "{naabu}");
        let nothing = Action {
            exclude: vec!["192.0.2.0/24".into()],
            ..action()
        };
        let why = get("nmap").unwrap().plan(&target, Some(&nothing));
        assert!(why.unwrap_err().contains("is excluded"));
        let why = get("nmap").unwrap().plan(&target, None).unwrap_err();
        assert!(why.contains("needs what was permitted"));
    }

    #[test]
    fn a_question_names_its_target() {
        let name = Target::parse("example.com").unwrap();
        let net = Target::parse("192.0.2.0/24").unwrap();
        let plan = |id: &str, target| get(id).unwrap().plan(target, None);
        let dig = plan("dig", &name).unwrap();
        assert_eq!(
            (dig.program, dig.argv.join(" ")),
            ("dig", "+short example.com".into())
        );
        assert_eq!(plan("whois", &net).unwrap().argv, ["192.0.2.0/24"]);
        assert!(plan("dig", &net).unwrap_err().contains("takes a host name"));
    }

    #[test]
    fn the_document_holds_this_table() {
        let doc = include_str!("../../../docs/arsenal.md");
        let table = table();
        assert!(doc.contains(&table), "docs/arsenal.md needs:\n{table}");
    }
}
