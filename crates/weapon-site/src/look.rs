//! The gate over the look: one source of colour, one set of parts, readable in both themes.

use crate::html::{attr, pieces, Piece};
use crate::read;
use std::collections::BTreeMap;
use std::path::Path;

/// Tailwind's own palettes. A page takes its colours from the tokens of `styles/theme.css`.
const PALETTES: [&str; 26] = [
    "slate", "gray", "zinc", "stone", "red", "orange", "amber", "yellow", "lime", "green",
    "emerald", "teal", "cyan", "sky", "blue", "indigo", "violet", "purple", "fuchsia", "pink",
    "rose", "taupe", "mauve", "mist", "olive", "neutral",
];
/// Ink, the grounds it stands on, and the least contrast WCAG 2.2 AA allows for its use.
const TEXT: f64 = 4.5;
const SHAPE: f64 = 3.0;
const GROUNDS: [&str; 3] = [
    "neutral-primary-soft",
    "neutral-primary",
    "neutral-secondary-soft",
];
const ON_EVERY_GROUND: [(&str, f64); 18] = [
    ("heading", TEXT),
    ("body", TEXT),
    ("fg-brand", TEXT),
    ("fg-danger-strong", TEXT),
    ("fg-success-strong", TEXT),
    ("tok-keyword", TEXT),
    ("tok-string", TEXT),
    ("tok-number", TEXT),
    ("tok-call", TEXT),
    ("tok-comment", TEXT),
    ("default-medium", SHAPE),
    ("line-core", SHAPE),
    ("line-offense", SHAPE),
    ("line-defense", SHAPE),
    ("line-surface", SHAPE),
    ("line-peer", SHAPE),
    ("line-kind", SHAPE),
    ("line-plain", SHAPE),
];
const PAIRS: [(&str, &str); 9] = [
    ("on-brand", "brand"),
    ("on-brand", "brand-strong"),
    ("fg-brand-strong", "brand-soft"),
    ("fg-brand-strong", "brand-softer"),
    ("heading", "success-soft"),
    ("heading", "danger-soft"),
    ("body", "danger-soft"),
    ("heading", "neutral-tertiary-medium"),
    ("body", "neutral-tertiary-medium"),
];

/// What `weapon serve` carries of others. Any other script it serves is weapon's own.
const LIBRARIES: [&str; 3] = ["codemirror.js", "cytoscape.js", "elk.js"];

/// Judge the built pages of `<site>/public` and the styles and scripts they are made from.
pub fn site(site: &Path) -> Result<String, String> {
    let styles = site.join("../styles");
    let theme = read(&styles.join("theme.css"))?;
    let mut faults = contrast(&theme);
    for (dir, skip) in [
        (styles, "theme.css"),
        (site.join("static/assets"), "site.css"),
    ] {
        for (name, text) in sources(&dir)? {
            if name != skip {
                faults.extend(colours(&name, &text));
            }
            if name.ends_with(".js") {
                faults.extend(written(&name, &text));
            }
        }
    }
    // The pages `weapon serve` carries wear the same look.
    let own = site.join("../crates/weapon/src");
    faults.extend(classes(
        "page.html",
        &read(&own.join("../assets/page.html"))?,
    ));
    for path in served(&read(&own.join("pages.rs"))?) {
        let text = read(&own.join(path))?;
        faults.extend(colours(path, &text));
        faults.extend(written(path, &text));
    }
    let mut pages = 0;
    walk(&site.join("public"), &mut |path, html| {
        pages += 1;
        faults.extend(classes(path, html));
        faults.extend(code(path, html));
    })?;
    if faults.is_empty() {
        return Ok(format!(
            "look check: {pages} pages in one look, readable in light and dark"
        ));
    }
    faults.sort();
    faults.dedup();
    Err(format!(
        "{} fault(s) in the look:\n  {}",
        faults.len(),
        faults.join("\n  ")
    ))
}

/// The scripts of weapon's own that pages.rs embeds, as paths from its folder.
pub fn served(pages: &str) -> Vec<&str> {
    let named = pages.split("include_str!(\"").skip(1);
    let named = named.filter_map(|rest| rest.split('"').next());
    let library = |path: &str| LIBRARIES.iter().any(|name| path.ends_with(name));
    named
        .filter(|path| path.ends_with(".js") && !library(path))
        .collect()
}

/// Every class a script writes that departs from the one look. It is found by its form anywhere in
/// the text, because a script keeps classes in constants and puts them together from parts.
pub fn written(name: &str, text: &str) -> Vec<String> {
    let part = |c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_' | ':'));
    let words = text.split(part).map(|word| word.trim_matches(':'));
    let class = |word: &&str| word.contains(['-', ':']) || matches!(*word, "shadow" | "rounded");
    let told = |word: &str| departs(word).map(|why| format!("{name}: `{word}`: {why}"));
    words.filter(class).filter_map(told).collect()
}

/// The style sheets and scripts right inside a folder.
fn sources(dir: &Path) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (name, path) in entries(dir)? {
        if name.ends_with(".css") || name.ends_with(".js") {
            out.push((name, read(&path)?));
        }
    }
    Ok(out)
}

