//! What a program takes: each parameter with its kind, its bounds and its place on the command line.
//!
//! A value is read as its kind and written anew, so what reaches a program is what was understood.
//! Every word is one argument and no shell reads it. A refusal never repeats the value, which can
//! hold a password.

use serde::Serialize;
use serde_json::{json, Map, Value};
use weapon_core::Ipv4Range;

use crate::target::{written, Target};

/// A text for a reader, in both languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Words {
    pub en: &'static str,
    pub cs: &'static str,
}

/// What a value is. A program says it of what it takes and of what it gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A host name.
    Host,
    /// One IPv4 address, network or range.
    Networks,
    /// Either of the two, as `whois` takes it.
    Target,
    /// Ports and ranges of ports, with commas between them.
    Ports,
    /// The address of a page, without a user or a password in it.
    Url,
    /// A whole number.
    Int,
    /// Anything a reader may see.
    Text,
    /// A program in the language of jq, which reads no other file. See [`filter`].
    Filter,
    /// The whole path of a file whose content the program gets. It never learns the path.
    InFile,
    /// The whole path of a file that weapon makes for the program. It never learns this path either.
    OutFile,
    /// The whole path of a folder, which the program learns.
    Folder,
    /// One commit of a repository of git. See [`revision`].
    Revision,
    /// The same, or a file in it after a colon.
    Object,
    /// `true` or `false`.
    Flag,
}

impl Kind {
    /// The value written anew, or nothing where the text is no such value. No kind takes what a
    /// program could read as an option, or a control character such as a line break or NUL.
    pub fn read(self, text: &str) -> Option<String> {
        let text = text.trim_matches(' ');
        if text.is_empty() || text.starts_with('-') || text.contains(char::is_control) {
            return None;
        }
        match self {
            Self::Host => host(text),
            Self::Networks => Ipv4Range::parse(text).ok().map(|range| written(&range)),
            // `Target` would keep the host of a URL and drop the rest without a word.
            Self::Target if text.contains("://") => None,
            Self::Target => Target::parts(text).ok().map(|target| target.to_string()),
            Self::Ports => ports(text),
            Self::Url => url(text),
            Self::Int => text.parse::<u64>().ok().map(|number| number.to_string()),
            Self::Text => Some(text.into()),
            Self::Filter => filter(text),
            Self::InFile | Self::OutFile | Self::Folder => {
                Some(std::path::absolute(text).ok()?.to_str()?.into())
            }
            Self::Revision => revision(text).then(|| text.into()),
            Self::Object => text
                .split(':')
                .next()
                .is_some_and(revision)
                .then(|| text.into()),
            Self::Flag => ["true", "false"].contains(&text).then(|| text.into()),
        }
    }

    fn words(self) -> &'static str {
        match self {
            Self::Host => "a host name",
            Self::Networks => "an IPv4 address, network or range",
            Self::Target => "a host name or IPv4 addresses",
            Self::Ports => "ports such as 80,8000-8099",
            Self::Url => "the address of a page, without a user in it",
            Self::Int => "a whole number",
            Self::Text => "a text on one line that does not begin with `-`",
            Self::Filter => {
                "a filter on one line, up to 4096 bytes, that does not begin with `-`, `import`, \
                 `include` or `module`"
            }
            Self::InFile => "the path of a file that does not begin with `-`",
            Self::OutFile => "the path of a new file that does not begin with `-`",
            Self::Folder => "the path of a folder that does not begin with `-`",
            Self::Revision => {
                "one commit, such as `HEAD~2`, a branch, a tag or a hash, and no range"
            }
            Self::Object => "one commit, or a file in it such as `HEAD:README.md`",
            Self::Flag => "`true` or `false`",
        }
    }
}

/// The longest filter. It stands on a command line and in the log.
const LONGEST: usize = 4096;

/// A filter that loads a module reads any file of the user, whatever the command line says:
/// `import "x" as $x {search: "/folder"}`. The grammar of jq has `module`, `import` and `include`
/// only before everything else, and a comment ends with a line, which a filter here has one of.
fn filter(text: &str) -> Option<String> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let first = text.split(|c| !word(c)).next().unwrap_or_default();
    let loads = ["module", "import", "include"].contains(&first);
    (!loads && text.len() <= LONGEST).then(|| text.into())
}

/// Whether a text can only name one commit. git takes `^a` and `a..b` for more than one or for none, and
/// `git blame` without a commit reads the work tree through the filters of the repository. `:a` reads
/// the index, and a path that begins with `/` is no ref.
fn revision(text: &str) -> bool {
    let odd = |c: char| c.is_whitespace() || ":*?[\\".contains(c);
    let parent = |rest: &str| {
        let next = rest.chars().next();
        next.is_none_or(|c| c.is_ascii_digit() || c == '^' || c == '~')
    };
    !text.is_empty()
        && !text.starts_with(['^', '/'])
        && !text.contains(odd)
        && !text.contains("..")
        && text.split('^').skip(1).all(parent)
}

