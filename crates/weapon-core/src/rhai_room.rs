//! Room for the values of a script: the stack for how deep they nest, and what keeps them from nesting
//! deeper than the stack holds. A stack that overflows ends the whole server, not the script.
//!
//! Rhai copies, compares, writes and drops a value inside a value by a function that calls itself. Each
//! level is an entry of a list or of a map, so `script.items` bounds how deep that goes, and
//! [`with_room`] gives the script a thread whose stack holds it. The entries do not show what a function
//! holds: `|| g` keeps `g`, and that may be such a function again, without end. [`kept`] and
//! [`no_bound_function`] let no script keep a function that holds a value, so none is inside another. What
//! nests as deep as a text is long, a text that is read as a script inside another, no script can ask for:
//! the engine has no `eval`, and reads JSON as data.

use std::cell::Cell;
use std::marker::PhantomData;
use std::thread::Builder;

use rhai::{ASTNode, Array, Dynamic, Engine, EvalAltResult, EvalContext, Expr, FnPtr, Map, Stmt};
use rhai::{FnCallExpr, Position, AST};
use serde::de::DeserializeOwned;

use crate::rhai_guards;

type Fallible<T> = Result<T, Box<EvalAltResult>>;

/// The stack of one level in the costliest function, writing a map as a text: 1703 bytes were measured
/// without optimization and 1669 with it. `a_level_takes_no_more_stack_than_reckoned` holds it.
const LEVEL: usize = 4 << 10;
/// Lists and maps are each bounded by `items`, and a value may have both. One call may put such a value
/// into another before it is measured; measuring, copying and dropping that takes half a level at most.
const LEVELS: usize = 2;
/// What everything else needs: twice what the deepest scripts of `the_deepest_script_fits_its_stack` took.
/// Without optimization they fit 8 MiB and not 6, on arm64, on arm64 with coverage and on x86_64 with
/// coverage, all three on macOS.
const REST: usize = 16 << 20;
/// How deep a value may nest that leaves the script. A reader of JSON takes no more either.
const OUT: usize = 128;

thread_local! {
    static ROOM: Cell<Option<usize>> = const { Cell::new(None) };
}

/// That this thread has the stack of a script. Only [`with_room`] makes one, and reading or running a script
/// asks for it, so nothing does either on another thread. That the stack is large enough is no matter of
/// types: tests hold that. Each example that must not compile stands below one that does and differs in one line.
///
/// ```
/// use weapon_core::rhai_room::{with_room, Room};
/// use std::marker::PhantomData;
/// fn reads(_: &Room) {}
/// let there: PhantomData<*const ()> = PhantomData;
/// with_room(100, |room| reads(room)).unwrap();
/// ```
///
/// ```compile_fail,E0451
/// use weapon_core::rhai_room::{with_room, Room};
/// use std::marker::PhantomData;
/// fn reads(_: &Room) {}
/// let there: PhantomData<*const ()> = PhantomData;
/// reads(&Room { items: 100, _here: there });
/// ```
///
/// It is lent for the work only and does not go to another thread:
///
/// ```
/// fn sent(_: impl Send) {}
/// weapon_core::rhai_room::with_room(100, |_| sent(100)).unwrap();
/// ```
///
/// ```compile_fail,E0277
/// fn sent(_: impl Send) {}
/// weapon_core::rhai_room::with_room(100, |room| sent(room)).unwrap();
/// ```
///
/// Without it no reaction is loaded:
///
/// ```no_run
/// use weapon_core::{audit::Audit, reactor::{Limits, Reactor}, rhai_room::Room};
/// fn loads(room: &Room) {
///     Reactor::load(room, "", todo!(), Limits::default(), false, Audit::new("log")).ok();
/// }
/// ```
///
/// ```compile_fail,E0061
/// use weapon_core::{audit::Audit, reactor::{Limits, Reactor}, rhai_room::Room};
/// fn loads(room: &Room) {
///     Reactor::load("", todo!(), Limits::default(), false, Audit::new("log")).ok();
/// }
/// ```
pub struct Room {
    items: usize,
    /// A pointer is for one thread.
    _here: PhantomData<*const ()>,
}

