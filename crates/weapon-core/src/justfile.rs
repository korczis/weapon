//! Reads a `justfile` without running it: its recipes, what each is made of and what it depends on.
//!
//! How many arguments a recipe takes is told by [`fold`] and [`recipe`]. What a line means is read by
//! [`crate::just_words`], and a line that it does not understand is a sign for every recipe.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Component, Path};
use std::sync::OnceLock;

use regex::Regex;

use crate::capability::PlainWord;
use crate::chase::{Chase, Reached};
use crate::definition::{hash, text_of, Definition};
use crate::just_words::{holes, words, Piece, Reader, Token};
use crate::shell::mark;
use crate::signs::{
    feeds, follow, of_other, starts_own, Found, Known, LATER, LISTS, OTHER, UNREAD, WROTE,
};
use crate::trace::{counts, started, Ground, Run, Traced, SHELLS};

/// The words that begin something else than a recipe.
const RESERVED: &[&str] = &["set", "export", "alias", "import", "mod"];
/// The most files that one justfile takes in, their letters together, the most recipes of all of
/// them, and the most recipes that one leads to.
const FILES: usize = 32;
const LETTERS: usize = 8 << 20;
const RECIPES: usize = 4096;
const LEADS: usize = 256;
/// The most steps in which the commands of all recipes are followed, and the most signs of one.
const STEPS: usize = 500_000;
const TOLD: usize = 64;
/// The most parameters with a default for which every choice is read.
const CHOICES: usize = 4;

/// The attributes that name a system. A recipe with one runs only there.
const SYSTEMS: [&str; 9] = [
    "android",
    "dragonfly",
    "freebsd",
    "linux",
    "macos",
    "netbsd",
    "openbsd",
    "unix",
    "windows",
];

/// Whether `just` runs a recipe for this system here.
fn here(system: &str) -> bool {
    system == std::env::consts::OS || (cfg!(unix) && system == "unix")
}

fn header_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // A just recipe header after `fold`: optional `@`, a name, parameters, then `:` not
    // followed by `=` (which would be an assignment).
    RE.get_or_init(|| {
        let parameter = r"\s+[*+]?\$?[A-Za-z_][\w-]*(?:\s*=\s*[\w-]+)?";
        let header = format!(r"^@?([A-Za-z0-9_][\w-]*)((?:{parameter})*)\s*:(?:$|[^=])");
        Regex::new(&header).unwrap()
    })
}

/// One logical line of a justfile, and what follows it.
struct Line<'a> {
    /// The line with every string, command and parenthesis put as the letter `x`, so that a
    /// parameter's default is one word, whatever colons and equals signs it holds.
    folded: String,
    rest: &'a str,
    /// Whether the line was understood: a string with code inside is not taken apart.
    plain: bool,
    /// Where the colon stands that ends the head of a recipe.
    colon: Option<usize>,
}

/// Read one line. A string, a parenthesis and a `\\` at the end carry it on to the next.
fn fold(text: &str) -> Line<'_> {
    let (mut folded, mut plain, mut depth, mut at) = (String::new(), true, 0, 0);
    // Whether the `[` of an attribute was closed.
    let (mut colon, mut closed) = (None, false);
    while let Some(c) = text[at..].chars().next() {
        let from = &text[at..];
        at += c.len_utf8();
        match c {
            '\'' | '"' | '`' => {
                plain &= !text[..at - 1].ends_with('f');
                let triple = c.to_string().repeat(3);
                let mark = if from.starts_with(&triple) { 3 } else { 1 };
                at += mark - 1;
                while !text[at..].is_empty() && !text[at..].starts_with(&triple[..mark]) {
                    let escaped = c == '"' && text[at..].starts_with('\\');
                    let step = text[at..].chars().take(1 + usize::from(escaped));
                    at += step.map(char::len_utf8).sum::<usize>();
                }
                at = (at + mark).min(text.len());
            }
            '(' => {
                // `env ('X')` is one word, and so is `arg ('p')`.
                folded.truncate(folded.trim_end().len());
                depth += 1;
            }
            ')' if depth > 0 => depth -= 1,
            '#' => {
                at = text[at..].find('\n').map_or(text.len(), |end| at + end);
                continue;
            }
            // The attributes of a recipe may stand on more lines.
            '\n' if depth == 0 && (!folded.starts_with('[') || closed) => break,
            '\\' if from.starts_with("\\\n") => {
                at += 1;
                folded.push(' ');
                continue;
            }
            _ => {
                if c == ':' && depth == 0 && !text[at..].starts_with('=') {
                    colon = colon.or(Some(at - 1));
                }
                closed |= c == ']' && depth == 0;
                folded.extend((depth == 0).then_some(c));
                continue;
            }
        }
        if depth == 0 {
            folded.push('x');
        }
    }
    let rest = &text[at..];
    Line {
        folded,
        rest,
        plain,
        colon,
    }
}

/// A parameter of a recipe.
#[derive(Debug, Clone)]
struct Parameter {
    name: String,
    many: bool,
    export: bool,
    /// The words of its default.
    default: Option<Vec<(usize, Token)>>,
}

/// A recipe that a head names, with the words that it gives it.
#[derive(Debug, Clone)]
struct Need {
    path: String,
    args: Vec<Vec<(usize, Token)>>,
}

/// A recipe as it stands in its file.
#[derive(Debug)]
struct Recipe {
    name: String,
    most: Option<usize>,
    /// Whether `just` runs it on this system.
    here: bool,
    /// Its attributes and its commands, its parameters, and what its head leads to.
    text: String,
    parameters: String,
    tail: String,
    /// The same, understood. None: it was not.
    head: Option<(Vec<Parameter>, Vec<Need>)>,
    attributes: Vec<Attribute>,
    /// The comment right above it.
    says: Vec<String>,
    /// The line of its head, its commands as they stand, and the line where these begin.
    line: usize,
    body: String,
    first: usize,
}

/// `[name(words)]`
#[derive(Debug, Clone)]
struct Attribute {
    name: String,
    words: Vec<Option<String>>,
}

/// `name := …`, with its line.
#[derive(Debug)]
struct Variable {
    name: String,
    export: bool,
    tokens: Vec<(usize, Token)>,
    line: usize,
}

/// `set name := …`
#[derive(Debug)]
struct Setting {
    name: String,
    words: Vec<Option<String>>,
}

/// What one file says.
#[derive(Debug, Default)]
struct Parsed {
    recipes: Vec<Recipe>,
    /// Whether every line was understood by [`fold`].
    plain: bool,
    /// All that is no recipe, without remarks: variables, settings, other names, files taken in.
    shared: String,
    aliases: Vec<(String, String)>,
    /// The files it takes in, each with whether it may be missing.
    imports: Vec<(String, bool)>,
    variables: Vec<Variable>,
    settings: Vec<Setting>,
    /// The names that a file such as `.env` sets, and whether it was understood.
    outer: Vec<String>,
    murky: bool,
    /// The lines that were not understood.
    odd: Vec<usize>,
    /// How many letters and recipes were looked at.
    steps: usize,
}

/// The attributes that change nothing of what a recipe does, but for its system.
const ATTRIBUTES: [&str; 14] = [
    "private",
    "no-cd",
    "no-exit-message",
    "exit-message",
    "no-quiet",
    "confirm",
    "group",
    "doc",
    "extension",
    "parallel",
    "default",
    "metadata",
    "arg",
    "argx",
];
/// The settings that need no more than their name to be known here. What `.env` holds is read by
/// [`outer`].
const SETTINGS: [&str; 16] = [
    "allow-duplicate-recipes",
    "allow-duplicate-variables",
    "dotenv-filename",
    "dotenv-load",
    "dotenv-path",
    "dotenv-required",
    "dotenv-override",
    "fallback",
    "ignore-comments",
    "no-exit-message",
    "quiet",
    "tempdir",
    "unstable",
    "windows-powershell",
    "windows-shell",
    "default-list",
];

/// Take a file apart. `just` runs a word too many as a recipe of that name, so where the number of
/// arguments is not certain it is none: after an `[arg(…)]`, which moves a parameter out of the row,
/// for a recipe of other systems only, whose name an import or a module may hold here, and in a file
/// with a string that holds code or a command that goes on inside `{{ }}`.
fn parse(mut text: &str) -> Parsed {
    let mut parsed = Parsed {
        plain: true,
        steps: text.len(),
        ..Parsed::default()
    };
    let (mut body, mut at, mut moved) = (false, 1, false);
    let (mut systems, mut attributes) = (Vec::new(), String::new());
    let (mut told, mut odd) = (Vec::new(), false);
    let mut says: Vec<String> = Vec::new();
    // Whether the line before belongs to the last recipe.
    let mut open = false;
    while !text.is_empty() {
        // The commands of a recipe are the shell's, with quotes of their own.
        if body && text.starts_with([' ', '\t', '\r', '\n']) {
            let (line, rest) = text.split_once('\n').unwrap_or((text, ""));
            parsed.plain &= line.rfind("{{") <= line.rfind("}}");
            let own = parsed
                .recipes
                .last_mut()
                .filter(|_| open)
                .map(|r| &mut r.body);
            if own.is_none() && !line.trim().is_empty() {
                parsed.odd.push(at);
            }
            let to = own.unwrap_or(&mut parsed.shared);
            *to += line;
            to.push('\n');
            (text, at) = (rest, at + 1);
            continue;
        }
        open = false;
        let line = fold(text);
        let raw = &text[..text.len() - line.rest.len()];
        parsed.plain &= line.plain;
        body = line.folded.replace(":=", "").contains(':');
        if line.folded.starts_with('[') {
            let words = line.folded.split(|c: char| !c.is_ascii_alphanumeric());
            for word in words {
                moved |= ["arg", "argx"].contains(&word);
                systems.extend(SYSTEMS.contains(&word).then(|| here(word)));
            }
        }
        let next = at + raw.matches('\n').count();
        // An empty line parts a comment from what follows it.
        match raw.strip_prefix('#') {
            Some(more) => says.push(more.trim().into()),
            None if raw.trim().is_empty() => says.clear(),
            None => {}
        }
        if let Some((name, most)) = recipe(&line.folded) {
            let (head, tail) = raw.split_at(line.colon.unwrap_or(raw.len()));
            let head = head.trim();
            let quiet = if head.starts_with('@') { "@" } else { "" };
            let parameters = head.trim_start_matches('@').strip_prefix(name.as_str());
            if odd {
                parsed.odd.push(at);
            }
            parsed.recipes.push(Recipe {
                name,
                most: if moved { Some(0) } else { most },
                here: systems.is_empty() || systems.contains(&true),
                text: format!("{attributes}{quiet}\n"),
                parameters: parameters.unwrap_or(head).trim().into(),
                tail: tail.trim_start_matches(':').trim().into(),
                head: words(raw).and_then(|tokens| headed(&tokens)),
                attributes: std::mem::take(&mut told),
                says: std::mem::take(&mut says),
                line: at,
                body: String::new(),
                first: next,
            });
            open = true;
            (moved, odd) = (false, false);
            systems.clear();
            attributes.clear();
        } else if line.folded.starts_with('[') {
            attributes += raw;
            match words(raw).and_then(|tokens| attributed(&tokens)) {
                Some(more) => told.extend(more),
                None => odd = true,
            }
        } else if !line.folded.trim().is_empty() {
            says.clear();
            parsed.shared += &std::mem::take(&mut attributes);
            parsed.shared += raw;
            told.clear();
            let known = words(raw).and_then(|tokens| shared(&mut parsed, tokens, at));
            if odd || known.is_none() {
                parsed.odd.push(at);
            }
            odd = false;
        }
        (text, at) = (line.rest, next);
    }
    if odd {
        parsed.odd.push(at);
    }
    for recipe in &mut parsed.recipes {
        recipe.text += recipe.body.trim_end();
    }
    parsed
}

