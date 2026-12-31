//! What may not part at the end of a line: a number and its unit, the groups of a long number, and an
//! address. The last step of the build writes it into the pages, whoever wrote the text, and the gate
//! refuses a page it would still change.

use crate::html::{attr, cut, is_void, name, pieces, Piece, Raw};
use crate::read;
use std::path::Path;

/// Elements whose text stays as it is, beside the script and the style, which hold no text.
const APART: [&str; 5] = ["title", "pre", "textarea", "option", "svg"];
/// The words that count or measure, in both languages.
const UNITS: &str = "s ms % px b kb mb gb kib mib gib hz khz mhz ghz \
    second seconds minute minutes hour hours day days address addresses port ports packet packets \
    probe probes line lines byte bytes character characters record records host hosts \
    sekunda sekundu sekundy sekund minuta minutu minuty minut hodina hodinu hodiny hodin den dny dní \
    adresa adresu adresy adres porty portů paket pakety paketů sonda sondu sondy sond \
    řádek řádky řádků bajt bajty bajtů znak znaky znaků záznam záznamy záznamů stroje strojů";
const NBSP: char = '\u{a0}';
/// The class of what never breaks (styles/app.css).
const WHOLE: &str = "whole";

/// Set every page under a folder; the answer says how many changed.
pub fn site(public: &Path) -> Result<String, String> {
    let mut changed = 0;
    walk(public, &mut changed)?;
    Ok(format!(
        "site set: {changed} pages with their code, numbers and addresses held together"
    ))
}

fn walk(dir: &Path, changed: &mut usize) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            walk(&path, changed)?;
        } else if path.extension().is_some_and(|e| e == "html") {
            let text = read(&path)?;
            let done = set(&text);
            if done != text {
                std::fs::write(&path, done).map_err(|e| format!("{}: {e}", path.display()))?;
                *changed += 1;
            }
        }
    }
    Ok(())
}

/// What a page still gets wrong: a number or an address that may part, a mark of code that a reader
/// would see as a backtick, a table that does not scroll in its own place.
pub fn faults(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    if set(html) != html {
        out.push("a number, an address or a piece of code is not set (weapon-site set)".into());
    }
    if !read_whole(html, &pieces(html)) {
        out.push("the reader of the page lost its way, so the rest of it was not judged".into());
    }
    // Per open element: its name, whether its text is code, whether it scrolls in its own place.
    let mut open: Vec<(String, bool, bool)> = Vec::new();
    for piece in pieces(html) {
        let (code, wide) = open.last().map_or((false, false), |(_, c, w)| (*c, *w));
        let mut seen = |text: &str| {
            if text.contains('`') {
                out.push(format!("a backtick is shown: “{text}”"));
            }
        };
        match piece {
            Piece::Open(name, attrs) => {
                let get = |key: &str| attr(&attrs, key).unwrap_or_default();
                for key in ["aria-label", "title", "placeholder", "alt"] {
                    seen(get(key));
                }
                if name == "meta" {
                    seen(get("content"));
                }
                let wide = wide || get("class").split_whitespace().any(|c| c == "wide");
                if name == "table" && !wide {
                    out.push(
                        "a table outside the class `wide`: cut off, it would not show it".into(),
                    );
                }
                if !is_void(&name) {
                    let own = ["code", "pre", "script", "style", "textarea"];
                    let code = code || own.contains(&name.as_str());
                    open.push((name, code, wide));
                }
            }
            Piece::Close(name) => {
                if let Some(at) = open.iter().rposition(|(n, ..)| *n == name) {
                    open.truncate(at);
                }
            }
            Piece::Text(text) if !code => seen(&text),
            Piece::Text(_) => {}
        }
    }
    out
}

/// Whether the reader came to the end. It is held against the page as it is written, not against
/// another reading: a reader out of step swallows the end of a script, and the end of the page.
fn read_whole(html: &str, pieces: &[Piece]) -> bool {
    let close = |p: &&Piece| matches!(p, Piece::Close(n) if n == "script");
    let scripts = pieces.iter().filter(close).count() >= html.matches("</script>").count();
    let last = pieces.last() == Some(&Piece::Close("html".into()));
    scripts && (last || !html.trim_end().ends_with("</html>"))
}

