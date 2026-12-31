//! The words and the expressions of a `justfile`. Nothing is run: a command in backticks is given back
//! as its text, and its value is not known.

use crate::shell::mark;

/// One word of a line, outside the commands of a recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// A string. None when its text depends on the environment.
    Text(Option<String>),
    /// Commands in backticks.
    Run(String),
    Name(String),
    Mark(&'static str),
}

/// Each word with the place where it begins.
pub type Tokens = Vec<(usize, Token)>;

const MARKS: [&str; 23] = [
    ":=", "::", "==", "!=", "=~", "!~", "&&", "||", ":", "=", "+", "*", "/", "(", ")", "{", "}",
    "[", "]", ",", "@", "$", "?",
];

/// The words of a text, without its remarks. None: it holds something that is none.
pub fn words(text: &str) -> Option<Tokens> {
    scan(text, 0, false).map(|(all, _)| all)
}

/// The words from a place on, up to the end or to the `}}` that ends an expression.
fn scan(text: &str, from: usize, inner: bool) -> Option<(Tokens, usize)> {
    let (mut all, mut at, mut depth) = (Tokens::new(), from, 0);
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let begins = at;
        if inner && depth == 0 && rest.starts_with("}}") {
            return Some((all, at + 2));
        }
        if c.is_ascii_whitespace() {
            at += 1;
            continue;
        }
        if rest.starts_with("\\\n") {
            at += 2;
            continue;
        }
        if c == '#' && !inner {
            at += rest.find('\n').unwrap_or(rest.len());
            continue;
        }
        // `x'…'` takes variables of the environment in, and `f'…'` holds expressions.
        let told = rest
            .strip_prefix('x')
            .filter(|r| r.starts_with(['\'', '"']));
        let quoted = told.unwrap_or(rest);
        if quoted.starts_with(['\'', '"', '`']) {
            let (value, length) = string(quoted)?;
            at += length + rest.len() - quoted.len();
            all.push((
                begins,
                match c {
                    '`' => Token::Run(value),
                    _ => {
                        let open = told.is_some() && value.contains(['$', '~']);
                        Token::Text((!open).then_some(value))
                    }
                },
            ));
            continue;
        }
        if c.is_ascii_alphanumeric() || c == '_' {
            let inner = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
            let end = rest.find(|c| !inner(c)).unwrap_or(rest.len());
            at += end;
            if text[at..].starts_with(['\'', '"']) {
                return None;
            }
            all.push((begins, Token::Name(rest[..end].into())));
            continue;
        }
        let mark = MARKS.into_iter().find(|m| rest.starts_with(m))?;
        depth += i32::from(mark == "{") - i32::from(mark == "}");
        at += mark.len();
        all.push((begins, Token::Mark(mark)));
    }
    (!inner).then_some((all, at))
}

/// The value of a string that begins here, and how long it is in the text.
fn string(text: &str) -> Option<(String, usize)> {
    let c = text.chars().next()?;
    let triple = c.to_string().repeat(3);
    let mark = if text.starts_with(&triple) { 3 } else { 1 };
    let (mut value, mut at) = (String::new(), mark);
    loop {
        let rest = &text[at..];
        if rest.starts_with(&triple[..mark]) {
            return Some((value, at + mark));
        }
        let next = rest.chars().next()?;
        at += next.len_utf8();
        if next != '\\' || c != '"' {
            value.push(next);
            continue;
        }
        let escaped = text[at..].chars().next()?;
        at += escaped.len_utf8();
        match escaped {
            'n' => value.push('\n'),
            't' => value.push('\t'),
            'r' => value.push('\r'),
            '\n' => {}
            '"' | '\\' => value.push(escaped),
            'u' => {
                let code = text[at..].strip_prefix('{')?;
                let end = code.find('}').filter(|end| *end < 9)?;
                value.push(char::from_u32(u32::from_str_radix(&code[..end], 16).ok()?)?);
                at += end + 2;
            }
            _ => return None,
        }
    }
}

/// A part of a line of commands.
#[derive(Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    /// What stands between `{{` and `}}`.
    Hole(Tokens),
}

