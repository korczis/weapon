//! The settings of weapon as serde reads them: every key of `Config`, at every depth, stands in
//! `weapon.example.toml` and in the table of `docs/settings.md`, with the default the program has. A
//! setting that a text names in code marks is one of them. `just docs` renews the table.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::de::value::{Error, StrDeserializer};
use serde::de::{DeserializeSeed, Deserializer, IntoDeserializer, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;
use weapon_core::Config;

/// The repository of the run, as in docs.rs: a path from compile time would be another worktree's when
/// two share one target directory, and `just docs` would write there.
fn root() -> PathBuf {
    let here = std::env::var("CARGO_MANIFEST_DIR").expect("run by cargo");
    Path::new(&here).join("../..")
}

fn read(file: &str) -> String {
    std::fs::read_to_string(root().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// Answers a type that asks to be read with one value of each kind, and writes down every key it
/// asks for: the names come from the program's own types and are typed nowhere.
#[derive(Clone)]
struct Asked<'a> {
    path: String,
    keys: &'a RefCell<BTreeSet<String>>,
}

impl Asked<'_> {
    fn note(&self) {
        self.keys.borrow_mut().insert(self.path.clone());
    }

    fn below(&self, name: &str) -> Self {
        let dot = if self.path.is_empty() { "" } else { "." };
        Self {
            path: format!("{}{dot}{name}", self.path),
            keys: self.keys,
        }
    }
}

/// The keys of a table, or the one entry of a map, or the one item of a list.
struct Each<'a> {
    at: Asked<'a>,
    names: std::iter::Copied<std::slice::Iter<'static, &'static str>>,
    now: &'static str,
}

impl<'de> MapAccess<'de> for Each<'_> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Error> {
        let Some(name) = self.names.next() else {
            return Ok(None);
        };
        self.now = name;
        let name: StrDeserializer<Error> = name.into_deserializer();
        seed.deserialize(name).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        seed.deserialize(self.at.below(self.now))
    }
}

impl<'de> SeqAccess<'de> for Each<'_> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        let one = self.names.next();
        one.map(|_| seed.deserialize(self.at.clone())).transpose()
    }
}

macro_rules! leaves {
    ($($ask:ident $give:ident $value:expr;)*) => {
        $(fn $ask<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            self.note();
            visitor.$give($value)
        })*
    };
}

impl<'de> Deserializer<'de> for Asked<'_> {
    type Error = Error;

    leaves! {
        deserialize_bool visit_bool false;
        deserialize_i64 visit_i64 1;
        deserialize_u16 visit_u16 1;
        deserialize_u32 visit_u32 1;
        deserialize_u64 visit_u64 1;
        deserialize_f64 visit_f64 1.0;
        // Read as a time too, which asks for a text.
        deserialize_str visit_str "2000-01-01T00:00:00Z";
        deserialize_string visit_str "";
        deserialize_any visit_str "";
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    /// Any of the words will do.
    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        words: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.note();
        visitor.visit_enum(words[0].into_deserializer())
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.note();
        visitor.visit_seq(Each {
            at: self,
            names: [""].iter().copied(),
            now: "",
        })
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        // The names in such a table are the reader's own.
        self.note();
        visitor.visit_map(Each {
            at: self,
            names: [].iter().copied(),
            now: "",
        })
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_map(Each {
            at: self,
            names: fields.iter().copied(),
            now: "",
        })
    }

    serde::forward_to_deserialize_any! {
        i8 i16 i32 i128 u8 u128 f32 char bytes byte_buf unit unit_struct tuple
        tuple_struct identifier ignored_any
    }
}

/// Every setting there is, as `federation.scan.events.page`.
fn keys() -> BTreeSet<String> {
    let keys = RefCell::default();
    let at = Asked {
        path: String::new(),
        keys: &keys,
    };
    Config::deserialize(at).expect("the configuration reads one value of each kind");
    keys.into_inner()
}

/// The example with each setting that stands in a comment switched on.
fn whole(example: &str) -> String {
    let key = |line: &str| {
        let name = line.split(" = ").next().unwrap_or_default();
        let word = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        (line.contains(" = ") && name.chars().all(word))
            || (line.starts_with("[[") && line.ends_with("]]"))
            || ["[groups]", "[danger]"].contains(&line)
            || line.starts_with("[danger.")
    };
    let line = |line: &str| match line.strip_prefix("# ") {
        Some(rest) if key(rest) => format!("{rest}\n"),
        _ => format!("{line}\n"),
    };
    // A table that is switched on ends the one above it, so the keys of the file itself go first.
    let (mut first, mut rest, mut table) = (String::new(), String::new(), false);
    for line in example.lines().map(line) {
        table |= line.starts_with('[');
        if table { &mut rest } else { &mut first }.push_str(&line);
    }
    first + rest.as_str()
}

