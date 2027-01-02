//! Tokens, and what showing the right one opens.
//!
//! A [`Secret`] is what weapon keeps, a [`Shown`] what a caller sent. They are compared in one place,
//! [`Secret::opens`], and never with `==`. The right that follows is a value, [`Known`] or [`Shell`]:
//! what needs it asks for the value, so a path that forgot the comparison does not compile.

use std::collections::{HashMap, VecDeque};
use std::fmt;

use serde::Deserialize;

use weapon_cases::Who;

use crate::config::Config;

/// A token weapon keeps. It is empty until somebody sets it, and then it opens nothing.
///
/// It cannot be printed, written as JSON or compared by accident:
///
/// ```compile_fail,E0277
/// println!("{}", weapon_core::secret::Secret::from("t"));
/// ```
///
/// ```compile_fail,E0277
/// serde_json::to_string(&weapon_core::secret::Secret::from("t"));
/// ```
///
/// ```compile_fail,E0369
/// use weapon_core::secret::Secret;
/// let same = Secret::from("t") == Secret::from("t");
/// ```
#[derive(Clone, Default, Deserialize)]
pub struct Secret(String);

/// A token as a caller showed it. It may be a right one, so it is not printed either:
///
/// ```compile_fail,E0277
/// println!("{:?}", weapon_core::secret::Shown::from("t"));
/// ```
///
/// ```compile_fail,E0277
/// serde_json::to_string(&weapon_core::secret::Shown::from("t"));
/// ```
#[derive(Default, Deserialize)]
pub struct Shown(String);

impl Shown {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Secret {
    pub fn is_set(&self) -> bool {
        !self.0.is_empty()
    }

    /// Is this the token? The time does not depend on where the two differ, and an empty token
    /// opens nothing.
    pub fn opens(&self, shown: &Shown) -> bool {
        let pairs = shown.0.bytes().zip(self.0.bytes());
        let differ = pairs.fold(0, |d, (a, b)| d | (a ^ b));
        self.is_set() && shown.0.len() == self.0.len() && std::hint::black_box(differ) == 0
    }

    /// The token itself, for the file and the terminal of its owner.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

/// A configuration can be printed; its tokens then say only whether they are set.
impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(if self.is_set() { "<set>" } else { "<empty>" })
    }
}

impl From<String> for Secret {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<&str> for Secret {
    fn from(text: &str) -> Self {
        Self(text.into())
    }
}

impl From<&str> for Shown {
    fn from(text: &str) -> Self {
        Self(text.into())
    }
}

/// That a caller showed the local token of the server or their own. Only [`Config::knows`] makes one:
///
/// ```compile_fail,E0451
/// let known = weapon_core::secret::Known { who: None };
/// ```
pub struct Known {
    who: Option<Who>,
}

impl Known {
    /// Whose token it was. The local token is nobody's.
    pub fn who(&self) -> Option<Who> {
        self.who.clone()
    }
}

/// The right to run commands in a shell. Only [`Config::shell`] and [`Config::operators_shell`] make
/// one, while exec mode is on:
///
/// ```compile_fail,E0451
/// let shell = weapon_core::secret::Shell { _seen: () };
/// ```
///
/// Without it no command runs:
///
/// ```compile_fail,E0061
/// weapon_core::capability::execute_raw("id", std::path::Path::new("."), &[], &Default::default());
/// ```
pub struct Shell {
    _seen: (),
}

/// Why a caller gets no shell although exec mode is on.
pub const NOT_SHOWN: &str = "invalid or missing exec token";

/// The wrong exec tokens that are answered within [`WINDOW_MS`]. After them the caller waits.
pub const WRONG: usize = 10;
pub const WINDOW_MS: u64 = 60_000;

/// The times of the wrong exec tokens, for all surfaces of a server together.
///
/// A named caller is counted alone, so the wrong tokens of one shut out nobody else who has a name. All who
/// show the local token are one caller. What is asked while a caller has to wait is not compared and not
/// counted, so the wait ends by itself. `lean/Weapon/Tries.lean` proves the bound on a model of this.
#[derive(Debug, Default)]
pub struct Tries(HashMap<Option<String>, VecDeque<u64>>);

/// That too many tokens were wrong, and how long the caller has to wait.
#[derive(Debug, PartialEq, Eq)]
pub struct Wait {
    pub ms: u64,
}

impl fmt::Display for Wait {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let seconds = self.ms.div_ceil(1000);
        write!(f, "too many wrong exec tokens; try again in {seconds} s")
    }
}

impl Tries {
    /// Answer whether a token is right, unless too many were wrong before.
    fn judge(
        &mut self,
        who: Option<String>,
        now_ms: u64,
        right: impl FnOnce() -> bool,
    ) -> Result<bool, Wait> {
        let wrong = self.0.entry(who).or_default();
        wrong.retain(|t| now_ms < t + WINDOW_MS);
        if wrong.len() >= WRONG {
            let ms = wrong[0] + WINDOW_MS - now_ms;
            return Err(Wait { ms });
        }
        let right = right();
        if !right {
            wrong.push_back(now_ms);
        }
        Ok(right)
    }
}

impl Config {
    pub fn knows(&self, shown: &Shown) -> Option<Known> {
        let own = self.local_token.opens(shown);
        let who = self.principals.iter().filter(|p| p.token.opens(shown));
        // Every token is compared, so the time does not tell which one is near.
        let who = who.fold(None, |found, p| found.or(Some(p.who())));
        let who = who.filter(|who| self.in_force(Some(who)).is_ok());
        (own || who.is_some()).then_some(Known { who })
    }

