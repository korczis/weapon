//! Tokens, and what showing the right one opens.
//!
//! A [`Secret`] is what weapon keeps, a [`Shown`] what a caller sent. They are compared in one place,
//! [`Secret::opens`], and never with `==`. The right that follows is a value, [`Known`] or [`Shell`]:
//! what needs it asks for the value, so a path that forgot the comparison does not compile.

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

impl Config {
    pub fn knows(&self, shown: &Shown) -> Option<Known> {
        let own = self.local_token.opens(shown);
        let who = self.principals.iter().filter(|p| p.token.opens(shown));
        // Every token is compared, so the time does not tell which one is near.
        let who = who.fold(None, |found, p| found.or(Some(p.who())));
        let who = who.filter(|who| self.in_force(Some(who)).is_ok());
        (own || who.is_some()).then_some(Known { who })
    }

    /// The shell for a caller of a server, who has to show the exec token.
    pub fn shell(&self, shown: &Shown) -> Option<Shell> {
        let open = self.modes.exec && self.exec_token.opens(shown);
        open.then_some(Shell { _seen: () })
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

    /// A configuration whose shell opens to the token `t`.
    pub(crate) fn with_shell() -> Config {
        let mut cfg = Config::default();
        cfg.modes.exec = true;
        cfg.exec_token = "t".into();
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
        assert!(cfg.shell(&"t".into()).is_some() && cfg.operators_shell().is_some());
        // One token does not stand for the other.
        assert!(cfg.shell(&"l".into()).is_none() && cfg.knows(&"t".into()).is_none());
        assert!(cfg.knows(&"l".into()).is_some());
        cfg.modes.exec = false;
        assert!(cfg.shell(&"t".into()).is_none() && cfg.operators_shell().is_none());
    }
}
