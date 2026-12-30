//! Room for the values of a script: the stack for how deep they nest, and what keeps them from nesting
//! deeper than the stack holds. A stack that overflows ends the whole server, not the script.
//!
//! Rhai copies, compares, writes and drops a value inside a value by a function that calls itself. Each
//! level is an entry of a list or of a map, so `script.items` bounds how deep that goes, and
//! [`with_room`] gives the script a thread whose stack holds it. The entries do not show what a function
//! holds: `|| g` keeps `g`, and that may be such a function again, without end. [`kept`] and
//! [`no_bound_function`] let no script keep a function that holds a value, so none is inside another.

use std::cell::Cell;
use std::thread::Builder;

use rhai::{ASTNode, Array, Dynamic, Engine, EvalAltResult, EvalContext, Expr, FnPtr, Map, Stmt};
use rhai::{FnCallExpr, Position, AST};

type Fallible<T> = Result<T, Box<EvalAltResult>>;

/// The stack of one level in the costliest function, writing a map as a text: 1703 bytes were measured
/// without optimization and 1669 with it. `a_level_takes_no_more_stack_than_reckoned` holds it.
const LEVEL: usize = 4 << 10;
/// Lists and maps are each bounded by `items`, and a value may have both. One call may put such a value
/// into another before it is measured; measuring, copying and dropping that takes half a level at most.
const LEVELS: usize = 2;
/// What everything else needs, as `the_deepest_script_fits_the_stack_of_a_thread` shows.
const REST: usize = 8 << 20;
/// The entries of a value on a thread without room. It has 2 MiB at least, and this takes half.
const NO_ROOM: usize = (1 << 20) / (LEVEL * LEVELS);
/// How deep a value may nest that leaves the script. A reader of JSON takes no more either.
const OUT: usize = 128;

thread_local! {
    static ROOM: Cell<usize> = const { Cell::new(NO_ROOM) };
}

/// The most entries that a value may have on this thread.
pub(crate) fn room() -> usize {
    ROOM.get()
}

/// Do something on a thread whose stack holds a value of so many entries, however it nests, and wait for
/// it. On such a thread already it is done at once.
pub fn with_room<T: Send>(items: usize, work: impl FnOnce() -> T + Send) -> Result<T, String> {
    if room() >= items {
        return Ok(work());
    }
    let none = |why: &dyn std::fmt::Display| {
        format!("no stack for values of {items} entries (script.items): {why}")
    };
    let stack = items
        .checked_mul(LEVEL * LEVELS)
        .and_then(|n| n.checked_add(REST));
    let stack = stack.ok_or_else(|| none(&"it is too large"))?;
    let work = || {
        ROOM.set(items);
        work()
    };
    std::thread::scope(|all| {
        let thread = Builder::new().name("script".into()).stack_size(stack);
        let done = thread.spawn_scoped(all, work).map_err(|e| none(&e))?.join();
        done.map_err(|panic| std::panic::resume_unwind(panic))
    })
}

fn nests(value: &Dynamic, most: usize) -> bool {
    if let Some(list) = value.read_lock::<Array>() {
        return most == 0 || list.iter().any(|v| nests(v, most - 1));
    }
    let map = value.read_lock::<Map>();
    map.is_some_and(|map| most == 0 || map.values().any(|v| nests(v, most - 1)))
}

/// A value of the script for everything outside it, whose threads have an ordinary stack.
pub(crate) fn out<T: serde::de::DeserializeOwned>(value: &Dynamic) -> Fallible<T> {
    if nests(value, OUT) {
        return Err(format!("a value that nests more than {OUT} deep stays in the script").into());
    }
    rhai::serde::from_dynamic(value)
}

/// The functions that ask another function and do not keep it, and at which argument they take it.
/// `every_function_that_asks_another_is_known` reads them from Rhai.
const ASK: [(&str, usize); 20] = [
    ("all", 1),
    ("dedup", 1),
    ("drain", 1),
    ("filter", 1),
    ("find", 1),
    ("find_map", 1),
    ("for_each", 1),
    ("index_of", 1),
    ("map", 1),
    ("on", 1),
    ("on", 2),
    ("order", 1),
    ("order_by", 1),
    ("reduce", 1),
    ("reduce_rev", 1),
    ("retain", 1),
    ("some", 1),
    ("sort", 1),
    ("sort_by", 1),
    ("zip", 2),
];

/// Whether this call takes the function `asked` for asking it only.
fn asks(call: &FnCallExpr, asked: &Expr, before: usize) -> bool {
    let place = call.args.iter().position(|arg| std::ptr::eq(arg, asked));
    let known = |n| ASK.contains(&(call.name.as_str(), n + before));
    place.is_some_and(known)
}

