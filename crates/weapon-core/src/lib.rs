//! weapon-core: discover every capability under a local dev tree and model it
//! as a typed, re-exposable surface.
//!
//! The crate is deliberately data-only about the host: discovery reads files,
//! it never executes anything. Execution happens solely through [`capability::execute`]
//! and is gated by the server layer. Nothing here embeds host-specific data, so the
//! published engine stays generic and safe for a public repository.

pub mod audit;
pub mod capability;
pub mod config;
pub mod discovery;
pub mod federation;
pub mod guard;
pub mod masscan;
pub mod plugin;
pub mod plugin_ffi;
pub mod reactor;
pub mod registry;
pub mod remote;
pub mod rhai_engine;

pub use capability::{Capability, CapabilityKind, Danger, InvokeResult, Invocation};
pub use config::{Config, Modes, RemoteMcp};
pub use registry::Registry;
