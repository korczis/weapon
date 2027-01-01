//! weapon-core: finds what can be run under a folder, joins other tools' servers and libraries,
//! and holds the gates every surface passes.
//!
//! The crate is deliberately data-only about the host: discovery reads files,
//! it never executes anything. Execution happens through [`registry::Program::run`], whose value only
//! [`registry::Registry::judge`] hands out, and in [`program`], which starts a joined server that the
//! configuration names. Nothing here embeds host-specific data, so the published engine stays generic
//! and safe for a public repository.

pub mod audit;
pub mod capability;
pub mod cases;
pub mod catalogue;
pub mod chain;
pub mod chase;
pub mod config;
pub mod correlation;
#[cfg(test)]
mod danger_cases;
pub mod definition;
pub mod discovery;
pub mod document;
pub mod egress;
pub mod engagement;
pub mod evidence;
pub mod federation;
pub mod findings;
pub mod grammar;
pub mod guard;
mod images;
pub mod jobs;
pub mod just_words;
pub mod justfile;
pub mod library;
pub mod lookup;
pub mod manifest;
pub mod observation;
pub mod operations;
pub mod plugin;
#[allow(unsafe_code)] // the one file that may, see `[lints.rust]` in Cargo.toml
pub mod plugin_ffi;
#[cfg(unix)]
pub mod program;
#[cfg(not(unix))]
#[path = "no_program.rs"]
pub mod program;
pub mod providers;
pub mod reactor;
pub mod registry;
pub mod remote;
pub mod request;
pub mod rhai_engine;
mod rhai_guards;
pub mod risk;
mod running;
pub mod says;
pub mod scripts;
pub mod secret;
pub mod shell;
pub mod signs;
pub mod trace;
pub mod transport;

pub use capability::{Capability, CapabilityKind, Danger, Invocation, InvokeResult};
pub use config::{Config, Modes, RemoteMcp};
pub use correlation::{correlate, Correlation, Refused, VENDOR_TIME_CAP};
pub use egress::{authorize, Denied, EgressPermit, Ipv4Range, Request, ScopeToken};
pub use observation::{Kind, Observation, Provenance, TimeSpan};
pub use registry::Registry;
pub use weapon_cases::Who;