/// The value at a path; a list of tables is asked for the first that has it.
fn at<'a>(value: &'a serde_json::Value, path: &str) -> Option<&'a serde_json::Value> {
    match (value, path.split_once('.')) {
        (serde_json::Value::Array(all), _)
            if !path.is_empty() && all.iter().any(|v| v.is_object()) =>
        {
            all.iter().find_map(|v| at(v, path))
        }
        (_, Some((name, rest))) => at(value.get(name)?, rest),
        (_, None) => value.get(path),
    }
}

/// Take a key out wherever it stands.
fn without(value: &mut toml::Value, path: &str) {
    if let toml::Value::Array(all) = value {
        all.iter_mut().for_each(|v| without(v, path));
        return;
    }
    let Some(table) = value.as_table_mut() else {
        return;
    };
    match path.split_once('.') {
        Some((name, rest)) => {
            if let Some(inner) = table.get_mut(name) {
                without(inner, rest);
            }
        }
        None => {
            table.remove(path);
        }
    }
}

/// What the program takes when each setting is left out: nothing where it has to be there.
fn defaults(example: &str) -> BTreeMap<String, Option<String>> {
    let all: toml::Value = toml::from_str(&whole(example)).expect("the example is TOML");
    let home = std::env::var("HOME").unwrap_or_default();
    let default = |key: String| {
        let mut less = all.clone();
        without(&mut less, &key);
        let cfg = less.try_into::<Config>().ok();
        let told = cfg.map(|cfg| {
            let cfg = serde_json::to_value(cfg).expect("the configuration is data");
            let value = at(&cfg, &key).cloned().unwrap_or_default();
            let empty = value.is_null()
                || value == ""
                || value == serde_json::json!([])
                || value == serde_json::json!({});
            if empty {
                String::new()
            } else {
                value.to_string().replace(&format!("\"{home}/"), "\"~/")
            }
        });
        (key, told)
    };
    keys().into_iter().map(default).collect()
}

/// What the example leaves out, and where it says another default than the program has. A value that
/// is only an example says so: the comment above it holds `Default: …`.
fn faults(example: &str) -> Vec<String> {
    let text = whole(example);
    let all: toml::Value = toml::from_str(&text).expect("the example is TOML");
    if let Err(why) = all.clone().try_into::<Config>() {
        return vec![format!("with every setting on, it is refused: {why}")];
    }
    let all = serde_json::to_value(all).expect("TOML is data");
    let mut out = Vec::new();
    for key in keys() {
        if at(&all, &key).is_none() {
            out.push(format!("lacks `{key}`"));
        }
    }
    // What holds without the file is shown. A neighbour, a library and the grouping are examples.
    let own = serde_json::to_value(Config::default()).expect("the configuration is data");
    for (key, default) in defaults(example)
        .iter()
        .filter(|(k, _)| at(&own, k).is_some())
    {
        let (Some(told), Some(default)) = (at(&all, key), default) else {
            continue;
        };
        let name = key.rsplit('.').next().expect("a name");
        let value = told.to_string();
        let same = value == *default || (default.is_empty() && told == "");
        let lines: Vec<&str> = text.lines().collect();
        let here = lines
            .iter()
            .position(|l| l.starts_with(&format!("{name} = ")));
        let above = here.map(|n| lines[..n].iter().rev().take_while(|l| l.starts_with('#')));
        let wanted = format!(
            "Default: {}.",
            if default.is_empty() { "none" } else { default }
        );
        let said = above.is_some_and(|mut a| a.any(|l| l.contains(&wanted)));
        let tables = told.is_object()
            || told
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v.is_object()));
        if !same && !said && !tables {
            out.push(format!(
                "`{key}` is {told}, and the comment above does not say `{wanted}`"
            ));
        }
    }
    out
}

/// Settings in code marks that do not exist: `[a.b]`, `a.b` below a table of the configuration.
fn unknown(text: &str, keys: &BTreeSet<String>) -> Vec<String> {
    let tables: BTreeSet<&str> = keys
        .iter()
        .filter_map(|k| Some(k.split_once('.')?.0))
        .collect();
    let marks = text.split('`').skip(1).step_by(2);
    let setting = |mark: &str| -> Option<String> {
        let path = mark.split(" = ").next()?.trim_matches(['[', ']']);
        let (first, rest) = path.split_once('.')?;
        let word = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.';
        let file = ["rs", "toml", "md", "wasm", "lean", "html"].contains(&rest);
        (tables.contains(first) && !file && path.chars().all(word)).then(|| path.to_string())
    };
    let there = |path: &String| {
        let below = format!("{path}.");
        keys.iter()
            .any(|k| k == path || k.starts_with(&below) || path.starts_with(&format!("{k}.")))
    };
    marks.filter_map(setting).filter(|p| !there(p)).collect()
}

