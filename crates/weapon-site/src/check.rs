//! The gate over the built pages: both languages, whole, on every page.

use crate::html::{attr, is_void, pieces, Piece};
use crate::{read, typeset, LANGS, ORIGIN, ROOT};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const DESCRIPTION: std::ops::RangeInclusive<usize> = 50..=170;
const TITLE_MAX: usize = 65;
/// Attributes a reader reads or hears.
const SPOKEN: [&str; 4] = ["aria-label", "title", "placeholder", "alt"];
/// Elements whose content is code or data, not language.
const CODE: [&str; 5] = ["code", "pre", "script", "style", "kbd"];

/// Judge `<site>/public`.
pub fn site(site: &Path) -> Result<String, String> {
    let same = serde_json::from_str(&read(&site.join("data/same.json"))?);
    let same: Vec<String> = same.map_err(|e| format!("same.json: {e}"))?;
    let public = site.join("public");
    let mut built = BTreeMap::new();
    walk(&public, "", &mut built)?;
    let faults = faults(&built, &same);
    if faults.is_empty() {
        let pages = built.keys().filter(|p| p.ends_with("index.html")).count();
        Ok(format!("site check: {pages} pages, each in both languages"))
    } else {
        Err(format!(
            "{} fault(s):\n  {}",
            faults.len(),
            faults.join("\n  ")
        ))
    }
}

/// Every file by its path; the text only of those that are read.
fn walk(dir: &Path, at: &str, out: &mut BTreeMap<String, String>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let name = format!("{at}{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            walk(&entry.path(), &format!("{name}/"), out)?;
        } else {
            let text = [".html", ".xml", ".txt"].iter().any(|e| name.ends_with(e));
            let text = if text {
                read(&entry.path())?
            } else {
                String::new()
            };
            out.insert(name, text);
        }
    }
    Ok(())
}

/// What the gate knows of one page.
#[derive(Default)]
struct Page {
    lang: String,
    title: String,
    h1: usize,
    ids: BTreeSet<String>,
    /// The anchors of its sections, in their order.
    parts: Vec<String>,
    /// The parts each of its lists of contents leads to.
    contents: Vec<Vec<String>>,
    /// `(address, hreflang of the link)`
    links: Vec<(String, String)>,
    /// What a reader takes a link for: its text and where it leads.
    named: Vec<(String, String)>,
    /// What `weapon-site set` should have done.
    unset: Vec<String>,
    meta: BTreeMap<String, String>,
    /// `link rel` or `alternate:<lang>` to its address.
    rel: BTreeMap<String, String>,
    said: BTreeSet<String>,
    jsonld: Vec<String>,
    moved: bool,
}

/// Every reason to refuse the build.
pub fn faults(built: &BTreeMap<String, String>, same: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for file in [
        "404.html",
        "robots.txt",
        "sitemap.xml",
        "llms.txt",
        "assets/og.png",
        "assets/og-cs.png",
        "data/build.json",
        "data/capabilities.json",
        "data/tests.json",
    ] {
        if !built.contains_key(file) {
            out.push(format!("{file}: missing"));
        }
    }
    let html = built.iter().filter(|(path, _)| path.ends_with(".html"));
    let pages: BTreeMap<&str, Page> = html
        .map(|(path, text)| (path.as_str(), page(text)))
        .filter(|(_, page)| !page.moved)
        .collect();
    let sitemap = built.get("sitemap.xml").map_or("", String::as_str);
    let mut reached = BTreeSet::new();
    for (path, page) in &pages {
        links(path, page, &pages, built, &mut reached, &mut out);
        alike(path, page, &mut out);
        out.extend(page.unset.iter().map(|why| format!("{path}: {why}")));
        if *path == "404.html" {
            continue;
        }
        head(path, page, &mut out);
        for list in page.contents.iter().filter(|list| **list != page.parts) {
            out.push(format!(
                "{path}: the contents name {}, the page has {}",
                list.join(", "),
                page.parts.join(", ")
            ));
        }
        if !sitemap.contains(&format!("<loc>{}</loc>", address(path))) {
            out.push(format!("{path}: not in sitemap.xml"));
        }
        let (lang, bare) = split(path);
        for (other, prefix) in LANGS.iter().filter(|(l, _)| *l != lang) {
            match pages.get(format!("{prefix}{bare}").as_str()) {
                None => out.push(format!("{path}: no page in `{other}`")),
                Some(twin) if lang == LANGS[0].0 => {
                    for text in page.said.intersection(&twin.said) {
                        // The text below a graph joins the names it shows with commas.
                        let known = |term: &str| same.iter().any(|s| s == term);
                        if !known(text) && !text.split(", ").all(known) {
                            out.push(format!("{path}: same text in both languages: “{text}”"));
                        }
                    }
                }
                Some(_) => {}
            }
        }
    }
    for path in pages
        .keys()
        .filter(|p| **p != "404.html" && !split(p).1.eq("index.html"))
    {
        if !reached.contains(*path) {
            out.push(format!("{path}: no page of its language links to it"));
        }
    }
    out
}

