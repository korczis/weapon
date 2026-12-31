//! What a script can call is what `FUNCTIONS` names: the page about Rhai, the editor and the gate of
//! the features read that list, so a function that is registered beside it would be known to nobody.

use weapon_core::rhai_engine::FUNCTIONS;

/// Functions of Rhai itself that the engine puts a guarded one in place of. The reader finds them in
/// the book of Rhai.
const GUARDED: [&str; 29] = [
    "!=",
    "==",
    "all",
    "contains",
    "debug",
    "dedup",
    "drain",
    "filter",
    "find",
    "find_map",
    "for_each",
    "index_of",
    "map",
    "pad",
    "parse_json",
    "reduce",
    "reduce_rev",
    "replace",
    "retain",
    "sleep",
    "some",
    "sort",
    "split",
    "split_rev",
    "to_chars",
    "to_debug",
    "to_json",
    "to_string",
    "zip",
];

/// What a source gives to scripts: the name of each `register_fn`, and any other way whole.
fn registered(source: &str) -> Vec<String> {
    let code = source.split("#[cfg(test)]").next().unwrap_or_default();
    let code = code.lines().filter(|l| !l.trim_start().starts_with("//"));
    let code = code.collect::<Vec<_>>().join("\n");
    let calls = code.split(".register_").skip(1);
    calls
        .map(|call| {
            let name = call.strip_prefix("fn(").map(str::trim_start);
            let name = name.and_then(|n| n.strip_prefix('"')?.split('"').next());
            let whole = call.lines().next().unwrap_or_default();
            name.map_or(format!(".register_{whole}"), String::from)
        })
        .collect()
}

/// The names that neither the list nor `GUARDED` holds.
fn unknown(source: &str) -> Vec<String> {
    let known = |name: &String| {
        FUNCTIONS.iter().any(|f| f.name == *name) || GUARDED.contains(&name.as_str())
    };
    let all = registered(source).into_iter();
    all.filter(|name| !known(name)).collect()
}

#[test]
fn a_script_gets_no_function_that_the_list_does_not_name() {
    let engine = include_str!("../src/rhai_engine.rs");
    let engine = engine.split("#[cfg(test)]").next().unwrap_or_default();
    let source = &format!("{}{engine}", include_str!("../src/rhai_guards.rs"));
    assert_eq!(unknown(source), Vec::<String>::new());
    let all = registered(source);
    let gone = GUARDED.iter().filter(|g| !all.iter().any(|n| n == *g));
    assert_eq!(gone.count(), 0, "a guard that is gone leaves the list");

    // The plant of the review, and its kin.
    let twice = "    engine.register_fn(\"twice\", |n: i64| n * 2);\n";
    assert_eq!(unknown(&format!("{twice}{source}")), ["twice"]);
    let split = twice.replace("(\"", "(\n        \"");
    assert_eq!(unknown(&format!("{split}{source}")), ["twice"]);
    let hidden = "engine.register_fn(NAME, f);\nengine.register_global_module(m);\n";
    assert_eq!(
        unknown(&format!("{hidden}{source}")),
        [".register_fn(NAME, f);", ".register_global_module(m);"]
    );
}
