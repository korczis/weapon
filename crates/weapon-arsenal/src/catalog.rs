//! The programs of the arsenal, as data. One engine runs them all, so a new one is an entry
//! here and, when its output is worth reading, a line in [`crate::parse`].
//!
//! An active entry has to hand its program every limit an engagement sets: a test refuses one
//! that does not. Handing a limit over is not enough, the program also has to keep to it and read
//! no other instructions. `docs/arsenal.md` says which programs failed that, and how.

use std::ffi::OsString;

use serde::Serialize;
use weapon_core::engagement::Action;
use weapon_core::providers::Program;
use weapon_core::{Danger, Ipv4Range};

use crate::surroundings::{find, passed};
use crate::target::{blocks, without, written, Target};

/// Whether a program sends anything to its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// It asks registries, archives or the configured name server. weapon has it send the target
    /// nothing, and the target may still be asked: `docs/arsenal.md` says when.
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
    /// Where it was found; its name alone until then.
    pub program: String,
    pub argv: Vec<String>,
}

use Arg::{Any, Fixed, Name, Networks, Ports, Rate};

pub const TOOLS: [Tool; 6] = [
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
        // `+short` would leave out the status, and an empty answer would look like a failed one.
        // Without `-q` it takes a name such as `ns` or `any` for the type of record to ask for.
        args: &[
            Fixed("+noall"),
            Fixed("+comments"),
            Fixed("+answer"),
            Fixed("-q"),
            Name,
        ],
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
        // No ping, no name lookups and no version probes, whose rate `--max-rate` does not limit.
        // In a local network nmap asks by ARP in spite of `-Pn`, if it may, and leaves out who is
        // silent; so that is turned off as well.
        args: &[
            Fixed("-sT"),
            Fixed("-n"),
            Fixed("-Pn"),
            Fixed("--disable-arp-ping"),
            Fixed("-p"),
            Ports,
            Fixed("--max-rate"),
            Rate,
            Fixed("-oX"),
            Fixed("-"),
            Networks,
        ],
    },
];

/// Every program with whether it can be started from here, in the environment it would get from `vars`.
pub fn programs(vars: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<Program> {
    let env = passed(vars);
    let one = |tool: &Tool| Program {
        name: tool.id,
        about: tool.about,
        active: tool.mode == Mode::Active,
        leaves: match tool.mode {
            Mode::Active => "packets, to the addresses the engagement permits",
            Mode::Passive => {
                "the name or address asked about, to registries, archives or name servers"
            }
        },
        danger: tool.danger(),
        missing: find(tool.program, &env).err(),
    };
    TOOLS.iter().map(one).collect()
}

pub fn get(id: &str) -> Result<&'static Tool, String> {
    let known = TOOLS.iter().find(|t| t.id == id);
    known.ok_or_else(|| {
        let names = TOOLS.map(|t| t.id).join(", ");
        format!("the arsenal has no `{id}`; it has {names}")
    })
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
            (Target::Ranges(ranges), Some(action)) => networks(ranges, action)?,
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
                Ports => argv.push(limit(|a| a.ports.clone())?),
                Rate => argv.push(limit(|a| a.rate.to_string())?),
            }
        }
        Ok(Plan {
            tool: self.id,
            mode: self.mode,
            target: target.clone(),
            networks,
            program: self.program.into(),
            argv,
        })
    }

    /// The command line with its blanks, for a reader.
    fn template(&self) -> String {
        let word = |arg: &Arg| match arg {
            Fixed(word) => *word,
            Any => "TARGET",
            Name => "NAME",
            Networks => "NETWORKS",
            Ports => "PORTS",
            Rate => "RATE",
        };
        let words: Vec<_> = self.args.iter().map(word).collect();
        format!("{} {}", self.program, words.join(" "))
    }
}

/// The most bytes of networks on a command line. macOS takes 1 MiB with the environment.
const LONGEST: usize = 1 << 19;

/// Refuse a range that is excluded as a whole: left out, it would look like one where nothing was
/// found.
pub(crate) fn none_excluded(ranges: &[Ipv4Range], action: &Action) -> Result<(), String> {
    let excluded = excluded(action)?;
    let gone = ranges
        .iter()
        .find(|r| without(&[**r], &excluded).is_empty());
    gone.map_or(Ok(()), |range| {
        Err(format!("every address of {} is excluded", written(range)))
    })
}

fn excluded(action: &Action) -> Result<Vec<Ipv4Range>, String> {
    action.exclude.iter().map(|e| Ipv4Range::parse(e)).collect()
}

/// The networks an action leaves of its target.
fn networks(ranges: &[Ipv4Range], action: &Action) -> Result<Vec<String>, String> {
    none_excluded(ranges, action)?;
    let excluded = excluded(action)?;
    let networks: Vec<_> = without(ranges, &excluded).iter().flat_map(blocks).collect();
    let length: usize = networks.iter().map(|n| n.len() + 1).sum();
    if length > LONGEST {
        return Err(format!(
            "the target without what is excluded has {} networks, too many for a command line",
            networks.len()
        ));
    }
    Ok(networks)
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
    use std::net::Ipv4Addr;

    #[test]
    fn a_target_that_is_excluded_or_too_long_is_refused() {
        let ranges = |text: &str| -> Vec<_> {
            let parts = text.split(',');
            parts.map(|one| Ipv4Range::parse(one).unwrap()).collect()
        };
        // The rest of the list would run, and nothing would say that this one did not.
        let why = networks(&ranges("192.0.2.6,192.0.2.0/30"), &action()).unwrap_err();
        assert_eq!(why, "every address of 192.0.2.0/30 is excluded");
        let holes = |n: u32| (0..n).map(|i| Ipv4Addr::from(0xC612_0001 + 2 * i).to_string());
        let with = |n| Action {
            exclude: holes(n).collect(),
            ..action()
        };
        let all = ranges("198.18.0.0/15");
        assert!(networks(&all, &with(1000)).is_ok());
        let why = networks(&all, &with(50_000)).unwrap_err();
        assert!(why.ends_with("too many for a command line"), "{why}");
    }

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
            let held = has(Ports) && has(Rate) && has(Networks);
            assert_eq!(held, tool.mode == Mode::Active, "{}", tool.id);
            assert_eq!(held, tool.danger() == Danger::High, "{}", tool.id);
            assert_eq!(get(tool.id).unwrap().id, tool.id);
        }
        assert_eq!(
            get("nope").unwrap_err(),
            "the arsenal has no `nope`; it has whois, dig, subfinder, gau, dnstwist, nmap"
        );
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
            "-sT -n -Pn --disable-arp-ping -p 80,443 --max-rate 50 -oX - 192.0.2.4 192.0.2.6/31"
        );
        // An exclusion is cut out of every range of a list.
        let hosts = Target::list("192.0.2.6,192.0.2.2-192.0.2.4,192.0.2.5").unwrap();
        let plan = get("nmap").unwrap().plan(&hosts, Some(&action())).unwrap();
        assert_eq!(plan.networks, ["192.0.2.4", "192.0.2.6"]);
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
            (&*dig.program, dig.argv.join(" ")),
            ("dig", "+noall +comments +answer -q example.com".into())
        );
        assert_eq!(plan("whois", &net).unwrap().argv, ["192.0.2.0/24"]);
        assert!(plan("dig", &net).unwrap_err().contains("takes a host name"));
    }
}