fn head(path: &str, page: &Page, out: &mut Vec<String>) {
    let (lang, bare) = split(path);
    let mut must = |ok: bool, why: &str| {
        if !ok {
            out.push(format!("{path}: {why}"));
        }
    };
    let meta = |name: &str| page.meta.get(name).map_or("", String::as_str);
    let rel = |name: &str| page.rel.get(name).map_or("", String::as_str);
    must(page.lang == lang, "html lang is not the page's language");
    must(page.h1 == 1, "needs exactly one h1");
    let title = page.title.chars().count();
    must(
        (1..=TITLE_MAX).contains(&title),
        "title is empty or over 65 characters",
    );
    let length = meta("description").chars().count();
    must(
        DESCRIPTION.contains(&length),
        "description is not 50 to 170 characters",
    );
    must(!meta("viewport").is_empty(), "no viewport");
    must(
        rel("canonical") == address(path),
        "canonical is not its address",
    );
    for (other, prefix) in LANGS {
        let twin = address(&format!("{prefix}{bare}"));
        must(
            rel(&format!("alternate:{other}")) == twin,
            "hreflang does not name its twin",
        );
    }
    must(
        rel("alternate:x-default") == address(bare),
        "no hreflang x-default",
    );
    must(meta("og:title") == page.title, "og:title is not the title");
    must(meta("og:url") == address(path), "og:url is not its address");
    must(
        meta("og:locale").starts_with(lang),
        "og:locale is not its language",
    );
    for name in ["og:description", "og:image", "twitter:card"] {
        must(!meta(name).is_empty(), &format!("no {name}"));
    }
    let ld = page.jsonld.iter().map(|t| serde_json::from_str::<Value>(t));
    let ld: Vec<Value> = ld.filter_map(Result::ok).collect();
    let spoken = |v: &Value| v["@graph"][0]["inLanguage"] == lang;
    must(ld.iter().any(spoken), "no JSON-LD in its language");
}

/// Two links of one text lead to one place, or a reader cannot tell them apart.
fn alike(path: &str, page: &Page, out: &mut Vec<String>) {
    let own = address(path);
    let whole = |href: &str| match href {
        h if h.starts_with('#') => format!("{own}{h}"),
        h if h.starts_with('/') => format!("{ORIGIN}{h}"),
        h => h.to_string(),
    };
    let mut known: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for (text, href) in &page.named {
        known.entry(text).or_default().insert(whole(href));
    }
    for (text, to) in known.iter().filter(|(_, to)| to.len() > 1) {
        let to: Vec<&str> = to.iter().map(String::as_str).collect();
        out.push(format!(
            "{path}: “{text}” is the text of links to {}",
            to.join(" and ")
        ));
    }
}