fn walk(dir: &Path, page: &mut impl FnMut(&str, &str)) -> Result<(), String> {
    for (name, path) in entries(dir)? {
        if path.is_dir() {
            walk(&path, page)?;
        } else if name.ends_with(".html") {
            page(&path.to_string_lossy(), &read(&path)?);
        }
    }
    Ok(())
}

fn entries(dir: &Path) -> Result<Vec<(String, std::path::PathBuf)>, String> {
    let found = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let named = |e: std::fs::DirEntry| (e.file_name().to_string_lossy().into_owned(), e.path());
    Ok(found.flatten().map(named).collect())
}

/// Every colour written outside the theme.
pub fn colours(name: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (at, _) in text.match_indices('#') {
        let word: String = text[at + 1..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        let hex = word.chars().all(|c| c.is_ascii_hexdigit());
        if hex && matches!(word.len(), 3 | 4 | 6 | 8) {
            out.push(format!(
                "{name}: #{word} is a colour outside styles/theme.css"
            ));
        }
    }
    out
}

/// Every class or style that departs from the one look.
pub fn classes(path: &str, html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for piece in pieces(html) {
        let Piece::Open(name, attrs) = piece else {
            continue;
        };
        if attr(&attrs, "style").is_some() {
            out.push(format!("{path}: <{name}> carries a style of its own"));
        }
        for class in attr(&attrs, "class").unwrap_or_default().split_whitespace() {
            if let Some(why) = departs(class) {
                out.push(format!("{path}: `{class}`: {why}"));
            }
        }
    }
    out
}

/// Every `<pre>` that is not the component `Code`, names no language, or holds Rhai that
/// `scripts/site-highlight.mjs` has not marked.
pub fn code(path: &str, html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rhai = false;
    for piece in pieces(html) {
        match piece {
            Piece::Open(name, attrs) if name == "pre" => match attr(&attrs, "data-code") {
                None => out.push(format!("{path}: a <pre> outside the component Code")),
                Some("") => out.push(format!("{path}: a block of code names no language")),
                Some(lang) => rhai = lang == "rhai",
            },
            Piece::Open(_, attrs) => {
                rhai &= !attr(&attrs, "class").is_some_and(|c| c.starts_with("tok-"));
            }
            Piece::Close(name) if name == "pre" && std::mem::take(&mut rhai) => {
                out.push(format!("{path}: a block of Rhai is not highlighted"));
            }
            _ => {}
        }
    }
    out
}

fn departs(class: &str) -> Option<&'static str> {
    let bare = class.rsplit(':').next().unwrap_or(class);
    let parts: Vec<&str> = bare.split('-').collect();
    let shade =
        |w: &[&str]| PALETTES.contains(&w[0]) && w[1].starts_with(|c: char| c.is_ascii_digit());
    if parts.windows(2).any(shade) || matches!(parts.last(), Some(&("white" | "black"))) {
        return Some("a colour that is no token");
    }
    if bare.starts_with("shadow") {
        return Some("the look has no shadows");
    }
    if bare.starts_with("rounded") && !matches!(bare, "rounded-base" | "rounded-full") {
        return Some("corners are rounded-base or rounded-full");
    }
    if class.contains("focus") {
        return Some("focus is drawn once, in styles/theme.css");
    }
    None
}

/// Every pair of ink and ground that is too faint, in light and in dark.
pub fn contrast(theme: &str) -> Vec<String> {
    let light = tokens(theme, "@theme static {");
    let mut dark = light.clone();
    dark.extend(tokens(theme, ".dark {"));
    let mut out = Vec::new();
    for (name, tokens) in [("light", &light), ("dark", &dark)] {
        let every = ON_EVERY_GROUND.iter();
        let every = every.flat_map(|(ink, least)| GROUNDS.map(|ground| (*ink, ground, *least)));
        let pairs = PAIRS.iter().map(|(ink, ground)| (*ink, *ground, TEXT));
        for (ink, ground, least) in every.chain(pairs) {
            let (Some(a), Some(b)) = (tokens.get(ink), tokens.get(ground)) else {
                out.push(format!("theme.css, {name}: {ink} or {ground} is missing"));
                continue;
            };
            let found = ratio(*a, *b);
            if found < least {
                out.push(format!(
                    "theme.css, {name}: {ink} on {ground} is {found:.2}, needs {least}"
                ));
            }
        }
    }
    out
}

/// The luminance of each `--color-*` in the block that `opens` starts.
fn tokens(theme: &str, opens: &str) -> BTreeMap<String, f64> {
    let block = theme.split_once(opens).map_or("", |(_, rest)| rest);
    let block = block.split_once("\n}").map_or("", |(block, _)| block);
    let lines = block
        .lines()
        .filter_map(|l| l.trim().strip_prefix("--color-"));
    lines
        .filter_map(|l| {
            let (name, hex) = l.strip_suffix(';')?.split_once(": #")?;
            Some((
                name.to_string(),
                luminance(u32::from_str_radix(hex, 16).ok()?),
            ))
        })
        .collect()
}

/// WCAG 2.2, relative luminance.
fn luminance(rgb: u32) -> f64 {
    let part = |shift: u32| {
        let c = f64::from(rgb >> shift & 0xff) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
}

/// WCAG 2.2, contrast ratio.
fn ratio(a: f64, b: f64) -> f64 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
