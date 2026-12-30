//! weapon-core: finds what can be run under a folder, joins other tools' servers and libraries,
//! and holds the gates every surface passes.
//!
//! The crate is deliberately data-only about the host: discovery reads files,
//! it never executes anything. Execution happens solely through [`capability::execute`]
//! and is gated by the server layer. Nothing here embeds host-specific data, so the
//! published engine stays generic and safe for a public repository.

pub mod audit;
pub mod capability;
pub mod config;
pub mod correlation;
pub mod discovery;
pub mod egress;
pub mod engagement;
pub mod federation;
pub mod findings;
pub mod guard;
pub mod jobs;
pub mod library;
mod memory;
pub mod observation;
pub mod operations;
pub mod plugin;
pub mod plugin_ffi;
pub mod reactor;
pub mod registry;
pub mod remote;
pub mod request;
pub mod rhai_engine;
mod rhai_guards;
pub mod rhai_room;
pub mod scripts;
pub mod secret;
pub mod transport;

pub use capability::{Capability, CapabilityKind, Danger, Invocation, InvokeResult};
pub use config::{Config, Modes, RemoteMcp};
pub use correlation::{correlate, Correlation, Refused, VENDOR_TIME_CAP};
pub use egress::{authorize, Denied, EgressPermit, Ipv4Range, Request, ScopeToken};
pub use observation::{Kind, Observation, Provenance, TimeSpan};
pub use registry::Registry;
