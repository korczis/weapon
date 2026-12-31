//! Cases: what was handed over, what was made of it, what is said about it and who reviewed that.
//!
//! - [`outcome`]: how a run ended, in words that keep "nothing found" apart from "nobody answered";
//! - [`item`]: the kinds of statements, what each one has to say, and the way of a review;
//! - [`cite`]: where in an artifact a statement has its support, checked against the bytes;
//! - [`journal`]: the file of a case, one line per change, each with the hash of the one before;
//! - [`case`]: the state that the lines add up to;
//! - [`store`]: the folders of the cases;
//! - [`pack`]: the services as data, and what a case still lacks for one;
//! - [`read`]: what is read out of a handed over mail, export or table, without another program;
//! - [`document`]: the readers that are programs, such as ExifTool, and what is made of their answers;
//! - [`report`]: the text for a client and its manifest;
//! - [`redact`]: what is taken out of every text that leaves a case.
//!
//! This crate starts no program and asks nobody. It knows nothing of weapon's modes and of its audit log:
//! `weapon-core` judges a caller before it comes here.

pub mod case;
pub mod cite;
pub mod document;
pub mod item;
pub mod journal;
pub mod outcome;
pub mod pack;
pub mod read;
pub mod redact;
pub mod report;
pub mod store;

pub use case::{Artifact, Case, Entry, Item, Made, Opened, Review, Run};
pub use outcome::Outcome;
pub use store::Cases;
