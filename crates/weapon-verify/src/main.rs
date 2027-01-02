//! What a recipient and a witness need, and nothing of weapon.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

use weapon_verify::witness::Witness;
use weapon_verify::{receipt, verify, Reference};

const USAGE: &str = "usage:
  weapon-verify EXPORT [--head HASH] [--signers FILE]
  weapon-verify statement EXPORT --by NAME
  weapon-verify witness --by NAME --key FILE --memory FOLDER

The first verifies the folder that you were handed.
  --head     the hash of a line of its journal that you were told another way
  --signers  the public keys of the witnesses, as a list of allowed signers of ssh-keygen
Take neither from the export itself. It ends with 0 when all holds and is confirmed from outside, with 10
when something is broken, and with 12 when it cannot tell, or cannot write what it has to tell.

The second prints what you sign with `ssh-keygen -Y sign -n weapon-checkpoint` to confirm the receipt.

The third is a witness on another machine. It reads a statement from its input, signs it with its own name and
clock, and refuses a case that became shorter or whose last line changed.";

/// Writes an answer and returns the exit code that goes with it. A reader that has gone, as `head` has once it
/// has seen enough, takes nothing from the verdict. An answer that could not be written for another reason was
/// not given.
fn ended(answer: &str, code: u8) -> ExitCode {
    let mut out = std::io::stdout().lock();
    match out.write_all(answer.as_bytes()).and_then(|()| out.flush()) {
        Err(why) if why.kind() != std::io::ErrorKind::BrokenPipe => {
            complain(&format!("the answer could not be written: {why}"));
            ExitCode::from(12)
        }
        _ => ExitCode::from(code),
    }
}

/// Says what went wrong, to whoever still listens.
fn complain(why: &str) {
    let _ = writeln!(std::io::stderr(), "{why}");
}

/// The words of the command line: those with a value, and the others.
type Words = (BTreeMap<String, String>, Vec<String>);

fn words(mut given: impl Iterator<Item = String>, known: &[&str]) -> Option<Words> {
    let (mut named, mut plain) = (BTreeMap::new(), Vec::new());
    while let Some(word) = given.next() {
        match word.strip_prefix("--") {
            Some(name) if known.contains(&name) => {
                named.insert(name.to_string(), given.next()?);
            }
            None if !word.starts_with('-') => plain.push(word),
            _ => return None,
        }
    }
    Some((named, plain))
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn told(done: Result<String, String>) -> ExitCode {
    match done {
        Ok(text) => ended(&text, 0),
        Err(why) => {
            complain(&why);
            ExitCode::from(10)
        }
    }
}

fn judged(folder: &Path, named: &BTreeMap<String, String>) -> ExitCode {
    let reference = Reference {
        head: named.get("head").map(String::as_str),
        signers: named.get("signers").map(Path::new),
    };
    let told = verify(folder, &reference);
    let mut answer = String::new();
    for check in &told.checks {
        let word = check.verdict.word();
        answer += &format!("{word:<12} {:<11} {}\n", check.of, check.why);
    }
    answer += &format!(
        "\n{} of {} lines are confirmed from outside: {}\n\
         Not judged: whether a document is genuine or a statement true, and what happened before line 1.\n",
        told.confirmed,
        told.lines,
        told.verdict().word()
    );
    ended(&answer, told.verdict().code())
}

fn run(given: Vec<String>) -> Option<ExitCode> {
    let rest = || given.iter().skip(1).cloned();
    match given.first()?.as_str() {
        "statement" => {
            let (named, plain) = words(rest(), &["by"])?;
            let [folder] = &plain[..] else { return None };
            Some(told(receipt(Path::new(folder), named.get("by")?, &now())))
        }
        "witness" => {
            let (named, plain) = words(rest(), &["by", "key", "memory"])?;
            let path = |name| named.get(name).map(Path::new);
            let own = Witness {
                name: named.get("by")?,
                key: path("key")?,
                memory: path("memory")?,
            };
            let mut asked = String::new();
            let read = std::io::stdin().take(4096).read_to_string(&mut asked);
            let read = read.map_err(|e| e.to_string());
            plain
                .is_empty()
                .then(|| told(read.and_then(|_| own.sign(&asked, &now()))))
        }
        _ => {
            let (named, plain) = words(given.into_iter(), &["head", "signers"])?;
            let [folder] = &plain[..] else { return None };
            Some(judged(Path::new(folder), &named))
        }
    }
}

fn main() -> ExitCode {
    run(std::env::args().skip(1).collect()).unwrap_or_else(|| {
        complain(USAGE);
        ExitCode::from(2)
    })
}
