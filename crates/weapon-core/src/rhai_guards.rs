//! Functions of Rhai that weapon puts its own in place of, because no bound reached into them.
//!
//! Rhai measures a value when a call has given it back. That is too late for a call that makes a
//! large one from small ones: `replace` asked for a terabyte in one go, and the memory of the server
//! was gone before anything was measured. The same holds for a call that asks a function of the
//! script about each entry and gathers what it says, or lets it change the entry through `this`.
//! These here know the size first, or measure after each entry.
//!
//! Comparing is here for its time. Rhai copies all that is left of both values at each level, and what it
//! looks for in a list at each entry: one `a == b` took minutes, and no bound looks into one call. Writing a value as a text is here for the
//! same reason: Rhai copies the text of the inside once more at each level.
//!
//! A function of the script that holds a value is refused wherever a value is measured. The parser lets no
//! script keep one, and the two do not depend on each other: what such a function holds is not counted,
//! and may be such a function again.
//!
//! `no_function_of_rhai_is_unjudged` in `rhai_engine.rs` holds a list of all the others.

use rhai::{Array, Blob, Dynamic, Engine, EvalAltResult, FnPtr, ImmutableString, Map};
use rhai::{NativeCallContext as Context, Position};

use crate::rhai_engine::{Ended, Why};

type Fallible<T> = Result<T, Box<EvalAltResult>>;
type List<'a> = &'a mut Array;

/// What a value holds, with everything inside it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Held {
    text: usize,
    /// Entries of lists, and bytes of blobs.
    items: usize,
    fields: usize,
    /// Whether a function that holds a value is in it.
    bound: bool,
}

impl Held {
    fn of(value: &Dynamic) -> Self {
        let mut all = Self::default();
        if let Some(text) = value.read_lock::<ImmutableString>() {
            all.text = text.len();
        } else if let Some(list) = value.read_lock::<Array>() {
            all.items = list.len();
            list.iter().for_each(|v| all.add(Self::of(v)));
        } else if let Some(map) = value.read_lock::<Map>() {
            all.fields = map.len();
            for (name, v) in map.iter() {
                all.text += name.len();
                all.add(Self::of(v));
            }
        } else if let Some(bytes) = value.read_lock::<Blob>() {
            all.items = bytes.len();
        } else if let Some(function) = value.read_lock::<FnPtr>() {
            all.bound = function.is_curried();
        }
        all
    }

    fn add(&mut self, more: Self) {
        self.text = self.text.saturating_add(more.text);
        self.items = self.items.saturating_add(more.items);
        self.fields = self.fields.saturating_add(more.fields);
        self.bound |= more.bound;
    }

    fn times(self, n: usize) -> Self {
        Self {
            text: self.text.saturating_mul(n),
            items: self.items.saturating_mul(n),
            fields: self.fields.saturating_mul(n),
            bound: self.bound,
        }
    }

    /// What `self` has more than `before`.
    fn over(self, before: Self) -> Self {
        Self {
            text: self.text.saturating_sub(before.text),
            items: self.items.saturating_sub(before.items),
            fields: self.fields.saturating_sub(before.fields),
            bound: self.bound,
        }
    }

    fn within(self, engine: &Engine) -> Fallible<()> {
        if self.bound {
            return Err("a function that holds values is not kept, written or given away".into());
        }
        let fits = self.fits(engine.max_string_size(), engine.max_array_size());
        fits.then_some(()).ok_or_else(too_large)
    }

    /// Lists and maps have the same bound, each its own.
    fn fits(self, text: usize, items: usize) -> bool {
        !self.bound && self.text <= text && self.items <= items && self.fields <= items
    }
}

/// Measure a value before all of it is written anew in one step. Rhai does not count the names in a map.
pub(crate) fn measure(engine: &Engine, value: &Dynamic) -> Fallible<()> {
    Held::of(value).within(engine)
}

pub(crate) fn fits(value: &Dynamic, text: usize, items: usize) -> bool {
    Held::of(value).fits(text, items)
}