fn host(text: &str) -> Option<String> {
    match Target::parse(text) {
        Ok(Target::Name(name)) if !text.contains("://") => Some(name),
        _ => None,
    }
}

fn ports(text: &str) -> Option<String> {
    let port = |text: &str| text.parse::<u16>().ok();
    let one = |item: &str| match item.split_once('-') {
        None => port(item).map(|port| port.to_string()),
        Some((low, high)) => {
            let (low, high) = (port(low)?, port(high)?);
            (low <= high).then(|| format!("{low}-{high}"))
        }
    };
    let all: Option<Vec<_>> = text.split(',').map(one).collect();
    all.map(|all| all.join(","))
}

fn url(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let known = ["http", "https"].contains(&&*scheme);
    let whole = known && !host.contains('@') && !rest.contains(char::is_whitespace);
    (whole && Target::parse(text).is_ok()).then(|| format!("{scheme}://{rest}"))
}

/// How a value stands on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spelling {
    /// After its flag, as a word of its own.
    Flag(&'static str),
    /// By itself.
    Positional,
    /// By itself, as one word with the first before it and the second after it.
    Around(&'static str, &'static str),
    /// This word when the value is `true`, and nothing otherwise.
    Switch(&'static str),
    /// Not at all: the program gets the content of this file on its stdin, or what weapon itself
    /// gets there when none is named.
    Stdin,
    /// Not at all: its stdin is this file itself, open for reading, since it has to jump back and forth
    /// in it.
    Opened,
    /// Not at all: its stdout is this file, which weapon makes anew. Its name ends with this.
    Created(&'static str),
}

/// A limit that an engagement sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Networks,
    Ports,
    Rate,
}

/// Who fills a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// It is what the program is pointed at.
    Target,
    /// Whoever asks for the run.
    Caller,
    /// Only what was permitted, never a caller.
    Permit(Limit),
}

/// One parameter of a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Param {
    pub name: &'static str,
    pub kind: Kind,
    pub source: Source,
    pub spelling: Spelling,
    /// What a number counts.
    pub unit: Option<&'static str>,
    /// The least and the most of a number.
    pub min: Option<u64>,
    pub max: Option<u64>,
    /// Taken when nobody gives a value, unless a parameter that excludes this one is given.
    pub default: Option<&'static str>,
    pub required: bool,
    pub repeatable: bool,
    /// The names of parameters that cannot stand beside it. One of the two has to say it.
    pub conflicts: &'static [&'static str],
    pub help: Words,
}

/// The values a caller gives, each with the name of its parameter.
pub type Given<'a> = &'a [(&'a str, &'a str)];

impl Param {
    /// One value, written anew.
    pub fn read(&self, tool: &str, text: &str) -> Result<String, String> {
        let within = |value: &String| match value.parse::<u64>() {
            Ok(number) if self.kind == Kind::Int => {
                self.min.is_none_or(|min| min <= number) && self.max.is_none_or(|max| number <= max)
            }
            _ => true,
        };
        self.kind.read(text).filter(within).ok_or_else(|| {
            let least = self.min.map(|min| format!(", at least {min}"));
            let most = self.max.map(|max| format!(", at most {max}"));
            let (least, most) = (least.unwrap_or_default(), most.unwrap_or_default());
            let (kind, name) = (self.kind.words(), self.name);
            match self.source {
                Source::Target => format!("`{tool}` takes {kind}"),
                _ => format!("`{tool}` takes {kind}{least}{most} as `{name}`"),
            }
        })
    }

    /// The words of some values on the command line.
    pub(crate) fn spell(&self, tool: &str, values: &[String]) -> Result<Vec<String>, String> {
        if values.is_empty() && self.required {
            return Err(format!("`{tool}` needs `{}`", self.name));
        }
        let mut words = Vec::new();
        for value in values {
            match self.spelling {
                Spelling::Flag(flag) => words.extend([flag.into(), value.clone()]),
                Spelling::Positional => words.push(value.clone()),
                Spelling::Around(before, after) => words.push(format!("{before}{value}{after}")),
                Spelling::Created(end) if !value.ends_with(end) => {
                    let name = self.name;
                    return Err(format!(
                        "`{tool}` takes a new file that ends with `{end}` as `{name}`"
                    ));
                }
                Spelling::Switch(word) if value == "true" => words.push(word.into()),
                Spelling::Switch(_) | Spelling::Stdin | Spelling::Opened | Spelling::Created(_) => {
                }
            }
        }
        Ok(words)
    }

