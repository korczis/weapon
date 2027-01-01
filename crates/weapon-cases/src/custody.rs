//! What happened to the material of a case after it was put in, and to what left it.
//!
//! Importing and processing stand in the lines of artifacts and runs already, so they are not entered twice:
//! [`Case::custody`](crate::Case) puts all of them in one order. What happened outside weapon is the word of
//! the one who entered it.

use serde::{Deserialize, Serialize};

use crate::who::Who;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    /// weapon read the bytes again, and they had the hashes that they were put in with.
    Verified,
    /// A working copy was made outside the case.
    Copied,
    /// weapon wrote an export of the case.
    Exported,
    HandedOver,
    ReceiptConfirmed,
    /// The client agreed to another time after which the case is deleted.
    RetentionChanged,
    /// A copy outside the case was destroyed. The case itself keeps what it holds.
    CopyDisposed,
}

impl Act {
    /// What a caller may enter. The others weapon enters itself, when it has done them.
    pub const ENTERED: [Self; 6] = [
        Self::Verified,
        Self::Copied,
        Self::HandedOver,
        Self::ReceiptConfirmed,
        Self::RetentionChanged,
        Self::CopyDisposed,
    ];
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Handling {
    #[serde(default)]
    pub id: String,
    pub act: Act,
    /// The artifacts it was about. None means the whole case.
    #[serde(default)]
    pub artifacts: Vec<String>,
    /// Who did it, as it was written.
    pub by: String,
    /// Who got it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// When it was done, if that was not now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    pub why: String,
    /// The handover that a receipt confirms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    /// The new number of days, for a changed retention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_days: Option<u32>,
}

/// One step of the way of the material, from whichever line it comes.
#[derive(Clone, Debug, Serialize)]
pub struct Step {
    /// The line of the journal, and when weapon wrote it.
    pub line: usize,
    pub entered: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who: Option<Who>,
    /// `received`, `made`, `processed` or an [`Act`].
    pub what: &'static str,
    /// The artifact, the run or the handling.
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handling: Option<Handling>,
}

impl Act {
    pub fn word(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Copied => "copied",
            Self::Exported => "exported",
            Self::HandedOver => "handed_over",
            Self::ReceiptConfirmed => "receipt_confirmed",
            Self::RetentionChanged => "retention_changed",
            Self::CopyDisposed => "copy_disposed",
        }
    }
}
