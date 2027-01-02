//! The programs of the arsenal, as data. One engine runs them all, so a new one is an entry
//! here: what it takes and gives, its command line, and the reader of its output from
//! [`crate::parse`]. Those of git stand in `git.rs`, those of ffmpeg in `media.rs`. `tests/conformance.rs` holds every entry to the same questions.
//!
//! An active entry has to hand its program every limit an engagement sets: a test refuses one
//! that does not. Handing a limit over is not enough, the program also has to keep to it and read
//! no other instructions. `docs/arsenal.md` says which programs failed that, and how.

use std::ffi::OsString;

use serde::Serialize;
use serde_json::Value;
use weapon_core::engagement::Action;
use weapon_core::providers::Program;
use weapon_core::{Danger, Ipv4Range};

use crate::gate;
use crate::git;
use crate::media;
use crate::param::{self, Given, Kind, Limit, Param, Source, Spelling, Words};
use crate::parse::{self, Parser, Reader};
use crate::surroundings::{find, passed};
use crate::target::{blocks, without, written, Target};

/// Whether a program sends anything to its target. Another crate has to say what it does with a mode
/// that it does not know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Mode {
    /// It asks registries, archives or the configured name server. weapon has it send the target
    /// nothing, and the target may still be asked: `docs/arsenal.md` says when.
    Passive,
    /// It sends packets to the target.
    Active,
    /// It has no target and sends nothing. It works on what the one at the command line gives it.
    Local,
}

impl Mode {
    /// Every mode.
    pub const ALL: [Self; 3] = [Self::Passive, Self::Active, Self::Local];

    /// Whether a caller over HTTP, MCP or Rhai may ask a program of this mode by itself. Only a mode
    /// that is named here is open, so a new one is closed until somebody decides (ADR 0017, ADR 0027).
    pub fn answers_callers(self) -> bool {
        self == Self::Passive
    }
}

/// One piece of a command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arg {
    /// A word as it stands.
    Fixed(&'static str),
    /// The place of a parameter.
    Takes(Param),
}

/// One thing a program tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Gives {
    /// The kind of [`crate::Finding`], or `line` for the output as it stands.
    pub name: &'static str,
    /// What its title is; of an open port, the part before the protocol.
    pub kind: Kind,
}

/// What an exit code means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Exit {
    /// Nothing for every other code.
    pub code: Option<i32>,
    pub means: &'static str,
}

/// Options of a program that weapon does not offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LeftOut {
    /// With blanks between them.
    pub flags: &'static str,
    pub why: &'static str,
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
    /// The variables it gets, each as `NAME=VALUE`. Only a local program has any: every other one gets
    /// those of [`crate::surroundings`].
    pub env: &'static [&'static str],
    pub gives: &'static [Gives],
    pub exits: &'static [Exit],
    /// As the help of the program names them.
    pub leaves_out: &'static [LeftOut],
    /// Makes the reader of its output, from how many addresses it was given where that is known.
    pub reader: fn(Option<u64>) -> Box<dyn Reader>,
}

/// What a tool says of itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Described {
    pub id: &'static str,
    pub about: &'static str,
    pub mode: Mode,
    /// The kinds of what it can be pointed at.
    pub takes: Vec<Kind>,
    pub gives: &'static [Gives],
    pub exits: &'static [Exit],
    pub leaves_out: &'static [LeftOut],
    /// The JSON Schema of its parameters.
    pub schema: Value,
}

/// A wrapped tool. There is no way to run one here: a run needs a [`crate::Cleared`], and a second
/// way would lead past the gate.
pub trait Wrapped {
    fn describe(&self) -> Described;

    /// The command line for a target, which a local program has none of, and the values a caller gives. Networks, ports and rate come
    /// only from what was permitted, without the excluded addresses.
    fn plan(
        &self,
        target: Option<&Target>,
        given: Given,
        permitted: Option<&Action>,
    ) -> Result<Plan, String>;

    /// The reader of what a planned run writes.
    fn read(&self, plan: &Plan) -> Parser;
}

/// The command line that would run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub tool: &'static str,
    pub mode: Mode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    /// What an active program may touch, the excluded addresses left out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub networks: Vec<String>,
    /// Where it was found; its name alone until then.
    pub program: String,
    pub argv: Vec<String>,
    /// The whole environment of a local program.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<&'static str>,
    /// The file whose content the program gets on its stdin, or [`STDIN`]. Nothing for one that gets no
    /// input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// The program gets that file itself and not a copy of its content.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub handed: bool,
    /// The file that weapon makes for its output. Nothing for one whose output is told.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

/// The input of a program is what weapon itself gets on its stdin.
pub const STDIN: &str = "-";

use Arg::{Fixed, Takes};

const NAME: Param = Param {
    name: "name",
    kind: Kind::Host,
    help: Words {
        en: "The host name to ask about",
        cs: "Jméno, na které se ptát",
    },
    ..TARGET
};

const TARGET: Param = Param {
    name: "target",
    kind: Kind::Target,
    source: Source::Target,
    spelling: Spelling::Positional,
    unit: None,
    min: None,
    max: None,
    default: None,
    required: true,
    repeatable: false,
    conflicts: &[],
    help: Words {
        en: "The host name or the addresses to ask about",
        cs: "Jméno nebo adresy, na které se ptát",
    },
};

