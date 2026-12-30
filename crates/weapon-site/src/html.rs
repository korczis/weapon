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

/// Read a page into its pieces. A self-closing tag (SVG) opens and closes.
pub fn pieces(html: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        text(&rest[..at], &mut out);
        rest = &rest[at..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.split_once("-->").map_or("", |(_, r)| r);
            continue;
        }
        let end = tag_end(rest);
        let tag = &rest[1..end];
        rest = rest.get(end + 1..).unwrap_or("");
        if let Some(name) = tag.strip_prefix('/') {
            out.push(Piece::Close(name.trim().to_lowercase()));
        } else if !tag.starts_with('!') {
            let closed = tag.ends_with('/');
            let (name, attrs) = open(tag.trim_end_matches('/'));
            out.push(Piece::Open(name.clone(), attrs));
            if RAW.contains(&name.as_str()) {
                let close = format!("</{name}>");
                let stop = rest.find(&close).unwrap_or(rest.len());
                out.push(Piece::Text(rest[..stop].into()));
                rest = &rest[stop..];
            } else if closed && !is_void(&name) {
                out.push(Piece::Close(name));
            }
        }
    }
    text(rest, &mut out);
    out
}

fn text(raw: &str, out: &mut Vec<Piece>) {
    let said = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if !said.is_empty() {
        out.push(Piece::Text(decode(&said)));
    }
}

/// The `>` that ends the tag, not one inside a quoted value.
pub(crate) fn tag_end(tag: &str) -> usize {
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
    fn broken_markup_ends_without_a_panic() {
        assert_eq!(pieces("<!-- open"), []);
        assert_eq!(pieces("<a href=\"x").len(), 1);
        assert_eq!(pieces("<script>x").len(), 2);
    }
}