/// Expressions with commas between them, up to this mark.
fn listed(reader: &mut Reader, end: &str) -> Option<Vec<Option<String>>> {
    let mut all = Vec::new();
    while !reader.take(end) {
        all.push(reader.expression()?);
        if !reader.take(",") {
            reader.take(end).then_some(())?;
            break;
        }
    }
    Some(all)
}

fn attributed(tokens: &[(usize, Token)]) -> Option<Vec<Attribute>> {
    let mut reader = Reader::new(tokens, &|_| None, "");
    let mut all = Vec::new();
    while !reader.ended() {
        reader.take("[").then_some(())?;
        loop {
            let name = reader.name()?.to_string();
            let words = match () {
                _ if name == "arg" || name == "argx" => {
                    // Its words name an option and a pattern, which the number of arguments covers.
                    while !reader.take(")") {
                        (!reader.ended()).then_some(())?;
                        reader.at += 1;
                    }
                    Vec::new()
                }
                _ if reader.take("(") => listed(&mut reader, ")")?,
                _ if reader.take(":") => vec![reader.expression()?],
                _ => Vec::new(),
            };
            let does = ["script", "positional-arguments", "working-directory", "env"];
            let known = ATTRIBUTES.contains(&name.as_str()) || SYSTEMS.contains(&name.as_str());
            (known || does.contains(&name.as_str())).then_some(())?;
            all.push(Attribute { name, words });
            if !reader.take(",") {
                break;
            }
        }
        reader.take("]").then_some(())?;
        // What an attribute runs would be run for every recipe.
        reader.runs.is_empty().then_some(())?;
    }
    Some(all)
}

/// The head of a recipe: its parameters, and the recipes that run before and after it.
fn headed(tokens: &[(usize, Token)]) -> Option<(Vec<Parameter>, Vec<Need>)> {
    let mut reader = Reader::new(tokens, &|_| None, "");
    reader.take("@");
    reader.name()?;
    let mut parameters = Vec::new();
    while !reader.take(":") {
        let many = reader.take("*") || reader.take("+");
        let export = reader.take("$");
        let name = reader.name()?.to_string();
        let mut default = None;
        if reader.take("=") {
            let from = reader.at;
            reader.value()?;
            default = Some(tokens[from..reader.at].to_vec());
        }
        parameters.push(Parameter {
            name,
            many,
            export,
            default,
        });
    }
    let mut needs = Vec::new();
    while !reader.ended() {
        if reader.take("&&") {
            continue;
        }
        let round = reader.take("(");
        let mut path = reader.name()?.to_string();
        while reader.take("::") {
            path += "::";
            path += reader.name()?;
        }
        let mut args = Vec::new();
        while round && !reader.take(")") {
            let from = reader.at;
            reader.expression()?;
            args.push(tokens[from..reader.at].to_vec());
        }
        needs.push(Need { path, args });
    }
    Some((parameters, needs))
}

/// A line that is no recipe: a variable, a setting, another name, a file or a module.
fn shared(parsed: &mut Parsed, tokens: Vec<(usize, Token)>, line: usize) -> Option<()> {
    let mut reader = Reader::new(&tokens, &|_| None, "");
    let first = reader.name()?;
    let assigns = matches!(reader.peek(), Some(Token::Mark(":=")));
    if first == "export" || assigns {
        let export = !assigns;
        let name = if export { reader.name()? } else { first };
        reader.take(":=").then_some(())?;
        let from = reader.at;
        reader.whole()?;
        parsed.variables.push(Variable {
            name: name.into(),
            export,
            tokens: tokens[from..].to_vec(),
            line,
        });
        return Some(());
    }
    match first {
        "alias" => {
            let name = reader.name()?.to_string();
            reader.take(":=").then_some(())?;
            let mut to = reader.name()?.to_string();
            while reader.take("::") {
                to += "::";
                to += reader.name()?;
            }
            parsed.aliases.push((name, to));
        }
        "unexport" => {
            reader.name()?;
        }
        "import" => {
            let optional = reader.take("?");
            let path = reader.value()??;
            parsed.imports.push((path, optional));
        }
        // Its recipes are read by no one here, and what leads to one of them says so.
        "mod" => {
            reader.take("?");
            reader.name()?;
            if !reader.ended() {
                reader.value()??;
            }
        }
        "set" => {
            let name = reader.name()?.to_string();
            let mut words = Vec::new();
            if reader.take(":=") {
                words = match reader.take("[") {
                    true => listed(&mut reader, "]")?,
                    false => vec![match reader.peek() {
                        Some(Token::Name(word)) => {
                            reader.at += 1;
                            // Another name is a variable, whose value is not looked up here.
                            Some(word.clone()).filter(|w| w == "true" || w == "false")
                        }
                        _ => reader.expression()?,
                    }],
                };
            }
            let does = [
                "shell",
                "script-interpreter",
                "positional-arguments",
                "export",
                "working-directory",
            ];
            let known = SETTINGS.contains(&name.as_str()) || does.contains(&name.as_str());
            (known && reader.runs.is_empty()).then_some(())?;
            parsed.settings.push(Setting { name, words });
        }
        _ => return None,
    }
    reader.ended().then_some(())
}

/// A recipe that a list shows, with what defines it and what it is seen to do.
#[derive(Debug)]
pub struct Read {
    pub name: String,
    /// The most arguments weapon passes to it; `None` means any number. Of two recipes with one name
    /// the smaller number counts. `just --one` refuses a second recipe as well.
    pub most: Option<usize>,
    /// None when the file lies outside the tree.
    pub definition: Option<Definition>,
    /// What the comment above it says. None when the file lies outside the tree.
    pub says: Option<String>,
    pub signs: Vec<String>,
    /// The programs that its commands start and that stand in no list.
    pub strangers: BTreeSet<String>,
    /// The code that it starts and that weapon does not read.
    pub code: BTreeSet<String>,
}

/// A file that a justfile takes in.
#[derive(Debug)]
struct Taken {
    /// From the tree on.
    path: String,
    /// The hash of its text, or none for one that may be missing and is.
    hash: Option<String>,
    parsed: Parsed,
}

const IMPORT: &str = "a file that the justfile takes in with `import`";
const LINE: &str = "a line of the justfile";
const HOLE: &str = "the value of an expression in the commands";
const FULL: &str = "a justfile with more recipes or more to follow than weapon takes";

