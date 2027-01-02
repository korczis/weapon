//! Who worked on a case, as weapon verified it, beside the names that people only write.
//!
//! The one who showed a token of their own is a [`Who`]. A name typed into `by` stays what it is, a claim.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Person,
    /// A program that acts for nobody in particular, such as a scheduled import.
    Service,
    /// A program that acts for a person, such as an assistant.
    Agent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Who {
    pub id: String,
    pub kind: Kind,
    /// The person an agent acts for.
    #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
    pub acts_for: Option<String>,
}

impl Who {
    /// The person who answers for the work. Nobody does for a service.
    pub fn person(&self) -> Option<&str> {
        match self.kind {
            Kind::Person => Some(&self.id),
            Kind::Agent => self.acts_for.as_deref(),
            Kind::Service => None,
        }
    }
}

/// The door something came through, such as `cli` or `http`, and who came, if they showed who they are.
#[derive(Clone, Copy, Debug)]
pub struct By<'a> {
    pub door: &'a str,
    pub who: Option<&'a Who>,
    /// Whether a script that somebody started speaks here, and not they themselves.
    pub script: bool,
}

/// The doors at which a person stands.
pub const DOORS: [&str; 2] = ["cli", "http"];

impl By<'_> {
    /// Whether a person who showed a token of their own does this by hand.
    pub fn is_a_person(&self) -> bool {
        let person = self.who.is_some_and(|who| who.kind == Kind::Person);
        person && !self.script && DOORS.contains(&self.door)
    }
}

impl<'a> From<&'a str> for By<'a> {
    fn from(door: &'a str) -> Self {
        Self {
            door,
            who: None,
            script: false,
        }
    }
}

/// Who reviewed, compared with who wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Eyes {
    /// Two verified persons.
    Two,
    /// One verified person did both, also when an agent of theirs did one of it.
    Same,
    /// At least one of them did not show who they are, so nobody can tell.
    Unknown,
}

pub fn eyes(wrote: Option<&Who>, reviewed: Option<&Who>) -> Eyes {
    match (wrote.and_then(Who::person), reviewed.and_then(Who::person)) {
        (Some(a), Some(b)) if a == b => Eyes::Same,
        (Some(_), Some(_)) => Eyes::Two,
        _ => Eyes::Unknown,
    }
}