fn too_large() -> Box<EvalAltResult> {
    EvalAltResult::ErrorDataTooLarge("Size of a value".into(), Position::NONE).into()
}

fn within(text: usize, ctx: &Context) -> Fallible<()> {
    let text = Held {
        text,
        ..Held::default()
    };
    text.within(ctx.engine())
}

fn number(n: usize) -> Dynamic {
    i64::try_from(n).unwrap_or(i64::MAX).into()
}

fn says(answer: Dynamic) -> bool {
    answer.as_bool().unwrap_or(false)
}

/// Asks a function of the script about one entry after another, and keeps count of what that made.
struct Asking<'a> {
    name: &'static str,
    ctx: &'a Context<'a>,
    asked: &'a FnPtr,
    made: Held,
}

impl<'a> Asking<'a> {
    fn new(name: &'static str, ctx: &'a Context<'a>, asked: &'a FnPtr) -> Self {
        let made = Held::default();
        Self {
            name,
            ctx,
            asked,
            made,
        }
    }

    /// The entry is `this`, or the argument at `place` where the function takes one more.
    fn ask<const N: usize, const E: usize>(
        &mut self,
        entry: &mut Dynamic,
        args: [Dynamic; N],
        extras: [Dynamic; E],
        place: Option<usize>,
    ) -> Fallible<Dynamic> {
        let before = Held::of(entry);
        let (ctx, this) = (self.ctx, Some(&mut *entry));
        let call = self.asked;
        let said = call.call_raw_with_extra_args(self.name, ctx, this, args, extras, place)?;
        self.count(Held::of(entry).over(before))?;
        Ok(said)
    }

    fn at(&mut self, entry: &mut Dynamic, index: usize) -> Fallible<Dynamic> {
        self.ask(entry, [], [number(index)], Some(0))
    }

    fn field(&mut self, name: &str, value: &mut Dynamic) -> Fallible<Dynamic> {
        self.ask(value, [name.into()], [], Some(1))
    }

    fn count(&mut self, more: Held) -> Fallible<()> {
        self.made.add(more);
        self.made.within(self.ctx.engine())
    }

    /// Count a value that is kept as an entry of the answer.
    fn keep(&mut self, value: Dynamic) -> Fallible<Dynamic> {
        self.count(Held::of(&value))?;
        Ok(value)
    }
}

/// Where a search starts: a negative place counts from the end.
fn from(len: usize, start: i64) -> usize {
    let far = usize::try_from(start.unsigned_abs()).unwrap_or(usize::MAX);
    match start < 0 {
        true => len.saturating_sub(far),
        false => far.min(len),
    }
}

