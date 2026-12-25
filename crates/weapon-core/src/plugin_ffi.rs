//! The unsafe plugin boundary: `dlopen` a shared library and read its manifest.
//!
//! This file is the single FFI exemption in the coverage gate (see
//! `scripts/coverage.sh`): loading a real `.so`/`.dll`/`.dylib` cannot be
//! exercised in a pure unit test without shipping a compiled fixture per target.
//! All manifest parsing and validation lives in `plugin.rs`, which is fully
//! tested; this file only calls two C functions and delegates.

use std::ffi::CStr;
use std::os::raw::c_char;
use std::path::Path;

use libloading::{Library, Symbol};

use crate::capability::Capability;
use crate::plugin::{self, is_plugin_file};

type AbiFn = unsafe extern "C" fn() -> u32;
type ManifestFn = unsafe extern "C" fn() -> *const c_char;

/// Load one plugin and return the capabilities it declares.
///
/// # Safety
/// Loads and executes native code from `path`. Only load plugins you trust.
pub unsafe fn load_plugin(path: &Path) -> anyhow::Result<Vec<Capability>> {
    let lib = Library::new(path)?;
    let abi: Symbol<AbiFn> = lib.get(b"weapon_plugin_abi_version")?;
    let version = abi();
    if !plugin::abi_ok(version) {
        anyhow::bail!(
            "plugin {} reports ABI {version}, weapon speaks {}",
            path.display(),
            plugin::ABI_VERSION
        );
    }
    let manifest_fn: Symbol<ManifestFn> = lib.get(b"weapon_plugin_manifest")?;
    let ptr = manifest_fn();
    if ptr.is_null() {
        anyhow::bail!("plugin {} returned a null manifest", path.display());
    }
    let json = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    plugin::parse_manifest(&json, path)
}

/// Load every plugin in `dir`. A plugin that fails to load is logged and
/// skipped, never fatal.
pub fn load_dir(dir: &Path) -> Vec<Capability> {
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return out,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_plugin_file(&path) {
            continue;
        }
        // SAFETY: the operator placed this library in the configured plugins dir.
        match unsafe { load_plugin(&path) } {
            Ok(caps) => out.extend(caps),
            Err(e) => tracing::warn!(plugin = %path.display(), error = %e, "plugin load failed"),
        }
    }
    out
}
