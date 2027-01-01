//! From an authorised operation to an export that somebody else can verify: an answer that a case keeps whole,
//! what happened to the material, how far a witness elsewhere confirms the journal, and the export.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use weapon_cases::case::{Artifact, Made, Run};
use weapon_cases::{store, Act, Case, Cases, Handling, Outcome, Signed};
use weapon_verify::statement::Statement;
use weapon_verify::witness::parts;
use weapon_verify::{checked, signer, verify, Reference};

use crate::cases::{counted, hashed_too};
use crate::config::Witness;
use crate::operations::{hashed, object, text, Desk};

/// How long a witness may take, and the most it may say.
const PATIENCE: Duration = Duration::from_secs(30);
const MOST_SAID: u64 = 64 << 10;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Asking {
    Call,
    Lookup,
}

/// What was asked is kept in the case. The log of the call or lookup has it as well.
fn left_to_its_own_line<S: serde::Serializer>(
    _: &Map<String, Value>,
    to: S,
) -> Result<S::Ok, S::Error> {
    to.serialize_str("in the line of the operation")
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Gather {
    case: String,
    operation: Asking,
    #[serde(serialize_with = "left_to_its_own_line")]
    input: Map<String, Value>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Handle {
    case: String,
    act: Act,
    #[serde(default)]
    artifacts: Vec<String>,
    #[serde(serialize_with = "hashed")]
    by: String,
    #[serde(default, serialize_with = "hashed_too")]
    to: Option<String>,
    #[serde(default)]
    at: Option<String>,
    #[serde(serialize_with = "hashed")]
    why: String,
    #[serde(default)]
    of: Option<String>,
    #[serde(default)]
    keep_days: Option<u32>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Attest {
    case: String,
    #[serde(default)]
    witness: Option<String>,
    #[serde(default, serialize_with = "hashed_too")]
    statement: Option<String>,
    #[serde(default, serialize_with = "hashed_too")]
    signature: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LeftOut {
    artifact: String,
    #[serde(serialize_with = "hashed")]
    why: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Export {
    case: String,
    #[serde(serialize_with = "hashed")]
    by: String,
    #[serde(serialize_with = "hashed")]
    why: String,
    #[serde(default, serialize_with = "counted")]
    leave_out: Vec<LeftOut>,
}

pub(crate) mod form {
    use super::*;

    fn case() -> Value {
        text("The id of the case, from `open_case` or `cases`")
    }

    pub fn gather() -> Value {
        object(
            &["case", "operation", "input"],
            json!({
                "case": case(),
                "operation": { "type": "string", "enum": ["call", "lookup"], "description": "The operation to run" },
                "input": { "type": "object", "description": "The input of that operation. What it refuses is refused here too" },
            }),
            json!({ "case": "c-1-1", "operation": "lookup", "input": { "tool": "whois", "target": "example.com" } }),
        )
    }

    pub fn handle() -> Value {
        let acts: Vec<_> = Act::ENTERED.iter().map(|a| a.word()).collect();
        object(
            &["case", "act", "by", "why"],
            json!({
                "case": case(),
                "act": { "type": "string", "enum": acts, "description":
                    "What happened. For `verified` weapon reads the bytes again and compares their hashes" },
                "artifacts": { "type": "array", "items": { "type": "string", "pattern": "^a[0-9]+$" },
                    "description": "The artifacts it was about, such as a1; none means the whole case" },
                "by": text("Who did it. The name is a claim; whoever shows a token of their own is noted beside it"),
                "to": text("Who got it, for `handed_over`"),
                "at": text("When it was done, as a date or a time with its zone, if that was not now"),
                "why": text("The reason"),
                "of": text("The handover that is confirmed, such as k1, for `receipt_confirmed`"),
                "keep_days": { "type": "integer", "minimum": 1, "description":
                    "After how many days since its opening the case is to be deleted, for `retention_changed`" },
            }),
            json!({ "case": "c-1-1", "act": "handed_over", "artifacts": ["a1"], "by": "an analyst", "to": "the client",
                "why": "The report was asked for" }),
        )
    }

    pub fn attest() -> Value {
        object(
            &["case"],
            json!({
                "case": case(),
                "witness": text("The name of a [[witness]] of the configuration with a `command`. Without it each of them is asked"),
                "statement": text("Instead of asking: the text that a witness or a recipient signed"),
                "signature": text("The signature of that text, as ssh-keygen wrote it"),
            }),
            json!({ "case": "c-1-1" }),
        )
    }

    pub fn export() -> Value {
        object(
            &["case", "by", "why"],
            json!({
                "case": case(),
                "by": text("Who exports. The name is a claim; whoever shows a token of their own is noted beside it"),
                "why": text("The reason, such as who asked for it"),
                "leave_out": { "type": "array", "description": "Artifacts that are named and not contained",
                    "items": { "type": "object", "additionalProperties": false, "required": ["artifact", "why"],
                        "properties": { "artifact": { "type": "string", "pattern": "^a[0-9]+$", "description": "Its id" },
                            "why": text("The reason, which the recipient reads") } } },
            }),
            json!({ "case": "c-1-1", "by": "an analyst", "why": "The client asked for the evidence" }),
        )
    }
}

/// The last line of a case that a kept statement confirms, and whose it is.
pub(crate) fn confirmed(shelf: &Cases, case: &Case) -> Result<Value, String> {
    let all = shelf.statements(&case.id)?;
    let all = all.iter().filter_map(|s| Statement::read(&s.words));
    let stands = |s: &Statement| s.lines > 0 && case.hashes.get(s.lines - 1) == Some(&s.head);
    let last = all.filter(stands).max_by_key(|s| s.lines);
    Ok(last.map_or(
        Value::Null,
        |s| json!({ "lines": s.lines, "by": s.by, "at": s.at }),
    ))
}

/// What went wrong, with what it means here.
fn because<T, E: std::fmt::Display>(what: &str, told: Result<T, E>) -> Result<T, String> {
    told.map_err(|e| format!("{what}: {e}"))
}

/// A folder of this user alone that ends with its use.
struct Aside(PathBuf);

impl Aside {
    fn new() -> std::io::Result<Self> {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let at = chrono::Utc::now().timestamp_micros();
        let dir = std::env::temp_dir().join(format!("weapon-{}-{at}-{n}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(Self(dir))
    }

    fn put(&self, name: &str, text: &str) -> Result<PathBuf, String> {
        let path = self.0.join(name);
        because(name, std::fs::write(&path, text))?;
        Ok(path)
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a program answers to `words`. It may refuse before it has read them, and a child it leaves behind may
/// keep its answer open for ever, so nothing here waits longer than `patience`.
fn said(
    mut command: Command,
    words: &str,
    patience: Duration,
    gone: &AtomicBool,
) -> Result<String, String> {
    let until = Instant::now() + patience;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = because("it does not start", command.spawn())?;
    let _ = child
        .stdin
        .take()
        .map(|mut to| to.write_all(words.as_bytes()));
    let hear = |from: Option<Box<dyn Read + Send>>| {
        let (tell, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut said = Vec::new();
            let _ = from.map(|from| from.take(MOST_SAID).read_to_end(&mut said));
            let _ = tell.send(String::from_utf8_lossy(&said).into_owned());
        });
        heard
    };
    let out = hear(child.stdout.take().map(|o| Box::new(o) as _));
    let err = hear(child.stderr.take().map(|e| Box::new(e) as _));
    const LATE: &str =
        "it did not answer in time, and whether it signed is not known; asking again is safe";
    let end = loop {
        match because("its end is not known", child.try_wait())? {
            Some(end) => break end,
            None if Instant::now() >= until || gone.load(Ordering::Relaxed) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(LATE.into());
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let left = until.saturating_duration_since(Instant::now());
    if end.success() {
        return out.recv_timeout(left).map_err(|_| LATE.into());
    }
    let why = err.recv_timeout(left).unwrap_or_default();
    Err(format!(
        "it refused: {}",
        why.trim().chars().take(300).collect::<String>()
    ))
}

impl Desk<'_> {
    /// Run a call or a lookup, and keep its whole answer in the case with the run it came from. That it ran,
    /// and that it was kept, are told apart.
    pub(crate) fn gather(&self, asked: Gather) -> Result<Value, String> {
        // A case that cannot take the answer is known before anybody is asked.
        self.shelf()?.read(&asked.case)?;
        let word = |name: &str| {
            asked
                .input
                .get(name)
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_string()
        };
        let (operation, tool) = match asked.operation {
            Asking::Call => ("call", format!("{}/{}", word("remote"), word("tool"))),
            Asking::Lookup => ("lookup", word("tool")),
        };
        // The contract that was in force, for a server; a program on this machine tells its version to nobody.
        let version = match asked.operation {
            Asking::Call => {
                let told = self.run("tools", json!({ "remote": asked.input.get("remote") }))?;
                format!(
                    "contract {}",
                    told["contract"].as_str().unwrap_or("not told")
                )
            }
            Asking::Lookup => "not told".into(),
        };
        let began = store::now();
        let answer = self.run(operation, Value::Object(asked.input.clone()));
        let run = |outcome, limits: String| Run {
            id: String::new(),
            tool: tool.clone(),
            version: version.clone(),
            inputs: Vec::new(),
            outcome,
            code: None,
            began: began.clone(),
            ended: store::now(),
            scope: Value::Object(asked.input.clone()).to_string(),
            limits,
            by: None,
        };
        let answer = match answer {
            Ok(answer) => answer,
            Err(why) => {
                let limits = format!(
                    "no answer that can be used, and what was done elsewhere is not known: {why}"
                );
                let kept = self.change("gather", &asked, |shelf| {
                    let id =
                        shelf.ran(&asked.case, run(Outcome::Unavailable, limits), self.by())?;
                    Ok(json!({ "case": asked.case, "id": id }))
                });
                return Err(match kept {
                    Ok(kept) => format!(
                        "{why}; the case keeps that as {}",
                        kept["id"].as_str().unwrap_or("?")
                    ),
                    Err(not) => format!("{why}; and the case did not keep that: {not}"),
                });
            }
        };
        let kept = self.change("gather", &asked, |shelf| {
            let limits =
                "weapon keeps what it was told and cannot say whether that is all there is";
            let id = shelf.ran(&asked.case, run(Outcome::Partial, limits.into()), self.by())?;
            let new = Artifact {
                id: String::new(),
                sha256: String::new(),
                bytes: 0,
                name: format!("{}.json", tool.replace('/', "-")),
                media: "application/json".into(),
                source: tool.clone(),
                acquired: Some(began.clone()),
                made: Some(Made {
                    from: Vec::new(),
                    run: id.clone(),
                }),
            };
            let bytes = format!("{answer:#}\n");
            let added = shelf.add(&asked.case, new, bytes.as_bytes(), self.by())?;
            let hash = weapon_cases::journal::hash(bytes.as_bytes());
            Ok(json!({ "case": asked.case, "id": added.id, "run": id, "sha256": hash }))
        });
        let kept = kept.unwrap_or_else(|why| json!({ "error": why }));
        Ok(json!({ "case": asked.case, "answer": answer, "kept": kept }))
    }

    pub(crate) fn handle(&self, asked: Handle) -> Result<Value, String> {
        if !Act::ENTERED.contains(&asked.act) {
            return Err(format!(
                "`{}` is entered by weapon when it has done it",
                asked.act.word()
            ));
        }
        self.change("handle", &asked, |shelf| {
            let new = Handling {
                id: String::new(),
                act: asked.act,
                artifacts: asked.artifacts.clone(),
                by: asked.by.clone(),
                to: asked.to.clone(),
                at: asked.at.clone(),
                why: asked.why.clone(),
                of: asked.of.clone(),
                keep_days: asked.keep_days,
            };
            let id = shelf.handle(&asked.case, new, self.by())?;
            Ok(json!({ "case": asked.case, "id": id, "act": asked.act }))
        })
    }

    /// Ask witnesses to sign how far the case stands, or take a statement that somebody signed.
    pub(crate) fn witness(&self, asked: Attest) -> Result<Value, String> {
        let given = match (&asked.statement, &asked.signature) {
            (Some(words), Some(signature)) => Some(Signed {
                words: words.clone(),
                signature: signature.clone(),
            }),
            (None, None) => None,
            _ => return Err("`statement` and `signature` belong together".into()),
        };
        self.change("witness", &asked, |shelf| {
            let case = shelf.read(&asked.case)?;
            let told = match given {
                Some(signed) => vec![self.accept(shelf, &case, &signed)?],
                None => self.ask_all(shelf, &case, asked.witness.as_deref())?,
            };
            Ok(
                json!({ "case": case.id, "lines": case.lines, "head": case.head, "witnesses": told,
                "confirmed": confirmed(shelf, &case)? }),
            )
        })
    }

    /// Ask one witness or each that has a command. One that does not answer is told and hides no other.
    fn ask_all(
        &self,
        shelf: &Cases,
        case: &Case,
        only: Option<&str>,
    ) -> Result<Vec<Value>, String> {
        let all = self.cfg.witnesses.iter().filter(|w| !w.command.is_empty());
        let all: Vec<_> = all
            .filter(|w| only.is_none_or(|name| w.name == name))
            .collect();
        if all.is_empty() {
            return Err("the configuration has no such [[witness]] with a `command`".into());
        }
        let ask = |w: &Witness| {
            let statement = Statement {
                by: w.name.clone(),
                case: case.id.clone(),
                lines: case.lines,
                head: case.head.clone(),
                at: store::now(),
            };
            let answer = self.ask_witness(w, &statement.text())?;
            let (words, signature) = parts(&answer).ok_or("its answer holds no signature")?;
            let told = Statement::read(words).ok_or("its answer is not a statement")?;
            if (told.lines, &told.head, &told.by) != (case.lines, &case.head, &w.name) {
                return Err("it signed something else than it was asked".to_string());
            }
            let signed = Signed {
                words: words.into(),
                signature: signature.into(),
            };
            self.accept(shelf, case, &signed)
        };
        let told = all
            .into_iter()
            .map(|w| ask(w).unwrap_or_else(|why| json!({ "witness": w.name, "error": why })));
        Ok(told.collect())
    }

    /// Keep a statement if it is about this case, says what the journal says, and carries the right signature.
    fn accept(&self, shelf: &Cases, case: &Case, signed: &Signed) -> Result<Value, String> {
        let told = Statement::read(&signed.words).ok_or("this is not a statement")?;
        let known = self.cfg.witnesses.iter().find(|w| w.name == told.by);
        let known =
            known.ok_or_else(|| format!("the configuration has no [[witness]] `{}`", told.by))?;
        if told.case != case.id {
            return Err("the statement is about another case".into());
        }
        let line = told.lines.checked_sub(1).and_then(|at| case.hashes.get(at));
        if line != Some(&told.head) {
            return Err(format!("line {} of the case has another hash", told.lines));
        }
        let aside = because("a folder for the check", Aside::new())?;
        let signature = aside.put("signature", &signed.signature)?;
        let signers = aside.put("signers", &signer(&known.name, &known.key))?;
        match checked(&signature, &signed.words, &told.by, &signers)? {
            false => Err(format!("the signature is not that of `{}`", told.by)),
            true => {
                let n = shelf.keep(&case.id, signed)?;
                Ok(
                    json!({ "witness": told.by, "statement": n, "lines": told.lines, "at": told.at }),
                )
            }
        }
    }

    /// Start the program that reaches a witness. It gets the statement and no variable but those it needs to
    /// find its way, and none that holds a secret of weapon.
    fn ask_witness(&self, witness: &Witness, words: &str) -> Result<String, String> {
        let path = std::env::var("PATH").unwrap_or_default();
        let program = crate::program::find(&witness.command[0], &path)?;
        let real = because(&program, PathBuf::from(&program).canonicalize())?;
        if self
            .cfg
            .examined()
            .iter()
            .any(|tree| real.starts_with(tree))
        {
            return Err(format!("{program} lies in the tree that weapon examines"));
        }
        let mut command = Command::new(&program);
        command
            .args(&witness.command[1..])
            .env_clear()
            .current_dir("/");
        let known = ["PATH", "HOME", "USER", "SSH_AUTH_SOCK"];
        command.envs(
            known
                .into_iter()
                .filter_map(|name| Some((name, std::env::var_os(name)?))),
        );
        said(command, words, PATIENCE, &self.gone).map_err(|why| format!("{program}: {why}"))
    }

    /// Write an export: a line that says so, the witnesses, the folder, and a look at the folder as its
    /// recipient takes one. What each of them came to stands in the answer by itself.
    pub(crate) fn export_case(&self, asked: Export) -> Result<Value, String> {
        self.change("export_case", &asked, |shelf| {
            let out: BTreeMap<_, _> = asked.leave_out.iter().map(|l| (l.artifact.clone(), l.why.clone())).collect();
            let before = shelf.read(&asked.case)?;
            for (id, why) in &out {
                before.artifact(id)?;
                if why.trim().is_empty() {
                    return Err(format!("say why `{id}` is left out"));
                }
            }
            let new = Handling {
                id: String::new(),
                act: Act::Exported,
                artifacts: before.artifacts.iter().map(|a| a.id.clone()).filter(|id| !out.contains_key(id)).collect(),
                by: asked.by.clone(),
                to: None,
                at: None,
                why: asked.why.clone(),
                of: None,
                keep_days: None,
            };
            let id = shelf.handle(&asked.case, new, self.by())?;
            let case = shelf.read(&asked.case)?;
            let witnesses = match self.cfg.witnesses.iter().any(|w| !w.command.is_empty()) {
                true => self.ask_all(shelf, &case, None)?,
                false => Vec::new(),
            };
            let folder = shelf.export(&case, &out)?;
            let aside = because("a folder for the check", Aside::new())?;
            let signers: String = self.cfg.witnesses.iter().map(|w| signer(&w.name, &w.key)).collect();
            let signers = aside.put("signers", &signers)?;
            let told = verify(&folder, &Reference { head: None, signers: Some(&signers) });
            let checks: Vec<_> = told.checks.iter()
                .map(|c| json!({ "of": c.of, "verdict": c.verdict.word(), "why": c.why })).collect();
            Ok(json!({ "case": case.id, "id": id, "folder": folder, "lines": case.lines, "head": case.head,
                "witnesses": witnesses, "verified": { "verdict": told.verdict().word(), "confirmed": told.confirmed,
                    "checks": checks } }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(script: &str, gone: bool) -> Result<String, String> {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        said(
            command,
            "words",
            Duration::from_millis(500),
            &AtomicBool::new(gone),
        )
    }

    #[test]
    fn nobody_waits_for_a_witness_for_ever() {
        assert_eq!(ask("cat", false).unwrap(), "words");
        assert_eq!(
            ask("echo no >&2; exit 1", false).unwrap_err(),
            "it refused: no"
        );
        for (script, gone) in [
            ("exec sleep 9", false),
            ("sleep 9 & exit 0", false),
            ("exec sleep 9", true),
        ] {
            let began = Instant::now();
            let why = ask(script, gone).unwrap_err();
            assert!(why.contains("whether it signed is not known"), "{why}");
            assert!(began.elapsed() < Duration::from_secs(5));
        }
        let nobody = said(
            Command::new("/nowhere"),
            "",
            Duration::ZERO,
            &AtomicBool::new(false),
        );
        assert!(nobody.unwrap_err().starts_with("it does not start: "));
        // One that leaves a child behind with its words still says that it refused.
        assert_eq!(ask("sleep 9 & exit 1", false).unwrap_err(), "it refused: ");
    }
}