const NETWORKS: Param = Param {
    name: "networks",
    kind: Kind::Networks,
    source: Source::Permit(Limit::Networks),
    repeatable: true,
    help: Words {
        en: "The permitted networks, one word each",
        cs: "Povolené sítě, každá jako jedno slovo",
    },
    ..TARGET
};

const PORTS: Param = Param {
    name: "ports",
    kind: Kind::Ports,
    source: Source::Permit(Limit::Ports),
    spelling: Spelling::Flag("-p"),
    help: Words {
        en: "The permitted TCP ports",
        cs: "Povolené porty TCP",
    },
    ..TARGET
};

const RATE: Param = Param {
    name: "rate",
    kind: Kind::Int,
    source: Source::Permit(Limit::Rate),
    spelling: Spelling::Flag("--max-rate"),
    unit: Some("packets per second"),
    min: Some(1),
    help: Words {
        en: "The permitted rate",
        cs: "Povolená rychlost",
    },
    ..TARGET
};

/// What jq works on. Without it, it is what weapon gets on its stdin.
const INPUT: Param = Param {
    name: "input",
    kind: Kind::InFile,
    source: Source::Caller,
    spelling: Spelling::Stdin,
    required: false,
    help: Words {
        en: "The file to read; without it, what comes on stdin",
        cs: "Soubor, který se má číst; bez něj to, co přijde na stdin",
    },
    ..TARGET
};

const FILTER: Param = Param {
    name: "filter",
    kind: Kind::Filter,
    spelling: Spelling::Positional,
    required: true,
    help: Words {
        en: "What to do with each JSON value, in the language of jq",
        cs: "Co udělat s každou hodnotou JSON, v jazyce jq",
    },
    ..INPUT
};

/// An option of jq that is on or off.
const SWITCH: Param = Param {
    kind: Kind::Flag,
    ..INPUT
};