    /// The shell for a caller of a server, who has to show the exec token. Who shows none gets none, and
    /// that is no try.
    pub fn shell(
        &self,
        shown: &Shown,
        who: Option<&Who>,
        tries: &mut Tries,
        now_ms: u64,
    ) -> Result<Option<Shell>, Wait> {
        if shown.is_empty() || !self.exec_allowed() {
            return Ok(None);
        }
        let who = who.map(|who| who.id.clone());
        let right = tries.judge(who, now_ms, || self.exec_token.opens(shown))?;
        Ok(right.then_some(Shell { _seen: () }))
    }

    /// The shell for the command line. Whoever starts it has one already, so no token is asked; the
    /// mode still has to be on.
    pub fn operators_shell(&self) -> Option<Shell> {
        self.exec_allowed().then_some(Shell { _seen: () })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const TOKEN: &str = "exec-token-of-thirty-two-letters";

    /// A configuration whose shell opens to [`TOKEN`].
    pub(crate) fn with_shell() -> Config {
        let mut cfg = Config::default();
        cfg.modes.exec = true;
        cfg.exec_token = TOKEN.into();
        cfg
    }

    #[test]
    fn only_the_whole_token_opens() {
        let opens = |shown: &str, kept: &str| Secret::from(kept).opens(&shown.into());
        assert!(opens("abc", "abc"));
        for (shown, kept) in [
            ("", ""),
            ("a", ""),
            ("", "abc"),
            ("ab", "abc"),
            ("abcd", "abc"),
            ("abd", "abc"),
        ] {
            assert!(!opens(shown, kept), "{shown} {kept}");
        }
    }

    #[test]
    fn a_configuration_tells_no_token() {
        let mut cfg = with_shell();
        cfg.exec_token = "s3cret".into();
        let debug = format!("{cfg:?}");
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(debug.contains("exec_token: <set>") && debug.contains("local_token: <empty>"));
        assert!(!debug.contains("s3cret") && !json.contains("s3cret") && !json.contains("_token"));
    }

    #[test]
    fn the_shell_opens_to_the_right_caller_while_the_mode_is_on() {
        let mut cfg = with_shell();
        cfg.local_token = "l".into();
        let shell = |cfg: &Config, shown: &str| {
            let found = cfg.shell(&shown.into(), None, &mut Tries::default(), 0);
            found.unwrap().is_some()
        };
        assert!(shell(&cfg, TOKEN) && cfg.operators_shell().is_some());
        // One token does not stand for the other.
        assert!(!shell(&cfg, "l") && cfg.knows(&TOKEN.into()).is_none());
        assert!(cfg.knows(&"l".into()).is_some());
        cfg.modes.exec = false;
        assert!(!shell(&cfg, TOKEN) && cfg.operators_shell().is_none());
        cfg.modes.exec = true;
        cfg.exec_token = "short".into();
        assert!(!shell(&cfg, "short") && cfg.operators_shell().is_none());
    }

    #[test]
    fn wrong_tokens_make_their_caller_wait_and_nobody_else() {
        let cfg = with_shell();
        let ann = Who {
            id: "ann".into(),
            kind: weapon_cases::who::Kind::Person,
            acts_for: None,
        };
        let mut tries = Tries::default();
        let mut ask = |shown: &str, who: Option<&Who>, now: u64| {
            let found = cfg.shell(&shown.into(), who, &mut tries, now);
            found.map(|shell| shell.is_some()).map_err(|wait| wait.ms)
        };
        for now in 0..WRONG as u64 {
            assert_eq!(ask("wrong", None, now), Ok(false));
            // Whoever shows nothing does not guess.
            assert_eq!(ask("", None, now), Ok(false));
        }
        // The right one waits too, or the answer would tell which one it is.
        assert_eq!(ask(TOKEN, None, 1000), Err(WINDOW_MS - 1000));
        assert_eq!(ask("wrong", None, 1000), Err(WINDOW_MS - 1000));
        assert_eq!(ask("", None, 1000), Ok(false));
        assert_eq!(ask(TOKEN, Some(&ann), 1000), Ok(true));
        // What was asked meanwhile does not make the wait longer.
        assert_eq!(ask(TOKEN, None, WINDOW_MS - 1), Err(1));
        assert_eq!(ask(TOKEN, None, WINDOW_MS), Ok(true));
        let said = Wait { ms: 1001 }.to_string();
        assert_eq!(said, "too many wrong exec tokens; try again in 2 s");
    }

    /// lean/Check.lean puts the same histories to the model.
    #[test]
    fn the_tries_are_those_of_the_model() {
        let all = include_str!("../../../tests/proof-cases.json");
        let all: serde_json::Value = serde_json::from_str(all).unwrap();
        for case in all["tries"].as_array().unwrap() {
            let asked: Vec<(bool, u64)> = serde_json::from_value(case["in"].clone()).unwrap();
            let (mut tries, mut now) = (Tries::default(), 0);
            let answers = asked.into_iter().map(|(right, later)| {
                now += later;
                match tries.judge(None, now, || right) {
                    Ok(right) => serde_json::json!(right),
                    Err(wait) => serde_json::json!(wait.ms),
                }
            });
            assert_eq!(serde_json::Value::from_iter(answers), case["out"], "{case}");
        }
    }
}
