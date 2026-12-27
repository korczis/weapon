//! weapon against the real algoglyph: its lab compiled to a no-imports WebAssembly module and
//! loaded as a `[[library]]` with the `input`/`run`/`output` convention, then asked in JSON. Pure
//! compute; nothing leaves the machine and the module reaches no file, network or clock.
//!
//! `scripts/neighbours.sh` builds the module from the pinned submodule and names it in
//! `WEAPON_ALGOGLYPH_LAB`; a missing one is an error, never a skip. The test is marked ignored so
//! a plain `cargo test` leaves it out.

use std::path::PathBuf;

use serde_json::json;
use weapon_core::library::{hash, Library, LibraryEntry};

/// Load the real algoglyph lab as a library with the input/run/output convention.
fn algoglyph() -> Library {
    let path = PathBuf::from(
        std::env::var("WEAPON_ALGOGLYPH_LAB")
            .expect("WEAPON_ALGOGLYPH_LAB names algoglyph_lab.wasm; run scripts/neighbours.sh"),
    );
    let bytes = std::fs::read(&path).expect("the lab module is readable");
    let entry: LibraryEntry = toml::from_str(&format!(
        // The lab builds a large registry (every kernel and Rhai package), so it is given more
        // than the default instruction and memory bounds; it still reaches no file, net or clock.
        "name = 'algoglyph'\npath = '{}'\nsha256 = '{}'\n\
         input = 'ag_lab_input'\nrun = 'ag_lab_run'\noutput = 'ag_lab_output'\n\
         fuel = 200000000000\nmemory_mib = 512",
        path.display(),
        hash(&bytes),
    ))
    .unwrap();
    Library::open(&entry).unwrap()
}

#[test]
#[ignore = "needs the neighbours: scripts/neighbours.sh"]
fn algoglyph_lab_answers_through_the_input_run_output_convention() {
    let mut lab = algoglyph();
    // A real capability, invoked by id with its input, proves weapon drives the module end to end
    // through input/run/output. The answer is the envelope algoglyph returns: the output and the
    // capability's own invariant on it.
    let answer = lab
        .call(&json!({
            "op": "invoke",
            "id": "algoglyph.euclid-gcd",
            "input": { "a": 1071, "b": 462 }
        }))
        .unwrap();
    // gcd(1071, 462) = 21, and the capability runs its own check on the answer.
    assert_eq!(
        answer["output"]["gcd"],
        json!(21),
        "the output carries the gcd: {answer}"
    );
    assert_eq!(
        answer["check"],
        json!(true),
        "the capability's own check held: {answer}"
    );
}
