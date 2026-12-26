// Try what may fail, and leave a note in the audit log either way.
fn attempt(id) {
    try {
        invoke(id);
        "ran"
    } catch (why) {
        `refused: ${why}`
    }
}

let outcome = attempt("no-such-capability");
log(`careful: ${outcome}`);
outcome
