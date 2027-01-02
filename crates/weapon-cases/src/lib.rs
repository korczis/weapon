//! Cases: what was handed over, what was made of it, what is said about it and who reviewed that.
//!
//! - [`outcome`]: how a run ended, in words that keep "nothing found" apart from "nobody answered";
//! - [`item`]: the kinds of statements, what each one has to say, and the way of a review;
//! - [`cite`]: where in an artifact a statement has its support, checked against the bytes;
//! - [`who`]: who worked on it, as weapon verified it;
//! - [`journal`]: the file of a case, one line per change, each with the hash of the one before;
//! - [`measure`]: a measure on a managed device, who permits it and what is known of it;
//! - [`case`]: the state that the lines add up to;
//! - [`custody`]: what happened to the material, from its import to a confirmed receipt;
//! - [`export`]: a folder that can be verified without weapon;
//! - [`store`]: the folders of the cases;
//! - [`pack`]: the services as data, and what a case still lacks for one;
//! - [`intake`]: what is too large to be held: files copied in and out while they are hashed;
//! - [`acquisition`]: how an image, an export, a snapshot or a recording came to be, as somebody states it;
//! - [`image`]: what a program said of an image, and what that says of its content;
//! - [`recording`]: what a stored packet recording covers and what it lost;
//! - [`read`]: what is read out of a handed over mail, export or table, without another program;
//! - [`document`]: the readers that are programs, such as ExifTool, and what is made of their answers;
//! - [`report`]: the text for a client and its manifest;
//! - [`redact`]: what is taken out of every text that leaves a case.
//!
//! This crate starts no program and asks nobody. It knows nothing of weapon's modes and of its audit log:
//! `weapon-core` judges a caller before it comes here.

pub mod acquisition;
pub mod case;
pub mod cite;
pub mod custody;
pub mod document;
pub mod export;
pub mod image;
pub mod intake;
pub mod item;
pub mod journal;
pub mod measure;
pub mod outcome;
pub mod pack;
pub mod read;
pub mod recording;
pub mod redact;
pub mod report;
pub mod store;
pub mod who;

pub use case::{Artifact, Case, Entry, Item, Made, Opened, Review, Run};
pub use custody::{Act, Handling, Step};
pub use export::Signed;
pub use outcome::Outcome;
pub use store::Cases;
pub use who::{By, Who};