/// A page with its numbers and addresses held together. Doing it again changes nothing.
pub fn set(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    // The element whose text stays as it is, and whether the text stands in code or is held already.
    let (mut apart, mut code, mut held) = (None::<String>, false, false);
    let mut all = cut(html).into_iter().peekable();
    while let Some(raw) = all.next() {
        let tag = match raw {
            Raw::Text(text) if apart.is_none() && !held && !code => {
                out.push_str(&said(text));
                continue;
            }
            Raw::Text(text) | Raw::Apart(text) => {
                out.push_str(text);
                continue;
            }
            Raw::Tag(tag) => tag,
        };
        let named = name(tag);
        let closes = named.starts_with('/');
        let name = named.trim_start_matches('/').to_string();
        let mut tag = tag.to_string();
        if let Some(open) = &apart {
            if closes && *open == name {
                apart = None;
            }
        } else if !closes && !tag.ends_with("/>") && APART.contains(&name.as_str()) {
            apart = Some(name);
        } else if name == "code" {
            code = !closes;
            let inside = match all.peek() {
                Some(Raw::Text(text)) => text,
                _ => "",
            };
            if code && !held && address(inside) == Some(inside.len()) && tag == "<code>" {
                tag = format!("<code class=\"{WHOLE}\">");
            }
        } else if name == "span" {
            held = !closes && tag.contains(&format!("\"{WHOLE}\""));
        }
        out.push_str(&tag);
    }
    out
}

/// One text between two tags.
fn said(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        // `code` between backticks, as every description of weapon writes it.
        let mark = text[at..].strip_prefix('`').and_then(|t| t.split_once('`'));
        if let Some((inside, _)) = mark.filter(|(inside, _)| !inside.is_empty()) {
            let whole = address(inside) == Some(inside.len());
            let class = if whole {
                format!(" class=\"{WHOLE}\"")
            } else {
                String::new()
            };
            out.push_str(&format!("<code{class}>{inside}</code>"));
            at += inside.len() + 2;
            continue;
        }
        let before = text[..at].chars().next_back();
        let starts = c.is_ascii_digit() && !before.is_some_and(|b| b.is_alphanumeric() || b == '.');
        if let Some(length) = address(&text[at..]).filter(|_| starts) {
            let whole = &text[at..at + length];
            out.push_str(&format!("<span class=\"{WHOLE}\">{whole}</span>"));
            at += length;
            continue;
        }
        let glued = c == ' ' && belongs(&text[..at], &text[at + 1..]);
        out.push(if glued { NBSP } else { c });
        at += c.len_utf8();
    }
    out
}

/// Whether what follows a space belongs to the number before it.
fn belongs(before: &str, after: &str) -> bool {
    let digits = |c: char| c.is_ascii_digit();
    let number = before.len() - before.trim_end_matches(digits).len();
    if number == 0 {
        return false;
    }
    let next = after.len() - after.trim_start_matches(digits).len();
    let ends = !after[next..].starts_with(|c: char| c.is_alphanumeric() || c == '.');
    if next > 0 {
        return next == 3 && number <= 3 && ends;
    }
    let word = after.split(|c: char| !c.is_alphanumeric() && c != '%');
    let word = word.into_iter().next().unwrap_or_default().to_lowercase();
    !word.is_empty() && UNITS.split_whitespace().any(|unit| unit == word)
}

/// The length of the IPv4 address a text begins with, with its prefix, its port or its other end.
fn address(text: &str) -> Option<usize> {
    let mut length = four(text)?;
    let rest = &text[length..];
    if let Some(last) = rest.strip_prefix(['-', '–']).and_then(four) {
        return Some(text.len() - rest.len() + rest.chars().next()?.len_utf8() + last);
    }
    if let Some(more) = rest.strip_prefix(['/', ':']) {
        let digits = more.len() - more.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        length += if digits > 0 { digits + 1 } else { 0 };
    }
    Some(length)
}