/// The first entry about which the function says yes.
fn first(
    name: &'static str,
    ctx: &Context,
    list: &mut Array,
    asked: &FnPtr,
    start: i64,
) -> Fallible<Option<usize>> {
    let (mut asking, start) = (Asking::new(name, ctx, asked), from(list.len(), start));
    for (i, entry) in list.iter_mut().enumerate().skip(start) {
        if says(asking.at(entry, i)?) {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

fn index_of(ctx: &Context, mut list: Array, asked: &FnPtr, start: i64) -> Fallible<i64> {
    let found = first("index_of", ctx, &mut list, asked, start)?;
    Ok(found.map_or(-1, |i| i as i64))
}

fn find(ctx: &Context, mut list: Array, asked: &FnPtr, start: i64) -> Fallible<Dynamic> {
    let found = first("find", ctx, &mut list, asked, start)?;
    Ok(found.map_or(Dynamic::UNIT, |i| list.swap_remove(i)))
}

fn find_map(ctx: &Context, mut list: Array, asked: &FnPtr, start: i64) -> Fallible<Dynamic> {
    let mut asking = Asking::new("find_map", ctx, asked);
    let start = from(list.len(), start);
    for (i, entry) in list.iter_mut().enumerate().skip(start) {
        let said = asking.at(entry, i)?;
        if !said.is_unit() {
            return Ok(said);
        }
    }
    Ok(Dynamic::UNIT)
}

/// Whether two values are the same, looking at each part of them once. A list and something else are not:
/// Rhai would look through the whole list before it says so, and that for each entry it is compared with.
fn same(ctx: &Context, a: &mut Dynamic, b: &mut Dynamic) -> Fallible<bool> {
    if let (Some(mut a), Some(mut b)) = (a.write_lock::<Array>(), b.write_lock::<Array>()) {
        return same_lists(ctx, &mut a, &mut b);
    }
    if let (Some(mut a), Some(mut b)) = (a.write_lock::<Map>(), b.write_lock::<Map>()) {
        return same_maps(ctx, &mut a, &mut b);
    }
    if a.is_array() != b.is_array() || a.is_map() != b.is_map() {
        return Ok(false);
    }
    let alike = a.type_id() == b.type_id();
    match ctx.call_native_fn_raw("==", true, &mut [a, b]) {
        Err(why) if !alike && unknown(&why, "==") => Ok(false),
        told => told.map(says),
    }
}

fn same_lists(ctx: &Context, a: &mut Array, b: &mut Array) -> Fallible<bool> {
    let mut same = a.len() == b.len();
    let mut pairs = a.iter_mut().zip(b.iter_mut());
    while let (true, Some((a, b))) = (same, pairs.next()) {
        same = self::same(ctx, a, b)?;
    }
    Ok(same)
}

fn same_maps(ctx: &Context, a: &mut Map, b: &mut Map) -> Fallible<bool> {
    let mut same = a.len() == b.len() && a.keys().eq(b.keys());
    let mut pairs = a.values_mut().zip(b.values_mut());
    while let (true, Some((a, b))) = (same, pairs.next()) {
        same = self::same(ctx, a, b)?;
    }
    Ok(same)
}

/// Add to a text what still fits its bound.
fn put(ctx: &Context, into: &mut String, more: &str) -> Fallible<()> {
    within(into.len().saturating_add(more.len()), ctx)?;
    into.push_str(more);
    Ok(())
}

/// Write a value into one text, as Rhai writes what is inside another.
fn write(ctx: &Context, value: &mut Dynamic, into: &mut String) -> Fallible<()> {
    if let Some(mut list) = value.write_lock::<Array>() {
        return write_list(ctx, &mut list, into);
    }
    if let Some(mut map) = value.write_lock::<Map>() {
        return write_map(ctx, &mut map, into);
    }
    measure(ctx.engine(), value)?;
    let told = ctx.call_native_fn_raw("to_debug", true, &mut [value])?;
    put(ctx, into, &told.into_immutable_string().unwrap_or_default())
}

fn write_list(ctx: &Context, list: &mut Array, into: &mut String) -> Fallible<()> {
    put(ctx, into, "[")?;
    for (i, entry) in list.iter_mut().enumerate() {
        put(ctx, into, if i > 0 { ", " } else { "" })?;
        write(ctx, entry, into)?;
    }
    put(ctx, into, "]")
}

fn write_map(ctx: &Context, map: &mut Map, into: &mut String) -> Fallible<()> {
    put(ctx, into, "#{")?;
    for (i, (name, value)) in map.iter_mut().enumerate() {
        put(ctx, into, if i > 0 { ", " } else { "" })?;
        put(ctx, into, &format!("{name:?}: "))?;
        write(ctx, value, into)?;
    }
    put(ctx, into, "}")
}

/// The place of a value in a list.
fn place(ctx: &Context, mut list: Array, mut value: Dynamic, start: i64) -> Fallible<i64> {
    let start = from(list.len(), start);
    for (i, entry) in list.iter_mut().enumerate().skip(start) {
        if same(ctx, entry, &mut value)? {
            return Ok(i as i64);
        }
    }
    Ok(-1)
}

/// Whether there is no function of this name.
fn unknown(why: &EvalAltResult, name: &str) -> bool {
    matches!(why.unwrap_inner(), EvalAltResult::ErrorFunctionNotFound(told, _) if told.starts_with(name))
}

fn all(ctx: &Context, mut list: Array, asked: &FnPtr) -> Fallible<bool> {
    let mut asking = Asking::new("all", ctx, asked);
    for (i, entry) in list.iter_mut().enumerate() {
        if !says(asking.at(entry, i)?) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// What the function makes of one entry and what it made of those before.
fn reduce(
    name: &'static str,
    ctx: &Context,
    list: Array,
    back: bool,
    asked: &FnPtr,
    initial: Dynamic,
) -> Fallible<Dynamic> {
    let (mut asking, mut made) = (Asking::new(name, ctx, asked), initial);
    let mut entries: Vec<_> = list.into_iter().enumerate().collect();
    if back {
        entries.reverse();
    }
    for (i, mut entry) in entries {
        made = asking.ask(&mut entry, [made], [number(i)], Some(1))?;
    }
    Ok(made)
}

/// The entries about which the function says yes, and the others.
fn part(name: &'static str, ctx: &Context, list: Array, asked: &FnPtr) -> Fallible<(Array, Array)> {
    let (mut asking, mut yes, mut no) = (Asking::new(name, ctx, asked), Array::new(), Array::new());
    for (i, mut entry) in list.into_iter().enumerate() {
        match says(asking.at(&mut entry, i)?) {
            true => yes.push(entry),
            false => no.push(entry),
        }
    }
    Ok((yes, no))
}

fn part_map(name: &'static str, ctx: &Context, map: Map, asked: &FnPtr) -> Fallible<(Map, Map)> {
    let (mut asking, mut yes, mut no) = (Asking::new(name, ctx, asked), Map::new(), Map::new());
    for (key, mut value) in map {
        match says(asking.field(&key, &mut value)?) {
            true => yes.insert(key, value),
            false => no.insert(key, value),
        };
    }
    Ok((yes, no))
}

/// Rhai's own never ends when there is nothing to pad with.
fn pad(ctx: &Context, text: &mut ImmutableString, len: i64, with: &str) -> Fallible<()> {
    let wanted = usize::try_from(len).unwrap_or(0);
    within(wanted, ctx)?;
    let missing = wanted.saturating_sub(text.chars().count());
    *text += with.chars().cycle().take(missing).collect::<String>();
    within(text.len(), ctx)
}

fn replace(ctx: &Context, text: &mut ImmutableString, old: &str, new: &str) -> Fallible<()> {
    if text.is_empty() {
        return Ok(());
    }
    let found = text.matches(old).count();
    let kept = text.len() - found * old.len();
    within(kept.saturating_add(found.saturating_mul(new.len())), ctx)?;
    *text = text.replace(old, new).into();
    Ok(())
}

/// The parts of a text. Rhai made all of them before it counted: a megabyte in letters took eighty.
fn few<T: Into<Dynamic>>(ctx: &Context, parts: impl Iterator<Item = T>) -> Fallible<Array> {
    let most = ctx.engine().max_array_size();
    let made: Array = parts.take(most.saturating_add(1)).map(Into::into).collect();
    let held = Held {
        items: made.len(),
        ..Held::default()
    };
    held.within(ctx.engine()).map(|()| made)
}

fn split(ctx: &Context, text: &str, by: &str, most: i64, back: bool) -> Fallible<Array> {
    let most = usize::try_from(most).unwrap_or(0).max(1);
    match back {
        _ if text.is_empty() => Ok(vec![text.into()]),
        true => few(ctx, text.rsplitn(most, by)),
        false => few(ctx, text.splitn(most, by)),
    }
}

/// Put weapon's own in place of the functions that no bound reaches into. One that Rhai lets a
/// script call on a constant takes a copy of the list, because a function that may change it is
/// refused there. One that takes entries out works on a copy as well, so a list is whole when the
/// function of the script fails. `ended` says so when a text could not be written whole.
pub(crate) fn guard(engine: &mut Engine, ended: &Ended) {
    text(engine);
    splits(engine);
    lists(engine);
    by_name(engine);
    maps(engine);
    compares(engine);
    writes(engine, ended);
}

fn list_text(ctx: &Context, mut list: Array) -> Fallible<String> {
    let mut text = String::new();
    write_list(ctx, &mut list, &mut text)?;
    Ok(text)
}

fn map_text(ctx: &Context, mut map: Map) -> Fallible<String> {
    let mut text = String::new();
    write_map(ctx, &mut map, &mut text)?;
    Ok(text)
}

/// Where Rhai puts a value into another text, as in `\`${a}\`` or `"" + a`, it takes a `to_string` that failed
/// for none, and writes the whole value itself. So this one never fails: it answers nothing and says in
/// `ended` that the script ends, which every step asks.
fn never_fails(ended: &Ended, text: Fallible<String>) -> String {
    text.unwrap_or_else(|_| {
        ended.set(ended.get().or(Some(Why::Size)));
        String::new()
    })
}

fn writes(engine: &mut Engine, ended: &Ended) {
    let at = ended.clone();
    let list = move |c: Context, l: Array| never_fails(&at, list_text(&c, l));
    let at = ended.clone();
    let map = move |c: Context, m: Map| never_fails(&at, map_text(&c, m));
    engine.register_fn("to_string", list.clone());
    engine.register_fn("to_debug", list);
    engine.register_fn("to_string", map.clone());
    engine.register_fn("to_debug", map);
    engine.register_fn("print", |c: Context, l: Array| list_text(&c, l));
    engine.register_fn("debug", |c: Context, l: Array| list_text(&c, l));
    engine.register_fn("print", |c: Context, m: Map| map_text(&c, m));
    engine.register_fn("debug", |c: Context, m: Map| map_text(&c, m));
}

fn compares(engine: &mut Engine) {
    engine.register_fn("==", |c: Context, mut a: Array, mut b: Array| {
        same_lists(&c, &mut a, &mut b)
    });
    engine.register_fn("!=", |c: Context, mut a: Array, mut b: Array| {
        same_lists(&c, &mut a, &mut b).map(|same| !same)
    });
    engine.register_fn("==", |c: Context, mut a: Map, mut b: Map| {
        same_maps(&c, &mut a, &mut b)
    });
    engine.register_fn("!=", |c: Context, mut a: Map, mut b: Map| {
        same_maps(&c, &mut a, &mut b).map(|same| !same)
    });
    engine.register_fn("contains", |c: Context, l: Array, v: Dynamic| {
        place(&c, l, v, 0).map(|at| at >= 0)
    });
    engine.register_fn("index_of", |c: Context, l: Array, v: Dynamic| {
        place(&c, l, v, 0)
    });
    engine.register_fn(
        "index_of",
        |c: Context, l: Array, v: Dynamic, start: i64| place(&c, l, v, start),
    );
}

fn text(engine: &mut Engine) {
    type Text<'a> = &'a mut ImmutableString;
    engine.register_fn("pad", |c: Context, t: Text, n: i64, with: &str| {
        pad(&c, t, n, with)
    });
    engine.register_fn("replace", |c: Context, t: Text, old: &str, new: &str| {
        replace(&c, t, old, new)
    });
    engine.register_fn("replace", |c: Context, t: Text, old: &str, new: char| {
        replace(&c, t, old, new.encode_utf8(&mut [0; 4]))
    });
    engine.register_fn("replace", |c: Context, t: Text, old: char, new: &str| {
        replace(&c, t, old.encode_utf8(&mut [0; 4]), new)
    });
    engine.register_fn("replace", |c: Context, t: Text, old: char, new: char| {
        let (mut from, mut to) = ([0; 4], [0; 4]);
        replace(&c, t, old.encode_utf8(&mut from), new.encode_utf8(&mut to))
    });
}

/// A function of the script is given itself, and not its name: a name may be that of a function of Rhai.
fn by_name(engine: &mut Engine) {
    const WHY: &str =
        "a function is given itself and not its name: write `|x| f(x)` in place of `\"f\"`";
    let one = |_: Array, _: &str| Fallible::<()>::Err(WHY.into());
    let two = |_: Array, _: &str, _: Dynamic| Fallible::<()>::Err(WHY.into());
    engine.register_fn("map", one);
    engine.register_fn("filter", one);
    engine.register_fn("drain", one);
    engine.register_fn("retain", one);
    engine.register_fn("some", one);
    engine.register_fn("all", one);
    engine.register_fn("sort", one);
    engine.register_fn("dedup", one);
    engine.register_fn("reduce", one);
    engine.register_fn("reduce_rev", one);
    engine.register_fn("reduce", two);
    engine.register_fn("reduce_rev", two);
}

fn splits(engine: &mut Engine) {
    engine.register_fn("split", |c: Context, t: &str, by: &str| {
        split(&c, t, by, i64::MAX, false)
    });
    engine.register_fn("split", |c: Context, t: &str, by: &str, n: i64| {
        split(&c, t, by, n, false)
    });
    engine.register_fn("split", |c: Context, t: &str, by: char| {
        split(&c, t, by.encode_utf8(&mut [0; 4]), i64::MAX, false)
    });
    engine.register_fn("split", |c: Context, t: &str, by: char, n: i64| {
        split(&c, t, by.encode_utf8(&mut [0; 4]), n, false)
    });
    engine.register_fn("split_rev", |c: Context, t: &str, by: &str| {
        split(&c, t, by, i64::MAX, true)
    });
    engine.register_fn("split_rev", |c: Context, t: &str, by: &str, n: i64| {
        split(&c, t, by, n, true)
    });
    engine.register_fn("split_rev", |c: Context, t: &str, by: char| {
        split(&c, t, by.encode_utf8(&mut [0; 4]), i64::MAX, true)
    });
    engine.register_fn("split_rev", |c: Context, t: &str, by: char, n: i64| {
        split(&c, t, by.encode_utf8(&mut [0; 4]), n, true)
    });
    engine.register_fn("split", |c: Context, t: &str| match t.is_empty() {
        true => Ok(vec![t.into()]),
        false => few(&c, t.split_whitespace()),
    });
    engine.register_fn("to_chars", |c: Context, t: &str| few(&c, t.chars()));
}

/// The functions that take one of the script and ask it about each entry.
fn asking(engine: &mut Engine) {
    engine.register_fn("map", |c: Context, mut l: Array, f: FnPtr| {
        let mut asking = Asking::new("map", &c, &f);
        let entries = l.iter_mut().enumerate();
        let made = entries.map(|(i, entry)| {
            let made = asking.at(entry, i)?;
            asking.keep(made)
        });
        made.collect::<Fallible<Array>>()
    });
    engine.register_fn("filter", |c: Context, l: Array, f: FnPtr| {
        part("filter", &c, l, &f).map(|(yes, _)| yes)
    });
    engine.register_fn("drain", |c: Context, l: List, f: FnPtr| {
        let (yes, no) = part("drain", &c, l.clone(), &f)?;
        *l = no;
        Fallible::Ok(yes)
    });
    engine.register_fn("retain", |c: Context, l: List, f: FnPtr| {
        let (yes, no) = part("retain", &c, l.clone(), &f)?;
        *l = yes;
        Fallible::Ok(no)
    });
    engine.register_fn("some", |c: Context, mut l: Array, f: FnPtr| {
        first("some", &c, &mut l, &f, 0).map(|found| found.is_some())
    });
    engine.register_fn("all", |c: Context, l: Array, f: FnPtr| all(&c, l, &f));
    engine.register_fn("reduce", |c: Context, l: Array, f: FnPtr| {
        reduce("reduce", &c, l, false, &f, Dynamic::UNIT)
    });
    engine.register_fn("reduce", |c: Context, l: Array, f: FnPtr, v: Dynamic| {
        reduce("reduce", &c, l, false, &f, v)
    });
    engine.register_fn("reduce_rev", |c: Context, l: Array, f: FnPtr| {
        reduce("reduce_rev", &c, l, true, &f, Dynamic::UNIT)
    });
    engine.register_fn(
        "reduce_rev",
        |c: Context, l: Array, f: FnPtr, v: Dynamic| reduce("reduce_rev", &c, l, true, &f, v),
    );
}

fn lists(engine: &mut Engine) {
    // The sum that Rhai's own compares with the bound went round past the largest number.
    engine.register_fn("pad", |c: Context, l: List, n: i64, with: Dynamic| {
        let wanted = usize::try_from(n).unwrap_or(0);
        let missing = wanted.saturating_sub(l.len());
        let mut all = Held::of(&with);
        all.items = all.items.saturating_add(1);
        all.times(missing).within(c.engine())?;
        l.extend(std::iter::repeat_n(with, missing));
        Fallible::Ok(())
    });
    engine.register_fn("zip", |c: Context, l: Array, other: Array, f: FnPtr| {
        let mut asking = Asking::new("zip", &c, &f);
        let pairs = l.into_iter().zip(other).enumerate();
        let made = pairs.map(|(i, (a, b))| {
            let made = f.call_raw_with_extra_args("zip", &c, None, [a, b], [number(i)], None)?;
            asking.keep(made)
        });
        made.collect::<Fallible<Array>>()
    });
    engine.register_fn("for_each", |c: Context, l: List, f: FnPtr| {
        let mut asking = Asking::new("for_each", &c, &f);
        let mut entries = l.iter_mut().enumerate();
        entries.try_for_each(|(i, entry)| asking.ask(entry, [], [number(i)], None).map(drop))
    });
    engine.register_fn("index_of", |c: Context, l: Array, f: FnPtr| {
        index_of(&c, l, &f, 0)
    });
    engine.register_fn("index_of", |c: Context, l: Array, f: FnPtr, start: i64| {
        index_of(&c, l, &f, start)
    });
    // Rhai takes the text for the name of a function first.
    engine.register_fn("index_of", |c: Context, l: Array, text: &str| {
        place(&c, l, text.into(), 0)
    });
    engine.register_fn(
        "index_of",
        |c: Context, l: Array, text: &str, start: i64| place(&c, l, text.into(), start),
    );
    engine.register_fn("find", |c: Context, l: Array, f: FnPtr| find(&c, l, &f, 0));
    engine.register_fn("find", |c: Context, l: Array, f: FnPtr, start: i64| {
        find(&c, l, &f, start)
    });
    engine.register_fn("find_map", |c: Context, l: Array, f: FnPtr| {
        find_map(&c, l, &f, 0)
    });
    engine.register_fn("find_map", |c: Context, l: Array, f: FnPtr, start: i64| {
        find_map(&c, l, &f, start)
    });
    asking(engine);
}

fn maps(engine: &mut Engine) {
    engine.register_fn("map", |c: Context, m: Map, f: FnPtr| {
        let mut asking = Asking::new("map", &c, &f);
        let made = m.into_iter().map(|(name, mut value)| {
            let made = asking.field(&name, &mut value)?;
            Ok((name, asking.keep(made)?))
        });
        made.collect::<Fallible<Map>>()
    });
    engine.register_fn("filter", |c: Context, m: Map, f: FnPtr| {
        part_map("filter", &c, m, &f).map(|(yes, _)| yes)
    });
    engine.register_fn("drain", |c: Context, m: &mut Map, f: FnPtr| {
        let (yes, no) = part_map("drain", &c, m.clone(), &f)?;
        *m = no;
        Fallible::Ok(yes)
    });
    engine.register_fn("retain", |c: Context, m: &mut Map, f: FnPtr| {
        let (yes, no) = part_map("retain", &c, m.clone(), &f)?;
        *m = yes;
        Fallible::Ok(no)
    });
}