/// The options left out were compared with the help of whois of macOS 26, dig 9.10.6, subfinder
/// 2.17.0, dnstwist 20250130, nmap 7.993 and jq 1.8.2 and 1.7.1, those of git with the manual of 2.56.1,
/// and those of ffmpeg and ffprobe with the help of 9.1.
/// Exit codes above 0 were seen on them. A dig that cannot open the file of `-f` is not listed, since weapon
/// never gives one: this dig ended with 10, and by the source of BIND 9.18 and 9.20 those end with 8. gau was
/// not installed: its entry follows its published source.
pub const TOOLS: [Tool; 18] = [
    Tool {
        id: "whois",
        program: "whois",
        mode: Mode::Passive,
        about: "Who registered a domain or an address, from the registry",
        args: &[Takes(TARGET)],
        env: &[],
        gives: &[Gives {
            name: "line",
            kind: Kind::Text,
        }],
        exits: &[
            Exit {
                code: Some(0),
                means: "It asked, which does not say that a record exists",
            },
            Exit {
                code: Some(64),
                means: "It did not understand its command line, on macOS",
            },
            Exit {
                code: None,
                means: "The program failed",
            },
        ],
        leaves_out: &[
            LeftOut {
                flags: "-a -A -b -c -f -g -h -i -I -k -l -m -p -P -r",
                why: "It sends the question to a server the caller names, and passive programs \
                      ask only the usual ones",
            },
            LeftOut {
                flags: "-Q -R",
                why: "The program follows referrals by default, and that finds the record",
            },
            LeftOut {
                flags: "-S",
                why: "It changes how the question is put, and no reader of the output needs it",
            },
        ],
        reader: parse::unread,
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
            Takes(Param {
                spelling: Spelling::Flag("-q"),
                ..NAME
            }),
        ],
        env: &[],
        gives: &[Gives {
            name: "line",
            kind: Kind::Text,
        }],
        exits: &[
            Exit {
                code: Some(0),
                means: "A name server answered, also when the name does not exist or the server \
                        failed",
            },
            Exit {
                code: Some(1),
                means: "It did not understand its command line",
            },
            Exit {
                code: Some(9),
                means: "No name server answered",
            },
            Exit {
                code: Some(10),
                means: "It failed inside",
            },
            Exit {
                code: None,
                means: "The program failed",
            },
        ],
        leaves_out: &[
            LeftOut {
                flags: "-4 -6 -b -p -k -y +subnet +trace +nssearch",
                why: "It changes who is asked or what they learn, and a passive program asks the \
                      configured name server",
            },
            LeftOut {
                flags: "-c -t -x -i",
                why: "It asks for another record than the addresses of a name; that needs a \
                      parameter of its own and is not built",
            },
            LeftOut {
                flags: "-f",
                why: "It reads or writes a file, and weapon passes the output on itself",
            },
            LeftOut {
                flags: "-h -v -m",
                why: "It tells of the program and not of a target",
            },
            LeftOut {
                flags: "+aaonly +adflag +besteffort +bufsize +cdflag +dnssec +edns +ednsflags \
                        +ednsnegotiation +ednsopt +noednsopt +expire +fail +ignore +keepopen \
                        +nsid +opcode +recurse +retry +tcp +vc +time +tries",
                why: "It tunes the question for those who look after name servers",
            },
            LeftOut {
                flags: "+defname +domain +search +showsearch +ndots",
                why: "It would ask for another name than the one given",
            },
            LeftOut {
                flags: "-u +additional +authority +cl +cmd +crypto +identify +idnout +multiline \
                        +onesoa +qr +question +rrcomments +short +split +stats +ttlid",
                why: "It changes the form of the output, which has to stay the one the reader \
                      knows",
            },
        ],
        reader: parse::dig,
    },
    Tool {
        id: "subfinder",
        program: "subfinder",
        mode: Mode::Passive,
        about: "Subdomains that public sources know",
        args: &[
            Fixed("-silent"),
            Fixed("-duc"),
            Takes(Param {
                spelling: Spelling::Flag("-d"),
                ..NAME
            }),
        ],
        env: &[],
        gives: &[Gives {
            name: "subdomain",
            kind: Kind::Host,
        }],
        exits: &[
            Exit {
                code: Some(0),
                means: "It asked its sources, which does not say that each one answered",
            },
            Exit {
                code: Some(1),
                means: "It could not ask",
            },
            Exit {
                code: Some(2),
                means: "It did not understand its command line",
            },
            Exit {
                code: None,
                means: "The program failed",
            },
        ],
        leaves_out: &[
            LeftOut {
                flags: "-dL -list -o -output -oD -output-dir -rL -rlist",
                why: "It reads or writes a file, and weapon passes the output on itself",
            },
            LeftOut {
                flags: "-config -pc -provider-config",
                why: "It runs with an empty home and without keys",
            },
            LeftOut {
                flags: "-nW -active -oI -ip -r",
                why: "It asks name servers about what it finds, and the target can run them",
            },
            LeftOut {
                flags: "-proxy -up -update",
                why: "It sends to somebody else than the sources",
            },
            LeftOut {
                flags: "-s -sources -recursive -all -es -exclude-sources -m -match -f -filter \
                        -match-regex -filter-regex -ei -exclude-ip -mr -max-results",
                why: "It chooses among sources or results; that needs a parameter of its own and \
                      is not built",
            },
            LeftOut {
                flags: "-rl -rate-limit -rls -rate-limits -t -timeout -max-time -rsr \
                        -response-size-read",
                why: "Its own defaults spare the sources, and weapon ends a lookup that takes \
                      too long",
            },
            LeftOut {
                flags: "-oJ -json -cs -collect-sources -v -nc -no-color",
                why: "It changes the form of the output, which has to stay the one the reader \
                      knows",
            },
            LeftOut {
                flags: "-version -ls -list-sources -stats",
                why: "It tells of the program and not of a target",
            },
        ],
        reader: parse::subfinder,
    },
    Tool {
        id: "gau",
        program: "gau",
        mode: Mode::Passive,
        about: "Addresses of pages that web archives know",
        args: &[Takes(NAME)],
        env: &[],
        gives: &[Gives {
            name: "known-url",
            kind: Kind::Url,
        }],
        exits: &[
            Exit {
                code: Some(0),
                means: "It asked the archives, which does not say that each one answered",
            },
            Exit {
                code: None,
                means: "The program failed",
            },
        ],
        leaves_out: &[
            LeftOut {
                flags: "--o",
                why: "It reads or writes a file, and weapon passes the output on itself",
            },
            LeftOut {
                flags: "--config",
                why: "It runs with an empty home and without keys",
            },
            LeftOut {
                flags: "--proxy",
                why: "It sends to somebody else than the archives",
            },
            LeftOut {
                flags: "--blacklist --fc --from --ft --fp --mc --mt --providers --subs --to",
                why: "It chooses among archives or results; that needs a parameter of its own \
                      and is not built",
            },
            LeftOut {
                flags: "--retries --timeout --threads",
                why: "Its own defaults spare the archives, and weapon ends a lookup that takes \
                      too long",
            },
            LeftOut {
                flags: "--json --verbose",
                why: "It changes the form of the output, which has to stay the one the reader \
                      knows",
            },
            LeftOut {
                flags: "--version",
                why: "It tells of the program and not of a target",
            },
        ],
        reader: parse::gau,
    },
    Tool {
        id: "dnstwist",
        program: "dnstwist",
        mode: Mode::Passive,
        about: "Registered domains that look like a name",
        args: &[
            Fixed("--registered"),
            Fixed("--format"),
            Fixed("csv"),
            Takes(NAME),
        ],
        env: &[],
        gives: &[Gives {
            name: "lookalike-domain",
            kind: Kind::Host,
        }],
        exits: &[
            Exit {
                code: Some(0),
                means: "It ended by itself",
            },
            Exit {
                code: Some(2),
                means: "It did not understand its command line",
            },
            Exit {
                code: None,
                means: "The program failed",
            },
        ],
        leaves_out: &[
            LeftOut {
                flags: "-d --dictionary -o --output --tld --screenshots",
                why: "It reads or writes a file, and weapon passes the output on itself",
            },
            LeftOut {
                flags: "-b --banners -m --mxcheck --lsh --lsh-url -p --phash --phash-url \
                        --useragent",
                why: "It connects to the machines it finds, and the program is passive",
            },
            LeftOut {
                flags: "-w --whois -g --geoip --nameservers",
                why: "It asks somebody else than the configured name server",
            },
            LeftOut {
                flags: "--fuzzers -t --threads",
                why: "It chooses how much is tried; that needs a parameter of its own and is not \
                      built",
            },
            LeftOut {
                flags: "-u --unregistered -a --all",
                why: "It tells of other names or records than the reader knows",
            },
        ],
        reader: parse::dnstwist,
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
            Takes(PORTS),
            Takes(RATE),
            Fixed("-oX"),
            Fixed("-"),
            Takes(NETWORKS),
        ],
        env: &[],
        gives: &[
            Gives {
                name: "open-port",
                kind: Kind::Ports,
            },
            Gives {
                name: "no-answer",
                kind: Kind::Ports,
            },
        ],
        exits: &[
            Exit {
                code: Some(0),
                means: "It ended by itself; only the end of its output says that the scan is \
                        whole",
            },
            Exit {
                code: Some(255),
                means: "It did not understand its command line",
            },
            Exit {
                code: None,
                means: "The program failed",
            },
        ],
        leaves_out: &[
            LeftOut {
                flags: "-iL -iR --exclude --excludefile --resume",
                why: "Addresses come only from what was permitted, with the excluded ones cut \
                      out",
            },
            LeftOut {
                flags: "--exclude-ports -F --top-ports --port-ratio",
                why: "Ports come only from what was permitted",
            },
            LeftOut {
                flags: "-sL -sn -PS -PA -PU -PY -PE -PP -PM -PO --traceroute",
                why: "It looks for machines with packets that are no connection to a permitted \
                      port",
            },
            LeftOut {
                flags: "-R --dns-servers --system-dns",
                why: "It tells a name server what is scanned",
            },
            LeftOut {
                flags: "-sS -sA -sW -sM -sU -sN -sF -sX --scanflags -sI -sY -sZ -sO -b",
                why: "It sends other packets than an ordinary connection, and some need root or \
                      a third machine",
            },
            LeftOut {
                flags: "-sV --version-intensity --version-light --version-all --version-trace \
                        -sC --script --script-args --script-args-file --script-trace \
                        --script-updatedb --script-help -O --osscan-limit --osscan-guess -A",
                why: "It talks to what it finds, and the permitted rate does not limit that",
            },
            LeftOut {
                flags: "-r -T --min-hostgroup --max-hostgroup --min-parallelism \
                        --max-parallelism --min-rtt-timeout --max-rtt-timeout \
                        --initial-rtt-timeout --max-retries --host-timeout --scan-delay \
                        --max-scan-delay --min-rate",
                why: "The pace comes only from the permitted rate and time",
            },
            LeftOut {
                flags: "-f --mtu -D -S -e -g --source-port --proxies --data --data-string \
                        --data-length --ip-options --ttl --spoof-mac --badsum --send-eth \
                        --send-ip --privileged --unprivileged",
                why: "It changes the packets or who seems to send them, and a permitted scan can \
                      be seen for what it is",
            },
            LeftOut {
                flags: "-oN -oS -oG -oA --append-output --datadir --stylesheet --webxml \
                        --no-stylesheet",
                why: "It reads or writes a file, and weapon passes the output on itself",
            },
            LeftOut {
                flags: "-v -d --reason --open --packet-trace --noninteractive",
                why: "It changes the form of the output, which has to stay the one the reader \
                      knows",
            },
            LeftOut {
                flags: "-6",
                why: "An engagement names IPv4 addresses",
            },
            LeftOut {
                flags: "--iflist -V -h",
                why: "It tells of the program and not of a target",
            },
        ],
        reader: parse::nmap,
    },
    Tool {
        id: "jq",
        program: "jq",
        mode: Mode::Local,
        about: "What a filter makes of JSON, one value a line",
        // `-L` names the empty folder it works in, so that it finds no module. After `--` no word is an
        // option; jq before 1.7 refuses that command line.
        args: &[
            Fixed("-c"),
            Fixed("--unbuffered"),
            Fixed("-L"),
            Fixed("."),
            Takes(Param {
                name: "raw-output",
                spelling: Spelling::Switch("-r"),
                help: Words {
                    en: "Write a text without its quotes and escapes",
                    cs: "Text vypsat bez uvozovek a zpětných lomítek",
                },
                ..SWITCH
            }),
            Takes(Param {
                name: "raw-input",
                spelling: Spelling::Switch("-R"),
                help: Words {
                    en: "Take each line of the input as a text, not as JSON",
                    cs: "Brát každý řádek vstupu jako text, ne jako JSON",
                },
                ..SWITCH
            }),
            Takes(Param {
                name: "slurp",
                spelling: Spelling::Switch("-s"),
                help: Words {
                    en: "Take all of the input as one list",
                    cs: "Brát celý vstup jako jeden seznam",
                },
                ..SWITCH
            }),
            Takes(Param {
                name: "null-input",
                spelling: Spelling::Switch("-n"),
                help: Words {
                    en: "Run the filter once, on `null`; `inputs` in it reads the input",
                    cs: "Spustit filtr jednou, nad `null`; vstup v něm čte `inputs`",
                },
                ..SWITCH
            }),
            Takes(Param {
                name: "sort-keys",
                spelling: Spelling::Switch("-S"),
                help: Words {
                    en: "Sort the keys of each object",
                    cs: "Seřadit klíče každého objektu",
                },
                ..SWITCH
            }),
            Takes(Param {
                name: "exit-status",
                spelling: Spelling::Switch("-e"),
                help: Words {
                    en: "Say by the exit code whether the last value is false, null or missing",
                    cs: "Říct návratovým kódem, zda je poslední hodnota false, null nebo chybí",
                },
                ..SWITCH
            }),
            Fixed("--"),
            Takes(FILTER),
            Takes(INPUT),
        ],
        env: &[],
        gives: &[Gives {
            name: "line",
            kind: Kind::Text,
        }],
        exits: &[
            Exit {
                code: Some(0),
                means: "It ended by itself",
            },
            Exit {
                code: Some(1),
                means: "With `exit-status`: the last value is false or null",
            },
            Exit {
                code: Some(2),
                means:
                    "It did not understand its command line; jq before 1.7 does not know this one",
            },
            Exit {
                code: Some(3),
                means: "It does not understand the filter",
            },
            Exit {
                code: Some(4),
                means: "With `exit-status`: the filter gave no value",
            },
            Exit {
                code: Some(5),
                means: "The input is not JSON, or the filter failed on it",
            },
            Exit {
                code: None,
                means: "The filter chose this code with `halt_error`, or the program failed",
            },
        ],
        leaves_out: &[
            LeftOut {
                flags: "-f --from-file --library-path --slurpfile --rawfile",
                why: "It reads another file than the input you name",
            },
            LeftOut {
                flags: "--arg --argjson --args --jsonargs",
                why: "It takes a name with a value, or any number of values; that needs a \
                      parameter of its own and is not built. A value can stand in the filter or \
                      in the input",
            },
            LeftOut {
                flags: "--stream --stream-errors",
                why: "It takes values apart while it reads them; that needs a parameter of its \
                      own and is not built",
            },
            LeftOut {
                flags: "-j --join-output --raw-output0 --seq -a --ascii-output -C \
                        --color-output -M --monochrome-output --tab --indent",
                why: "It changes the form of the output, which stays one value a line",
            },
            LeftOut {
                flags: "-h --help -V --version --build-configuration",
                why: "It tells of the program and not of the input",
            },
        ],
        reader: parse::unread,
    },
    git::LOG,
    git::SHOW,
    git::DIFF,
    git::FILES,
    git::BLAME,
    git::REFS,
    media::PROBE,
    media::CONVERT,
    media::CUT,
    media::AUDIO,
    media::PICTURE,
];