const MARKS: [&str; 2] = ["<!-- settings -->", "<!-- /settings -->"];

/// The words of the table in the language of the page.
const PAGES: [(&str, [&str; 4]); 2] = [
    (
        "docs/settings.md",
        ["Setting", "Without it", "has to be there", "none"],
    ),
    (
        "docs/settings.cs.md",
        ["Nastavení", "Když chybí", "musí být uvedené", "nic"],
    ),
];

fn table(example: &str, [setting, without, needed, none]: [&str; 4]) -> String {
    let row = |(key, default): (String, Option<String>)| match default {
        None => format!("| `{key}` | {needed} |"),
        Some(value) if value.is_empty() => format!("| `{key}` | {none} |"),
        Some(value) => format!("| `{key}` | `{value}` |"),
    };
    let rows: Vec<String> = defaults(example).into_iter().map(row).collect();
    format!(
        "{}\n| {setting} | {without} |\n| --- | --- |\n{}\n{}",
        MARKS[0],
        rows.join("\n"),
        MARKS[1]
    )
}

#[test]
fn the_example_and_the_documents_name_every_setting() {
    let example = read("weapon.example.toml");
    let mut found: Vec<String> = faults(&example)
        .iter()
        .map(|f| format!("weapon.example.toml: {f}"))
        .collect();
    for (page, words) in PAGES {
        let text = read(page);
        let (before, rest) = text.split_once(MARKS[0]).expect("the mark");
        let (_, after) = rest.split_once(MARKS[1]).expect("the end of the mark");
        let fresh = format!("{before}{}{after}", table(&example, words));
        if std::env::var("WEAPON_DOCS").is_ok_and(|v| v == "write") {
            std::fs::write(root().join(page), &fresh).expect("written");
        } else if fresh != text {
            found.push(format!("{page}: the table is stale; run `just docs`"));
        }
    }
    let listed = Command::new("git")
        .args(["ls-files", "*.md", "site/i18n"])
        .current_dir(root())
        .output()
        .expect("git");
    let listed = String::from_utf8(listed.stdout).expect("names");
    let keys = keys();
    // A decision record tells what was planned on its day.
    for file in listed
        .lines()
        .filter(|f| !f.starts_with("docs/adr/") && !f.starts_with(".ai/repo/rules/vendor"))
    {
        found.extend(
            unknown(&read(file), &keys)
                .iter()
                .map(|k| format!("{file}: there is no setting `{k}`")),
        );
    }
    assert!(
        found.is_empty(),
        "{} faults:\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn a_setting_that_is_missing_wrong_or_made_up_is_refused() {
    let keys = keys();
    for key in [
        "root",
        "library.fuel",
        "modes.exec",
        "federation.scan.events.kinds.record",
        "groups.most_edges",
    ] {
        assert!(keys.contains(key), "{key}");
    }
    assert!(!keys.contains("base"), "what serde skips is no setting");
    let example = read("weapon.example.toml");
    let changed = |from: &str, to: &str| {
        assert!(example.contains(from), "{from}");
        faults(&example.replacen(from, to, 1)).join("\n")
    };
    assert!(changed("max_depth = 4\n", "").contains("lacks `max_depth`"));
    assert!(changed("max_depth = 4\n", "max_depth = 5\n")
        .contains("`max_depth` is 5, and the comment above does not say `Default: 4.`"));
    assert!(changed("exec = false", "exec = true").contains("`modes.exec` is true"));
    assert!(changed("# exec_token = ", "# exec_tokn = ").contains("refused"));
    let marks = "`modes.exec`, `[federation.scan]`, `library.rs`, `federation.effects.x`, `a.b`, `[modes.exce]` and `modes.elevate = true`";
    assert_eq!(unknown(marks, &keys), ["modes.exce", "modes.elevate"]);
}

/// The comparison of the defaults sees only what the configuration writes as data. The two tokens
/// stay out of it and are asked here; another key that does is refused.
#[test]
fn no_setting_stays_out_of_the_comparison() {
    let own = Config::default();
    let data = serde_json::to_value(&own).expect("the configuration is data");
    let hidden = |key: &String| {
        let (table, name) = key.rsplit_once('.').unwrap_or(("", key));
        let table = if table.is_empty() {
            Some(&data)
        } else {
            at(&data, table)
        };
        table.is_some_and(|t| t.is_object() && t.get(name).is_none())
    };
    let hidden: Vec<String> = keys().into_iter().filter(hidden).collect();
    assert_eq!(
        hidden,
        [
            "exec_token",
            "local_token",
            "manager",
            "principal",
            "witness"
        ],
        "two tokens, and three lists that are left out while they are empty"
    );
    assert!(own.principals.is_empty() && own.witnesses.is_empty() && own.managers.is_empty());
    assert!(!own.exec_token.is_set() && !own.local_token.is_set());
}
