//! Reads the text of a shell script into a tree and runs nothing.
//!
//! The grammar is that of `sh`, `bash` and `dash`, as far as it stands here. A construct that does not
//! stand here is not guessed: [`Program::cut`] names the line and nothing behind it is read. What the
//! commands mean, and what a variable holds, is worked out in [`crate::trace`].

use std::cell::RefCell;
use std::rc::Rc;

/// The deepest nesting that is followed.
const DEEP: usize = 24;

/// Letters of the private range stand in a word for what is not a letter. A text that holds one of them
/// itself is not read.
pub mod mark {
    /// Text that is not known, within one word.
    pub const ONE: char = '\u{E001}';
    /// Plain letters that a caller chooses: [`crate::capability::PlainWord`] refuses a mark of the shell.
    pub const WORD: char = '\u{E002}';
    /// Text that is not known and may be any number of words.
    pub const MANY: char = '\u{E003}';
    /// A `*`, a `?` or a `[…]` without quotes.
    pub const GLOB: char = '\u{E004}';
    /// Any number of plain words that a caller chooses.
    pub const WORDS: char = '\u{E005}';
    /// The home folder.
    pub const HOME: char = '\u{E006}';
    /// The folder for temporary files that the system names.
    pub const TEMP: char = '\u{E007}';
    /// A folder or a file that `mktemp` has just made.
    pub const FRESH: char = '\u{E008}';
    /// Ends a word inside a value.
    pub const END: char = '\u{E009}';
    /// Keeps an empty word that stood in quotes.
    pub const EMPTY: char = '\u{E00A}';
    /// `{`, `,` and `}` without quotes.
    pub const OPEN: char = '\u{E00B}';
    pub const COMMA: char = '\u{E00C}';
    pub const CLOSE: char = '\u{E00D}';
    /// The folder of the workspace.
    pub const ROOT: char = '\u{E00E}';

    pub fn is(c: char) -> bool {
        (ONE..=ROOT).contains(&c)
    }
}

/// A piece of a word.
#[derive(Debug, Clone)]
pub enum Part {
    /// Text without quotes, where `*`, `~` and `{a,b}` count.
    Bare(String),
    Quoted(String),
    Var(Var),
    /// `$(…)`, or `<(…)` when `file` is set.
    Run {
        body: Rc<Vec<Step>>,
        quoted: bool,
        file: bool,
    },
    /// `$((…))`: a number.
    Sum(Vec<Part>),
}

pub type Word = Vec<Part>;

/// `$name` or `${name…}`.
#[derive(Debug, Clone)]
pub struct Var {
    pub name: String,
    /// `[@]` and `[*]`.
    pub all: bool,
    /// What follows the name, such as `:-`, and the word behind it. `!` stands for the one before the
    /// name, and `len` for `#` there.
    pub op: String,
    pub arg: Word,
    pub quoted: bool,
}

#[derive(Debug, Clone)]
pub enum Value {
    One(Word),
    List(Vec<Word>),
    /// `a[i]=` or `a+=`: what the name holds is not worked out.
    Unknown(Vec<Word>),
}

#[derive(Debug, Clone)]
pub enum Redirect {
    /// The file that is written.
    /// And whether what the file holds stays.
    To(Word, bool),
    From(Word),
    /// The text of `<<` or `<<<`.
    Text(Rc<RefCell<Word>>),
}

#[derive(Debug, Clone, Default)]
pub struct Simple {
    pub sets: Vec<(String, Value)>,
    pub words: Vec<Word>,
    /// `local a=(b)` and the like, whose words are values.
    pub declares: Vec<(String, Value)>,
    pub redirects: Vec<Redirect>,
}

/// The names that a stretch of text may set. `cd` stands for the folder and `eval` for anything.
pub type Names = Vec<String>;

#[derive(Debug, Clone)]
pub enum Node {
    Simple(Simple),
    Pipe(Vec<Step>),
    /// `!` before one step.
    Not(Vec<Step>),
    /// `{ …; }`, or `( … )` when the first field is set.
    Group(bool, Vec<Step>, Vec<Redirect>),
    /// Each condition with its branch, and the last branch.
    If(Vec<(Vec<Step>, Vec<Step>)>, Vec<Step>, Vec<Redirect>),
    /// A condition and what is repeated.
    While(Vec<Step>, Vec<Step>, Names, Vec<Redirect>),
    /// A name, its values or none for the arguments, and what is repeated.
    For(String, Option<Vec<Word>>, Vec<Step>, Names, Vec<Redirect>),
    Case(Word, Vec<(Vec<Word>, Vec<Step>)>, Vec<Redirect>),
    /// `[[ … ]]`: only the substitutions inside do something.
    Test(Word),
    /// `(( … ))` with its text, which `sh` may read as commands in brackets.
    Sum(Word, String),
    /// A function begins here. All of them stand in [`Program::functions`].
    Function,
}

/// What stands before a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Joint {
    First,
    /// `&&`
    And,
    /// `||`
    Or,
}

#[derive(Debug, Clone)]
pub struct Step {
    pub line: usize,
    pub node: Node,
    pub joint: Joint,
}