    fn excludes(&self, other: &Param) -> bool {
        self.conflicts.contains(&other.name) || other.conflicts.contains(&self.name)
    }
}

/// The values a caller gave for `param`, or its default.
pub(crate) fn given(param: &Param, params: &[&Param], given: Given) -> Vec<String> {
    let of = |param: &Param| -> Vec<String> {
        let own = given.iter().filter(|(name, _)| *name == param.name);
        own.map(|(_, value)| value.to_string()).collect()
    };
    let values = of(param);
    let excluded = params
        .iter()
        .any(|p| p.excludes(param) && !of(p).is_empty());
    if !values.is_empty() || excluded {
        return values;
    }
    param
        .default
        .iter()
        .map(|value| value.to_string())
        .collect()
}

/// Refuse names a caller may not give, a value too many and two that exclude each other.
pub(crate) fn check(tool: &str, params: &[&Param], given: Given) -> Result<(), String> {
    let times = |name: &str| given.iter().filter(|(given, _)| *given == name).count();
    for (name, _) in given {
        let Some(param) = params.iter().find(|p| p.name == *name) else {
            let name = name.escape_debug();
            return Err(format!("`{tool}` has no parameter `{name}`"));
        };
        match param.source {
            Source::Caller => {}
            Source::Target => return Err(format!("`{tool}` takes `{name}` only as its target")),
            Source::Permit(_) => {
                return Err(format!(
                    "`{tool}` takes `{name}` only from what was permitted"
                ))
            }
        }
        if !param.repeatable && times(name) > 1 {
            return Err(format!("`{tool}` takes `{name}` once"));
        }
        let other = params
            .iter()
            .find(|p| p.excludes(param) && times(p.name) > 0);
        if let Some(other) = other {
            let other = other.name;
            return Err(format!("`{tool}` takes `{name}` or `{other}`, not both"));
        }
    }
    Ok(())
}

