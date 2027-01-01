//! What a file says of itself in its first comment. Whoever may write the file wrote it, so it is shown as
//! the text of a stranger: one line of plain letters, and no longer than a few sentences.

/// The most letters of it that are told.
pub const MOST: usize = 300;

/// One line of these, without letters that no reader sees and some terminals obey. None when nothing is left.
pub fn line<'a>(parts: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let words = parts.into_iter().flat_map(str::split_whitespace);
    let plain = words.map(|word| word.replace(strange, ""));
    let plain: Vec<String> = plain.filter(|word| !word.is_empty()).collect();
    let all = plain.join(" ");
    match all.char_indices().nth(MOST) {
        Some((end, _)) => Some(format!("{}…", all[..end].trim_end())),
        None => Some(all).filter(|all| !all.is_empty()),
    }
}

/// Letters that steer a terminal, take no room or turn the direction of the text.
fn strange(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

/// The first paragraph of the comment that a script begins with, after the line that names its interpreter.
pub fn opening(text: &str, mark: &str) -> Option<String> {
    let lines = text.trim_start_matches('\u{feff}').lines();
    let after = lines.skip_while(|l| l.starts_with("#!") || l.trim().is_empty());
    let said = after.map_while(|l| {
        let more = l.trim_start().strip_prefix(mark)?;
        // `///` and `//!` are the same comment to a reader.
        Some(more.trim_start_matches(['/', '!', '#']).trim()).filter(|more| !more.is_empty())
    });
    line(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_says_what_stands_in_its_first_comment() {
        for (text, mark, wanted) in [
            (
                "#!/bin/sh\n# Builds it.\n# All of it.\n#\n# Usage: x\nls",
                "#",
                Some("Builds it. All of it."),
            ),
            ("\n// One.\ncode();\n// Two.", "//", Some("One.")),
            ("//! Of a module.\n", "//", Some("Of a module.")),
            ("#!/bin/sh\nls\n# Too late.\n", "#", None),
            ("#!/bin/sh\n#\n# After an empty line.\n", "#", None),
            ("", "#", None),
        ] {
            assert_eq!(opening(text, mark).as_deref(), wanted, "{text}");
        }
    }

    #[test]
    fn what_a_file_says_is_short_and_plain() {
        let long = format!("# {}\n", "ž".repeat(MOST + 5));
        let said = opening(&long, "#").unwrap();
        assert_eq!(said, format!("{}…", "ž".repeat(MOST)));
        let sly = "# red\u{1b}[31m \u{202e}back\u{200b} \u{7}\u{e0041}\n";
        assert_eq!(opening(sly, "#").unwrap(), "red[31m back");
    }
}
