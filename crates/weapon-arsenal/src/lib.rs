//! The programs weapon runs on this machine by itself, such as nmap, and the gate before them.
//!
//! - [`catalog`]: the programs as data, and the command line each one gets;
//! - [`param`]: what a program takes, each value with its kind;
//! - [`target`]: what they are pointed at;
//! - [`gate`]: who may run what, decided by weapon-core's engagement, modes and audit log;
//! - `git` and `media`: the reads of git and the jobs of ffmpeg, the longest entries of the catalog;
//! - [`surroundings`]: what a program gets from the environment;
//! - [`parse`]: what their output says.
//!
//! This crate starts nothing. `weapon-flow` spends a [`Cleared`] and runs it.

pub mod catalog;
pub mod gate;
mod git;
mod media;
pub mod param;
pub mod parse;
pub mod surroundings;
pub mod target;

pub use catalog::{programs, Described, Mode, Plan, Tool, Wrapped, TOOLS};
pub use gate::{clear, Asked, Cleared, Limits, Run, Values};
pub use param::{Kind, Param};
pub use parse::{Finding, Parser, Reader};
pub use target::Target;
