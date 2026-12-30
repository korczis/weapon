// Try what may fail, and leave a note in the audit log either way.
fn attempt(id) {
    try {
        invoke(id);
        return "ran";
    } catch (why) {
        return `refused: ${why}`;
    }
}

let outcome = attempt("no-such-capability");
log(`careful: ${outcome}`);
print(outcome);
outcome