fn links<'a>(
    path: &str,
    page: &Page,
    pages: &BTreeMap<&'a str, Page>,
    built: &BTreeMap<String, String>,
    reached: &mut BTreeSet<&'a str>,
    out: &mut Vec<String>,
) {
    let lang = split(path).0;
    for (href, hreflang) in &page.links {
        if let Some(id) = href.strip_prefix('#') {
            if !page.ids.contains(id) {
                out.push(format!("{path}: {href} names no element"));
            }
            continue;
        }
        let Some(target) = href.strip_prefix(ROOT) else {
            if !href.starts_with("https://") && !mailbox(href) {
                out.push(format!(
                    "{path}: {href} is neither https, a mailbox nor under {ROOT}"
                ));
            }
            continue;
        };
        let (file, id) = target.split_once('#').unwrap_or((target, ""));
        let file = file.split('?').next().unwrap_or_default();
        let file = match file {
            f if f.is_empty() || f.ends_with('/') => format!("{f}index.html"),
            f => f.to_string(),
        };
        if !built.contains_key(&file) {
            out.push(format!("{path}: {href} leads nowhere"));
        }
        let Some((name, found)) = pages.get_key_value(file.as_str()) else {
            continue;
        };
        if !id.is_empty() && !found.ids.contains(id) {
            out.push(format!("{path}: {href} names no element"));
        }
        let to = split(name).0;
        if to == lang && *name != path {
            reached.insert(*name);
        }
        if path != "404.html" && to != lang && hreflang != to {
            out.push(format!(
                "{path}: {href} leaves the language without hreflang"
            ));
        }
    }
}

/// A `mailto:` link that names one whole address.
fn mailbox(href: &str) -> bool {
    let to = href.strip_prefix("mailto:").unwrap_or_default();
    let to = to.split('?').next().unwrap_or_default();
    to.split_once('@').is_some_and(|(who, host)| {
        !who.is_empty()
            && !host.contains('@')
            && host.split('.').count() > 1
            && host.split('.').all(|part| !part.is_empty())
    })
}

/// The language of a page and its path without the prefix.
fn split(path: &str) -> (&'static str, &str) {
    let mut found = (LANGS[0].0, path);
    for (lang, prefix) in LANGS {
        if let Some(bare) = path.strip_prefix(prefix) {
            found = (lang, bare);
        }
    }
    found
}

fn address(path: &str) -> String {
    format!("{ORIGIN}{ROOT}{}", path.trim_end_matches("index.html"))
}

fn page(html: &str) -> Page {
    let mut page = Page::default();
    // One entry per open element: its name, and whether its text is judged.
    let mut open: Vec<(String, bool)> = Vec::new();
    let mut data = false;
    // How many elements stood open where the list of contents began.
    let mut listing = None;
    // The link that is open: its text so far, where it leads, and whether a label says it all.
    let mut link: Option<(Vec<String>, String, bool)> = None;
    page.unset = typeset::faults(html);
    for piece in pieces(html) {
        match piece {
            Piece::Open(name, attrs) => {
                let get = |n: &str| attr(&attrs, n).unwrap_or_default().to_string();
                let foreign =
                    attr(&attrs, "lang").is_some_and(|l| l != page.lang) && name != "html";
                let quiet = foreign || get("translate") == "no" || CODE.contains(&name.as_str());
                let judged = !quiet && open.last().is_none_or(|(_, j)| *j);
                match name.as_str() {
                    "html" => page.lang = get("lang"),
                    "h1" => page.h1 += 1,
                    "section" if !get("id").is_empty() => page.parts.push(get("id")),
                    "a" => {
                        page.links.push((get("href"), get("hreflang")));
                        let label = Some(get("aria-label")).filter(|l| !l.is_empty());
                        link = Some((
                            label.clone().into_iter().collect(),
                            get("href"),
                            label.is_some(),
                        ));
                        let list = page.contents.last_mut().filter(|_| listing.is_some());
                        if let Some(list) = list.filter(|_| attr(&attrs, "data-to-rests").is_none())
                        {
                            list.push(get("href").trim_start_matches('#').into());
                        }
                    }
                    "img" => {
                        if let Some((said, _, false)) = &mut link {
                            said.push(get("alt"));
                        }
                    }
                    "meta" => meta(&mut page, &attrs),
                    "link" if attr(&attrs, "hreflang").is_some() => {
                        let key = format!("alternate:{}", get("hreflang"));
                        page.rel.insert(key, get("href"));
                    }
                    "link" => {
                        page.rel.insert(get("rel"), get("href"));
                    }
                    _ => {}
                }
                if let Some(id) = attr(&attrs, "id") {
                    page.ids.insert(id.into());
                }
                for spoken in SPOKEN.iter().filter(|_| judged) {
                    say(&mut page, &get(spoken));
                }
                data = name == "script" && get("type") == "application/ld+json";
                if attr(&attrs, "data-contents").is_some() {
                    listing = Some(open.len());
                    page.contents.push(Vec::new());
                }
                if !is_void(&name) {
                    open.push((name, judged));
                }
            }
            Piece::Close(name) => {
                if name == "a" {
                    let (said, href, _) = link.take().unwrap_or_default();
                    let said = said.join(" ").to_lowercase();
                    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !said.is_empty() {
                        page.named.push((said, href));
                    }
                }
                if let Some(at) = open.iter().rposition(|(n, _)| *n == name) {
                    open.truncate(at);
                    listing = listing.filter(|from| at > *from);
                }
            }
            Piece::Text(text) => {
                let (name, judged) = open.last().cloned().unwrap_or_default();
                if let Some((said, _, false)) = &mut link {
                    said.push(text.clone());
                }
                if data && name == "script" {
                    page.jsonld.push(text);
                } else {
                    if name == "title" {
                        page.title = text.clone();
                    }
                    if judged {
                        say(&mut page, &text);
                    }
                }
            }
        }
    }
    page
}