/// Every program with whether it can be started from here, in the environment it would get from `vars`.
pub fn programs(vars: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<Program> {
    let env = passed(vars);
    let one = |tool: &Tool| Program {
        name: tool.id,
        about: tool.about,
        active: tool.mode == Mode::Active,
        by_hand: tool.mode == Mode::Local,
        leaves: match tool.mode {
            Mode::Active => "packets, to the addresses the engagement permits",
            Mode::Passive => {
                "the name or address asked about, to registries, archives or name servers"
            }
            Mode::Local => "nothing; it works on what you give it, on the command line only",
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
            Mode::Local => Danger::Low,
            Mode::Passive => Danger::Medium,
            Mode::Active => Danger::High,
        }
    }

    /// The longest it runs, in seconds. One that makes a file works longer than one that answers.
    pub fn longest(&self) -> u64 {
        let makes = |p: &&Param| matches!(p.spelling, Spelling::Created(_));
        match self.params().iter().any(makes) {
            true => gate::LONGEST_JOB,
            false => gate::LONGEST,
        }
    }

    /// The command line for a target and nothing else from the caller, as the gate asks for it.
    pub fn plan(&self, target: &Target, permitted: Option<&Action>) -> Result<Plan, String> {
        Wrapped::plan(self, Some(target), &[], permitted)
    }

    /// What it takes, in the order of its command line.
    pub fn params(&self) -> Vec<&'static Param> {
        let param = |arg: &'static Arg| match arg {
            Fixed(_) => None,
            Takes(param) => Some(param),
        };
        self.args.iter().filter_map(param).collect()
    }

    /// The JSON Schema of its parameters. What only a permit fills is `readOnly` in it.
    pub fn schema(&self) -> Value {
        param::schema(&self.params())
    }

    /// What an exit code of this program means.
    pub fn means(&self, code: i32) -> Option<&'static str> {
        let of = |code| self.exits.iter().find(|exit| exit.code == code);
        of(Some(code)).or(of(None)).map(|exit| exit.means)
    }

    /// The command line with its blanks, for a reader.
    fn template(&self) -> String {
        let mut words = vec![self.program.to_string()];
        for arg in self.args {
            match arg {
                Fixed(word) => words.push(word.to_string()),
                Takes(param) => {
                    let name = param.name.to_uppercase();
                    match param.spelling {
                        Spelling::Flag(flag) => words.extend([flag.into(), name]),
                        Spelling::Positional => words.push(name),
                        Spelling::Around(before, after) => {
                            words.push(format!("{before}{name}{after}"))
                        }
                        Spelling::Switch(word) => words.push(format!("[{word}]")),
                        Spelling::Stdin | Spelling::Opened => words.extend(["<".into(), name]),
                        Spelling::Created(_) => words.extend([">".into(), name]),
                    }
                }
            }
        }
        words.join(" ")
    }
}