/// A line of commands as its parts. None: an expression does not end on it.
pub fn holes(line: &str) -> Option<Vec<Piece>> {
    let (mut all, mut text, mut at) = (Vec::new(), String::new(), 0);
    while let Some(open) = line[at..].find("{{") {
        text += &line[at..at + open];
        at += open + 2;
        if line[at..].starts_with("{{") {
            text += "{{";
            at += 2;
            continue;
        }
        let (tokens, end) = scan(line, at, true)?;
        all.push(Piece::Text(std::mem::take(&mut text)));
        all.push(Piece::Hole(tokens));
        at = end;
    }
    all.push(Piece::Text(text + &line[at..]));
    Some(all)
}

/// What a name stands for. None: its value is not known.
pub type Scope<'a> = dyn Fn(&str) -> Option<String> + 'a;

/// Reads expressions. A value of None is not known, and an answer of None was not understood.
pub struct Reader<'a> {
    pub tokens: &'a [(usize, Token)],
    pub at: usize,
    pub scope: &'a Scope<'a>,
    /// The folder of the justfile, as a mark.
    pub folder: &'a str,
    /// Commands that `just` runs to work the expression out, each with its place. None: not told.
    pub runs: Vec<(usize, Option<String>)>,
    depth: usize,
}

impl<'a> Reader<'a> {
    pub fn new(tokens: &'a [(usize, Token)], scope: &'a Scope<'a>, folder: &'a str) -> Self {
        Self {
            tokens,
            at: 0,
            scope,
            folder,
            runs: Vec::new(),
            depth: 0,
        }
    }

