//! Libraries of other projects, loaded while weapon runs and asked in JSON.
//!
//! A library is one WebAssembly module. It must import nothing, so it reaches no file, no
//! network and no clock: it can only answer. Which file, which hash and which functions is
//! configuration, so adding one needs no build of weapon, and its licence stays its own.
//!
//! The way in is the one of waveglass's `native/json`: `alloc(length)` gives a place, the
//! caller writes UTF-8 there and calls the entry with place and length, and the entry answers
//! the place of a length (u32, little endian) followed by JSON.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use wasmi::{Engine, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder, TypedFunc};

/// The longest answer that is read.
const MAX_ANSWER: usize = 16 * 1024 * 1024;
/// The most entries of its table of functions. The table is outside `memory_mib`.
const MAX_TABLE: usize = 100_000;

/// One `[[library]]` of the configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryEntry {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The module's file.
    pub path: PathBuf,
    /// Its SHA-256 in hexadecimal. Another file under the same name is not loaded.
    pub sha256: String,
    /// The `entry`/`alloc`/`free` convention (waveglass's `native/json`): `alloc(length)` gives a
    /// place, the caller writes there and calls `entry(place, length)`, which answers the place of
    /// a length (u32, little endian) then JSON; `free` takes a place back.
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub alloc: Option<String>,
    #[serde(default)]
    pub free: Option<String>,
    /// The `input`/`run`/`output` convention (algoglyph's lab): `input(length)` gives a place for
    /// the question, `run(length)` answers the length of the output, and `output()` gives the
    /// place of that many JSON bytes. The module owns its buffers; nothing is freed.
    #[serde(default)]
    pub input: Option<String>,
    #[serde(default)]
    pub run: Option<String>,
    #[serde(default)]
    pub output: Option<String>,
    /// What is asked first, once, for a library that has to be set up.
    #[serde(default)]
    pub begin: Option<Value>,
    /// Instructions one question may cost.
    #[serde(default = "fuel")]
    pub fuel: u64,
    /// The most memory it may hold, in MiB.
    #[serde(default = "memory_mib")]
    pub memory_mib: usize,
    /// The most questions of one call. Each has its own `fuel`, so this bounds what a call may cost.
    #[serde(default = "questions")]
    pub questions: usize,
}

fn fuel() -> u64 {
    2_000_000_000
}
fn memory_mib() -> usize {
    256
}
fn questions() -> usize {
    1000
}

/// Which calling convention a module's exports follow. An entry names one set or the other.
pub(crate) enum Convention {
    /// waveglass's `native/json`: `alloc`, `entry`, `free`.
    Entry {
        alloc: String,
        entry: String,
        free: String,
    },
    /// algoglyph's lab: `input`, `run`, `output`.
    Run {
        input: String,
        run: String,
        output: String,
    },
}

impl LibraryEntry {
    /// The one convention this entry names. Both sets, neither, or a set given only in part is an
    /// error: a module is asked one way, and the configuration has to be unambiguous.
    pub(crate) fn convention(&self) -> Result<Convention, String> {
        let first = [&self.entry, &self.alloc, &self.free];
        let second = [&self.input, &self.run, &self.output];
        let named = |set: &[&Option<String>; 3]| set.iter().filter(|x| x.is_some()).count();
        match (named(&first), named(&second)) {
            (0, 0) => Err("names no exports; give entry/alloc/free or input/run/output".into()),
            (a, b) if a > 0 && b > 0 => {
                Err("names both an entry/alloc/free and an input/run/output set; give one".into())
            }
            (3, 0) => Ok(Convention::Entry {
                alloc: self.alloc.clone().unwrap(),
                entry: self.entry.clone().unwrap(),
                free: self.free.clone().unwrap(),
            }),
            (0, 3) => Ok(Convention::Run {
                input: self.input.clone().unwrap(),
                run: self.run.clone().unwrap(),
                output: self.output.clone().unwrap(),
            }),
            (_, 0) => Err("names only part of entry/alloc/free; give all three".into()),
            // All that is left: no entry/alloc/free part, one or two of input/run/output.
            _ => Err("names only part of input/run/output; give all three".into()),
        }
    }
}