impl Wrapped for Tool {
    fn describe(&self) -> Described {
        let pointed = |p: &&Param| match p.source {
            Source::Target | Source::Permit(Limit::Networks) => true,
            // A program without a target works on what it is given.
            Source::Caller => self.mode == Mode::Local && p.kind != Kind::Flag,
            Source::Permit(_) => false,
        };
        let params = self.params();
        Described {
            id: self.id,
            about: self.about,
            mode: self.mode,
            takes: params.into_iter().filter(pointed).map(|p| p.kind).collect(),
            gives: self.gives,
            exits: self.exits,
            leaves_out: self.leaves_out,
            schema: self.schema(),
        }
    }

    fn plan(
        &self,
        target: Option<&Target>,
        given: Given,
        permitted: Option<&Action>,
    ) -> Result<Plan, String> {
        let networks = match (target, permitted) {
            (Some(Target::Ranges(ranges)), Some(action)) => networks(ranges, action)?,
            _ => Vec::new(),
        };
        if self.mode == Mode::Local && target.is_some() {
            return Err(format!("`{}` takes no target", self.id));
        }
        let params = self.params();
        param::check(self.id, &params, given)?;
        let limit = |limit: Limit| {
            let action = permitted.ok_or_else(|| format!("`{}` needs what was permitted", self.id));
            action.map(|action| match limit {
                Limit::Networks => networks.clone(),
                Limit::Ports => vec![action.ports.clone()],
                Limit::Rate => vec![action.rate.to_string()],
            })
        };
        let (mut argv, mut input, mut output) = (Vec::new(), None, None);
        let mut handed = false;
        for arg in self.args {
            match arg {
                Fixed(word) => argv.push(word.to_string()),
                Takes(param) => {
                    let values = match param.source {
                        Source::Target => target.iter().map(ToString::to_string).collect(),
                        Source::Caller => param::given(param, &params, given),
                        Source::Permit(which) => limit(which)?,
                    };
                    let read = values.iter().map(|value| param.read(self.id, value));
                    let values = read.collect::<Result<Vec<_>, _>>()?;
                    argv.extend(param.spell(self.id, &values)?);
                    let named = values.into_iter().next();
                    match param.spelling {
                        Spelling::Stdin | Spelling::Opened => {
                            input = Some(named.unwrap_or(STDIN.into()));
                            handed = param.spelling == Spelling::Opened;
                        }
                        Spelling::Created(_) => output = named,
                        _ => {}
                    }
                }
            }
        }
        Ok(Plan {
            tool: self.id,
            mode: self.mode,
            target: target.cloned(),
            networks,
            program: self.program.into(),
            argv,
            env: self.env.to_vec(),
            input,
            handed,
            output,
        })
    }