fn meta(page: &mut Page, attrs: &[(String, String)]) {
    let content = attr(attrs, "content").unwrap_or_default();
    if attr(attrs, "http-equiv") == Some("refresh") {
        page.moved = true;
    }
    if let Some(name) = attr(attrs, "name").or(attr(attrs, "property")) {
        page.meta.insert(name.into(), content.into());
        if name == "description" {
            say(page, content);
        }
    }
}

/// Keep a text that holds at least one word. A number with its unit, such as `15 min`, holds none.
fn say(page: &mut Page, text: &str) {
    let mut parts = text.split_whitespace();
    let number =
        |w: &str| w.starts_with(|c: char| c.is_ascii_digit()) && !w.contains(char::is_alphabetic);
    let unit = |w: &str| w.len() <= 3 && w.chars().all(|c| c.is_ascii_lowercase());
    if parts.next().is_some_and(number) && parts.next().is_some_and(unit) && parts.next().is_none()
    {
        return;
    }
    let word = |w: &str| w.chars().filter(|c| c.is_alphabetic()).count() > 1;
    if text.split_whitespace().any(word) {
        page.said.insert(text.trim().into());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_contents_and_the_sections_of_a_page_are_read_in_their_order() {
        let page = super::page(
            "<a href=\"#out\">x</a><ul data-contents><li><a href=\"#one\">1</a><ul><li>\
             <a href=\"#one-rests\" data-to-rests>r</a></li></ul></li><li><a href=\"#two\">2</a></li></ul>\
             <a href=\"#three\">x</a><section id=\"one\"></section><section>no anchor</section>\
             <section id=\"two\"></section>",
        );
        assert_eq!(page.contents, [["one", "two"]]);
        assert_eq!(page.parts, ["one", "two"]);
    }

    /// A picture gives its link a name, and a link without any is not one that can be looked for.
    #[test]
    fn a_link_is_named_by_its_words_and_its_pictures() {
        let page = super::page(
            "<img alt=\"alone\"><a href=\"#a\"><img alt=\"The  Map\"> of it</a><a href=\"#b\"></a>",
        );
        assert_eq!(page.named, [("the map of it".into(), "#a".into())]);
    }

    #[test]
    fn a_mailbox_is_one_whole_address() {
        for good in ["mailto:a@b.org", "mailto:a@b.org?subject=Due%20diligence"] {
            assert!(super::mailbox(good), "{good}");
        }
        for bad in [
            "a@b.org",
            "mailto:",
            "mailto:a",
            "mailto:@b.org",
            "mailto:a@b",
            "mailto:a@b.",
            "mailto:a@b@c.org",
        ] {
            assert!(!super::mailbox(bad), "{bad}");
        }
    }
}