impl Room {
    fn here(items: usize) -> Self {
        let _here = PhantomData;
        Self { items, _here }
    }

    /// The most entries that a value may have here.
    pub(crate) fn items(&self) -> usize {
        self.items
    }
}

/// Do something on a thread whose stack holds a value of so many entries, however it nests, and wait for
/// it. On such a thread already it is done at once. Any other may be too small for the script itself.
pub fn with_room<T: Send>(items: usize, work: impl FnOnce(&Room) -> T + Send) -> Result<T, String> {
    if let Some(held) = ROOM.get().filter(|held| *held >= items) {
        return Ok(work(&Room::here(held)));
    }
    let none = |why: &dyn std::fmt::Display| {
        format!("no stack for values of {items} entries (script.items): {why}")
    };
    let stack = items
        .checked_mul(LEVEL * LEVELS)
        .and_then(|n| n.checked_add(REST));
    let stack = stack.ok_or_else(|| none(&"it is too large"))?;
    let work = || {
        ROOM.set(Some(items));
        work(&Room::here(items))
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

/// Whether a value may leave the script: threads outside it have an ordinary stack.
pub(crate) fn leaves(engine: &Engine, value: &Dynamic) -> Fallible<()> {
    rhai_guards::measure(engine, value)?;
    if nests(value, OUT) {
        return Err(format!("a value that nests more than {OUT} deep stays in the script").into());
    }
    Ok(())
}

/// A value of the script for everything outside it.
pub(crate) fn out<T: DeserializeOwned>(engine: &Engine, value: &Dynamic) -> Fallible<T> {
    leaves(engine, value)?;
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
    script.walk(&mut |path: &[ASTNode]| look(path, &mut found));
    found
}

/// Look at the last node of the path. Answers whether to go on.
fn look(path: &[ASTNode], found: &mut Option<(String, Position)>) -> bool {
    let (above, function, names) = match path {
        // Rhai's walk leaves out what a `break` gives. It is the only node with something inside that it does
        // not go into: `no_place_for_a_function_is_left_out` has them all.
        [.., ASTNode::Stmt(Stmt::BreakLoop(Some(given), ..))] => {
            let mut path = path.to_vec();
            return given.walk(&mut path, &mut |path: &[ASTNode]| look(path, found));
        }
        [above @ .., ASTNode::Expr(function), ASTNode::Stmt(Stmt::Share(names))] => {
            (above, function, names)
        }
        _ => return true,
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
        *found = Some((bound(&name.name), name.pos));
    }
    asked
}

/// Whether Rhai or weapon gives a script a function of this name.
fn is_native(engine: &Engine, name: &str) -> bool {
    let same = |f: rhai::FuncInfo| (f.metadata.name == name).then_some(());
    !engine.collect_fn_metadata(None, same, true).is_empty()
}

fn bound(name: &str) -> String {
    format!(
        "a function that takes `{name}` from around it is written where it is asked, as in \
        `list.map(|x| x + {name})`: kept, or given to a function of the script, it could hold others without \
        end. Such a one takes it as an argument, as in `let f = |x, {name}| x + {name};`"
    )
}

/// A map may name a function of the script `map`, and that one would get the function in a variable.
/// It cannot do anything with it. What the map names has to be a function of the script. One of Rhai would
/// put it into the map: `set` does. So no script has a pointer to one of Rhai. The parser refuses `Fn`, and
/// this one a function of the script whose name is also one of Rhai's: asked with other arguments, Rhai would
/// ask its own.
pub(crate) fn no_bound_function(engine: &mut Engine) {
    let read = |name: &str, _: usize, context: EvalContext| {
        let value = context.scope().get(name);
        let holds = value.and_then(|v| v.read_lock::<FnPtr>().map(|f| f.is_curried()));
        if holds == Some(true) {
            return Err(
                format!("`{name}` is a function that holds values, and is not kept").into(),
            );
        }
        if value.is_none() && is_native(context.engine(), name) {
            return Err(format!(
                "`{name}` is no variable, and a function of that name is not kept, because Rhai has \
                one too: write `|x| {name}(x)`"
            )
            .into());
        }
        Ok(None)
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
                    rhai_guards::guard(&mut engine, &Default::default());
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
        let id = |_: &Room| std::thread::current().id();
        let inside = |room: &Room| {
            let same = with_room(4000, |inner| (id(inner), inner.items()));
            (room.items(), same == Ok((id(room), 5000)))
        };
        assert_eq!(with_room(5000, inside), Ok((5000, true)));
        assert_ne!(with_room(1, id), Ok(std::thread::current().id()));
        for many in [usize::MAX, usize::MAX / LEVEL / LEVELS - REST] {
            let why = with_room(many, |_| ()).unwrap_err();
            assert!(why.contains("(script.items)"), "{why}");
        }
        let panics = std::panic::catch_unwind(|| with_room(5000, |_| panic!("as it was")));
        assert_eq!(panics.unwrap_err().downcast_ref(), Some(&"as it was"));
    }

    /// Wherever a script can write down a function that holds a value, it is found. The first word of what
    /// Rhai shows of a statement is its kind, and each kind that has something inside is here, but for
    /// `FnCall`: only the optimizer makes that one, and it is off.
    #[test]
    fn no_place_for_a_function_is_left_out() {
        let kept_here = "f(|| n)";
        let mut kinds = BTreeSet::new();
        for place in [
            "HERE;",
            "let x = HERE;",
            "const X = HERE;",
            "export let x = HERE;",
            "let x = 0; x = HERE;",
            "let x = 0; x += HERE;",
            "let x = [0]; x[HERE] = 1;",
            "let x = #{}; x.y = HERE;",
            "if HERE {}",
            "if true { HERE; }",
            "if true {} else { HERE; }",
            "if true {} else if HERE {}",
            "switch HERE { _ => 1 }",
            "switch 1 { 1 => HERE }",
            "switch 1 { 1 if HERE => 1 }",
            "switch 1 { 0..3 => HERE }",
            "switch 1 { 0..3 if HERE => 1 }",
            "switch 1 { 1 => 1, _ => HERE }",
            "while HERE {}",
            "while true { HERE; }",
            "loop { HERE; }",
            "do { HERE; } while true",
            "do {} while HERE",
            "do {} until HERE",
            "for i in HERE {}",
            "for i in 0..1 { HERE; }",
            "{ HERE; }",
            "try { HERE; } catch {}",
            "try {} catch { HERE; }",
            "try {} catch (e) { HERE; }",
            "loop { break HERE; }",
            "while true { break HERE; }",
            "loop { break loop { break HERE; }; }",
            "loop { break [1, #{ a: loop { break g(HERE); } }]; }",
            "return HERE;",
            "throw HERE;",
            "import HERE as x;",
            "fn own() { let n = 1; HERE; }",
            "fn own() { let n = 1; loop { break HERE; } }",
            "g(HERE);",
            "1 + g(HERE);",
            "n.g(HERE);",
            "n?.g(HERE);",
            "n.y.g(HERE).z;",
            "`${HERE}`;",
            "[HERE];",
            "#{ a: HERE };",
            "n[HERE];",
            "n[0][HERE];",
            "n in HERE;",
            "-HERE;",
            "(HERE);",
            "true && HERE;",
            "false || HERE;",
            "() ?? HERE;",
            "[1].map(|x| HERE);",
            "[1].map(|x| loop { break HERE; });",
        ] {
            let mut engine = Engine::new();
            engine.set_optimization_level(rhai::OptimizationLevel::None);
            let script = format!("let n = 1; {}", place.replace("HERE", kept_here));
            let read = engine.compile(&script).expect(place);
            read.walk(&mut |path: &[ASTNode]| {
                if let Some(ASTNode::Stmt(one)) = path.last() {
                    let shown = format!("{one:?}");
                    kinds.insert(shown.split(['(', ' ']).next().map(String::from));
                }
                true
            });
            assert!(kept(&read).is_some(), "{place}");
        }
        for kind in [
            "Assignment",
            "Block",
            "BreakLoop",
            "Do",
            "Expr",
            "For",
            "If",
            "Import",
            "Return",
            "Share",
            "Switch",
            "TryCatch",
            "Var",
            "While",
        ] {
            assert!(kinds.contains(&Some(kind.into())), "{kind}: {kinds:?}");
        }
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
