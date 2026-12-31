//! What is taken out of every text that leaves a case: secrets that a document happened to hold. The original
//! keeps them; it is evidence. A secret of a form that is not listed here stays, and no document says otherwise.

use std::sync::LazyLock;

use regex::Regex;

/// What stands in the place of a secret.
pub const GONE: &str = "[redacted]";

static SECRETS: LazyLock<Regex> = LazyLock::new(|| {
    let known = [
        r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|\z)",
        r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b",
        r"\bgh[pousr]_[A-Za-z0-9]{36,}\b",
        r"\bgithub_pat_[A-Za-z0-9_]{20,}\b",
        r"\bglpat-[A-Za-z0-9_-]{20,}",
        r"\bxox[abeprs]-[A-Za-z0-9-]{10,}",
        r"\bsk-[A-Za-z0-9_-]{20,}",
        r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]+",
    ];
    Regex::new(&known.join("|")).expect("the patterns are constants")
});

/// The value after a word that names a secret, and a password in an address.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    let after = r#"(?i)((?:password|passwd|passphrase|heslo|secret|api[_-]?key|access[_-]?token)["']?\s*[:=]\s*["']?|\bbearer\s+)[^\s"',;]{6,}"#;
    let address = r"([a-zA-Z][a-zA-Z0-9+.-]*://[^\s:/@]+:)[^\s@/]+@";
    Regex::new(&format!("{after}|{address}")).expect("the patterns are constants")
});

/// Give it the whole text. A secret that was cut, or a line of a key alone, has not the form that is looked for.
pub fn redact(text: &str) -> String {
    // A key takes several lines. Their ends stay, so that every line keeps its number and every page its place.
    let hidden = |found: &regex::Captures| {
        let ends = found[0].chars().filter(|c| "\n\u{c}".contains(*c));
        std::iter::once(GONE.to_string())
            .chain(ends.map(String::from))
            .collect::<String>()
    };
    let text = SECRETS.replace_all(text, hidden);
    let named = |found: &regex::Captures| match (found.get(1), found.get(2)) {
        (Some(word), _) => format!("{}{GONE}", word.as_str()),
        (_, address) => format!("{}{GONE}@", address.map_or("", |a| a.as_str())),
    };
    NAMED.replace_all(&text, named).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// None of these is a real secret; each only has the form of one.
    #[test]
    fn a_secret_does_not_leave_a_case() {
        let made = |head: &str, n: usize| format!("{head}{}", "A1b2C3d4".repeat(8)[..n].to_owned());
        let all = [
            format!("AKIA{}", "ABCD".repeat(4)),
            made("ghp_", 36),
            made("github_pat_", 30),
            made("glpat-", 20),
            made("xoxb-", 20),
            made("sk-", 24),
            format!("{}.{}.{}", made("eyJ", 20), made("eyJ", 20), made("", 10)),
            "-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY-----".into(),
            "-----BEGIN PRIVATE KEY-----\ncut before its end".into(),
        ];
        for secret in all {
            assert_eq!(
                redact(&format!("before {secret}")).trim_end(),
                format!("before {GONE}")
            );
        }
        assert_eq!(
            redact("password: hunter22 and"),
            format!("password: {GONE} and")
        );
        assert_eq!(
            redact("Authorization: Bearer abcdef123"),
            format!("Authorization: Bearer {GONE}")
        );
        assert_eq!(redact("Heslo = 'tajne123'"), format!("Heslo = '{GONE}'"));
        assert_eq!(
            redact("https://me:secret@example.com/x"),
            format!("https://me:{GONE}@example.com/x")
        );
    }

    #[test]
    fn an_ordinary_text_stays_as_it_is() {
        for text in [
            "The password policy of the client",
            "https://example.com/a:b",
            "IČO 00000019, 2026-12-31",
        ] {
            assert_eq!(redact(text), text);
        }
    }
}
