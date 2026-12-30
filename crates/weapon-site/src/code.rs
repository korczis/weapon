//! The code of the site: what a fence may say, and the block each piece of code becomes.
//!
//! A fence names its language. Rhai comes from `examples/` by its path, so that every script a
//! page shows is a file that a test runs: the fence holds the path and no line of its own.

use crate::project::REPO;
use serde_json::{json, Map, Value};

const FENCE: &str = "```";
/// Where every script of the site lives, and the ones the editor can run.
const EXAMPLES: &str = "examples/";
const PIPELINES: &str = "examples/pipelines/";
/// The page of the editor and the place on it.
const EDITOR: &str = "topics/rhai-editor/";

/// A text of `i18n/` with the examples its fences name put into them, or every fence that is
/// not whole. `langs` are the languages the site has a word for; `read` answers a file.
pub fn expand(
    name: &str,
    text: &str,
    langs: &Map<String, Value>,
    read: impl Fn(&str) -> Result<String, String>,
) -> Result<String, String> {
    let mut out = String::new();
    let mut faults = Vec::new();
    let mut open: Option<(usize, &str)> = None;
    for (i, line) in text.lines().enumerate() {
        let mut fault = |why: String| faults.push(format!("{name}:{}: {why}", i + 1));
        let mark = line.trim_start().strip_prefix(FENCE);
        match (open, mark) {
            (None, Some(_)) if !line.starts_with(FENCE) => fault("a fence is indented".into()),
            (None, Some(info)) => {
                let (lang, path) = said(info);
                open = Some((i + 1, path));
                match stated(lang, path, langs) {
                    Err(why) => fault(why),
                    Ok(()) if path.is_empty() => {}
                    Ok(()) => match read(path) {
                        Ok(code) => {
                            out.push_str(&format!("{line}\n{}\n", code.trim_end()));
                            continue;
                        }
                        Err(why) => fault(why),
                    },
                }
            }
            (Some(_), Some("")) => open = None,
            (Some((_, path)), _) if !path.is_empty() => {
                fault(format!("the fence shows {path}; leave it empty"));
            }
            _ => {}
        }
        out.push_str(line);
        out.push('\n');
    }
    if let Some((line, _)) = open {
        faults.push(format!("{name}:{line}: the fence has no end"));
    }
    if faults.is_empty() {
        Ok(out)
    } else {
        Err(faults.join("\n  "))
    }
}

/// The language and the file a fence names.
fn said(info: &str) -> (&str, &str) {
    let (lang, path) = info.split_once(' ').unwrap_or((info, ""));
    (lang.trim(), path.trim())
}

/// Whether a piece of code may stand on a page.
fn stated(lang: &str, path: &str, langs: &Map<String, Value>) -> Result<(), String> {
    if lang.is_empty() {
        return Err("the code names no language".into());
    }
    if !langs.contains_key(lang) {
        return Err(format!("site.toml, [code.langs]: no name for `{lang}`"));
    }
    if (lang == "rhai" || !path.is_empty()) && !path.starts_with(EXAMPLES) {
        return Err(format!("{lang} comes from a file of {EXAMPLES}"));
    }
    Ok(())
}

/// Put the code of its file into an entry of `site.toml` that shows one, or say why it may not.
pub fn fill(
    entry: &mut Value,
    langs: &Map<String, Value>,
    read: impl Fn(&str) -> Result<String, String>,
) -> Result<(), String> {
    let text = |key: &str| entry[key].as_str().unwrap_or_default().to_string();
    let (lang, path) = (text("lang"), text("example"));
    stated(&lang, &path, langs)?;
    if !path.is_empty() {
        entry["code"] = json!(read(&path)?.trim_end());
    }
    Ok(())
}

/// What the component `Code` shows. A file is named and linked at the built commit; a pipeline
/// also opens in the editor, by its name only.
pub fn block(
    lang: &str,
    path: &str,
    code: &str,
    commit: &str,
    url: impl Fn(&str) -> String,
) -> Value {
    let mut out = json!({ "lang": lang, "code": code });
    if let Some((_, name)) = path.rsplit_once('/') {
        out["name"] = json!(name);
        out["url"] = json!(format!("{REPO}/blob/{commit}/{path}"));
        if path.starts_with(PIPELINES) {
            out["open"] = json!(format!("{}?example={name}#lab", url(EDITOR)));
        }
    }
    out
}