#[derive(Debug, Default)]
pub struct Program {
    pub body: Vec<Step>,
    pub functions: Vec<(String, Rc<Vec<Step>>)>,
    /// Every name that the text sets, as often as it does.
    pub names: Names,
    /// The names that are set inside a function.
    pub inner: Names,
    /// The line of the first thing that was not understood, and what it is.
    pub cut: Option<(usize, &'static str)>,
    /// How many letters were looked at, for a bound on the work.
    pub steps: usize,
}

/// The last part of a path in small letters: `/usr/bin/git` is `git`, and so is `GIT` on a disk that
/// does not tell them apart.
pub fn base(word: &str) -> String {
    word.rsplit('/').next().unwrap_or(word).to_ascii_lowercase()
}

/// Words that begin or end a construct, where a command may stand.
const RESERVED: [&str; 22] = [
    "if", "then", "elif", "else", "fi", "while", "until", "for", "select", "do", "done", "case",
    "in", "esac", "{", "}", "[[", "]]", "function", "time", "!", "coproc",
];
/// Commands whose words set a name.
const SETTERS: [&str; 13] = [
    "declare",
    "local",
    "export",
    "readonly",
    "typeset",
    "read",
    "mapfile",
    "readarray",
    "getopts",
    "printf",
    "let",
    "unset",
    "wait",
];
/// Commands of the shell that run the one behind them in the same shell.
pub const PASSING: [&str; 4] = ["command", "builtin", "noglob", "nocorrect"];
const DECLARES: [&str; 5] = ["declare", "local", "export", "readonly", "typeset"];

fn named(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Read a text whose first line has this number. `marked` says that weapon put marks into it.
pub fn read(text: &str, line: usize, marked: bool) -> Program {
    let mut reader = Reader::over(text.chars().collect(), line);
    let odd = |c: char| c.is_control() && !"\n\t".contains(c) || !marked && mark::is(c);
    if let Some(at) = reader.text.iter().position(|c| odd(*c)) {
        reader.line += reader.text[..at].iter().filter(|c| **c == '\n').count();
        reader.fail("a letter that is none");
    }
    reader.out.body = reader.list(&[]);
    reader.out
}

struct Reader {
    text: Vec<char>,
    at: usize,
    line: usize,
    depth: usize,
    /// Texts that begin after this line: the word that ends one, whether tabs before it count, whether
    /// it stood in quotes, and where the text goes.
    waiting: Vec<(String, bool, bool, Rc<RefCell<Word>>)>,
    out: Program,
}

impl Reader {
    fn over(text: Vec<char>, line: usize) -> Self {
        Self {
            text,
            at: 0,
            line,
            depth: 0,
            waiting: Vec::new(),
            out: Program::default(),
        }
    }

    /// Nothing behind what is not understood is read, because it could be read as anything.
    fn fail(&mut self, what: &'static str) {
        self.out.cut.get_or_insert((self.line, what));
        self.at = self.text.len();
    }

    fn peek(&self) -> Option<char> {
        self.text.get(self.at).copied()
    }

    fn see(&self, wanted: &str) -> bool {
        let mut at = self.at;
        wanted.chars().all(|c| {
            at += 1;
            self.text.get(at - 1) == Some(&c)
        })
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        self.out.steps += 1;
        self.line += usize::from(c == '\n');
        Some(c)
    }

    fn take(&mut self, wanted: &str) -> bool {
        let there = self.see(wanted);
        if there {
            wanted.chars().for_each(|_| {
                self.next();
            });
        }
        there
    }

    fn want(&mut self, wanted: &str) {
        if !self.take(wanted) {
            self.fail("a construct that does not end");
        }
    }

    /// Go one level deeper, unless that is too deep.
    fn within<T: Default>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        if self.depth == DEEP {
            self.fail("a construct that is nested too deeply");
            return T::default();
        }
        self.depth += 1;
        let read = read(self);
        self.depth -= 1;
        read
    }

    /// Spaces, a line that goes on, and a remark.
    fn space(&mut self) {
        loop {
            match self.peek() {
                Some(' ' | '\t') => {
                    self.next();
                }
                Some('\\') if self.see("\\\n") => {
                    self.take("\\\n");
                }
                Some('#') => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.next();
                    }
                }
                _ => return,
            }
        }
    }

    /// Spaces and ends of lines, each with the texts that begin behind it.
    fn blank(&mut self) {
        self.space();
        while self.take("\n") {
            for (end, tabs, quoted, to) in std::mem::take(&mut self.waiting) {
                self.here(&end, tabs, quoted, &to);
            }
            self.space();
        }
    }

    fn here(&mut self, end: &str, tabs: bool, quoted: bool, to: &RefCell<Word>) {
        let (line, mut text) = (self.line, String::new());
        loop {
            if self.peek().is_none() {
                return self.fail("a text after `<<` that does not end");
            }
            let mut one = String::new();
            loop {
                let mut part = String::new();
                while let Some(c) = self.next().filter(|c| *c != '\n') {
                    part.push(c);
                }
                one += part.trim_start_matches(if tabs { '\t' } else { mark::EMPTY });
                // Without quotes a line that ends in an odd number of backslashes goes on, and what
                // it is joined to may be the end.
                let ends = one.len() - one.trim_end_matches('\\').len();
                if quoted || ends.is_multiple_of(2) || self.peek().is_none() {
                    break;
                }
                one.pop();
            }
            if one == end {
                break;
            }
            text += &one;
            text.push('\n');
        }
        *to.borrow_mut() = match quoted {
            true => vec![Part::Quoted(text)],
            false => {
                // Its lines are counted here and read once more there.
                let mut inner = Reader::over(text.chars().collect(), line);
                inner.depth = self.depth;
                let word = inner.within(|r| r.soft(None));
                self.join(inner.out);
                word
            }
        };
    }

    /// Take over what a reader of a part of this text found.
    fn join(&mut self, other: Program) {
        self.out.steps += other.steps;
        self.out.functions.extend(other.functions);
        self.out.names.extend(other.names);
        self.out.inner.extend(other.inner);
        if let Some((line, what)) = other.cut {
            self.line = line;
            self.fail(what);
        }
    }

    /// The letters up to the next one that ends a word.
    fn keyword(&self) -> String {
        let ends = |c: &&char| !" \t\n;&|()<>".contains(**c);
        self.text[self.at..]
            .iter()
            .take_while(ends)
            .take(9)
            .collect()
    }

    fn ends(&self, until: &[&str]) -> bool {
        let word = self.keyword();
        self.peek().is_none()
            || until.iter().any(|end| match *end {
                ")" | ";;" => self.see(end) || *end == ";;" && self.see(";&"),
                end => word == end,
            })
    }

    /// Commands up to one of these words, which is left standing.
    fn list(&mut self, until: &[&str]) -> Vec<Step> {
        let (mut all, mut joint) = (Vec::new(), Joint::First);
        loop {
            self.blank();
            if self.ends(until) {
                if self.peek().is_none() && !until.is_empty() {
                    self.fail("a construct that does not end");
                }
                return all;
            }
            let line = self.line;
            let node = self.pipeline();
            all.push(Step { line, node, joint });
            self.space();
            joint = match () {
                _ if self.take("&&") => Joint::And,
                _ if self.take("||") => Joint::Or,
                _ => Joint::First,
            };
            let ended = joint != Joint::First || self.see("\n") || self.ends(until);
            if !ended && (self.see(";;") || !(self.take(";") || self.take("&"))) {
                self.fail("a mark in a place where none is expected");
            }
        }
    }

    fn pipeline(&mut self) -> Node {
        let mut not = false;
        loop {
            match self.keyword().as_str() {
                "!" => {
                    self.want("!");
                    not = true;
                }
                "time" => {
                    self.want("time");
                    self.space();
                    if self.keyword() == "-p" {
                        self.want("-p");
                    }
                }
                _ => break,
            }
            self.space();
        }
        let mut all = Vec::new();
        loop {
            let line = self.line;
            let node = self.within(|r| Some(r.command())).unwrap_or(Node::Function);
            let joint = Joint::First;
            all.push(Step { line, node, joint });
            self.space();
            if self.see("||") || !self.take("|") {
                break;
            }
            self.take("&");
            self.blank();
        }
        let (line, joint) = (self.line, Joint::First);
        let node = match all.len() {
            1 => all.remove(0).node,
            _ => Node::Pipe(all),
        };
        match not {
            true => Node::Not(vec![Step { line, node, joint }]),
            false => node,
        }
    }

    /// What is repeated, with the names that it sets.
    fn repeated(&mut self, from: usize) -> (Vec<Step>, Names) {
        self.blank();
        self.want("do");
        let body = self.list(&["done"]);
        self.want("done");
        (body, self.out.names[from..].to_vec())
    }

    fn command(&mut self) -> Node {
        let from = self.out.names.len();
        match self.keyword().as_str() {
            "if" => {
                self.want("if");
                let (mut arms, mut other) = (Vec::new(), Vec::new());
                loop {
                    let condition = self.list(&["then"]);
                    self.want("then");
                    let branch = self.list(&["elif", "else", "fi"]);
                    arms.push((condition, branch));
                    if self.take("elif") {
                        continue;
                    }
                    if self.take("else") {
                        other = self.list(&["fi"]);
                    }
                    self.want("fi");
                    return Node::If(arms, other, self.redirects());
                }
            }
            word @ ("while" | "until") => {
                self.want(word);
                let condition = self.list(&["do"]);
                let (body, names) = self.repeated(from);
                Node::While(condition, body, names, self.redirects())
            }
            word @ ("for" | "select") => {
                self.want(word);
                self.space();
                if self.take("((") {
                    let sum = self.sum();
                    self.space();
                    self.take(";");
                    let (body, names) = self.repeated(from);
                    let sum = Node::Sum(sum, String::new());
                    let (line, joint) = (self.line, Joint::First);
                    let first = vec![Step {
                        line,
                        node: sum,
                        joint,
                    }];
                    return Node::While(first, body, names, self.redirects());
                }
                let name = self.name();
                self.out.names.push(name.clone());
                self.blank();
                let mut values = None;
                if self.keyword() == "in" {
                    self.want("in");
                    let mut all = Vec::new();
                    self.space();
                    while !matches!(self.peek(), None | Some('\n' | ';')) {
                        all.push(self.word());
                        self.space();
                        if matches!(self.peek(), Some('&' | '|' | '(' | ')' | '<' | '>')) {
                            self.fail("a mark in a place where none is expected");
                        }
                    }
                    values = Some(all);
                }
                self.take(";");
                let (body, names) = self.repeated(from);
                Node::For(name, values, body, names, self.redirects())
            }
            "case" => {
                self.want("case");
                self.space();
                let of = self.word();
                self.blank();
                self.want("in");
                let mut arms = Vec::new();
                loop {
                    self.blank();
                    if self.peek().is_none() || self.keyword() == "esac" {
                        break;
                    }
                    self.take("(");
                    let mut patterns = Vec::new();
                    loop {
                        self.space();
                        patterns.push(self.word());
                        self.space();
                        if !self.take("|") {
                            break;
                        }
                    }
                    self.want(")");
                    let body = self.list(&[";;", "esac"]);
                    arms.push((patterns, body));
                    if !(self.take(";;&") || self.take(";;") || self.take(";&")) {
                        break;
                    }
                }
                self.want("esac");
                Node::Case(of, arms, self.redirects())
            }
            "{" => {
                self.want("{");
                let body = self.list(&["}"]);
                self.want("}");
                Node::Group(false, body, self.redirects())
            }
            "[[" => {
                self.want("[[");
                Node::Test(self.test())
            }
            "function" => {
                self.want("function");
                self.space();
                let name = self.name();
                self.space();
                if self.take("(") {
                    self.space();
                    self.want(")");
                }
                self.function(name, from)
            }
            _ if self.see("((") => {
                self.want("((");
                let begin = self.at;
                let sum = self.sum();
                let end = self.at.saturating_sub(2).max(begin);
                Node::Sum(sum, self.text[begin..end].iter().collect())
            }
            _ if self.take("(") => {
                let body = self.list(&[")"]);
                self.want(")");
                Node::Group(true, body, self.redirects())
            }
            word if RESERVED.contains(&word) => {
                self.fail("a word in a place where it means nothing");
                Node::Function
            }
            _ => self.simple(from),
        }
    }

    /// The name of a variable or of a function.
    fn name(&mut self) -> String {
        let mut name = String::new();
        while let Some(c) = self.peek().filter(|c| named(*c) || "-.:".contains(*c)) {
            name.push(c);
            self.next();
        }
        if name.is_empty() {
            self.fail("a name that is none");
        }
        name
    }

    fn function(&mut self, name: String, from: usize) -> Node {
        self.blank();
        let line = self.line;
        let node = self.within(|r| Some(r.command())).unwrap_or(Node::Function);
        if matches!(node, Node::Simple(_)) {
            self.fail("a function without a body");
        }
        let joint = Joint::First;
        let body = Rc::new(vec![Step { line, node, joint }]);
        self.out.functions.push((name, body));
        let names = self.out.names[from..].to_vec();
        self.out.inner.extend(names);
        Node::Function
    }

    /// `NAME=`, `NAME+=` or `NAME[…]=` with its value, if one stands here.
    fn assignment(&mut self) -> Option<(String, Value)> {
        let rest = &self.text[self.at..];
        let name: String = rest.iter().take_while(|c| named(**c)).collect();
        if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let mut behind = &rest[name.len()..];
        let indexed = behind.first() == Some(&'[');
        if indexed {
            let end = behind.iter().position(|c| *c == ']')?;
            let plain = |c: &char| named(*c) || "$@*\"".contains(*c);
            if !behind[1..end].iter().all(plain) {
                return None;
            }
            behind = &behind[end + 1..];
        }
        let more = behind.first() == Some(&'+');
        behind = &behind[usize::from(more)..];
        if behind.first() != Some(&'=') {
            return None;
        }
        let length = rest.len() - behind.len() + 1;
        for _ in 0..length {
            self.next();
        }
        self.out.names.push(name.clone());
        let (known, value) = (!indexed && !more, self.value());
        let value = match value {
            Value::One(word) if !known => Value::Unknown(vec![word]),
            Value::List(words) if !known => Value::Unknown(words),
            value => value,
        };
        Some((name, value))
    }

    fn value(&mut self) -> Value {
        if !self.take("(") {
            return Value::One(self.word());
        }
        let mut all = Vec::new();
        loop {
            self.blank();
            match self.peek() {
                Some(')') => break,
                None | Some(';' | '&' | '|' | '(' | '<' | '>') => {
                    self.fail("a list of values");
                    break;
                }
                // `[key]=value` puts a value at a place of its own.
                Some('[') => {
                    self.fail("a list with places");
                    break;
                }
                _ => all.push(self.word()),
            }
        }
        self.want(")");
        Value::List(all)
    }

    fn simple(&mut self, from: usize) -> Node {
        let mut one = Simple::default();
        // The first word as it is written, if it is plain.
        let mut first = String::new();
        loop {
            self.space();
            let number = |c: &char| c.is_ascii_digit();
            let digits = self.text[self.at..]
                .iter()
                .take(9)
                .take_while(|c| number(c))
                .count();
            let stream = matches!(self.text.get(self.at + digits), Some('<' | '>'));
            match self.peek() {
                None | Some('\n' | ';' | '|' | ')') => break,
                Some('&') if !self.see("&>") => break,
                Some('(') => {
                    self.next();
                    self.space();
                    let alone = one.words.len() == 1 && one.sets.is_empty();
                    if !(alone && !first.is_empty() && self.take(")")) {
                        self.fail("a parenthesis inside a command");
                        break;
                    }
                    return self.function(first, from);
                }
                Some('<' | '>') if self.see("<(") || self.see(">(") => one.words.push(self.word()),
                Some('&' | '<' | '>') => one.redirects.extend(self.redirect()),
                Some(_) if digits > 0 && stream => {
                    (0..digits).for_each(|_| {
                        self.next();
                    });
                    one.redirects.extend(self.redirect());
                }
                Some(_) => {
                    let declares = DECLARES.contains(&first.as_str());
                    if one.words.is_empty() || declares {
                        if let Some(set) = self.assignment() {
                            let to = match declares {
                                true => &mut one.declares,
                                false => &mut one.sets,
                            };
                            to.push(set);
                            continue;
                        }
                    }
                    let word = self.word();
                    if let [Part::Bare(text)] = &word[..] {
                        if SETTERS.contains(&first.as_str()) {
                            let name: String = text.chars().take_while(|c| named(*c)).collect();
                            self.out.names.push(name);
                        }
                        // Behind `command` stands the command that counts.
                        let passes = PASSING.contains(&first.as_str()) && !text.starts_with('-');
                        if one.words.is_empty() || passes {
                            first = text.clone();
                            let moves = ["cd", "pushd", "popd"].contains(&first.as_str());
                            let any = ["eval", "source", "."].contains(&first.as_str());
                            self.out.names.extend(moves.then(|| "cd".to_string()));
                            self.out.names.extend(any.then(|| "eval".to_string()));
                        }
                    }
                    one.words.push(word);
                }
            }
        }
        Node::Simple(one)
    }

    fn redirects(&mut self) -> Vec<Redirect> {
        let mut all = Vec::new();
        loop {
            self.space();
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.next();
            }
            let writes = self.see("&>") || self.see("<") || self.see(">");
            if !writes || self.see("<(") || self.see(">(") {
                return all;
            }
            all.extend(self.redirect());
        }
    }

    fn redirect(&mut self) -> Option<Redirect> {
        if self.take("<<<") {
            self.space();
            return Some(Redirect::Text(Rc::new(RefCell::new(self.word()))));
        }
        if self.take("<<") {
            let tabs = self.take("-");
            self.space();
            let (mut end, mut quoted) = (String::new(), false);
            let mut within = None;
            while let Some(c) = self
                .peek()
                .filter(|c| within.is_some() || !" \t\n;&|()<>".contains(*c))
            {
                self.next();
                match c {
                    c if within == Some(c) => within = None,
                    // An end over more lines, and an escape in quotes, are not worked out.
                    '\n' | '\\' if within.is_some() => self.fail("the end of a text after `<<`"),
                    c if within.is_some() => end.push(c),
                    '\'' | '"' => (quoted, within) = (true, Some(c)),
                    '\\' => {
                        quoted = true;
                        end.extend(self.next().filter(|c| *c != '\n'));
                    }
                    '$' | '`' => self.fail("the end of a text after `<<`"),
                    _ => end.push(c),
                }
            }
            if end.is_empty() {
                self.fail("the end of a text after `<<`");
            }
            let to = Rc::new(RefCell::new(Vec::new()));
            self.waiting.push((end, tabs, quoted, to.clone()));
            return Some(Redirect::Text(to));
        }
        let from = self.take("<");
        // `<>` opens a file for both.
        let both = from && self.take(">");
        let mut adds = both;
        if !from {
            self.take("&");
            self.want(">");
            adds = self.take(">");
            let _ = !adds && self.take("|");
        }
        let stream = self.take("&");
        self.space();
        if stream && self.peek().is_some_and(|c| c.is_ascii_digit() || c == '-') {
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '-') {
                self.next();
            }
            return None;
        }
        let word = self.word();
        if word.is_empty() {
            self.fail("a redirection to nowhere");
        }
        Some(match from && !both {
            true => Redirect::From(word),
            false => Redirect::To(word, adds),
        })
    }

    /// The inside of `[[ … ]]`, where `<`, `(` and `|` are no marks of the shell.
    fn test(&mut self) -> Word {
        let mut word = Word::new();
        loop {
            let begins = matches!(
                self.text.get(self.at.wrapping_sub(1)),
                Some(' ' | '\t' | '\n')
            );
            if begins && self.keyword() == "]]" {
                self.want("]]");
                return word;
            }
            match self.peek() {
                None => {
                    self.fail("a construct that does not end");
                    return word;
                }
                Some(' ' | '\t' | '\n' | '<' | '>' | '(' | ')' | '|' | '&' | ';') => {
                    self.next();
                }
                // A remark, which may hold a quote or the end.
                Some('#') if begins => self.space(),
                Some(_) => word.extend(self.word()),
            }
        }
    }

    /// The inside of `(( … ))` up to its end. The names that it sets hold a number then.
    fn sum(&mut self) -> Word {
        let (mut word, mut depth, mut name) = (Word::new(), 0, String::new());
        while let Some(c) = self.peek() {
            if named(c) {
                name.push(c);
                self.next();
                continue;
            }
            let sets = [
                "++", "--", "=", "+=", "-=", "*=", "/=", "%=", "<<=", ">>=", "&=", "|=", "^=",
            ];
            if sets.iter().any(|s| self.see(s)) && !self.see("==") {
                self.out.names.push(name.clone());
            }
            if ["++", "--"].iter().any(|s| self.see(s)) {
                // `++a` sets the name behind it.
                let behind = self.text[self.at + 2..].iter().take_while(|c| named(**c));
                self.out.names.push(behind.collect());
            }
            if c != ' ' {
                name.clear();
            }
            match c {
                '(' => depth += 1,
                ')' if depth == 0 => {
                    self.want("))");
                    return word;
                }
                ')' => depth -= 1,
                '$' => {
                    self.next();
                    word.extend(self.dollar(true));
                    continue;
                }
                '`' | '\'' | '"' | '\\' | '#' => self.fail("a mark in a sum"),
                _ => {}
            }
            self.next();
        }
        self.fail("a construct that does not end");
        word
    }

    /// One word. What ends it is left standing.
    fn word(&mut self) -> Word {
        let (mut word, mut bare) = (Word::new(), String::new());
        while let Some(c) = self.peek() {
            let part = match c {
                '<' | '>' if self.see("<(") || self.see(">(") => {
                    self.next();
                    self.next();
                    Some(self.inside(false, true))
                }
                ' ' | '\t' | '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>' => break,
                '\\' => {
                    self.next();
                    match self.next() {
                        Some('\n') => continue,
                        Some(c) => Some(Part::Quoted(c.into())),
                        None => {
                            self.fail("a construct that does not end");
                            break;
                        }
                    }
                }
                '\'' => {
                    self.next();
                    Some(Part::Quoted(self.single()))
                }
                '"' => {
                    self.next();
                    word.extend((!bare.is_empty()).then(|| Part::Bare(std::mem::take(&mut bare))));
                    word.push(Part::Quoted(String::new()));
                    word.extend(self.within(|r| r.soft(Some('"'))));
                    continue;
                }
                '$' => {
                    self.next();
                    let part = self.dollar(false);
                    word.extend((!bare.is_empty()).then(|| Part::Bare(std::mem::take(&mut bare))));
                    word.extend(part);
                    continue;
                }
                '`' => {
                    self.next();
                    Some(self.ticks(false))
                }
                _ => {
                    self.next();
                    bare.push(c);
                    None
                }
            };
            if let Some(part) = part {
                word.extend((!bare.is_empty()).then(|| Part::Bare(std::mem::take(&mut bare))));
                word.push(part);
            }
        }
        word.extend((!bare.is_empty()).then_some(Part::Bare(bare)));
        word
    }

    fn single(&mut self) -> String {
        let mut text = String::new();
        loop {
            match self.next() {
                Some('\'') => return text,
                Some(c) => text.push(c),
                None => {
                    self.fail("a quote that does not end");
                    return text;
                }
            }
        }
    }

    /// `$'…'`, whose escapes stand for letters.
    fn escaped(&mut self) -> String {
        let mut text = String::new();
        loop {
            let c = match self.next() {
                Some('\'') => return text,
                Some('\\') => match self.next() {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('e' | 'E' | 'a' | 'b' | 'f' | 'r' | 'v') => ' ',
                    Some(c @ ('\\' | '\'' | '"' | '?')) => c,
                    Some(c @ ('x' | '0'..='7')) => {
                        let (base, most) = if c == 'x' { (16, 2) } else { (8, 2) };
                        let mut code = c.to_digit(8).unwrap_or(0);
                        for _ in 0..most {
                            let digit = self.peek().and_then(|c| c.to_digit(base));
                            let Some(digit) = digit else { break };
                            code = code * base + digit;
                            self.next();
                        }
                        // One that ends the text early or is no letter is not worked out.
                        match char::from_u32(code).filter(|_| (1..128).contains(&code)) {
                            Some(c) if c.is_control() => ' ',
                            Some(c) => c,
                            None => {
                                self.fail("an escape in `$'…'`");
                                return text;
                            }
                        }
                    }
                    _ => {
                        self.fail("an escape in `$'…'`");
                        return text;
                    }
                },
                Some(c) => c,
                None => {
                    self.fail("a quote that does not end");
                    return text;
                }
            };
            text.push(c);
        }
    }

    /// A text where substitutions count, up to this mark or to the end of the text.
    fn soft(&mut self, until: Option<char>) -> Word {
        let (mut word, mut text) = (Word::new(), String::new());
        loop {
            let c = self.next();
            let part = match c {
                c if c == until => break,
                None => {
                    self.fail("a quote that does not end");
                    break;
                }
                Some('\\') => {
                    match self.next() {
                        Some('\n') => {}
                        Some(c @ ('$' | '`' | '\\')) => text.push(c),
                        Some('"') if until.is_some() => text.push('"'),
                        c => {
                            text.push('\\');
                            text.extend(c);
                        }
                    }
                    continue;
                }
                Some('$') => self.dollar(true),
                Some('`') => vec![self.ticks(true)],
                Some(c) => {
                    text.push(c);
                    continue;
                }
            };
            word.extend((!text.is_empty()).then(|| Part::Quoted(std::mem::take(&mut text))));
            word.extend(part);
        }
        word.extend((!text.is_empty()).then_some(Part::Quoted(text)));
        word
    }

    /// The commands of `$(`, `<(` or `>(`, whose opening was read.
    fn inside(&mut self, quoted: bool, file: bool) -> Part {
        // A text after `<<` that begins behind this line would begin inside the substitution.
        let (waiting, line) = (std::mem::take(&mut self.waiting), self.line);
        let body = self.within(|r| r.list(&[")"]));
        if !self.waiting.is_empty() || !waiting.is_empty() && self.line > line {
            self.fail("a text after `<<` across a substitution");
        }
        self.waiting = waiting;
        self.want(")");
        let body = Rc::new(body);
        Part::Run { body, quoted, file }
    }

    /// The commands between backticks, whose first was read.
    fn ticks(&mut self, quoted: bool) -> Part {
        let (line, mut text) = (self.line, String::new());
        loop {
            match self.next() {
                Some('`') => break,
                Some('\\') => match self.next() {
                    Some(c @ ('$' | '`' | '\\')) => text.push(c),
                    Some('"') if quoted => text.push('"'),
                    c => {
                        text.push('\\');
                        text.extend(c);
                    }
                },
                Some(c) => text.push(c),
                None => {
                    self.fail("a quote that does not end");
                    break;
                }
            }
        }
        let mut inner = Reader::over(text.chars().collect(), line);
        inner.depth = self.depth;
        let body = Rc::new(inner.within(|r| r.list(&[])));
        self.join(inner.out);
        let file = false;
        Part::Run { body, quoted, file }
    }

    /// What follows a `$`.
    fn dollar(&mut self, quoted: bool) -> Word {
        if self.see("((") {
            self.want("((");
            return vec![Part::Sum(self.within(Self::sum))];
        }
        if self.take("(") {
            return vec![self.inside(quoted, false)];
        }
        if self.take("{") {
            return self.within(|r| r.braced(quoted));
        }
        match self.peek() {
            Some('[') => {
                self.fail("the old form of a sum");
                Word::new()
            }
            Some('\'') if !quoted => {
                self.next();
                vec![Part::Quoted(self.escaped())]
            }
            Some('"') if !quoted => {
                self.next();
                let mut word = vec![Part::Quoted(String::new())];
                word.extend(self.within(|r| r.soft(Some('"'))));
                word
            }
            Some(c) if named(c) || "@*#?$!-".contains(c) => {
                let mut name = String::new();
                if named(c) && !c.is_ascii_digit() {
                    while let Some(c) = self.peek().filter(|c| named(*c)) {
                        name.push(c);
                        self.next();
                    }
                } else {
                    name.push(c);
                    self.next();
                }
                let (all, op, arg) = (false, String::new(), Word::new());
                vec![Part::Var(Var {
                    name,
                    all,
                    op,
                    arg,
                    quoted,
                })]
            }
            // `zsh` reads more of them, and other shells take them as they stand.
            Some('=' | '~' | '^' | '+') => {
                self.fail("a mark behind `$`");
                Word::new()
            }
            _ => vec![Part::Quoted("$".into())],
        }
    }

    /// The inside of `${…}`.
    fn braced(&mut self, quoted: bool) -> Word {
        let mut op = String::new();
        let special = |c: char| "@*?$!-".contains(c);
        for before in ["!", "#"] {
            let one = !self.see(&format!("{before}}}"));
            if op.is_empty() && one && self.take(before) {
                op = if before == "#" { "len" } else { before }.into();
            }
        }
        let mut name = String::new();
        while let Some(c) = self.peek().filter(|c| named(*c)) {
            name.push(c);
            self.next();
        }
        if name.is_empty() {
            name.extend(self.peek().filter(|c| special(*c) || *c == '#'));
            self.next();
        }
        let mut arg = Word::new();
        let (mut all, mut place) = (false, String::new());
        if self.take("[") {
            while let Some(c) = self.next().filter(|c| *c != ']') {
                match c {
                    '$' => {
                        place.push(c);
                        arg.extend(self.dollar(true));
                    }
                    '`' | '"' | '\'' | '\\' | '[' => self.fail("the place in a list"),
                    c => place.push(c),
                }
            }
            all = place == "@" || place == "*";
            // Another place than the first is not worked out.
            if !all && place != "0" {
                op += "[";
            }
        }
        for c in [
            ":", "-", "=", "+", "?", "%", "%", "#", "#", "/", "/", "^", "^", ",", ",", "@",
        ] {
            let ready = op.is_empty() || op == ":" || op == c;
            if ready && (op != ":" || "-=+?".contains(c)) && self.take(c) {
                op += c;
            }
        }
        if op.ends_with('=') {
            self.out.names.push(name.clone());
        }
        let mut text = String::new();
        loop {
            let part = match self.next() {
                Some('}') => break,
                Some('$') => self.dollar(true),
                Some('`') => vec![self.ticks(true)],
                Some('"') => self.within(|r| r.soft(Some('"'))),
                // Inside other quotes this one is read in two ways, by the operator before it.
                Some('\'') if quoted => {
                    self.fail("a quote inside `\"${…}\"`");
                    break;
                }
                Some('\'') => vec![Part::Quoted(self.single())],
                Some('\\') => {
                    text.extend(self.next());
                    continue;
                }
                Some(c) => {
                    text.push(c);
                    continue;
                }
                None => {
                    self.fail("a construct that does not end");
                    break;
                }
            };
            arg.extend((!text.is_empty()).then(|| Part::Quoted(std::mem::take(&mut text))));
            arg.extend(part);
        }
        arg.extend((!text.is_empty()).then_some(Part::Quoted(text)));
        if op.is_empty() && !arg.is_empty() {
            self.fail("an operator in `${…}`");
        }
        let var = Var {
            name,
            all,
            op,
            arg,
            quoted,
        };
        vec![Part::Var(var)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each construct that is not understood ends the reading with its line and a name, and none of
    /// them is passed over.
    #[test]
    fn what_is_not_understood_is_said() {
        for (text, line, what) in [
            ("a\u{0}b", 1, "a letter that is none"),
            ("a\nb\r\n", 2, "a letter that is none"),
            ("a \u{E001}", 1, "a letter that is none"),
            ("a\nx=$[1<<2]", 2, "the old form of a sum"),
            ("ls 'a", 1, "a quote that does not end"),
            ("ls \"a", 1, "a quote that does not end"),
            ("ls $'a", 1, "a quote that does not end"),
            ("$=a", 1, "a mark behind `$`"),
            ("ls `a", 1, "a quote that does not end"),
            ("ls \\", 1, "a construct that does not end"),
            ("ls $(a", 1, "a construct that does not end"),
            ("ls ${a", 1, "a construct that does not end"),
            ("if a; then b", 1, "a construct that does not end"),
            ("[[ a", 1, "a construct that does not end"),
            ("(( a", 1, "a construct that does not end"),
            ("(( a ) )", 1, "a construct that does not end"),
            ("(( \"a\" ))", 1, "a mark in a sum"),
            ("ls $'\\u0067'", 1, "an escape in `$'…'`"),
            ("ls $'\\0a'", 1, "an escape in `$'…'`"),
            ("ls \"${a%'}'}\"", 1, "a quote inside `\"${…}\"`"),
            ("ls ${a[\"b\"]}", 1, "the place in a list"),
            ("ls ${a;b}", 1, "an operator in `${…}`"),
            ("ls a@(b)", 1, "a parenthesis inside a command"),
            ("fi", 1, "a word in a place where it means nothing"),
            ("coproc a", 1, "a word in a place where it means nothing"),
            ("a ;; b", 1, "a mark in a place where none is expected"),
            (
                "for a in b & do c; done",
                1,
                "a mark in a place where none is expected",
            ),
            ("for $a in b; do c; done", 1, "a name that is none"),
            ("f() a", 1, "a function without a body"),
            ("a=(b;c)", 1, "a list of values"),
            ("a=([1]=b)", 1, "a list with places"),
            ("cat <<$a\nb", 1, "the end of a text after `<<`"),
            ("cat << \nb", 1, "the end of a text after `<<`"),
            ("cat <<a\nb", 2, "a text after `<<` that does not end"),
            ("cat <<'a\nb'", 2, "the end of a text after `<<`"),
            (
                "cat <<a $(b\nc)\na",
                2,
                "a text after `<<` across a substitution",
            ),
            ("cat >", 1, "a redirection to nowhere"),
            ("cat <<E\n${a\nE\n", 3, "a construct that does not end"),
        ] {
            assert_eq!(read(text, 1, false).cut, Some((line, what)), "{text}");
        }
        for (open, close) in [("( ", ")"), ("$(", ")"), ("${a:-", "}"), ("\"$(", ")\"")] {
            let deep = format!("{}a{}", open.repeat(40), close.repeat(40));
            let what = "a construct that is nested too deeply";
            assert_eq!(read(&deep, 1, false).cut, Some((1, what)), "{open}");
        }
        assert_eq!(read("a \u{E001}", 1, true).cut, None);
    }

    /// Reading takes as many steps as the text is long, times its nesting, whatever it holds.
    #[test]
    fn the_work_is_bounded_by_the_length_of_a_text() {
        for one in [
            "a ", "$(", "((", "<<a\n", "{a,", "`", "\"", "if ", "a[", "f() ", "${a[", "((a=",
            "case ", "1",
        ] {
            let text = one.repeat(4000);
            let steps = read(&text, 1, false).steps;
            assert!(steps <= 4 * text.len(), "{one}: {steps}");
        }
    }
}