/// A path from the tree on without `.` and `..`, or None when it leaves the tree.
fn inside(path: &str) -> Option<String> {
    let mut names: Vec<_> = Vec::new();
    for part in Path::new(path).components() {
        match part {
            Component::Normal(name) => names.push(name.to_string_lossy()),
            Component::ParentDir => {
                names.pop()?;
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(names.join("/"))
}

/// What a justfile takes in, in the order in which it names it, and what was not read of it.
fn taken(tree: &Path, folder: &str, own: &Parsed, letters: usize) -> (Vec<Taken>, Vec<String>) {
    let (mut files, mut unread, mut left) =
        (Vec::new(), Vec::new(), LETTERS - letters.min(LETTERS));
    let ahead = |folder: &str, parsed: &Parsed| -> Vec<(String, bool)> {
        let one = |(name, optional): &(String, bool)| {
            let near = !folder.is_empty() && !name.starts_with(['/', '~']);
            let name = if near {
                format!("{folder}/{name}")
            } else {
                name.clone()
            };
            (name, *optional)
        };
        // The last one is taken from the end first.
        parsed.imports.iter().rev().map(one).collect()
    };
    let mut waiting = ahead(folder, own);
    let mut seen = HashSet::new();
    while let Some((name, optional)) = waiting.pop() {
        // A full path counts when it leads back into the tree.
        let file = tree.join(&name);
        let path = inside(&name).filter(|_| !name.starts_with('~') && files.len() < FILES);
        let missing = std::fs::symlink_metadata(&file).is_err();
        if let Some(path) = path.filter(|_| optional && missing) {
            files.push(Taken {
                path,
                hash: None,
                parsed: Parsed::default(),
            });
            continue;
        }
        let real = file.canonicalize().ok();
        let place = real.as_ref().and_then(|real| real.strip_prefix(tree).ok());
        let Some(place) = place.map(|p| p.to_string_lossy().into_owned()) else {
            unread.push(IMPORT.to_string());
            continue;
        };
        // One file by several ways, as when two take in each other, is one.
        if !seen.insert(place.clone()) {
            continue;
        }
        let text = (files.len() < FILES).then(|| text_of(&file).ok()).flatten();
        let Some(text) = text.filter(|text| text.len() <= left) else {
            unread.push(IMPORT.to_string());
            continue;
        };
        left -= text.len();
        let parsed = parse(&text);
        let folder = place.rsplit_once('/').map_or("", |(folder, _)| folder);
        waiting.extend(ahead(folder, &parsed));
        files.push(Taken {
            path: place,
            hash: Some(hash(&text)),
            parsed,
        });
    }
    unread.dedup();
    (files, unread)
}

const VARIABLES: &str = "a file of variables that the justfile loads";

/// The file of variables that the settings load, as one more file that is taken in. `just` looks for
/// it in the folder of the justfile and in those above it, of which only the tree is looked at.
fn outer(tree: &Path, folder: &str, files: &[&Parsed]) -> Result<Option<Taken>, String> {
    let settings = || files.iter().flat_map(|f| &f.settings);
    let off = |s: &Setting| s.words == [Some("false".to_string())];
    if !settings().any(|s| s.name.starts_with("dotenv-") && !off(s)) {
        return Ok(None);
    }
    let named = |name: &str| -> Result<Option<String>, String> {
        let mut all = settings().filter(|s| s.name == name);
        match (all.next(), all.next()) {
            (None, _) => Ok(None),
            (Some(one), None) => match &one.words[..] {
                [Some(word)] if crate::trace::known(word) => Ok(Some(word.clone())),
                _ => Err(VARIABLES.into()),
            },
            _ => Err(VARIABLES.into()),
        }
    };
    let (path, name) = (named("dotenv-path")?, named("dotenv-filename")?);
    let near = |name: &str| {
        if folder.is_empty() || name.starts_with('/') {
            name.into()
        } else {
            format!("{folder}/{name}")
        }
    };
    let places: Vec<String> = match &path {
        Some(path) => vec![near(path)],
        None => {
            let name = name.unwrap_or_else(|| ".env".into());
            let above = Path::new(folder).ancestors().map(|a| a.join(&name));
            above.map(|a| a.to_string_lossy().into_owned()).collect()
        }
    };
    for place in places {
        let file = tree.join(&place);
        if std::fs::symlink_metadata(&file).is_err() {
            continue;
        }
        let inside = || {
            let real = file.canonicalize().ok()?;
            let place = real.strip_prefix(tree).ok()?.to_path_buf();
            Some((place, text_of(&file).ok()?))
        };
        let (real, text) = inside().ok_or(VARIABLES)?;
        let mut parsed = Parsed::default();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let line = line.strip_prefix("export ").unwrap_or(line);
            let name = line.split_once('=').map(|(name, _)| name.trim());
            let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
            // A value over more lines shows itself in a line without a name.
            match name.filter(|n| !n.is_empty() && n.chars().all(plain)) {
                Some(name) => parsed.outer.push(name.into()),
                None => parsed.murky = true,
            }
        }
        return Ok(Some(Taken {
            path: real.to_string_lossy().into_owned(),
            hash: Some(hash(&text)),
            parsed,
        }));
    }
    let path = path.map_or("no file of variables".into(), |p| near(&p));
    let (hash, parsed) = (None, Parsed::default());
    Ok(Some(Taken { path, hash, parsed }))
}

/// The names of the recipes of a file. No command is followed.
pub fn names(path: &Path) -> Result<Vec<Read>, String> {
    Ok(bare(parse(&text_of(path)?), UNJUDGED, true))
}

fn says(lines: &[String]) -> Option<String> {
    crate::says::line(lines.iter().map(String::as_str))
}

/// Each recipe of a file once, of which nothing is told but why.
fn bare(own: Parsed, why: &str, near: bool) -> Vec<Read> {
    let mut seen = HashSet::new();
    let recipes = own.recipes.into_iter();
    let recipes = recipes.filter(|r| seen.insert(r.name.clone()));
    let gone = |r: Recipe| Read {
        name: r.name,
        most: Some(0),
        definition: None,
        says: says(&r.says).filter(|_| near),
        signs: vec![why.into()],
        strangers: BTreeSet::new(),
        code: BTreeSet::new(),
    };
    recipes.map(gone).collect()
}

/// The recipes of a file in this tree, with those that it takes in from others where one leads there.
/// Nothing runs.
pub fn read(path: &Path, tree: &Path) -> Result<Vec<Read>, String> {
    let text = text_of(path)?;
    let own = parse(&text);
    let full = |place: &Path| place.canonicalize().map_err(|e| e.kind().to_string());
    let (tree, real) = (full(tree)?, full(path)?);
    let folder = path.parent().and_then(|f| f.canonicalize().ok());
    let folder =
        folder.and_then(|f| Some(f.strip_prefix(&tree).ok()?.to_string_lossy().into_owned()));
    let Some(folder) = folder.filter(|_| real.starts_with(&tree)) else {
        // Its names are listed, and nothing else is told of a file that lies elsewhere.
        return Ok(bare(own, ELSEWHERE, false));
    };
    let (mut files, mut unread) = taken(&tree, &folder, &own, text.len());
    let all: Vec<&Parsed> = [&own]
        .into_iter()
        .chain(files.iter().map(|f| &f.parsed))
        .collect();
    match outer(&tree, &folder, &all) {
        Ok(more) => files.extend(more),
        Err(why) => unread.push(why),
    }
    let ground = Ground {
        root: Some(&tree),
        folder: &folder,
        ..Ground::default()
    };
    Ok(whole(&own, &files, &unread, &ground).0)
}

/// What is told of a file that a link takes out of the tree.
/// Why an entry of a list that was made without judging is high.
pub const UNJUDGED: &str = "it is not judged yet, a call judges it when it comes";
pub const ELSEWHERE: &str = "its file lies outside the workspace and is not read";

/// The longest row of variables that need each other, and the most that are exported.
const CHAIN: usize = 64;
const EXPORTS: usize = 64;

/// All that is known of the names, for the recipes of every file together.
struct Book<'a> {
    ground: Ground<'a>,
    /// The folder of the justfile as a mark.
    folder: String,
    values: HashMap<&'a str, Option<String>>,
    exports: Vec<(&'a str, Option<String>)>,
    shell: Option<Vec<String>>,
    interpreter: Option<Vec<String>>,
    /// Whether the words of a call are `$1` and the following.
    positional: bool,
    export: bool,
    /// Whether a line that begins with `#` is left out, so that a `\\` at its end joins nothing.
    remarks: bool,
}

/// What the text of one recipe was followed to.
#[derive(Default)]
struct Followed {
    traced: Traced,
    found: Vec<Found>,
    /// The language of a text that is not read.
    code: BTreeSet<String>,
}

impl Followed {
    fn add(&mut self, traced: Traced) {
        self.traced.runs.extend(traced.runs);
        self.traced.facts.extend(traced.facts);
        self.traced.work += traced.work;
    }

    fn miss(&mut self, line: usize, what: &str) {
        self.found.push(Found::unread(line, what));
    }
}

/// Whether a value can stand in a command as one word and nothing else, for any that a caller gives.
fn is_plain(value: &str) -> bool {
    let word = value.replace([mark::WORD, mark::WORDS], "w");
    PlainWord::read(&word).is_ok()
}

impl<'a> Book<'a> {
    fn of(files: &[&'a Parsed], ground: &Ground<'a>, out: &mut Followed) -> Self {
        let folder = match ground.folder {
            "" => mark::ROOT.to_string(),
            folder => format!("{}/{folder}", mark::ROOT),
        };
        let mut tokens: HashMap<&str, Option<&Variable>> = HashMap::new();
        for variable in files.iter().flat_map(|f| &f.variables) {
            // Which of two counts depends on where they stand.
            let twice = tokens.contains_key(variable.name.as_str());
            tokens.insert(&variable.name, (!twice).then_some(variable));
        }
        let mut values: HashMap<&str, Option<String>> = HashMap::new();
        let mut names: Vec<_> = tokens.keys().copied().collect();
        names.sort_unstable();
        for name in names {
            // The names that this one needs come first, without going round in a circle.
            let mut waiting = vec![name];
            while let Some(name) = waiting.last().copied() {
                let Some(Some(variable)) = tokens.get(name) else {
                    values.insert(name, None);
                    waiting.pop();
                    continue;
                };
                let mut needs = variable.tokens.iter().filter_map(|(_, t)| match t {
                    Token::Name(name) => tokens.get_key_value(name.as_str()).map(|(n, _)| *n),
                    _ => None,
                });
                let next = needs.find(|n| !values.contains_key(n) && !waiting.contains(n));
                if let Some(next) = next.filter(|_| waiting.len() < CHAIN) {
                    waiting.push(next);
                    continue;
                }
                let known = |name: &str| values.get(name).cloned().flatten();
                let value = Reader::new(&variable.tokens, &known, &folder)
                    .whole()
                    .flatten();
                values.insert(name, value);
                waiting.pop();
            }
        }
        let settings = |name: &str| {
            let all = files.iter().flat_map(|f| &f.settings);
            all.filter(|s| s.name == name).collect::<Vec<_>>()
        };
        let program = |name: &str, usual: &[&str]| -> Option<Vec<String>> {
            match settings(name)[..] {
                [] => Some(usual.iter().map(|w| w.to_string()).collect()),
                [one] if !one.words.is_empty() => one.words.iter().cloned().collect(),
                _ => None,
            }
        };
        let shell = program("shell", &["sh", "-cu"]);
        let interpreter = program("script-interpreter", &["sh", "-eu"]);
        let on = |name: &str| {
            let on = |s: &&Setting| s.words != [Some("false".to_string())];
            settings(name).iter().any(on)
        };
        let export = on("export");
        let mut ground = ground.clone();
        (ground.marked, ground.just) = (true, true);
        let mut book = Self {
            ground,
            folder,
            exports: Vec::new(),
            shell,
            interpreter,
            positional: on("positional-arguments"),
            remarks: on("ignore-comments"),
            export,
            values,
        };
        if !settings("working-directory").is_empty() {
            out.miss(1, "a working folder that the justfile sets");
        }
        for variable in files.iter().flat_map(|f| &f.variables) {
            let value = book.values.get(variable.name.as_str()).cloned().flatten();
            if variable.export || export {
                book.exports.push((&variable.name, value));
            }
        }
        for name in files.iter().flat_map(|f| &f.outer) {
            if counts(name) {
                out.miss(1, "a variable in `.env` that changes how commands run");
            }
            book.exports.push((name, None));
        }
        if files.iter().any(|f| f.murky) {
            out.miss(1, "a line of the file of variables that the justfile loads");
        }
        // Each command is looked through for each of these names.
        if book.exports.len() > EXPORTS {
            book.exports.clear();
            out.miss(
                1,
                "a justfile that exports more variables than weapon follows",
            );
        }
        book
    }

    /// What the variables of a file run.
    fn variables(&self, file: &Parsed) -> Followed {
        let mut out = Followed::default();
        for variable in &file.variables {
            let known = |name: &str| self.values.get(name).cloned().flatten();
            let mut reader = Reader::new(&variable.tokens, &known, &self.folder);
            reader.whole();
            for (_, text) in reader.runs {
                self.ran(text, variable.line, &mut out);
            }
        }
        out
    }

    /// Whether what a recipe gives another one is one plain word.
    fn gives(&self, recipe: &Recipe, arg: &[(usize, Token)]) -> bool {
        let own = recipe.head.iter().flat_map(|(parameters, _)| parameters);
        let own: Vec<_> = own.map(|p| p.name.as_str()).collect();
        let scope = |name: &str| match own.contains(&name) {
            true => Some(mark::WORD.to_string()),
            false => self.values.get(name).cloned().flatten(),
        };
        let mut reader = Reader::new(arg, &scope, &self.folder);
        reader
            .whole()
            .flatten()
            .is_some_and(|value| is_plain(&value))
    }

    /// A command that `just` runs to work an expression out.
    fn ran(&self, text: Option<String>, line: usize, out: &mut Followed) {
        match text {
            Some(text) => self.command(&text, line, &[], out),
            None => out.miss(line, "a command that an expression runs"),
        }
    }

    /// One command, as `just` gives it to its shell.
    fn command(
        &self,
        text: &str,
        line: usize,
        exports: &[(&str, Option<String>)],
        out: &mut Followed,
    ) {
        let Some(shell) = &self.shell else {
            return out.miss(line, "the shell that the justfile sets");
        };
        let mut before = String::new();
        for (name, value) in self.exports.iter().chain(exports) {
            // A variable that the command does not name matters when it changes how others are read.
            if counts(name) || text.contains(name) {
                let value = value.clone().filter(|v| !v.contains('\''));
                let value = value.unwrap_or(mark::ONE.into());
                before += &format!("export {name}='{value}'; ");
            }
        }
        let mut words = shell.clone();
        words.push(before + text);
        if self.positional {
            words.extend(["just".into(), mark::MANY.into()]);
        }
        // A program that is no shell gets the line as it is, without the names before it.
        let mut traced = started(&words, line, &self.ground);
        let reads = traced
            .runs
            .iter()
            .any(|r| SHELLS.contains(&r.name.as_str()));
        if !reads {
            words.truncate(shell.len());
            words.push(text.into());
            // It gets the line as one word. What a program makes of it is looked for in its words too.
            out.add(started(&words, line, &self.ground));
            words.truncate(shell.len());
            words.extend(text.split_whitespace().map(String::from));
            traced = started(&words, line, &self.ground);
        }
        out.add(traced);
    }

    /// The line with a value for each expression, and what works them out.
    fn filled(
        &self,
        line: &str,
        at: usize,
        scope: &dyn Fn(&str) -> Option<String>,
        out: &mut Followed,
    ) -> String {
        let Some(pieces) = holes(line) else {
            out.miss(at, HOLE);
            return String::new();
        };
        let mut text = String::new();
        for piece in pieces {
            match piece {
                Piece::Text(more) => text += &more,
                Piece::Hole(tokens) => {
                    let mut reader = Reader::new(&tokens, scope, &self.folder);
                    let value = reader.whole().flatten();
                    for (_, run) in reader.runs {
                        self.ran(run, at, out);
                    }
                    if value.is_none() {
                        out.miss(at, HOLE);
                    }
                    // It has its sign, so the rest is read as if it were one word.
                    text += &value.unwrap_or(mark::WORD.into());
                }
            }
        }
        text
    }

    /// The commands of a recipe, for every choice of its defaults.
    fn recipe(&self, recipe: &Recipe) -> Followed {
        let mut out = Followed::default();
        let Some((parameters, _)) = &recipe.head else {
            out.miss(recipe.line, "the head of a recipe");
            return out;
        };
        let known = |name: &str| self.values.get(name).cloned().flatten();
        // The value of each default, once with the commands that work it out.
        let mut defaults: Vec<Option<Option<String>>> = Vec::new();
        for parameter in parameters {
            defaults.push(parameter.default.as_ref().map(|tokens| {
                let before = parameters.iter().map(|p| p.name.as_str());
                let before: Vec<_> = before.take_while(|n| *n != parameter.name).collect();
                let scope = |name: &str| {
                    if before.contains(&name) {
                        None
                    } else {
                        known(name)
                    }
                };
                let mut reader = Reader::new(tokens, &scope, &self.folder);
                let value = reader.whole().flatten();
                for (_, run) in reader.runs {
                    self.ran(run, recipe.line, &mut out);
                }
                value
            }));
        }
        let choices = defaults.iter().filter(|d| d.is_some()).count();
        if choices > CHOICES {
            out.miss(recipe.line, "a head with more defaults than weapon follows");
            return out;
        }
        for choice in 0..1 << choices {
            let mut bit = 0;
            let mut values: HashMap<&str, Option<String>> = HashMap::new();
            for (parameter, default) in parameters.iter().zip(&defaults) {
                let given = if parameter.many {
                    mark::WORDS
                } else {
                    mark::WORD
                };
                let own = default.as_ref().filter(|_| {
                    bit += 1;
                    choice >> (bit - 1) & 1 == 1
                });
                let value = own.cloned().unwrap_or(Some(given.into()));
                values.insert(&parameter.name, value);
            }
            let scope = |name: &str| match values.get(name) {
                Some(value) => value.clone(),
                None => known(name),
            };
            let exported = parameters.iter().filter(|p| p.export || self.export);
            let mut exports: Vec<(&str, Option<String>)> = exported
                .map(|p| (p.name.as_str(), scope(&p.name)))
                .collect();
            for attribute in &recipe.attributes {
                match (attribute.name.as_str(), &attribute.words[..]) {
                    ("env", [Some(name), value]) => exports.push((name, value.clone())),
                    ("env" | "working-directory", _) => {
                        out.miss(recipe.line, "an attribute of a recipe");
                    }
                    _ => {}
                }
            }
            self.body(recipe, &scope, &exports, &mut out);
        }
        out
    }

    fn body(
        &self,
        recipe: &Recipe,
        scope: &dyn Fn(&str) -> Option<String>,
        exports: &[(&str, Option<String>)],
        out: &mut Followed,
    ) {
        let start = recipe.body.trim_start_matches(['\n', '\r']);
        let empty = &recipe.body[..recipe.body.len() - start.len()];
        let first = recipe.first + empty.matches('\n').count();
        let width = start.len() - start.trim_start_matches([' ', '\t']).len();
        let indent = &start[..width];
        let lines = start
            .lines()
            .map(|l| l.strip_prefix(indent).unwrap_or(l.trim_start()));
        let lines: Vec<&str> = lines.collect();
        let script = recipe.attributes.iter().find(|a| a.name == "script");
        let shebang = lines.first().and_then(|l| l.strip_prefix("#!"));
        let program = match (script, shebang) {
            (Some(script), _) if script.words.is_empty() => self.interpreter.clone(),
            (Some(script), _) => script.words.iter().cloned().collect(),
            (None, Some(line)) => {
                let line = self.filled(line, first, scope, out);
                let (program, rest) = line
                    .trim()
                    .split_once([' ', '\t'])
                    .unwrap_or((line.trim(), ""));
                let words = [program, rest.trim()].into_iter().filter(|w| !w.is_empty());
                Some(words.map(String::from).collect())
            }
            _ => return self.lines(&lines, first, scope, exports, out),
        };
        let Some(mut program) = program else {
            return out.miss(first, "the program that a recipe names for its text");
        };
        let mut text = String::new();
        for (n, line) in lines.iter().enumerate() {
            text += &self.filled(line, first + n, scope, out);
            text.push('\n');
        }
        // The text lies in a file then, which the program gets as its last word.
        const FILE: &str = "./.recipe";
        program.push(FILE.into());
        let mut traced = started(&program, first, &self.ground);
        let last = traced
            .runs
            .iter()
            .rev()
            .find(|r| r.file.as_deref() == Some(FILE))
            .cloned();
        // It is read here, and no file of that name lies in the tree.
        for run in &mut traced.runs {
            run.file = run.file.take().filter(|f| f != FILE);
        }
        out.add(traced);
        match last {
            Some(run) if SHELLS.contains(&run.name.as_str()) => {
                let strict = |c: char| {
                    let has =
                        |w: &String| w.starts_with('-') && !w.starts_with("--") && w.contains(c);
                    run.words.iter().any(has)
                };
                let ground = Ground {
                    errexit: strict('e'),
                    nounset: strict('u'),
                    ..self.ground.clone()
                };
                let set = |(name, value): &(&str, Option<String>)| {
                    let value = value.clone().filter(|v| !v.contains('\''));
                    format!("export {name}='{}'; ", value.unwrap_or(mark::ONE.into()))
                };
                let before: String = self.exports.iter().chain(exports).map(set).collect();
                // The first line is a remark then, which would hide what stands on it.
                let text = match text.split_once('\n') {
                    Some((_, rest)) if shebang.is_some() => format!("\n{rest}"),
                    _ => text,
                };
                out.add(follow(&(before + text.as_str()), first, &ground));
            }
            Some(run) => {
                out.code
                    .insert(format!("code for `{}` in a recipe", run.name));
                out.found.extend(of_other(&text, first));
            }
            None => out.miss(first, OTHER),
        }
    }

    /// Commands that each get a shell of their own.
    fn lines(
        &self,
        lines: &[&str],
        first: usize,
        scope: &dyn Fn(&str) -> Option<String>,
        exports: &[(&str, Option<String>)],
        out: &mut Followed,
    ) {
        let mut at = 0;
        while at < lines.len() {
            let (from, mut text, mut goes_on) = (at, String::new(), false);
            while let Some(line) = lines.get(at) {
                if self.remarks && line.trim_start().starts_with('#') {
                    at += 1;
                    // Behind more spaces it is not certain what `just` takes it for.
                    if !line.starts_with('#') && line.ends_with('\\') {
                        out.miss(first + at - 1, LINE);
                    }
                    break;
                }
                let line = if goes_on { line.trim_start() } else { line };
                text += &self.filled(line, first + at, scope, out);
                at += 1;
                goes_on = line.ends_with('\\');
                if !goes_on {
                    break;
                }
                text.pop();
            }
            let bare = text.strip_prefix("@-").or(text.strip_prefix("-@"));
            let bare = bare.or(text.strip_prefix(['@', '-'])).unwrap_or(&text);
            if !bare.trim().is_empty() {
                self.command(bare, first + from, exports, out);
            }
        }
    }
}

/// What a recipe leads to by itself: other recipes, and what of it was not read.
#[derive(Default)]
struct Way<'a> {
    leads: Vec<&'a str>,
    unread: Vec<String>,
}

const CALL: &str = "what a call of `just` in its commands may lead to";
const GIVEN: &str = "a word that a recipe gives another one";
/// The options of `just` after which its words are recipes as without them.
const QUIET: [&str; 7] = [
    "-q",
    "--quiet",
    "-v",
    "--verbose",
    "--yes",
    "--one",
    "--no-deps",
];
/// Put the recipes of the first file together with all they lead to. The second value counts the
/// steps that this took.
fn whole(own: &Parsed, files: &[Taken], unread: &[String], ground: &Ground) -> (Vec<Read>, usize) {
    let parsed: Vec<&Parsed> = [own]
        .into_iter()
        .chain(files.iter().map(|f| &f.parsed))
        .collect();
    let mut steps: usize = parsed.iter().map(|p| p.steps).sum();
    let all: Vec<(&Recipe, bool)> = parsed
        .iter()
        .enumerate()
        .flat_map(|(n, p)| p.recipes.iter().map(move |r| (r, n > 0)))
        .collect();
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (n, (recipe, _)) in all.iter().enumerate() {
        places.entry(&recipe.name).or_default().push(n);
    }
    let aliases: HashMap<&str, &str> = parsed
        .iter()
        .flat_map(|f| f.aliases.iter().map(|(a, b)| (a.as_str(), b.as_str())))
        .collect();
    let place = |name: &str| {
        let real = aliases.get(name).copied().unwrap_or(name);
        places.get_key_value(real).map(|(name, _)| *name)
    };

    // What holds for every recipe: variables, settings, and lines that say nothing to weapon.
    let mut general = Followed::default();
    let book = Book::of(&parsed, ground, &mut general);
    let mut rest: Vec<(bool, Followed)> = Vec::new();
    for (n, file) in parsed.iter().enumerate() {
        let mut out = book.variables(file);
        file.odd.iter().for_each(|line| out.miss(*line, LINE));
        steps += out.traced.work;
        rest.push((n > 0, out));
    }
    let mut followed: Vec<Followed> = Vec::new();
    for (recipe, _) in &all {
        let mut one = Followed::default();
        match all.len() > RECIPES || steps > STEPS {
            true => one.miss(recipe.line, FULL),
            false => one = book.recipe(recipe),
        }
        steps += one.traced.work;
        followed.push(one);
    }
    // The files that the commands run, each read once for all the recipes.
    let mut chase = Chase::new(ground.root);
    let mut reach = |f: &Followed| chase.reach(&f.traced.runs);
    let shares: Vec<Reached> = rest.iter().map(|(_, f)| reach(f)).collect();
    let reached: Vec<Reached> = followed.iter().map(reach).collect();
    let texts = rest.iter().map(|(_, f)| f).chain(&followed);
    let runs = texts.flat_map(|f| &f.traced.runs);
    let started = shares.iter().chain(&reached).flat_map(Reached::runs);
    let known = Known::of(runs.chain(started), ground);
    let told = |(followed, reached): (&Followed, &Reached)| -> Vec<Found> {
        let mut found = reached.signs(&followed.traced, &known);
        found.extend(followed.found.iter().cloned());
        let mut seen = HashSet::new();
        found.retain(|f| seen.insert(f.clone()));
        found.sort_by(|a, b| (&a.through, a.line).cmp(&(&b.through, b.line)));
        found.truncate(TOLD);
        found
    };
    let mut shared: Vec<String> = general.found.iter().map(Found::told).collect();
    for ((imported, followed), reached) in rest.iter().zip(&shares) {
        let from = match imported {
            true => "in the variables of an imported file",
            false => "in the variables",
        };
        let calls = followed.traced.runs.iter().any(|r| r.name == "just");
        shared.extend(
            told((followed, reached))
                .iter()
                .map(|f| format!("{from}, {}", f.told())),
        );
        shared.extend(calls.then(|| format!("{from}, a call of `just` {UNREAD}")));
    }
    shared.truncate(TOLD);

    let first = own
        .recipes
        .iter()
        .find(|r| r.attributes.iter().any(|a| a.name == "default"));
    let first = first.or(own.recipes.first()).map(|r| r.name.as_str());
    let mut signs: Vec<Vec<Found>> = followed.iter().zip(&reached).map(told).collect();
    let mut ways: Vec<Way> = Vec::new();
    for (n, (recipe, _)) in all.iter().enumerate() {
        let mut way = Way::default();
        for need in recipe.head.iter().flat_map(|(_, needs)| needs) {
            match place(&need.path) {
                Some(name) => way.leads.push(name),
                None => {
                    let name = &need.path;
                    let gone = format!("a recipe `{name}` that is not in the file");
                    way.unread.push(gone);
                }
            }
            if need.args.iter().any(|arg| !book.gives(recipe, arg)) {
                signs[n].push(Found::unread(recipe.line, GIVEN));
            }
        }
        for run in followed[n].traced.runs.iter().filter(|r| r.name == "just") {
            match call(run, &book.folder, first, &place) {
                None => way.unread.push(CALL.into()),
                Some((leads, plain)) => {
                    way.leads.extend(leads);
                    if !plain {
                        signs[n].push(Found::unread(run.line, GIVEN));
                    }
                }
            }
        }
        ways.push(way);
    }

    let hashes: Vec<String> = all
        .iter()
        .map(|(r, _)| Definition::of([("a", &r.text), ("b", &r.parameters), ("c", &r.tail)]).sha256)
        .collect();
    let mut settings = own.shared.clone();
    for file in files {
        // Its place counts, because `just` runs another recipe when two files change theirs.
        let hash = file.hash.as_deref().unwrap_or("absent");
        settings += &format!("\n{} {hash}", file.path);
    }
    let settings = (!settings.is_empty()).then(|| hash(&settings));

    let mut one = |name: &str| -> Read {
        let mut unread: BTreeSet<String> = unread.iter().cloned().collect();
        let mut told = Vec::new();
        let (mut started, mut strangers) = (Reached::default(), BTreeSet::new());
        for ((_, followed), reached) in rest.iter().zip(&shares) {
            started.join(reached);
            strangers.extend(reached.strangers(&followed.traced));
        }
        let (mut loads, mut builds) = (HashSet::new(), HashSet::new());
        let (mut fed, mut uses) = (HashSet::new(), HashSet::new());
        let mut leads: Vec<&str> = vec![name];
        let mut seen: HashSet<&str> = leads.iter().copied().collect();
        let mut at = 0;
        while let Some(next) = leads.get(at).copied() {
            at += 1;
            for n in &places[next] {
                let from = match (next == name, all[*n].1) {
                    (true, false) => String::new(),
                    (_, false) => format!("through `{next}`, "),
                    (_, true) => format!("through `{next}` of an imported file, "),
                };
                let room = TOLD.saturating_sub(told.len());
                told.extend(
                    signs[*n]
                        .iter()
                        .take(room)
                        .map(|f| format!("{from}{}", f.told())),
                );
                unread.extend(ways[*n].unread.iter().cloned());
                started.join(&reached[*n]);
                started.code.extend(followed[*n].code.iter().cloned());
                strangers.extend(reached[*n].strangers(&followed[*n].traced));
                steps += 1 + ways[*n].leads.len();
                leads.extend(ways[*n].leads.iter().filter(|lead| seen.insert(lead)));
            }
            for n in &places[next] {
                for run in followed[*n].traced.runs.iter().chain(reached[*n].runs()) {
                    loads.extend(known.loads(run).then_some(next));
                    builds.extend(known.builds(run).then_some(next));
                    fed.extend(feeds(run).map(|program| (next, program)));
                    uses.extend(starts_own(run).map(|_| (next, run.name.as_str())));
                }
            }
            if leads.len() > LEADS {
                unread.insert("one or more of the recipes that it leads to".into());
                break;
            }
        }
        // One recipe brings something in, and another one runs or builds what lies there.
        if loads.iter().any(|l: &&str| builds.iter().any(|b| b != l)) {
            told.push(LATER.into());
        }
        let others =
            |(at, program): &(&str, &str)| uses.iter().any(|(b, p)| b != at && p == program);
        if fed.iter().any(others) {
            told.push(format!("{WROTE} {UNREAD}"));
        }
        told.extend(shared.iter().cloned());
        told.extend(unread.iter().map(|what| format!("{what} {UNREAD}")));
        let mut others: Vec<String> = leads[1..].iter().map(|l| l.to_string()).collect();
        others.sort_unstable();
        let mine: Vec<_> = places[name].iter().map(|n| all[*n].0).collect();
        let part = |of: fn(&Recipe) -> &str| -> String {
            let texts: Vec<_> = mine.iter().map(|r| of(r)).collect();
            texts.join("\0").trim_matches('\0').into()
        };
        let mut dependencies = part(|r| &r.tail);
        for other in &others {
            for n in &places[other.as_str()] {
                dependencies += &format!("\n{other} {}", hashes[*n]);
            }
        }
        let mut definition = Definition::of([
            ("text", part(|r| &r.text)),
            ("parameters", part(|r| &r.parameters)),
            ("dependencies", dependencies),
        ]);
        if let Some(hash) = &settings {
            definition = definition.with("settings", hash);
        }
        definition.unread = unread.into_iter().collect();
        definition = started.defines(definition);
        definition.leads = others;
        let runs = || mine.iter().filter(|r| r.here);
        let sure = own.plain && runs().next().is_some();
        Read {
            name: name.into(),
            most: if sure {
                runs().filter_map(|r| r.most).min()
            } else {
                Some(0)
            },
            definition: Some(definition),
            // The first one of a name is the one that is listed.
            says: runs().next().and_then(|r| says(&r.says)),
            signs: told,
            strangers,
            code: started.code,
        }
    };
    let mut names = HashSet::new();
    let own = own.recipes.iter().map(|r| r.name.as_str());
    let read = own.filter(|n| names.insert(*n)).map(&mut one).collect();
    (read, steps)
}

/// The recipes that a call of `just` in the commands of a recipe names, and whether all it gives them
/// is plain. None: it may lead anywhere.
fn call<'a>(
    run: &Run,
    folder: &str,
    first: Option<&'a str>,
    place: &dyn Fn(&str) -> Option<&'a str>,
) -> Option<(Vec<&'a str>, bool)> {
    if run.folder.iter().any(|f| f != folder) {
        return None;
    }
    let mut words = run.words.iter().map(String::as_str).peekable();
    while let Some(option) = words.next_if(|w| w.starts_with('-')) {
        if LISTS.contains(&option) {
            return Some((Vec::new(), true));
        }
        QUIET.contains(&option).then_some(())?;
    }
    let mut leads = Vec::new();
    match words.next() {
        None => leads.extend(first),
        Some(name) => leads.push(place(name)?),
    }
    let mut plain = true;
    for word in words {
        // It is an argument, or the name of another recipe.
        plain &= is_plain(word);
        leads.extend(place(word));
    }
    Some((leads, plain))
}

/// The name of the recipe a folded line starts, and the most arguments it takes (`None`: any number).
fn recipe(line: &str) -> Option<(String, Option<usize>)> {
    let found = header_re().captures(line)?;
    let (name, parameters) = (&found[1], &found[2]);
    if RESERVED.contains(&name) {
        return None;
    }
    let variadic = parameters.contains(['*', '+']);
    // A default is glued to its parameter first, so that each word is one parameter.
    let glued: Vec<_> = parameters.split('=').map(str::trim).collect();
    let most = (!variadic).then(|| glued.join("=").split_whitespace().count());
    Some((name.to_string(), most))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_told_from_the_tree_on() {
        let own = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
        let why = read(own, Path::new("/no/such/tree")).err().unwrap();
        assert!(why.contains("not found"), "{why}");
        for (path, told) in [
            ("./a/../b", Some("b")),
            ("a/./b", Some("a/b")),
            ("../a", None),
            ("/a", None),
        ] {
            assert_eq!(inside(path).as_deref(), told, "{path}");
        }
    }

    fn all(text: &str) -> Vec<Read> {
        whole(&parse(text), &[], &[], &Ground::default()).0
    }

    fn one(text: &str, name: &str) -> Read {
        all(text).into_iter().find(|r| r.name == name).unwrap()
    }

    fn made(text: &str, name: &str) -> Definition {
        one(text, name).definition.unwrap()
    }

    /// Which parts of `name` differ between two texts.
    fn parts(before: &str, after: &str, name: &str) -> Vec<String> {
        let (old, new) = (made(before, name), made(after, name));
        let same = old.sha256 == new.sha256;
        let names = new.parts.keys().chain(old.parts.keys()).cloned();
        let names: std::collections::BTreeSet<_> = names.collect();
        let differs = |n: &String| old.parts.get(n) != new.parts.get(n);
        let names: Vec<_> = names.into_iter().filter(differs).collect();
        assert_eq!(same, names.is_empty());
        names
    }

    const TWO: &str =
        "v := \"1\"\n\n# why\na p=\"x\": b\n\techo {{p}}\n\nb:\n\techo b\n\nc:\n\techo c\n";

    #[test]
    fn the_line_ends_of_windows_hide_no_sign() {
        for text in ["a:\r\n    git push\r\n", "a:\n    git push \n"] {
            let signs = one(text, "a").signs;
            assert!(signs[0].contains("`git push` changes"), "{signs:?}");
        }
    }

    #[test]
    fn every_change_of_a_recipe_is_seen_in_the_part_it_belongs_to() {
        for (from, to, name, wanted) in [
            ("echo {{p}}", "echo {{p}}!", "a", vec!["text"]),
            ("\"x\"", "\"y\"", "a", vec!["parameters"]),
            ("p=\"x\"", "p=\"x\" *q", "a", vec!["parameters"]),
            (": b", ": b c", "a", vec!["dependencies"]),
            (": b", ": (b)", "a", vec!["dependencies"]),
            // What it depends on is another one now.
            ("echo b", "echo d", "a", vec!["dependencies"]),
            ("echo b", "echo d", "c", vec![]),
            ("\"1\"", "\"2\"", "c", vec!["settings"]),
            ("a p=", "[private]\na p=", "a", vec!["text"]),
            ("a p=", "@a p=", "a", vec!["text"]),
            ("c:", "set shell := ['sh', '-c']\nc:", "a", vec!["settings"]),
            ("# why", "# because\n", "a", vec![]),
            // A second recipe of the name, for another system, belongs to it.
            ("c:\n", "[windows]\nb:\n  dir\nc:\n", "b", vec!["text"]),
        ] {
            let found = parts(TWO, &TWO.replacen(from, to, 1), name);
            assert_eq!(found, wanted, "{from} -> {to}");
        }
    }

    #[test]
    fn a_recipe_leads_to_what_its_head_and_its_commands_name() {
        let text = "alias s := c\na: (b 'x y' (d)) && e\n\tjust s --yes\nb:\nc: b\nd:\ne: f # g\nf:\ng:\nh:\n\tjust {{x}}\ni: no::where\n\techo just x\n";
        assert_eq!(made(text, "a").leads, ["b", "c", "e", "f"]);
        assert_eq!(made(text, "a").unread, [""; 0]);
        let call = "what a call of `just` in its commands may lead to";
        assert_eq!(made(text, "h").unread, [call]);
        let gone = made(text, "i").unread;
        assert_eq!(gone, ["a recipe `no::where` that is not in the file"]);
        assert_eq!(one(text, "i").signs, [format!("{} is not read", gone[0])]);
        // A circle ends, which `just` itself refuses.
        assert_eq!(made("a: b\nb: a\n", "a").leads, ["b"]);
    }

    /// A call of `just` in the commands leads on, or it is not known where.
    #[test]
    fn a_call_of_just_is_followed_or_a_sign() {
        let call = |command: &str| {
            let text = format!(
                "alias z := b\nset positional-arguments\na p='x':\n  {command}\nb q='1':\nc:\n"
            );
            let read = one(&text, "a");
            (read.definition.unwrap().leads, read.signs.is_empty())
        };
        for (command, leads) in [
            ("just b", vec!["b"]),
            ("just --yes -q b 1 c", vec!["b", "c"]),
            ("just b {{p}}", vec!["b"]),
            ("{{just_executable()}} z", vec!["b"]),
            ("if true; then just c; fi", vec!["c"]),
            ("just --list", vec![]),
            ("just", vec![]),
        ] {
            let leads: Vec<_> = leads.into_iter().map(String::from).collect();
            assert_eq!(call(command), (leads, true), "{command}");
        }
        for command in [
            "just {{p}}",
            "just $X",
            "just -f x b",
            "just nope",
            "just m::b",
            "just v=1 b",
            "cd x && just b",
            "just b '; ls'",
            "just b \"$X\"",
        ] {
            assert!(!call(command).1, "{command}");
        }
        // Without a name it is the first recipe, or the one that is marked.
        assert_eq!(made("a:\nb:\n  just\n", "b").leads, ["a"]);
        assert_eq!(made("a:\n[default]\nc:\nb:\n  just\n", "b").leads, ["c"]);
    }

    #[test]
    fn a_sign_is_found_wherever_just_would_run_it() {
        let push = "`git push` changes something on another machine";
        let hole = "the value of an expression in the commands is not read";
        for (text, wanted) in [
            ("a:\n\techo a\n", vec![]),
            ("a:\n\n\t@-git push\n", vec![format!("line 3: {push}")]),
            ("a:\n\techo \\\n\t-git push\n", vec![]),
            (
                "a:\n\ttrue; \\\n\t git \\\n\tpush\n",
                vec![format!("line 2: {push}")],
            ),
            (
                "a:\n  #!/usr/bin/env bash\n  git push\n",
                vec![format!("line 3: {push}")],
            ),
            ("a:\n  #!/usr/bin/env node\n  git push\n", vec![]),
            (
                "a:\n  #!/usr/bin/env node\n  exec('git push')\n",
                vec![format!("line 3: {push}")],
            ),
            (
                "[script('node')]\na:\n  exec('git push')\n",
                vec![format!("line 3: {push}")],
            ),
            (
                "a:\n  echo {{`git push`}}\n",
                vec![format!("line 2: {push}"), format!("line 2: {hole}")],
            ),
            (
                "a:\n  # {{`git push >&2`}}\n",
                vec![format!("line 2: {push}"), format!("line 2: {hole}")],
            ),
            (
                "a:\n  echo {{shell('git ' + \"push\")}}\n",
                vec![format!("line 2: {push}"), format!("line 2: {hole}")],
            ),
            ("a p=`git push`:\n  echo\n", vec![format!("line 1: {push}")]),
            (
                "# `git push`\nx := \"a\"\ny := shell( 'git push')\na:\n",
                vec![format!("in the variables, line 3: {push}")],
            ),
            (
                "x := ```\n  git push\n```\na:\n",
                vec![format!("in the variables, line 2: {push}")],
            ),
            (
                "a: b\nb: c\nc:\n  git push\n",
                vec![format!("through `c`, line 4: {push}")],
            ),
            (
                "a:\n  just b\nb:\n  git push\n",
                vec![format!("through `b`, line 4: {push}")],
            ),
            ("a:\n  echo a\nb:\n  git push\n", vec![]),
        ] {
            assert_eq!(one(text, "a").signs, wanted, "{text}");
        }
        let many: String = (0..=LEADS).map(|n| format!("r{n}: r{}\n", n + 1)).collect();
        let far = one(&(many + "r257:\n"), "r0");
        let past = "one or more of the recipes that it leads to";
        assert_eq!(far.signs, [format!("{past} is not read")]);
        assert_eq!(far.definition.unwrap().unread, [past]);
    }

    /// The program that `just` gives the commands to is judged as a command, and says how they are read.
    #[test]
    fn the_words_of_a_shell_are_a_command() {
        let first = |text: &str| one(text, "a").signs.first().cloned().unwrap_or_default();
        let rights = "`sudo` takes the rights of another user";
        for (text, wanted) in [
            (
                "set shell := ['sudo', 'bash', '-uc']\na:\n  id\n",
                format!("line 3: {rights}"),
            ),
            (
                "set shell := ['git']\na:\n  push\n",
                "line 3: `git push` changes something on another machine".into(),
            ),
            (
                "a:\n  #!/usr/bin/env -S sudo bash\n  id\n",
                format!("line 2: {rights}"),
            ),
            (
                "a:\n  #!/usr/bin/env -S node --title bash\n  id\n",
                "line 2: an option that weapon does not know is not read".into(),
            ),
            (
                "[script('sudo', 'bash')]\na:\n  id\n",
                format!("line 3: {rights}"),
            ),
            (
                "set script-interpreter := ['sudo', 'sh']\n[script]\na:\n  id\n",
                format!("line 4: {rights}"),
            ),
            ("[script]\na:\n  id\n", String::new()),
            (
                "[script('cat')]\na:\n  id\n",
                "line 3: a program in a language that is no shell is not read".into(),
            ),
            (
                "a p:\n  #!{{p + `x`}}\n  id\n",
                "line 2: a program whose name the text does not tell is not read".into(),
            ),
            (
                "set shell := ['bash', '-euo', 'pipefail', '-c']\na:\n  id\n",
                String::new(),
            ),
            (
                "set shell := [x'$S', '-c']\na:\n  id\n",
                "line 3: the shell that the justfile sets is not read".into(),
            ),
            (
                "[script(x'$S')]\na:\n  id\n",
                "line 3: the program that a recipe names for its text is not read".into(),
            ),
            // `set -e` of the options holds for the text.
            (
                "a:\n  #!/bin/bash -eu\n  T=$(mktemp -d)\n  rm -rf \"$T/a\"\n",
                String::new(),
            ),
        ] {
            assert_eq!(first(text), wanted, "{text}");
        }
    }

    /// What `just` puts into the commands is known, or it is a sign.
    #[test]
    fn a_value_is_put_in_or_is_a_sign() {
        let clean = |text: &str| one(text, "a").signs.is_empty();
        for text in [
            "v := 'target'\na:\n  rm -rf {{v}}\n",
            "v := w / 'x'\nw := 'target'\na:\n  rm -rf {{ v }}/a {{\"dist\"}}\n",
            "a p='x' *q:\n  echo {{p}} '{{q}}' \"{{quote(p)}}\" {{{{ x\n",
            "a p='--write':\n  echo x {{p}}\n",
            "a:\n  touch {{justfile_directory()}}/x\n",
            "export D := 'target'\na:\n  rm -rf \"$D\"\n",
            "a $p='target':\n  echo \"$p\"\n",
            "[env('A', 'b')]\na:\n  echo $A\n",
        ] {
            assert!(clean(text), "{text}: {:?}", one(text, "a").signs);
        }
        for text in [
            "v := 'src'\na:\n  rm -rf {{v}}\n",
            "v := 'target'\nv := 'src'\na:\n  rm -rf {{v}}\n",
            "v := v\na:\n  echo {{v}}\n",
            "a:\n  echo {{v}}\n",
            "a p:\n  rm -rf {{p}}\n",
            "a p:\n  git {{p}}\n",
            "a p='; git push':\n  echo {{p}}\n",
            "a p='; git ' q='push':\n  echo {{p}}{{q}}\n",
            "a p=`x`:\n  echo {{p}}\n",
            "a p='1' q='2' r='3' s='4' t='5':\n",
            "a:\n  echo {{env('X')}}\n",
            "a:\n  echo {{shell(env('X'))}}\n",
            "a:\n  echo {{ 'x\n",
            "v := f'{{`git push`}}'\na:\n",
            "export HOME := 'src'\na:\n  ls\n  touch ~/x\n",
            "export TMPDIR := '/x'\na:\n  rm -rf \"${TMPDIR:-/tmp}/x\"\n",
            "set export\nTMPDIR := '/x'\na:\n  rm -rf \"${TMPDIR:-/tmp}/x\"\n",
            "export BASH_ENV := 'x'\na:\n  ls\n",
            "[env(`x`, 'b')]\na:\n",
            "[working-directory('..')]\na:\n",
            "set working-directory := '..'\na:\n",
            "x := `just b`\na:\nb:\n",
            "a: (b '; ls')\nb p:\n",
            "a p: (b p + `x`)\nb p:\n",
            "a:\n  echo 'x' > y.sh\n  sh y.sh\n",
            "b:\n  curl -o y https://a.example\na:\n  ./y\n",
        ] {
            assert!(!clean(text), "{text}");
        }
        let many: String = (0..65).map(|n| format!("export v{n} := 'x'\n")).collect();
        assert!(!clean(&(many + "a:\n  ls\n")));
        // A row of variables longer than it is followed ends with a value that is not known.
        let row: String = (0..200).map(|n| format!("v{n} := v{}\n", n + 1)).collect();
        assert!(!clean(&(row + "v200 := 'x'\na:\n  echo {{v0}}\n")));
    }

    /// A line that weapon does not understand is a sign for every recipe, and so is what a line that
    /// begins with `import` or `mod` hides.
    #[test]
    fn every_line_is_understood_or_a_sign() {
        for line in [
            "# why",
            "export V := 'x' # y",
            "unexport V",
            "alias b := a",
            "alias b := m::c",
            "mod m",
            "mod? m 'x/y'",
            "set dotenv-load",
            "set quiet := true",
            "set windows-shell := ['x', 'y']",
            "[private]\nv := '1'",
            "[group('x'), doc: 'y']\nb:",
            "[arg('p', long)]\nb p:",
            "b +$p=(\"a\" + 'b'): a (a)",
        ] {
            let signs = one(&format!("{line}\na:\n  ls\n"), "a").signs;
            assert_eq!(signs, [""; 0], "{line}");
        }
        for line in [
            "import",
            "import x",
            "import x'$A'",
            "import 'a' 'b'",
            "mod",
            "mod m 'x' y",
            "mod m x",
            "v = 1",
            "v := ?",
            "set what := 1",
            "set shell := ['x'",
            "set quiet := `x`",
            "alias b",
            "what",
            "[what]\nb:",
            "[what]\nv := '1'",
            "[group(]\nb:",
            "[private] x\nb:",
            "unexport",
        ] {
            let signs = one(&format!("a:\n  ls\n\n{line}\n"), "a").signs;
            assert!(!signs.is_empty(), "{line}");
        }
        assert!(!one("a:\n[what]\n", "a").signs.is_empty());
        // A line that goes on without a recipe above it.
        assert!(!one("x := 'b:c'\n  y\na:\n", "a").signs.is_empty());
        assert!(!one("x := '1'\n  y:\na:\n", "a").signs.is_empty());
        let head = one("a p=x::y:\n  ls\n", "a").signs;
        assert_eq!(head, ["line 1: the head of a recipe is not read"]);
    }

    /// The work has a bound that is counted, whatever the file holds.
    #[test]
    fn the_work_of_a_justfile_is_bounded() {
        let work = |text: &str| whole(&parse(text), &[], &[], &Ground::default());
        let many: String = (0..=RECIPES).map(|n| format!("r{n}:\n  ls\n")).collect();
        let (read, steps) = work(&many);
        assert_eq!(read[0].signs, [format!("line 1: {FULL} is not read")]);
        assert!(steps < 2 * many.len());
        // Many recipes that each lead to many.
        let row: String = (0..2000).map(|n| format!("r{n}: r{}\n", n + 1)).collect();
        let (_, steps) = work(&(row + "r2000:\n"));
        assert!(steps < 2000 * (LEADS + 2) * 2 + 100_000, "{steps}");
        // Commands that take many steps each.
        let calls: String = (0..14)
            .map(|n| format!("f{n}() {{ f{}; f{}; f{}; }}; ", n + 1, n + 1, n + 1))
            .collect();
        let heavy: String = (0..100)
            .map(|n| format!("r{n}:\n  {calls} f14() {{ ls; }}; f0\n"))
            .collect();
        let (read, steps) = work(&heavy);
        assert!(steps < 2 * STEPS, "{steps}");
        assert!(read[99].signs[0].contains(FULL));
        // One attribute over many lines, and many strings.
        for text in ["[a(\n".repeat(20_000), "x := ('a' \\\n".repeat(20_000)] {
            assert_eq!(parse(&text).recipes.len(), 0);
        }
    }

    #[test]
    fn files_that_are_taken_in_belong_to_every_recipe() {
        let dir = std::env::temp_dir().join(format!("weapon-just-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
        write(
            "justfile",
            "import 'sub/one.just'\nimport? 'gone.just'\na: far\nb:\n",
        );
        write(
            "sub/one.just",
            "import '../two.just'\nx := `sudo ls`\nfar:\n\tgit push\n",
        );
        write("two.just", "import 'sub/one.just'\nalias f := far\n");
        let get = || super::read(&dir.join("justfile"), &dir).unwrap();
        let all = get();
        assert_eq!(
            all.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        let of = |read: &Read| read.definition.clone().unwrap();
        assert_eq!(all[0].signs, [
            "through `far` of an imported file, line 4: `git push` changes something on another machine",
            "in the variables of an imported file, line 2: `sudo` takes the rights of another user",
        ]);
        assert_eq!((all[1].signs.len(), of(&all[0]).unread), (1, vec![]));
        write("two.just", "y := '1'\n");
        let before = of(&get()[1]).sha256;
        assert_ne!(before, of(&all[1]).sha256);
        // A file that was missing appears, and two files change their places.
        write("gone.just", "");
        let appeared = of(&get()[1]).sha256;
        assert_ne!(appeared, before);
        write(
            "justfile",
            "import? 'gone.just'\nimport 'sub/one.just'\na: far\nb:\n",
        );
        assert_ne!(of(&get()[1]).sha256, appeared);
        // An escape in the name and an absolute path are read as `just` reads them.
        write(
            "justfile",
            &format!(
                "import? \"go\\u{{6e}}e.just\"\nimport '{}/two.just'\na:\n",
                dir.canonicalize().unwrap().display()
            ),
        );
        assert_eq!((of(&get()[0]).unread, get()[0].signs.len()), (vec![], 0));
        write("gone.just", "x := `sudo ls`\n");
        assert_eq!(get()[0].signs.len(), 1);
        write("gone.just", "");
        write(
            "justfile",
            "import 'gone.just'\nimport '/etc/x'\nimport '~/x'\na:\n",
        );
        let missed = "a file that the justfile takes in with `import`";
        assert_eq!(of(&get()[0]).unread, [missed]);
        assert_eq!(get()[0].signs, [format!("{missed} is not read")]);
        // Too much, a place outside, and more files than are taken.
        write("big.just", &format!("#{}\n", "x".repeat(4 << 20)));
        write("justfile", "import 'big.just'\na:\n");
        assert_eq!(of(&get()[0]).unread, [missed]);
        write("justfile", "import? '../x/gone.just'\na:\n");
        assert_eq!(of(&get()[0]).unread, [missed]);
        let names = (0..=FILES).map(|n| format!("import? 'no{n}'\n"));
        write("justfile", &(names.collect::<String>() + "a:\n"));
        assert_eq!(of(&get()[0]).unread, [missed]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(super::read(&dir.join("justfile"), &dir).is_err());
    }

    /// A tree with a justfile and other files, and what is told of its first recipe.
    fn tree(name: &str, files: &[(&str, &str)]) -> (std::path::PathBuf, Read) {
        let dir = std::env::temp_dir().join(format!("weapon-just-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, text) in files {
            let file = dir.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let near = ["app/justfile", "justfile"].map(|f| dir.join(f));
        let file = near.iter().find(|f| f.exists()).unwrap();
        let read = super::read(file, &dir).unwrap().remove(0);
        (dir, read)
    }

    #[test]
    fn a_file_that_a_recipe_runs_counts_as_its_text() {
        let just = "a: b\n\techo a\nb:\n\t./scripts/deploy.sh\n";
        let (_, read) = tree(
            "runs",
            &[("justfile", just), ("scripts/deploy.sh", "git push\n")],
        );
        let push = "line 1: `git push` changes something on another machine";
        assert_eq!(
            read.signs,
            [format!("through `b`, through scripts/deploy.sh, {push}")]
        );
        let before = read.definition.unwrap();
        let (dir, read) = tree(
            "runs",
            &[("justfile", just), ("scripts/deploy.sh", "foo\n")],
        );
        let now = read.definition.unwrap();
        assert_ne!(before.parts["started"], now.parts["started"]);
        assert_eq!((read.signs.len(), now.unread.len()), (0, 0));
        assert_eq!(read.strangers.into_iter().collect::<Vec<_>>(), ["foo"]);
        std::fs::remove_dir_all(dir).unwrap();
        let (dir, read) = tree(
            "runs",
            &[
                ("justfile", "a:\n\tnode x.mjs\n\tcargo test\n"),
                ("x.mjs", ""),
            ],
        );
        assert_eq!(read.signs, [""; 0]);
        assert_eq!(
            read.code.into_iter().collect::<Vec<_>>(),
            ["cargo test", "x.mjs"]
        );
        assert_eq!(
            read.definition.unwrap().unread,
            ["what `cargo test` starts in the workspace"]
        );
        // Code that stands in the recipe itself is named as well.
        let read = one("a: b\nb:\n  #!/usr/bin/env node\n  x()\n", "a");
        assert!(read.code.contains("code for `node` in a recipe") && read.signs.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_remark_that_just_leaves_out_joins_nothing() {
        let text = "set ignore-comments\na:\n    # old \\\n    rm -rf src\n";
        assert_eq!(one(text, "a").signs.len(), 1);
        assert!(one(text, "a").signs[0].contains("line 4: `rm`"));
        let text = "set ignore-comments\na:\n    echo a\n      # old \\\n    ls\n";
        assert_eq!(
            one(text, "a").signs,
            ["line 4: a line of the justfile is not read"]
        );
        // Without the setting it is the shell's remark, which goes on.
        assert_eq!(
            one("a:\n    # old \\\n    rm -rf src\n", "a").signs,
            [""; 0]
        );
    }

    #[test]
    fn the_file_of_variables_belongs_to_every_recipe() {
        let load = "set dotenv-load\na:\n\tls\n";
        for (files, sign, unread) in [
            (vec![("justfile", load)], 0, 0),
            (
                vec![("justfile", load), (".env", "# a\n\nA=b\nexport C=d\n")],
                0,
                0,
            ),
            (
                vec![("justfile", load), (".env", "BASH_ENV=./x.sh\n")],
                1,
                0,
            ),
            (vec![("justfile", load), (".env", "A='b\nc'\n")], 1, 0),
            (vec![("app/justfile", load), (".env", "PATH=./x\n")], 1, 0),
            (
                vec![
                    ("justfile", "set dotenv-load := false\na:\n"),
                    (".env", "PATH=./x\n"),
                ],
                0,
                0,
            ),
            (
                vec![
                    ("justfile", "set dotenv-filename := 'x'\na:\n"),
                    ("x", "PATH=./x\n"),
                ],
                1,
                0,
            ),
            (
                vec![
                    ("justfile", "set dotenv-path := 'x'\na:\n"),
                    ("x", "LD_PRELOAD=./x\n"),
                ],
                1,
                0,
            ),
            (vec![("justfile", "set dotenv-path := 'none'\na:\n")], 0, 0),
            (
                vec![
                    ("app/justfile", "set dotenv-path := 'x'\na:\n"),
                    ("app/x", "PATH=./x\n"),
                ],
                1,
                0,
            ),
            (
                vec![("justfile", "set dotenv-path := '../weapon-none'\na:\n")],
                0,
                0,
            ),
            (
                vec![("justfile", "x := '../y'\nset dotenv-path := x\na:\n")],
                1,
                1,
            ),
            (
                vec![(
                    "justfile",
                    "set dotenv-path := 'x'\nset dotenv-path := 'y'\na:\n",
                )],
                1,
                1,
            ),
            (
                vec![("app/justfile", "set dotenv-path := '/etc/hosts'\na:\n")],
                1,
                1,
            ),
        ] {
            let (dir, read) = tree("env", &files);
            let (signs, none) = (&read.signs, sign == 0);
            assert_eq!(signs.is_empty(), none, "{files:?}: {signs:?}");
            assert_eq!(read.definition.unwrap().unread.len(), unread, "{files:?}");
            std::fs::remove_dir_all(dir).unwrap();
        }
        let of = |text| {
            tree("env", &[("justfile", load), (".env", text)])
                .1
                .definition
                .unwrap()
        };
        assert_ne!(of("A=b").sha256, of("A=c").sha256);
    }

    #[test]
    fn what_changes_how_commands_run_is_a_sign() {
        for text in [
            "export PATH := \"./evil:\" + env(\"PATH\")\na:\n\tls\n",
            "export LD_PRELOAD := \"./x\"\na:\n\tls\n",
            "set shell := [\"zsh\", \"-cu\"]\na:\n\tdirs=(target src); rm -rf $dirs\n",
            "a:\n\t@- rm -rf src\n",
        ] {
            assert_ne!(one(text, "a").signs, [""; 0], "{text}");
        }
    }
}