/// The JSON Schema of some parameters. What only a permit fills is `readOnly` and never required of a
/// caller.
pub(crate) fn schema(params: &[&Param]) -> Value {
    let mut properties = Map::new();
    for param in params {
        let unit = param.unit.map(|unit| format!(" ({unit})"));
        let about = format!("{}{}", param.help.en, unit.unwrap_or_default());
        let number = param.kind == Kind::Int;
        let of = match param.kind {
            Kind::Int => "integer",
            Kind::Flag => "boolean",
            _ => "string",
        };
        let mut one = json!({ "type": of });
        if of == "string" {
            one["format"] = json!(param.kind);
        }
        for (key, bound) in [("minimum", param.min), ("maximum", param.max)] {
            if let Some(bound) = bound {
                one[key] = json!(bound);
            }
        }
        if param.repeatable {
            one = json!({ "type": "array", "items": one });
        }
        if let Some(default) = param.default {
            let default = match default.parse::<u64>() {
                Ok(default) if number => json!(default),
                _ => json!(default),
            };
            one["default"] = if param.repeatable {
                json!([default])
            } else {
                default
            };
        }
        if let Source::Permit(_) = param.source {
            one["readOnly"] = json!(true);
        }
        one["description"] = json!(about);
        properties.insert(param.name.into(), one);
    }
    let asked =
        |p: &&&Param| p.required && p.default.is_none() && !matches!(p.source, Source::Permit(_));
    let required: Vec<_> = params.iter().filter(asked).map(|p| p.name).collect();
    let mut schema = json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    });
    let both = |p: &&Param| -> Vec<Value> {
        let pairs = p.conflicts.iter();
        pairs
            .map(|other| json!({ "not": { "required": [p.name, other] } }))
            .collect()
    };
    let apart: Vec<_> = params.iter().flat_map(both).collect();
    if !apart.is_empty() {
        schema["allOf"] = json!(apart);
    }
    schema
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: [Kind; 14] = [
        Kind::Host,
        Kind::Networks,
        Kind::Target,
        Kind::Ports,
        Kind::Url,
        Kind::Int,
        Kind::Text,
        Kind::Filter,
        Kind::InFile,
        Kind::OutFile,
        Kind::Folder,
        Kind::Revision,
        Kind::Object,
        Kind::Flag,
    ];

    #[test]
    fn a_value_is_written_anew_as_its_kind() {
        for (kind, text, wanted) in [
            (Kind::Host, " Example.COM ", "example.com"),
            (Kind::Networks, "192.0.2.0-192.0.2.255", "192.0.2.0/24"),
            (Kind::Target, "Example.com", "example.com"),
            (Kind::Target, "192.0.2.9,192.0.2.1", "192.0.2.9,192.0.2.1"),
            (Kind::Ports, "080,443,8000-8099", "80,443,8000-8099"),
            (
                Kind::Url,
                "HTTPS://example.com/a?b=-c",
                "https://example.com/a?b=-c",
            ),
            (Kind::Int, "+007", "7"),
            (Kind::Text, "a; rm $(b) | c", "a; rm $(b) | c"),
            (
                Kind::Filter,
                " .import | {module: 1} ",
                ".import | {module: 1}",
            ),
            (Kind::Filter, "importer", "importer"),
            (Kind::InFile, "/a b.json", "/a b.json"),
            (Kind::OutFile, "/a b.mp4", "/a b.mp4"),
            (Kind::Folder, "/a b", "/a b"),
            (Kind::Revision, "HEAD^^2~3", "HEAD^^2~3"),
            (Kind::Revision, "v1^", "v1^"),
            (Kind::Revision, "main", "main"),
            (Kind::Object, "HEAD", "HEAD"),
            (Kind::Object, "HEAD:a b..c^@", "HEAD:a b..c^@"),
            (Kind::Flag, "true", "true"),
        ] {
            let read = kind.read(text).unwrap();
            assert_eq!(read, wanted);
            assert_eq!(kind.read(&read), Some(read), "{kind:?}");
        }
    }

    #[test]
    fn a_hostile_value_is_no_value_of_any_kind() {
        for kind in EVERY {
            for text in [
                "",
                " ",
                "-oN",
                " --script=x",
                "a\nb",
                "example.com\n",
                "a\0b",
                "\x1b[2J",
            ] {
                assert_eq!(kind.read(text), None, "{kind:?} {text:?}");
            }
        }
        for (kind, texts) in [
            (
                Kind::Host,
                &[
                    "a..b",
                    "../a",
                    "192.0.2.1",
                    "http://a.example/",
                    "a b",
                    "a,b",
                ][..],
            ),
            (
                Kind::Networks,
                &["example.com", "192.0.2.0/33", "192.0.2.1,192.0.2.2"],
            ),
            (
                Kind::Target,
                &["http://u:p@a.example/", "a..b", "192.0.2.1,-oN"],
            ),
            (
                Kind::Ports,
                &["U:53", "65536", "9-1", "80,", "80 -A", "1-2-3"],
            ),
            (
                Kind::Url,
                &[
                    "example.com",
                    "file:///etc/hosts",
                    "http://u:p@a.example/",
                    "http://a.example/ -x",
                    "http:///x",
                ],
            ),
            (Kind::Int, &["1.5", "ten", "0x10", "18446744073709551616"]),
            (
                Kind::Filter,
                &[
                    "import \"a\" as $a {search: \"/\"}; $a",
                    "import\"a\" as a; 1",
                    "  include \"a\"; 1",
                    "module {}; import \"a\" as a; 1",
                    &".".repeat(4097),
                ],
            ),
            (
                Kind::Revision,
                &[
                    "^a", "a..b", "a...b", "a^@", "a^!", "a^-", "a^{/x}", ":a", ":/x", "HEAD:a",
                    "/a", "a b", "a*",
                ],
            ),
            (Kind::Object, &[":a", ":0:a", "^a:b", "a..b:c", ":"]),
            (Kind::Flag, &["yes", "1", "True"]),
        ] {
            for text in texts {
                assert_eq!(kind.read(text), None, "{kind:?} {text}");
            }
        }
    }

    #[test]
    fn a_path_is_told_whole_and_never_to_the_program() {
        let here = std::env::current_dir().unwrap().join("a.json");
        let here = here.to_str().unwrap();
        assert_eq!(Kind::InFile.read("a.json").as_deref(), Some(here));
        assert_eq!(Kind::Folder.read("a.json").as_deref(), Some(here));
        assert_eq!(Kind::Filter.read(&"a".repeat(4096)).unwrap().len(), LONGEST);
    }

    /// A refusal says what was wanted and keeps what was given to itself.
    #[test]
    fn a_refusal_says_what_was_wanted_and_not_what_was_given() {
        for kind in EVERY {
            let param = Param {
                name: "x",
                kind,
                source: Source::Caller,
                spelling: Spelling::Positional,
                unit: None,
                min: None,
                max: None,
                default: None,
                required: false,
                repeatable: false,
                conflicts: &[],
                help: Words { en: "", cs: "" },
            };
            let why = param.read("t", "-secret").unwrap_err();
            assert_eq!(why, format!("`t` takes {} as `x`", kind.words()));
            assert!(!why.contains("secret"));
        }
    }
}