    fn read(&self, plan: &Plan) -> Parser {
        Parser::with(self.reader, Some(plan.addresses()))
    }
}

impl Plan {
    /// How many addresses an active program gets.
    pub(crate) fn addresses(&self) -> u64 {
        let ranges = self.networks.iter().flat_map(|n| Ipv4Range::parse(n));
        ranges.map(|r| u64::from(r.end - r.start) + 1).sum()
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
            Mode::Local => "local",
        };
        let (id, about) = (tool.id, tool.about);
        out += &format!("| `{id}` | {mode} | {about} | `{}` |\n", tool.template());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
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
            let has = |limit| {
                let params = tool.params();
                params.iter().any(|p| p.source == Source::Permit(limit))
            };
            let held = has(Limit::Ports) && has(Limit::Rate) && has(Limit::Networks);
            assert_eq!(held, tool.mode == Mode::Active, "{}", tool.id);
            assert_eq!(held, tool.danger() == Danger::High, "{}", tool.id);
            assert_eq!(get(tool.id).unwrap().id, tool.id);
        }
        assert_eq!(
            get("nope").unwrap_err(),
            "the arsenal has no `nope`; it has whois, dig, subfinder, gau, dnstwist, nmap, jq, git-log, \
             git-show, git-diff, git-files, git-blame, git-refs, ffmpeg-probe, ffmpeg-convert, ffmpeg-cut, \
             ffmpeg-audio, ffmpeg-picture"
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
        assert_eq!(plan("dig", &net).unwrap_err(), "`dig` takes a host name");
    }

    /// Word by word as before the parameters had kinds.
    #[test]
    fn the_command_line_of_every_program_is_pinned() {
        let lines: [(&str, &str, &[&str]); 7] = [
            ("whois", "example.com", &["example.com"]),
            ("whois", "192.0.2.1-192.0.2.9", &["192.0.2.1-192.0.2.9"]),
            (
                "dig",
                "example.com",
                &["+noall", "+comments", "+answer", "-q", "example.com"],
            ),
            (
                "subfinder",
                "example.com",
                &["-silent", "-duc", "-d", "example.com"],
            ),
            ("gau", "example.com", &["example.com"]),
            (
                "dnstwist",
                "example.com",
                &["--registered", "--format", "csv", "example.com"],
            ),
            (
                "nmap",
                "192.0.2.0/29",
                &[
                    "-sT",
                    "-n",
                    "-Pn",
                    "--disable-arp-ping",
                    "-p",
                    "80,443",
                    "--max-rate",
                    "50",
                    "-oX",
                    "-",
                    "192.0.2.4",
                    "192.0.2.6/31",
                ],
            ),
        ];
        // That of jq is made of what a caller gives: `jq_gets_one_word_and_no_path`, and
        // those of git are in `git.rs`.
        for tool in TOOLS.iter().filter(|t| t.mode != Mode::Local) {
            assert!(lines.iter().any(|(id, ..)| *id == tool.id), "{}", tool.id);
        }
        for (id, target, argv) in lines {
            let (tool, target) = (get(id).unwrap(), Target::parse(target).unwrap());
            let action = (tool.mode == Mode::Active).then(action);
            assert_eq!(tool.plan(&target, action.as_ref()).unwrap().argv, argv);
        }
        assert!(include_str!("../../../docs/arsenal.md").contains(&table()));
    }

    const COUNT: Param = Param {
        name: "count",
        kind: Kind::Int,
        source: Source::Caller,
        spelling: Spelling::Flag("-c"),
        unit: Some("questions"),
        min: Some(1),
        max: Some(9),
        default: Some("3"),
        required: false,
        ..TARGET
    };
    const FOREVER: Param = Param {
        name: "until",
        kind: Kind::Text,
        default: None,
        min: None,
        max: None,
        unit: None,
        spelling: Spelling::Flag("-u"),
        conflicts: &["count"],
        ..COUNT
    };
    const SKIP: Param = Param {
        name: "skip",
        kind: Kind::Host,
        spelling: Spelling::Flag("-s"),
        repeatable: true,
        default: Some("localhost"),
        conflicts: &[],
        ..FOREVER
    };
    const KEY: Param = Param {
        name: "key",
        spelling: Spelling::Positional,
        repeatable: false,
        required: true,
        default: None,
        ..SKIP
    };

    #[test]
    fn jq_gets_one_word_and_no_path() {
        let jq = get("jq").unwrap();
        let plan = |given: Given| Wrapped::plan(jq, None, given, None);
        let told = plan(&[("filter", ".a | -1")]).unwrap();
        let line = ["-c", "--unbuffered", "-L", ".", "--", ".a | -1"];
        assert_eq!(
            (told.argv, told.input),
            (line.map(String::from).into(), Some(STDIN.into()))
        );
        let all = [
            ("exit-status", "true"),
            ("filter", ". as $x | `id`; $(id)"),
            ("input", "/a b.json"),
            ("null-input", "true"),
            ("raw-input", "true"),
            ("raw-output", "true"),
            ("slurp", "true"),
            ("sort-keys", "false"),
        ];
        let told = plan(&all).unwrap();
        let line = "-c --unbuffered -L . -r -R -s -n -e -- . as $x | `id`; $(id)";
        assert_eq!(told.argv.join(" "), line);
        assert_eq!(
            (told.input.as_deref(), told.target),
            (Some("/a b.json"), None)
        );
        assert_eq!(jq.describe().takes, [Kind::Filter, Kind::InFile]);
        for (given, wanted) in [
            (&[][..], "`jq` needs `filter`"),
            (&[("filter", "--from-file=/etc/hosts")], "as `filter`"),
            (&[("filter", "import \"a\" as $a; $a")], "as `filter`"),
            (&[("filter", "."), ("input", "-")], "as `input`"),
            (&[("filter", "."), ("filter", ".a")], "takes `filter` once"),
            (
                &[("filter", "."), ("from-file", "x")],
                "no parameter `from-file`",
            ),
            (
                &[("filter", "."), ("slurp", "maybe")],
                "takes `true` or `false` as `slurp`",
            ),
        ] {
            let why = plan(given).unwrap_err();
            assert!(why.contains(wanted), "{why} / {wanted}");
        }
        let name = Target::parse("example.com").unwrap();
        let why = jq.plan(&name, None).unwrap_err();
        assert_eq!(why, "`jq` takes no target");
        let why = Wrapped::plan(get("dig").unwrap(), None, &[], None);
        assert_eq!(why.unwrap_err(), "`dig` needs `name`");
        let schema = jq.schema();
        assert_eq!(schema["required"], json!(["filter"]));
        assert_eq!(schema["properties"]["slurp"]["type"], "boolean");
    }

    #[test]
    fn an_exit_code_is_explained() {
        let jq = get("jq").unwrap();
        for (code, wanted) in [
            (0, "ended by itself"),
            (1, "last value is false or null"),
            (2, "its command line"),
            (3, "understand the filter"),
            (4, "gave no value"),
            (5, "is not JSON"),
            (77, "`halt_error`"),
        ] {
            assert!(jq.means(code).unwrap().contains(wanted), "{code}");
        }
        assert_eq!(MODEL.means(0), None);
    }

    /// A new mode does not compile here until it stands in the list, and then it is asked.
    #[test]
    fn a_caller_reaches_only_the_passive_mode() {
        let place = |mode| match mode {
            Mode::Passive => 0,
            Mode::Active => 1,
            Mode::Local => 2,
        };
        for (n, mode) in Mode::ALL.into_iter().enumerate() {
            assert_eq!(place(mode), n);
            assert_eq!(mode.answers_callers(), n == 0, "{mode:?}");
        }
    }

    /// No program of the arsenal has a default, a bound or two values that exclude each other, so this
    /// one does.
    const MODEL: Tool = Tool {
        id: "model",
        program: "model",
        mode: Mode::Active,
        about: "Nothing",
        args: &[
            Takes(COUNT),
            Takes(FOREVER),
            Takes(SKIP),
            Takes(KEY),
            Takes(RATE),
            Takes(NAME),
        ],
        env: &[],
        gives: &[],
        exits: &[],
        leaves_out: &[],
        reader: parse::unread,
    };

    fn model(given: Given) -> Result<String, String> {
        let name = Target::parse("example.com").unwrap();
        let plan = Wrapped::plan(&MODEL, Some(&name), given, Some(&action()));
        plan.map(|plan| plan.argv.join(" "))
    }

    #[test]
    fn a_caller_gives_values_within_their_bounds() {
        let key = ("key", "a.example");
        let end = "a.example --max-rate 50 example.com";
        for (given, wanted) in [
            (&[key][..], "-c 3 -s localhost"),
            (&[("count", "09"), key], "-c 9 -s localhost"),
            // A value that excludes another one also leaves out its default.
            (&[key, ("until", "the end")], "-u the end -s localhost"),
            (
                &[("skip", "B.example"), key, ("skip", "c.example")],
                "-c 3 -s b.example -s c.example",
            ),
        ] {
            assert_eq!(model(given).unwrap(), format!("{wanted} {end}"));
        }
        let count = "`model` takes a whole number, at least 1, at most 9 as `count`";
        let host = "`model` takes a host name as `key`";
        for (given, wanted) in [
            (&[][..], "`model` needs `key`"),
            (&[("count", "0"), key], count),
            (&[("count", "10"), key], count),
            (&[("count", "-1"), key], count),
            (&[("count", "1;id"), key], count),
            (&[("key", "-oN")], host),
            (&[("key", "a.example\n")], host),
            (&[("key", "../a")], host),
            (&[key, key], "`model` takes `key` once"),
            (
                &[("count", "3"), ("until", "x"), key],
                "`model` takes `count` or `until`, not both",
            ),
            (
                &[("until", "x"), ("count", "3"), key],
                "`model` takes `until` or `count`, not both",
            ),
            (&[("x\n", "1")], "`model` has no parameter `x\\n`"),
            (
                &[("rate", "9")],
                "`model` takes `rate` only from what was permitted",
            ),
            (
                &[("name", "b.example")],
                "`model` takes `name` only as its target",
            ),
        ] {
            assert_eq!(model(given).unwrap_err(), wanted, "{given:?}");
        }
    }

    #[test]
    fn no_caller_names_the_networks_the_ports_or_the_rate() {
        let (tool, target) = (get("nmap").unwrap(), Target::parse("192.0.2.6").unwrap());
        for name in ["networks", "ports", "rate"] {
            let why = Wrapped::plan(tool, Some(&target), &[(name, "1")], Some(&action()));
            let why = why.unwrap_err();
            assert!(why.ends_with("only from what was permitted"), "{why}");
        }
        // A name has no networks, and without them nmap would scan nothing and say that it is done.
        let name = Target::parse("example.com").unwrap();
        let why = tool.plan(&name, Some(&action())).unwrap_err();
        assert_eq!(why, "`nmap` needs `networks`");
    }

    #[test]
    fn a_schema_tells_what_a_caller_may_give() {
        let host =
            |about: &str| json!({ "type": "string", "format": "host", "description": about });
        assert_eq!(
            get("dig").unwrap().schema(),
            json!({
                "type": "object",
                "properties": { "name": host("The host name to ask about") },
                "required": ["name"],
                "additionalProperties": false,
            })
        );
        let nmap = get("nmap").unwrap().schema();
        assert_eq!(nmap["required"], json!([]));
        assert_eq!(
            nmap["properties"]["rate"],
            json!({
                "type": "integer", "minimum": 1, "readOnly": true,
                "description": "The permitted rate (packets per second)",
            })
        );
        assert_eq!(nmap["properties"]["networks"]["type"], "array");
        let model = MODEL.schema();
        assert_eq!(model["required"], json!(["key", "name"]));
        let count = &model["properties"]["count"];
        assert_eq!(
            (&count["default"], &count["maximum"]),
            (&json!(3), &json!(9))
        );
        let skip = &model["properties"]["skip"];
        assert_eq!(skip["default"], json!(["localhost"]));
        assert_eq!(skip["items"]["format"], "host");
        let apart = json!([{ "not": { "required": ["until", "count"] } }]);
        assert_eq!(model["allOf"], apart);
    }
}
