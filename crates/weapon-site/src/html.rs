//! A small reader of the HTML Zola writes: tags with their attributes, and the text between.

/// One piece of a page.
#[derive(Debug, PartialEq)]
pub enum Piece {
    Open(String, Vec<(String, String)>),
    Close(String),
    Text(String),
}

const VOID: [&str; 6] = ["meta", "link", "input", "br", "hr", "img"];
const RAW: [&str; 2] = ["script", "style"];

/// Whether an element has no closing tag.
pub fn is_void(name: &str) -> bool {
    VOID.contains(&name)
}

/// The value of an attribute.
pub fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

/// A stretch of a page as it is written. All of them in a row are the page.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Raw<'a> {
    Tag(&'a str),
    Text(&'a str),
    /// A comment, or what a script or a style holds: a `<` in it begins nothing.
    Apart(&'a str),
}

/// Cut a page where its tags begin and end. This is the only place that knows where that is.
pub fn cut(html: &str) -> Vec<Raw<'_>> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let (text, tag) = rest.split_at(at);
        if !text.is_empty() {
            out.push(Raw::Text(text));
        }
        if tag.starts_with("<!--") {
            let (comment, after) = tag.split_at(tag.find("-->").map_or(tag.len(), |i| i + 3));
            out.push(Raw::Apart(comment));
            rest = after;
            continue;
        }
        let (tag, after) = tag.split_at((tag_end(tag) + 1).min(tag.len()));
        out.push(Raw::Tag(tag));
        rest = after;
        if let Some(name) = RAW.iter().find(|raw| name(tag) == **raw) {
            let (body, after) = rest.split_at(body_end(rest, name));
            out.push(Raw::Apart(body));
            rest = after;
        }
    }
    if !rest.is_empty() {
        out.push(Raw::Text(rest));
    }
    out
}

/// The name of a tag in small letters, with the `/` of one that closes.
pub fn name(tag: &str) -> String {
    let tag = tag.trim_start_matches('<');
    let end = tag
        .char_indices()
        .find(|(i, c)| c.is_whitespace() || *c == '>' || (*c == '/' && *i > 0));
    tag[..end.map_or(tag.len(), |(i, _)| i)].to_lowercase()
}

/// Where the text of a script or a style ends: at its own closing tag, whatever stands before.
fn body_end(text: &str, name: &str) -> usize {
    let ends = |at: &usize| {
        let after = &text.as_bytes()[at + 2..];
        after.len() > name.len()
            && after[..name.len()].eq_ignore_ascii_case(name.as_bytes())
            && !after[name.len()].is_ascii_alphanumeric()
    };
    let mut closing = text.match_indices("</").map(|(at, _)| at);
    closing.find(ends).unwrap_or(text.len())
}

/// Read a page into its pieces. A self-closing tag (SVG) opens and closes.
pub fn pieces(html: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    for raw in cut(html) {
        let tag = match raw {
            Raw::Text(raw) => {
                text(raw, &mut out);
                continue;
            }
            Raw::Apart(raw) => {
                if !raw.starts_with("<!--") {
                    out.push(Piece::Text(raw.into()));
                }
                continue;
            }
            Raw::Tag(tag) => tag.trim_start_matches('<').trim_end_matches('>'),
        };
        if let Some(name) = tag.strip_prefix('/') {
            out.push(Piece::Close(name.trim().to_lowercase()));
        } else if !tag.starts_with('!') {
            let closed = tag.ends_with('/');
            let (name, attrs) = open(tag.trim_end_matches('/'));
            out.push(Piece::Open(name.clone(), attrs));
            if closed && !is_void(&name) && !RAW.contains(&name.as_str()) {
                out.push(Piece::Close(name));
            }
        }
    }
    out
}

fn text(raw: &str, out: &mut Vec<Piece>) {
    let said = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if !said.is_empty() {
        out.push(Piece::Text(decode(&said)));
    }
}

/// The `>` that ends the tag, not one inside a quoted value.
fn tag_end(tag: &str) -> usize {
    let mut quote = None;
    for (i, c) in tag.char_indices() {
        match quote {
            Some(q) if q == c => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return i,
            None => {}
        }
    }
    tag.len()
}

fn open(tag: &str) -> (String, Vec<(String, String)>) {
    let (name, mut rest) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
    let mut attrs = Vec::new();
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return (name.to_lowercase(), attrs);
        }
        let stop = rest
            .find(|c: char| c == '=' || c.is_whitespace())
            .unwrap_or(rest.len());
        let key = rest[..stop].to_lowercase();
        rest = &rest[stop..];
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'');
            (value, rest) = match quote {
                Some(q) => after[1..].split_once(q).unwrap_or((&after[1..], "")),
                None => after.split_once(char::is_whitespace).unwrap_or((after, "")),
            };
        }
        attrs.push((key, decode(value)));
    }
}

fn decode(raw: &str) -> String {
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&#x27;", "'"),
        ("&#x2F;", "/"),
        ("&nbsp;", " "),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(raw.to_string(), |s, (from, to)| s.replace(from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tags_attributes_and_text() {
        let got = pieces(
            "<!DOCTYPE html><!-- <p>no</p> --><A href=\"/x?a=1&amp;b\" x-show='a > b' hidden data-n=1>\n Hi &amp; \n bye</A>\
             <br><path d=\"M0\"/><script>if (a < b) {}</script>end",
        );
        let mut attrs = &Vec::new();
        for piece in &got {
            if let Piece::Open(name, found) = piece {
                if name == "a" {
                    attrs = found;
                }
            }
        }
        assert_eq!(attr(attrs, "href"), Some("/x?a=1&b"));
        assert_eq!(attr(attrs, "x-show"), Some("a > b"));
        assert_eq!(attr(attrs, "hidden"), Some(""));
        assert_eq!(attr(attrs, "data-n"), Some("1"));
        assert_eq!(attr(attrs, "none"), None);
        assert_eq!(got[1], Piece::Text("Hi & bye".into()));
        assert_eq!(got[2], Piece::Close("a".into()));
        assert_eq!(got[3], Piece::Open("br".into(), vec![]));
        assert_eq!(got[5], Piece::Close("path".into()));
        assert_eq!(got[7], Piece::Text("if (a < b) {}".into()));
        assert_eq!(got[9], Piece::Text("end".into()));
    }

    #[test]
    fn what_is_cut_is_the_whole_page() {
        for page in [
            "a<b c='>'>d</b><!-- <p> -->e<!---->f",
            "<script>if (a < b) { \"</scripts>' }</SCRIPT ><style>a > b</style><p>x",
            "<script src=x></script><br/><p",
            "<!-- open",
            "<a href=\"x>y</a>",
            "",
        ] {
            let all = cut(page).into_iter().map(|raw| match raw {
                Raw::Tag(s) | Raw::Text(s) | Raw::Apart(s) => s,
            });
            assert_eq!(all.collect::<String>(), page);
        }
        let odd = cut("<script>if (a < b) { \"</scripts>' }</SCRIPT ><p>x");
        assert_eq!(odd[1], Raw::Apart("if (a < b) { \"</scripts>' }"));
        assert_eq!(odd[4], Raw::Text("x"));
        assert_eq!(
            ["<A b>", "</p>", "<br/>", "<x"].map(name),
            ["a", "/p", "br", "x"]
        );
    }

    #[test]
    fn broken_markup_ends_without_a_panic() {
        assert_eq!(pieces("<!-- open"), []);
        assert_eq!(pieces("<a href=\"x").len(), 1);
        assert_eq!(pieces("<script>x").len(), 2);
    }
}