/// A Markdown text as its page draws it: running text and blocks of code, in their order.
pub fn parts(text: &str, commit: &str, url: impl Fn(&str) -> String) -> Value {
    let mut out = Vec::new();
    let mut lines = Vec::new();
    let mut open = None;
    for line in text.lines().chain([FENCE]) {
        let Some(info) = line.strip_prefix(FENCE) else {
            lines.push(line);
            continue;
        };
        let held = std::mem::take(&mut lines).join("\n");
        match open.take() {
            Some(info) => {
                let (lang, path) = said(info);
                out.push(block(lang, path, &held, commit, &url));
            }
            None => {
                open = Some(info);
                if !held.trim().is_empty() {
                    out.push(json!({ "text": held }));
                }
            }
        }
    }
    json!(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn langs() -> Map<String, Value> {
        let langs = json!({ "sh": "Shell", "rhai": "Rhai" });
        langs.as_object().cloned().unwrap()
    }

    fn read(path: &str) -> Result<String, String> {
        let known = path == "examples/pipelines/a.rhai";
        known
            .then(|| "list()\n".into())
            .ok_or(format!("{path}: gone"))
    }

    #[test]
    fn a_fence_takes_its_script_from_the_examples() {
        let text = "one\n\n```rhai examples/pipelines/a.rhai\n```\n\n```sh\nls\n```\nend";
        let whole = expand("t", text, &langs(), read).unwrap();
        let shown = parts(&whole, "abc", |path| format!("/w/{path}"));
        assert_eq!(
            shown,
            json!([
                { "text": "one\n" },
                { "lang": "rhai", "code": "list()", "name": "a.rhai",
                  "url": format!("{REPO}/blob/abc/examples/pipelines/a.rhai"),
                  "open": "/w/topics/rhai-editor/?example=a.rhai#lab" },
                { "lang": "sh", "code": "ls" },
                { "text": "end" },
            ])
        );
        let reaction = block(
            "rhai",
            "examples/reactions/b.rhai",
            "",
            "abc",
            str::to_string,
        );
        assert!(reaction["open"].is_null() && reaction["name"] == "b.rhai");
    }

    #[test]
    fn a_fence_that_is_not_whole_is_refused_by_file_and_line() {
        for (text, why) in [
            ("a\n```\nls\n```", "t:2: the code names no language"),
            (
                "```cobol\nx\n```",
                "t:1: site.toml, [code.langs]: no name for `cobol`",
            ),
            (
                "```rhai\nlist()\n```",
                "t:1: rhai comes from a file of examples/",
            ),
            (
                "```sh README.md\n```",
                "t:1: sh comes from a file of examples/",
            ),
            (
                "```rhai examples/no.rhai\n```",
                "t:1: examples/no.rhai: gone",
            ),
            (
                "```rhai examples/pipelines/a.rhai\nlist()\n```",
                "t:2: the fence shows examples/pipelines/a.rhai; leave it empty",
            ),
            ("- a\n  ```sh\n  ls", "t:2: a fence is indented"),
            ("```sh\nls", "t:1: the fence has no end"),
        ] {
            assert_eq!(expand("t", text, &langs(), read).unwrap_err(), why);
        }
    }

    #[test]
    fn an_entry_of_the_landing_is_held_to_the_same() {
        let mut tab = json!({ "lang": "rhai", "example": "examples/pipelines/a.rhai" });
        fill(&mut tab, &langs(), read).unwrap();
        assert_eq!(tab["code"], "list()");
        assert_eq!(
            fill(&mut json!({ "lang": "sh", "code": "ls" }), &langs(), read),
            Ok(())
        );
        let said = fill(&mut json!({ "code": "ls" }), &langs(), read).unwrap_err();
        assert_eq!(said, "the code names no language");
        let mut lost = json!({ "lang": "rhai", "example": "examples/no.rhai" });
        assert_eq!(
            fill(&mut lost, &langs(), read).unwrap_err(),
            "examples/no.rhai: gone"
        );
    }
}