/// The length of four numbers with dots between them.
fn four(text: &str) -> Option<usize> {
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.');
    let run = text[..end.unwrap_or(text.len())].trim_end_matches('.');
    let parts: Vec<&str> = run.split('.').collect();
    let part = |p: &&str| (1..=3).contains(&p.len());
    (parts.len() == 4 && parts.iter().all(part)).then_some(run.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_keeps_its_unit_and_an_address_its_end() {
        for (text, wanted) in [
            ("<p>10 000 spuštění</p>", "<p>10\u{a0}000 spuštění</p>"),
            ("<p>6 703 200 sond</p>", "<p>6\u{a0}703\u{a0}200\u{a0}sond</p>"),
            ("<p>It takes 13 seconds.</p>", "<p>It takes 13\u{a0}seconds.</p>"),
            ("<p>1,5 GB a 40 %</p>", "<p>1,5\u{a0}GB a 40\u{a0}%</p>"),
            ("<p>in 2026 100 of 80 443x</p>", "<p>in 2026 100 of 80 443x</p>"),
            ("<p>Table 2 shows</p>", "<p>Table 2 shows</p>"),
            (
                "<p>at 192.0.2.0/28, 192.0.2.1:80 and 192.0.2.1-192.0.2.9.</p>",
                "<p>at <span class=\"whole\">192.0.2.0/28</span>, <span class=\"whole\">192.0.2.1:80</span> \
                 and <span class=\"whole\">192.0.2.1-192.0.2.9</span>.</p>",
            ),
            ("<p>v1.2.3.4 1.2.3 12345.1.1.1 192.0.2.1/x</p>",
             "<p>v1.2.3.4 1.2.3 12345.1.1.1 <span class=\"whole\">192.0.2.1</span>/x</p>"),
            (
                "<td><code>203.0.113.0/28</code></td><code>nmap 192.0.2.1 10 000</code>",
                "<td><code class=\"whole\">203.0.113.0/28</code></td><code>nmap 192.0.2.1 10 000</code>",
            ),
            (
                "<title>10 000</title><pre a=\">\">10 000 <b>x</b> 192.0.2.1</pre><!-- 10 000 <p> -->5 s",
                "<title>10 000</title><pre a=\">\">10 000 <b>x</b> 192.0.2.1</pre><!-- 10 000 <p> -->5\u{a0}s",
            ),
            (
                "<p>`a b` or `192.0.2.1`, ``</p><textarea>`x`</textarea>",
                "<p><code>a b</code> or <code class=\"whole\">192.0.2.1</code>, ``</p><textarea>`x`</textarea>",
            ),
            ("<svg/>10 000<script>5 s", "<svg/>10\u{a0}000<script>5 s"),
        ] {
            assert_eq!(set(text), wanted);
            assert_eq!(set(wanted), wanted, "a second time");
        }
    }

    /// Data in a script, as the page of the editor holds it: a `<` and an odd number of quotes.
    const ODD: &str = r#"<html><p>5 s</p><script type="application/json">{"a": "if n < 2 { \"x"}</script><p>6 s</p><SCRIPT>a </scripts> "</SCRIPT ><p>7 s</p></html>"#;

    #[test]
    fn a_script_does_not_end_the_setting_of_a_page() {
        let done = set(ODD);
        for text in ["5\u{a0}s", "6\u{a0}s", "7\u{a0}s"] {
            assert!(done.contains(text), "{text}: {done}");
        }
        assert_eq!(done.replace('\u{a0}', " "), ODD, "a script is changed");
        assert!(faults(&done).is_empty(), "{:?}", faults(&done));
        // The first half is set, the rest is not: the gate sees past the script.
        let half = ODD.replacen("5 s", "5\u{a0}s", 1);
        assert_eq!(faults(&half).len(), 1, "{:?}", faults(&half));
    }

    #[test]
    fn a_reader_that_stops_early_is_told() {
        assert!(read_whole(ODD, &pieces(ODD)));
        // Out of step in the script, and before the end of the page.
        for stop in ["2 { ", "7 s"] {
            let seen = pieces(&ODD[..ODD.find(stop).unwrap()]);
            assert!(!read_whole(ODD, &seen), "{stop}");
        }
        assert!(faults("<html><script>a = '</html>'</script></html>").is_empty());
        let lost = faults("<html><!-- </script> --></html>").join("\n");
        assert!(lost.contains("lost its way"), "{lost}");
    }

    #[test]
    fn a_page_that_is_not_set_is_refused() {
        let good =
            "<div class=\"x wide\"><table><td>5\u{a0}s</td></table></div><br><p><code>`</code></p>";
        assert!(faults(good).is_empty(), "{:?}", faults(good));
        for (bad, why) in [
            ("<p>5 s</p>", "is not set"),
            ("<p>192.0.2.1</p>", "is not set"),
            ("<p>`x`</p>", "is not set"),
            ("<p>one ` left</p>", "a backtick is shown: “one ` left”"),
            ("<a title=\"`x`\">", "a backtick is shown"),
            (
                "<meta name=description content=\"`x`\">",
                "a backtick is shown",
            ),
            (
                "<div class=\"wide\"></div><table></table>",
                "a table outside",
            ),
        ] {
            let told = faults(bad);
            assert!(told.iter().any(|f| f.contains(why)), "{bad}: {told:?}");
        }
    }

    #[test]
    fn every_page_of_a_folder_is_set() {
        let dir = std::env::temp_dir().join(format!("weapon-set-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(dir.join("a/index.html"), "<p>5 s</p>").unwrap();
        std::fs::write(dir.join("b.html"), "<p>x</p>").unwrap();
        std::fs::write(dir.join("c.txt"), "5 s").unwrap();
        assert!(site(&dir).unwrap().starts_with("site set: 1 pages"));
        assert_eq!(read(&dir.join("a/index.html")).unwrap(), "<p>5\u{a0}s</p>");
        assert_eq!(read(&dir.join("c.txt")).unwrap(), "5 s");
        // One that cannot be written is named.
        let closed = dir.join("closed.html");
        std::fs::write(&closed, "<p>5 s</p>").unwrap();
        let mut rights = std::fs::metadata(&closed).unwrap().permissions();
        rights.set_readonly(true);
        std::fs::set_permissions(&closed, rights).unwrap();
        let why = site(&dir).unwrap_err();
        assert!(why.contains("closed.html: "), "{why}");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(site(&dir).is_err());
    }
}
