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
    /// The function that is asked.
    pub entry: String,
    /// The function that gives a place of a length.
    pub alloc: String,
    /// The function that takes it back.
    pub free: String,
    /// What is asked first, once, for a library that has to be set up.
    #[serde(default)]
    pub begin: Option<Value>,
    /// Instructions one question may cost.
    #[serde(default = "fuel")]
    pub fuel: u64,
    /// The most memory it may hold, in MiB.
    #[serde(default = "memory_mib")]
    pub memory_mib: usize,
}

fn fuel() -> u64 {
    2_000_000_000
}
fn memory_mib() -> usize {
    256
}

/// A loaded library with its memory: what it was told stays until it is dropped.
pub struct Library {
    store: Store<StoreLimits>,
    memory: Memory,
    alloc: TypedFunc<u32, u32>,
    free: TypedFunc<(u32, u32), ()>,
    ask: TypedFunc<(u32, u32), u32>,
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
        let mut library = Self {
            alloc: instance
                .get_typed_func(&store, &entry.alloc)
                .map_err(told)?,
            free: instance.get_typed_func(&store, &entry.free).map_err(told)?,
            ask: instance
                .get_typed_func(&store, &entry.entry)
                .map_err(told)?,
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
        match value.get("error") {
            Some(error) => Err(error["message"]
                .as_str()
                .map_or_else(|| error.to_string(), String::from)),
            None => Ok(value.get("ok").cloned().unwrap_or(value)),
        }
    }

    fn run(&mut self, question: &[u8], length: u32) -> Result<Vec<u8>, wasmi::Error> {
        self.store.set_fuel(self.entry.fuel)?;
        let place = self.alloc.call(&mut self.store, length)?;
        self.memory
            .write(&mut self.store, place as usize, question)?;
        let answer = self.ask.call(&mut self.store, (place, length))?;
        self.free.call(&mut self.store, (place, length))?;
        let mut head = [0; 4];
        self.memory.read(&self.store, answer as usize, &mut head)?;
        let size = u32::from_le_bytes(head);
        if size as usize > MAX_ANSWER {
            return Err(wasmi::Error::new(format!(
                "an answer of {size} bytes is too long"
            )));
        }
        let mut text = vec![0; size as usize];
        self.memory
            .read(&self.store, answer as usize + 4, &mut text)?;
        self.free.call(&mut self.store, (answer, size + 4))?;
        Ok(text)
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
            (|e| e.entry = "nothing".into()) as fn(&mut LibraryEntry),
            |e| e.alloc = "nothing".into(),
            |e| e.free = "nothing".into(),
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
}
