//! The programs weapon runs on this machine by itself, such as nmap, and the gate before them.
//!
//! - [`catalog`]: the programs as data, and the command line each one gets;
//! - [`target`]: what they are pointed at;
//! - [`gate`]: who may run what, decided by weapon-core's engagement, modes and audit log;
//! - [`surroundings`]: what a program gets from the environment;
//! - [`parse`]: what their output says.
//!
//! This crate starts nothing. `weapon-flow` spends a [`Cleared`] and runs it.

pub mod catalog;
pub mod gate;
pub mod parse;
pub mod surroundings;
pub mod target;

pub use catalog::{programs, Mode, Plan, Tool, TOOLS};
pub use gate::{clear, Asked, Cleared, Limits, Run};
pub use parse::{Finding, Parser};
pub use target::Target;
