//! The unsafe plugin boundary: `dlopen` a shared library and read its manifest.
//!
//! This file is the single FFI exemption in the coverage gate (see `scripts/coverage.sh`). What is
//! done with the text lives in `plugin.rs`; this file only calls two C functions. The test
//! `tests/native_plugin.rs` builds a real library and opens it.

use std::ffi::CStr;
use std::os::raw::c_char;
use std::path::Path;

use libloading::{Library, Symbol};

use crate::plugin;

type AbiFn = unsafe extern "C" fn() -> u32;
type ManifestFn = unsafe extern "C" fn() -> *const c_char;

/// Open a library that [`plugin::trusted`] named and return the description it tells. This runs its
/// code. The only caller is a call that was judged, in elevated mode.
pub fn manifest(path: &Path) -> anyhow::Result<String> {
    // SAFETY: the operator placed this library in the configured plugins dir and turned elevated
    // mode on, and the two functions have the types of the contract.
    unsafe {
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
        let manifest: Symbol<ManifestFn> = lib.get(b"weapon_plugin_manifest")?;
        let ptr = manifest();
        if ptr.is_null() {
            anyhow::bail!("plugin {} returned a null manifest", path.display());
        }
        Ok(CStr::from_ptr(ptr).to_string_lossy().into_owned())
    }
}