/// Where a script writes down a function that takes values from around it, and what it would keep, when
/// that is not where the function is asked.
pub(crate) fn kept(script: &AST) -> Option<(String, Position)> {
    let mut found = None;
    script.walk(&mut |path: &[ASTNode]| {
        let [above @ .., ASTNode::Expr(function), ASTNode::Stmt(Stmt::Share(names))] = path else {
            return true;
        };
        let asked = match above.last() {
            Some(ASTNode::Expr(Expr::MethodCall(call, _))) => asks(call, function, 1),
            Some(ASTNode::Expr(Expr::FnCall(call, _)) | ASTNode::Stmt(Stmt::FnCall(call, _))) => {
                asks(call, function, 0)
            }
            _ => false,
        };
        if !asked {
            let (name, _) = &names[0];
            found = Some((bound(&name.name), name.pos));
        }
        asked
    });
    found
}

fn bound(name: &str) -> String {
    format!(
        "a function that takes `{name}` from around it is written where it is asked, as in \
        `list.map(|x| x + {name})`: kept, it could hold others without end"
    )
}

/// A map may name a function of the script `map`, and that one would get the function in a variable.
/// It cannot do anything with it.
pub(crate) fn no_bound_function(engine: &mut Engine) {
    let read = |name: &str, _: usize, context: EvalContext| {
        let value = context.scope().get(name);
        let holds = value.and_then(|v| v.read_lock::<FnPtr>().map(|f| f.is_curried()));
        match holds {
            Some(true) => {
                Err(format!("`{name}` is a function that holds values, and is not kept").into())
            }
            _ => Ok(None),
        }
    };
    // Rhai calls a hook deprecated that may change with a version, and says so itself.
    #[expect(deprecated)]
    engine.on_var(read);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::any::TypeId;
    use std::collections::BTreeSet;

    /// Hardly any stack is left over beside the levels.
    #[test]
    fn a_level_takes_no_more_stack_than_reckoned() {
        const DEEP: usize = 4000;
        type Work = fn(&Dynamic) -> usize;
        let all: [(Work, usize); 5] = [
            (|a| a.to_string().len(), DEEP),
            (|a| format!("{a:?}").len(), DEEP),
            (|a| usize::from(!a.clone().is_unit()), 2 * DEEP),
            (
                |a| usize::from(Engine::new().ensure_data_size_within_limits(a).is_ok()),
                2 * DEEP,
            ),
            (
                |a| {
                    let mut engine = Engine::new();
                    crate::rhai_guards::guard(&mut engine);
                    engine
                        .set_max_string_size(1 << 20)
                        .set_max_array_size(DEEP)
                        .set_max_map_size(DEEP);
                    let mut scope = rhai::Scope::new();
                    scope
                        .push_dynamic("a", a.clone())
                        .push_dynamic("b", a.clone());
                    engine
                        .eval_with_scope::<bool>(&mut scope, "print(a); debug(b); a == b")
                        .unwrap()
                        .into()
                },
                DEEP,
            ),
        ];
        for (work, deep) in all {
            for list in [false, true] {
                let nested = move || {
                    let mut a = Dynamic::from(1_i64);
                    for _ in 0..deep {
                        a = match list {
                            true => vec![a].into(),
                            false => Map::from([("a".into(), a)]).into(),
                        };
                    }
                    work(&a)
                };
                let thread = Builder::new().stack_size(DEEP * LEVEL + (512 << 10));
                assert!(thread.spawn(nested).unwrap().join().unwrap() > 0);
            }
        }
    }

    #[test]
    fn a_thread_has_the_room_that_was_asked_for() {
        assert_eq!(room(), NO_ROOM);
        let inside = || {
            let here = std::thread::current().id();
            let same = with_room(4000, || std::thread::current().id());
            (room(), same == Ok(here))
        };
        assert_eq!(with_room(5000, inside), Ok((5000, true)));
        assert_eq!(room(), NO_ROOM);
        for many in [usize::MAX, usize::MAX / LEVEL / LEVELS - REST] {
            let why = with_room(many, || ()).unwrap_err();
            assert!(why.contains("(script.items)"), "{why}");
        }
        let panics = std::panic::catch_unwind(|| with_room(5000, || panic!("as it was")));
        assert_eq!(panics.unwrap_err().downcast_ref(), Some(&"as it was"));
    }

    /// A function of Rhai that takes another is in the table, or takes it for a look at itself.
    #[test]
    fn every_function_that_asks_another_is_known() {
        let (mut asks, mut other) = (BTreeSet::from([("on", 1), ("on", 2)].map(own)), vec![]);
        let kind =
            |f: rhai::FuncInfo| Some((f.metadata.name.to_string(), f.metadata.param_types.clone()));
        let functions = Engine::new().collect_fn_metadata(None, kind, true);
        for (name, types) in &functions {
            for (place, of) in types.iter().enumerate() {
                if *of == TypeId::of::<FnPtr>() && place > 0 {
                    asks.insert((name.clone(), place));
                }
            }
        }
        for (name, types) in functions {
            for (place, of) in types.iter().enumerate() {
                if *of == TypeId::of::<Dynamic>() && asks.contains(&(name.clone(), place)) {
                    other.push(name.clone());
                }
            }
        }
        assert_eq!(asks, BTreeSet::from(ASK.map(own)));
        // It compares, and keeps nothing.
        other.dedup();
        assert_eq!(other, ["index_of"]);
    }

    fn own((name, place): (&str, usize)) -> (String, usize) {
        (name.into(), place)
    }
}