    pub fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.at).map(|(_, token)| token)
    }

    pub fn take(&mut self, mark: &str) -> bool {
        let there = matches!(self.peek(), Some(Token::Mark(m)) if *m == mark);
        self.at += usize::from(there);
        there
    }

    pub fn name(&mut self) -> Option<&'a str> {
        let Some(Token::Name(name)) = self.peek() else {
            return None;
        };
        self.at += 1;
        Some(name)
    }

    pub fn ended(&self) -> bool {
        self.at >= self.tokens.len()
    }

    /// An expression, and nothing behind it.
    pub fn whole(&mut self) -> Option<Option<String>> {
        let value = self.expression()?;
        self.ended().then_some(value)
    }

    pub fn expression(&mut self) -> Option<Option<String>> {
        self.depth += 1;
        if self.depth > 48 {
            return None;
        }
        let value = self.sum();
        self.depth -= 1;
        // A value that grows without end is not followed.
        value.map(|v| v.filter(|v| v.len() < 4096))
    }

    fn sum(&mut self) -> Option<Option<String>> {
        if matches!(self.peek(), Some(Token::Name(name)) if name == "if") {
            self.at += 1;
            self.compared()?;
            loop {
                self.want("{")?;
                self.expression()?;
                self.want("}")?;
                (self.name()? == "else").then_some(())?;
                if self.take("{") {
                    self.expression()?;
                    self.want("}")?;
                    return Some(None);
                }
                (self.name()? == "if").then_some(())?;
                self.compared()?;
            }
        }
        if self.take("/") {
            return Some(self.expression()?.map(|v| format!("/{v}")));
        }
        let left = self.value()?;
        let between = [("+", ""), ("/", "/")];
        for (mark, joint) in between {
            if self.take(mark) {
                let right = self.expression()?;
                return Some(left.zip(right).map(|(a, b)| format!("{a}{joint}{b}")));
            }
        }
        if self.take("&&") || self.take("||") {
            self.expression()?;
            return Some(None);
        }
        Some(left)
    }

    fn want(&mut self, mark: &str) -> Option<()> {
        self.take(mark).then_some(())
    }

    /// Two expressions with a comparison between them, or one.
    fn compared(&mut self) -> Option<Option<String>> {
        let value = self.expression()?;
        if ["==", "!=", "=~", "!~"].iter().any(|m| self.take(m)) {
            self.expression()?;
            return Some(None);
        }
        Some(value)
    }

    pub fn value(&mut self) -> Option<Option<String>> {
        let (place, token) = self.tokens.get(self.at)?;
        self.at += 1;
        match token {
            Token::Text(text) => Some(text.clone()),
            Token::Run(text) => {
                self.runs.push((*place, Some(text.clone())));
                Some(None)
            }
            Token::Name(name) if self.take("(") => {
                let mut args = Vec::new();
                while !self.take(")") {
                    args.push(self.compared()?);
                    if !self.take(",") {
                        self.want(")")?;
                        break;
                    }
                }
                Some(self.call(name, args, *place))
            }
            Token::Name(name) => Some((self.scope)(name)),
            Token::Mark("(") => {
                let value = self.expression()?;
                self.want(")")?;
                Some(value)
            }
            _ => None,
        }
    }

    fn call(&mut self, name: &str, mut args: Vec<Option<String>>, place: usize) -> Option<String> {
        match name {
            "just_executable" => Some("just".into()),
            "justfile_directory" => Some(self.folder.into()),
            "os" | "arch" | "os_family" => Some(mark::WORD.into()),
            "num_cpus" => Some("0".into()),
            "quote" => {
                let value = args.pop()?.filter(|v| !v.contains('\''))?;
                Some(format!("'{value}'"))
            }
            "shell" => {
                self.runs.push((place, args.into_iter().next().flatten()));
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str) -> Option<Option<String>> {
        let tokens = words(text)?;
        let scope = |name: &str| (name == "v").then(|| "one".to_string());
        Reader::new(&tokens, &scope, "/x").whole()
    }

    #[test]
    fn an_expression_has_the_value_that_just_gives_it() {
        for (text, wanted) in [
            (
                "'a' + \"b\\n\\t\\r\\\"\\\\\\u{63}\" # d",
                Some("ab\n\t\r\"\\c"),
            ),
            ("'''a'b''' / v", Some("a'b/one")),
            ("/ 'a'", Some("/a")),
            ("('a' + \\\n v)", Some("aone")),
            ("\"a\\\nb\"", Some("ab")),
            ("x'./a'", Some("./a")),
            ("x'~/a'", None),
            ("x\"$A\"", None),
            ("`date`", None),
            ("w", None),
            ("w + 'a'", None),
            ("just_executable()", Some("just")),
            ("justfile_directory() / 'a'", Some("/x/a")),
            ("num_cpus()", Some("0")),
            ("quote(v)", Some("'one'")),
            ("quote(\"it's\")", None),
            ("env('A', 'b',)", None),
            ("shell('a')", None),
            (
                "if v == 'a' { 'b' } else if v =~ 'c' { 'd' } else { 'e' }",
                None,
            ),
            ("v && 'a' || 'b'", None),
            ("assert(v != 'a', 'b')", None),
        ] {
            assert_eq!(value(text), Some(wanted.map(String::from)), "{text}");
        }
        assert_eq!(value("os()"), Some(Some(mark::WORD.into())));
        let long = format!("'{}'", "a".repeat(5000));
        assert_eq!(value(&long), Some(None));
    }

    #[test]
    fn what_is_no_expression_is_not_guessed() {
        let deep = format!("{}v{}", "(".repeat(60), ")".repeat(60));
        for text in [
            "f'{{a}}'",
            "'a",
            "\"\\q\"",
            "\"\\u{zz}\"",
            "\"\\u{63\"",
            "a b",
            "a +",
            "(a",
            "a ? b",
            ")",
            "f(a b)",
            "f(a",
            "if a { b }",
            "if a { b } or { c }",
            "if a b",
            "",
            &deep,
        ] {
            assert_eq!(value(text), None, "{text}");
        }
    }

    #[test]
    fn a_line_is_taken_apart_at_its_expressions() {
        let hole = |text: &str| Piece::Hole(words(text).unwrap());
        let text = |text: &str| Piece::Text(text.into());
        let flat = |pieces: Option<Vec<Piece>>| {
            let strip = |p: Piece| match p {
                Piece::Hole(tokens) => {
                    Piece::Hole(tokens.into_iter().map(|(_, t)| (0, t)).collect())
                }
                p => p,
            };
            pieces.map(|p| p.into_iter().map(strip).collect::<Vec<_>>())
        };
        assert_eq!(flat(holes("a {{{{ b }}")), Some(vec![text("a {{ b }}")]));
        assert_eq!(
            flat(holes("a{{v}}b")),
            Some(vec![text("a"), hole("v"), text("b")])
        );
        assert_eq!(
            flat(holes("{{'}}'}}")),
            Some(vec![text(""), hole("'}}'"), text("")])
        );
        let two = holes("{{if v == '' { 'a' } else { 'b' }}}").unwrap();
        assert_eq!((two.len(), &two[2]), (3, &text("")));
        for open in ["{{a", "{{ 'a }}", "{{ ; }}"] {
            assert_eq!(holes(open), None, "{open}");
        }
    }
}