impl LibraryEntry {
    /// Whether the file is there with the content that the configuration names. Nothing is loaded, and
    /// the reason names no path.
    pub(crate) fn there(&self) -> Result<(), &'static str> {
        let bytes = std::fs::read(&self.path).map_err(|_| "its file cannot be read")?;
        match hash(&bytes).eq_ignore_ascii_case(&self.sha256) {
            true => Ok(()),
            false => Err("its file is not the one whose hash the configuration names"),
        }
    }
}

/// The module's exports, by the convention its configuration names.
#[derive(Clone, Copy)]
enum Abi {
    Entry {
        alloc: TypedFunc<u32, u32>,
        free: TypedFunc<(u32, u32), ()>,
        ask: TypedFunc<(u32, u32), u32>,
    },
    Run {
        input: TypedFunc<u32, u32>,
        run: TypedFunc<u32, u32>,
        output: TypedFunc<(), u32>,
    },
}

/// A loaded library with its memory: what it was told stays until it is dropped.
pub struct Library {
    store: Store<StoreLimits>,
    memory: Memory,
    abi: Abi,
    entry: LibraryEntry,
    broken: bool,
}

fn told(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The SHA-256 of a file, as `[[library]]` wants it.
pub fn hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

impl Library {
    pub fn open(entry: &LibraryEntry) -> Result<Self, String> {
        let bytes = std::fs::read(&entry.path)
            .map_err(|e| format!("{}: {}: {e}", entry.name, entry.path.display()))?;
        Self::load(entry, &bytes).map_err(|e| format!("{}: {e}", entry.name))
    }

    fn load(entry: &LibraryEntry, bytes: &[u8]) -> Result<Self, String> {
        let convention = entry.convention()?;
        let found = hash(bytes);
        if !found.eq_ignore_ascii_case(&entry.sha256) {
            return Err(format!(
                "the file is {found}, the configuration names another"
            ));
        }
        let mut config = wasmi::Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes).map_err(told)?;
        if let Some(import) = module.imports().next() {
            let (from, name) = (import.module(), import.name());
            return Err(format!(
                "it asks for `{from}.{name}`; a library may ask for nothing"
            ));
        }
        let limits = StoreLimitsBuilder::new()
            .memory_size(entry.memory_mib.saturating_mul(1024 * 1024))
            .memories(1)
            .tables(1)
            .table_elements(MAX_TABLE)
            .instances(1)
            .build();
        let mut store = Store::new(&engine, limits);
        store.limiter(|limits| limits);
        store.set_fuel(entry.fuel).map_err(told)?;
        let instance = Linker::new(&engine)
            .instantiate_and_start(&mut store, &module)
            .map_err(told)?;
        let memory = instance
            .get_memory(&store, "memory")
            .ok_or("it has no memory")?;
        let abi = match convention {
            Convention::Entry { alloc, entry, free } => Abi::Entry {
                alloc: instance.get_typed_func(&store, &alloc).map_err(told)?,
                free: instance.get_typed_func(&store, &free).map_err(told)?,
                ask: instance.get_typed_func(&store, &entry).map_err(told)?,
            },
            Convention::Run { input, run, output } => Abi::Run {
                input: instance.get_typed_func(&store, &input).map_err(told)?,
                run: instance.get_typed_func(&store, &run).map_err(told)?,
                output: instance.get_typed_func(&store, &output).map_err(told)?,
            },
        };
        let mut library = Self {
            abi,
            memory,
            store,
            entry: entry.clone(),
            broken: false,
        };
        if let Some(begin) = &entry.begin {
            library.answer(begin)?;
        }
        Ok(library)
    }

    /// Ask once. A library that failed inside a question is in an unknown state and is not
    /// asked again: open it anew.
    pub fn call(&mut self, question: &Value) -> Result<Value, String> {
        self.answer(question)
            .map_err(|e| format!("{}: {e}", self.entry.name))
    }

    fn answer(&mut self, question: &Value) -> Result<Value, String> {
        if self.broken {
            return Err("it failed before and has to be opened again".into());
        }
        self.broken = true;
        let question = question.to_string();
        let length = u32::try_from(question.len()).map_err(told)?;
        let answer = self.run(question.as_bytes(), length).map_err(told)?;
        self.broken = false;
        let value: Value = serde_json::from_slice(&answer).map_err(told)?;
        // Each calling convention carries its own answer envelope.
        match self.abi {
            Abi::Entry { .. } => Self::entry_envelope(value),
            Abi::Run { .. } => Self::run_envelope(value),
        }
    }

    /// The entry/alloc/free envelope (waveglass): a bare payload, `{ok: <payload>}`, or an
    /// `{error: {message?}}` that is turned into the error string.
    fn entry_envelope(value: Value) -> Result<Value, String> {
        match value.get("error") {
            Some(error) => Err(error["message"]
                .as_str()
                .map_or_else(|| error.to_string(), String::from)),
            None => Ok(value.get("ok").cloned().unwrap_or(value)),
        }
    }

    /// The input/run/output envelope (algoglyph's lab): `{ok: true, result: <payload>}` on
    /// success, `{ok: false, error: {code, reason}}` on failure, which becomes `"code: reason"`.
    fn run_envelope(value: Value) -> Result<Value, String> {
        if value.get("ok") == Some(&Value::Bool(true)) {
            return Ok(value.get("result").cloned().unwrap_or(value));
        }
        let error = value.get("error").cloned().unwrap_or_else(|| value.clone());
        let code = error.get("code").and_then(Value::as_str);
        let reason = error.get("reason").and_then(Value::as_str);
        Err(match (code, reason) {
            (Some(c), Some(r)) => format!("{c}: {r}"),
            (Some(c), None) => c.to_owned(),
            (None, Some(r)) => r.to_owned(),
            (None, None) => error.to_string(),
        })
    }

    fn run(&mut self, question: &[u8], length: u32) -> Result<Vec<u8>, wasmi::Error> {
        self.store.set_fuel(self.entry.fuel)?;
        let too_long = |size: u32| -> Result<(), wasmi::Error> {
            if size as usize > MAX_ANSWER {
                return Err(wasmi::Error::new(format!(
                    "an answer of {size} bytes is too long"
                )));
            }
            Ok(())
        };
        match self.abi {
            Abi::Entry { alloc, free, ask } => {
                let place = alloc.call(&mut self.store, length)?;
                self.memory
                    .write(&mut self.store, place as usize, question)?;
                let answer = ask.call(&mut self.store, (place, length))?;
                free.call(&mut self.store, (place, length))?;
                let mut head = [0; 4];
                self.memory.read(&self.store, answer as usize, &mut head)?;
                let size = u32::from_le_bytes(head);
                too_long(size)?;
                let mut text = vec![0; size as usize];
                self.memory
                    .read(&self.store, answer as usize + 4, &mut text)?;
                free.call(&mut self.store, (answer, size + 4))?;
                Ok(text)
            }
            Abi::Run { input, run, output } => {
                let place = input.call(&mut self.store, length)?;
                self.memory
                    .write(&mut self.store, place as usize, question)?;
                let size = run.call(&mut self.store, length)?;
                too_long(size)?;
                let answer = output.call(&mut self.store, ())?;
                let mut text = vec![0; size as usize];
                self.memory.read(&self.store, answer as usize, &mut text)?;
                Ok(text)
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    /// A module in the binary format: `alloc` answers 1024, `free` does nothing, `ask` runs
    /// `body`. Memory starts with `data` at 0.
    pub(crate) fn module(body: &[u8], data: &[u8], import: bool) -> Vec<u8> {
        fn section(id: u8, items: &[Vec<u8>]) -> Vec<u8> {
            let mut inner = leb(items.len());
            inner.extend(items.concat());
            [vec![id], leb(inner.len()), inner].concat()
        }
        /// A length in one byte: everything here is shorter than 128.
        fn leb(n: usize) -> Vec<u8> {
            vec![u8::try_from(n).ok().filter(|n| *n < 0x80).unwrap()]
        }
        let name = |text: &str| [leb(text.len()), text.as_bytes().to_vec()].concat();
        let code = |body: &[u8]| [leb(body.len() + 2), vec![0], body.to_vec(), vec![0x0b]].concat();
        let (i32t, first) = (0x7f, u8::from(import));
        let mut out = b"\0asm\x01\0\0\0".to_vec();
        out.extend(section(
            1,
            &[
                vec![0x60, 1, i32t, 1, i32t],
                vec![0x60, 2, i32t, i32t, 0],
                vec![0x60, 2, i32t, i32t, 1, i32t],
            ],
        ));
        if import {
            out.extend(section(
                2,
                &[[name("env"), name("socket"), vec![0, 0]].concat()],
            ));
        }
        out.extend(section(3, &[vec![0], vec![1], vec![2]]));
        out.extend(section(5, &[vec![0, 1]]));
        out.extend(section(
            7,
            &[
                [name("memory"), vec![2, 0]].concat(),
                [name("wg_alloc"), vec![0, first]].concat(),
                [name("wg_free"), vec![0, first + 1]].concat(),
                [name("ask"), vec![0, first + 2]].concat(),
            ],
        ));
        // i32.const 1024
        out.extend(section(
            10,
            &[code(&[0x41, 0x80, 0x08]), code(&[]), code(body)],
        ));
        out.extend(section(
            11,
            &[[vec![0, 0x41, 0, 0x0b], leb(data.len()), data.to_vec()].concat()],
        ));
        out
    }

    pub(crate) fn answers(text: &str) -> Vec<u8> {
        [&(text.len() as u32).to_le_bytes(), text.as_bytes()].concat()
    }

    pub(crate) fn entry(bytes: &[u8]) -> LibraryEntry {
        let text = format!(
            "name = 'l'\npath = 'l.wasm'\nentry = 'ask'\nalloc = 'wg_alloc'\nfree = 'wg_free'\nsha256 = '{}'",
            hash(bytes)
        );
        toml::from_str(&text).unwrap()
    }

    /// A module for the input/run/output convention: `input` returns 1024 (where the question is
    /// written, out of the way), `run` returns the answer length, `output` returns 0 (the answer
    /// lives in a data segment at offset 0). The answer must be shorter than 64 bytes.
    pub(crate) fn run_module(answer: &[u8]) -> Vec<u8> {
        assert!(
            answer.len() < 64,
            "the test answer fits a one-byte constant"
        );
        fn leb(n: usize) -> Vec<u8> {
            vec![u8::try_from(n).ok().filter(|n| *n < 0x80).unwrap()]
        }
        fn section(id: u8, items: &[Vec<u8>]) -> Vec<u8> {
            let mut inner = leb(items.len());
            inner.extend(items.concat());
            [vec![id], leb(inner.len()), inner].concat()
        }
        let name = |text: &str| [leb(text.len()), text.as_bytes().to_vec()].concat();
        let code = |body: &[u8]| [leb(body.len() + 2), vec![0], body.to_vec(), vec![0x0b]].concat();
        let i32t = 0x7f;
        let mut out = b"\0asm\x01\0\0\0".to_vec();
        // types: 0 = (i32) -> i32 (input, run); 1 = () -> i32 (output)
        out.extend(section(
            1,
            &[vec![0x60, 1, i32t, 1, i32t], vec![0x60, 0, 1, i32t]],
        ));
        out.extend(section(3, &[vec![0], vec![0], vec![1]]));
        out.extend(section(5, &[vec![0, 1]]));
        out.extend(section(
            7,
            &[
                [name("memory"), vec![2, 0]].concat(),
                [name("input"), vec![0, 0]].concat(),
                [name("run"), vec![0, 1]].concat(),
                [name("output"), vec![0, 2]].concat(),
            ],
        ));
        out.extend(section(
            10,
            &[
                code(&[0x41, 0x80, 0x08]),         // input: i32.const 1024
                code(&[0x41, answer.len() as u8]), // run: i32.const <len>
                code(&[0x41, 0]),                  // output: i32.const 0
            ],
        ));
        out.extend(section(
            11,
            &[[vec![0, 0x41, 0, 0x0b], leb(answer.len()), answer.to_vec()].concat()],
        ));
        out
    }

    pub(crate) fn run_entry(bytes: &[u8]) -> LibraryEntry {
        let text = format!(
            "name = 'l'\npath = 'l.wasm'\ninput = 'input'\nrun = 'run'\noutput = 'output'\nsha256 = '{}'",
            hash(bytes)
        );
        toml::from_str(&text).unwrap()
    }

    /// `ask` answers what stands at 0.
    pub(crate) const FROM_ZERO: [u8; 2] = [0x41, 0];

    fn told(text: &str) -> Result<Value, String> {
        let bytes = module(&FROM_ZERO, &answers(text), false);
        Library::load(&entry(&bytes), &bytes)?.call(&json!({}))
    }

    #[test]
    fn it_answers_a_value_or_its_own_error() {
        assert_eq!(told(r#"{"ok":7}"#).unwrap(), 7);
        assert_eq!(told(r#"{"a":1}"#).unwrap(), json!({ "a": 1 }));
        assert_eq!(told(r#"{"error":{"message":"no"}}"#).unwrap_err(), "l: no");
        assert_eq!(told(r#"{"error":3}"#).unwrap_err(), "l: 3");
        assert!(told("{").unwrap_err().contains("EOF"));
    }

    #[test]
    fn what_is_not_pinned_or_wants_more_is_not_loaded() {
        let bytes = module(&FROM_ZERO, &answers("{}"), false);
        let refused =
            |entry: &LibraryEntry, bytes: &[u8]| Library::load(entry, bytes).err().unwrap();
        let other = module(&FROM_ZERO, &answers("[]"), false);
        assert!(refused(&entry(&bytes), &other).contains("names another"));
        let reaching = module(&FROM_ZERO, &answers("{}"), true);
        assert!(refused(&entry(&reaching), &reaching).contains("`env.socket`"));
        assert!(!refused(&entry(b"no module"), b"no module").is_empty());
        for set in [
            (|e: &mut LibraryEntry| e.entry = Some("nothing".into())) as fn(&mut LibraryEntry),
            |e| e.alloc = Some("nothing".into()),
            |e| e.free = Some("nothing".into()),
            |e| e.memory_mib = 0,
        ] {
            let mut wrong = entry(&bytes);
            set(&mut wrong);
            assert!(!refused(&wrong, &bytes).is_empty());
        }
        let bare = b"\0asm\x01\0\0\0";
        assert!(refused(&entry(bare), bare).contains("no memory"));
        // Memory taken past `memory_mib`: a table of 268 million entries, then two memories.
        let table = b"\0asm\x01\0\0\0\x04\x08\x01\x70\0\x80\x80\x80\x80\x01";
        let twice = b"\0asm\x01\0\0\0\x05\x05\x02\0\x01\0\x01";
        for greedy in [&table[..], &twice[..]] {
            let why = refused(&entry(greedy), greedy);
            assert!(why.contains("limit") || why.contains("many"), "{why}");
        }
        assert!(Library::open(&entry(&bytes))
            .err()
            .unwrap()
            .contains("l.wasm"));
    }

    #[test]
    fn one_that_fails_inside_is_not_asked_again() {
        // A loop without end, a trap, an answer outside its memory, one that is too long.
        let endless: &[u8] = &[0x03, 0x40, 0x0c, 0, 0x0b, 0x41, 0];
        let long = (MAX_ANSWER as u32 + 1).to_le_bytes();
        for (body, data) in [
            (endless, &b"\0\0\0\0"[..]),
            (&[0x00, 0x41, 0], b"\0\0\0\0"),
            (&[0x41, 0x7f], b"\0\0\0\0"),
            (&FROM_ZERO, &long),
        ] {
            let bytes = module(body, data, false);
            let mut slow = entry(&bytes);
            slow.fuel = 100_000;
            let mut library = Library::load(&slow, &bytes).unwrap();
            assert!(library.call(&json!({})).is_err());
            assert!(library
                .call(&json!({}))
                .unwrap_err()
                .contains("opened again"));
        }
    }

    #[test]
    fn it_is_set_up_once_from_the_configuration() {
        let bytes = module(
            &FROM_ZERO,
            &answers(r#"{"error":{"message":"bad bands"}}"#),
            false,
        );
        let mut set_up = entry(&bytes);
        set_up.begin = Some(json!({ "op": "begin" }));
        assert_eq!(Library::load(&set_up, &bytes).err().unwrap(), "bad bands");
    }

    #[test]
    fn it_is_read_from_the_file_the_configuration_names() {
        let bytes = module(&FROM_ZERO, &answers(r#"{"ok":7}"#), false);
        let mut named = entry(&bytes);
        named.path = std::env::temp_dir().join(format!("weapon-{}.wasm", std::process::id()));
        std::fs::write(&named.path, &bytes).unwrap();
        let answer = Library::open(&named).unwrap().call(&json!({}));
        std::fs::write(&named.path, b"changed").unwrap();
        let changed = Library::open(&named).err().unwrap();
        std::fs::remove_file(&named.path).unwrap();
        assert_eq!(answer.unwrap(), 7);
        assert!(changed.starts_with("l: the file is"), "{changed}");
        assert!(Library::open(&named).err().unwrap().contains(".wasm: "));
    }

    #[test]
    fn a_library_names_exactly_one_calling_convention() {
        let bytes = module(&FROM_ZERO, &answers("{}"), false);
        let load = |e: &LibraryEntry| Library::load(e, &bytes).err().unwrap();

        // Both conventions at once.
        let mut both = entry(&bytes);
        both.input = Some("ag_lab_input".into());
        both.run = Some("ag_lab_run".into());
        both.output = Some("ag_lab_output".into());
        let why = load(&both);
        assert!(why.contains("both"), "{why}");

        // Neither convention.
        let mut neither = entry(&bytes);
        neither.entry = None;
        neither.alloc = None;
        neither.free = None;
        let why = load(&neither);
        assert!(why.contains("no exports"), "{why}");

        // The entry/alloc/free set, given only in part.
        let mut part_entry = entry(&bytes);
        part_entry.alloc = None;
        let why = load(&part_entry);
        assert!(why.contains("only part of entry"), "{why}");

        // The input/run/output set, given only in part.
        let mut part_run = entry(&bytes);
        part_run.entry = None;
        part_run.alloc = None;
        part_run.free = None;
        part_run.input = Some("ag_lab_input".into());
        let why = load(&part_run);
        assert!(why.contains("only part of input"), "{why}");

        // A whole input/run/output set reaches its named exports: absent in this module, so it is
        // refused for the missing export, not for the convention.
        let mut run = entry(&bytes);
        run.entry = None;
        run.alloc = None;
        run.free = None;
        run.input = Some("ag_lab_input".into());
        run.run = Some("ag_lab_run".into());
        run.output = Some("ag_lab_output".into());
        let why = load(&run);
        assert!(!why.contains("part of") && !why.contains("both"), "{why}");
    }

    #[test]
    fn each_convention_reads_its_own_answer_envelope() {
        // Entry (waveglass): a bare payload, {ok: payload}, and {error}.
        assert_eq!(
            Library::entry_envelope(json!({ "ok": { "v": 1 } })).unwrap(),
            json!({ "v": 1 })
        );
        assert_eq!(
            Library::entry_envelope(json!({ "v": 2 })).unwrap(),
            json!({ "v": 2 })
        );
        assert_eq!(
            Library::entry_envelope(json!({ "error": { "message": "boom" } })).unwrap_err(),
            "boom"
        );

        // Run (algoglyph's lab): {ok:true, result} is the result, {ok:false, error:{code,reason}}
        // is "code: reason".
        assert_eq!(
            Library::run_envelope(json!({ "ok": true, "result": { "output": { "gcd": 21 } } }))
                .unwrap(),
            json!({ "output": { "gcd": 21 } })
        );
        assert_eq!(
            Library::run_envelope(
                json!({ "ok": false, "error": { "code": "invalid_input", "reason": "out_of_range" } })
            )
            .unwrap_err(),
            "invalid_input: out_of_range"
        );
        // An error with only a code, or only a reason, uses whichever it has.
        assert_eq!(
            Library::run_envelope(json!({ "ok": false, "error": { "code": "unknown" } }))
                .unwrap_err(),
            "unknown"
        );
        assert_eq!(
            Library::run_envelope(json!({ "ok": false, "error": { "reason": "halted" } }))
                .unwrap_err(),
            "halted"
        );
        // A Run answer that is not ok and names no error is still an error, never a false success.
        assert!(Library::run_envelope(json!({ "ok": false })).is_err());
    }

    #[test]
    fn the_run_convention_drives_input_run_output() {
        // A real (synthetic) input/run/output module, loaded and asked: covers the Run transport.
        let ok = run_module(br#"{"ok":true,"result":{"v":7}}"#);
        let mut lib = Library::load(&run_entry(&ok), &ok).unwrap();
        assert_eq!(lib.call(&json!({})).unwrap(), json!({ "v": 7 }));

        let bad = run_module(br#"{"ok":false,"error":{"code":"c","reason":"r"}}"#);
        let mut lib = Library::load(&run_entry(&bad), &bad).unwrap();
        assert_eq!(lib.call(&json!({})).unwrap_err(), "l: c: r");
    }

    /// The lab of the site answers these cases by its model, `library` in site/static/assets/labs.js.
    #[test]
    fn the_lab_of_the_site_answers_as_a_library_does() {
        let all: Value =
            serde_json::from_str(include_str!("../../../tests/lab-vectors.json")).unwrap();
        let refusals = [
            ("names no exports", "nothing"),
            ("names both", "both"),
            ("names only part", "part"),
            ("names another", "changed"),
            ("may ask for nothing", "imports"),
        ];
        for case in all["library"].as_array().unwrap() {
            let asked = &case["in"];
            let named = |key: &str, export: &str| (asked[key] == true).then(|| export.to_string());
            let answer = asked["answer"].as_str().unwrap();
            let bytes = if asked["input"] == true {
                run_module(answer.as_bytes())
            } else {
                module(&FROM_ZERO, &answers(answer), asked["imports"] != "")
            };
            let mut entry = entry(&bytes);
            entry.entry = named("entry", "ask");
            entry.alloc = named("alloc", "wg_alloc");
            entry.free = named("free", "wg_free");
            entry.input = named("input", "input");
            entry.run = named("run", "run");
            entry.output = named("output", "output");
            if asked["changed"] == true {
                entry.sha256 = hash(b"another file");
            }
            let said = match Library::load(&entry, &bytes) {
                Err(why) => {
                    let known = refusals.iter().find(|(text, _)| why.contains(text));
                    json!({ "refused": known.expect(&why).1 })
                }
                Ok(mut library) => match library.call(&json!({})) {
                    Ok(value) => json!({ "value": value }),
                    Err(_) if serde_json::from_str::<Value>(answer).is_err() => {
                        json!({ "refused": "no_json" })
                    }
                    Err(why) => json!({ "error": why.strip_prefix("l: ").unwrap() }),
                },
            };
            assert_eq!(said, case["out"], "{asked}");
        }
    }

    #[test]
    #[should_panic(expected = "one-byte constant")]
    fn run_module_guards_its_one_byte_length() {
        let _ = run_module(&[b'x'; 64]);
    }
}
