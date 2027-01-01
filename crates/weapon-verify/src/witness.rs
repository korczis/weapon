//! A witness: a program on another machine that signs how far a case stood, and remembers it.
//!
//! It learns the id of a case, a number and a hash, and nothing of what the case holds. It does not sign that a
//! case became shorter, nor two different lines with one number. Whether an earlier line was changed it cannot
//! see; [`verify`](crate::verify) sees that, because each statement names its line.

use std::fs::{DirBuilder, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::statement::{Statement, NAMESPACE};

/// How the signature begins, which stands behind the statement in an answer.
pub const SIGNATURE: &str = "-----BEGIN SSH SIGNATURE-----";

/// Split an answer into the words and their signature.
pub fn parts(answer: &str) -> Option<(&str, &str)> {
    answer.find(SIGNATURE).map(|at| answer.split_at(at))
}

/// Why a witness that signed what `known` says does not sign this. Modelled as `signs` in
/// `lean/Weapon/Evidence.lean`.
pub fn against(known: &str, lines: usize, head: &str) -> Result<(), String> {
    for line in known.lines() {
        let past = line.split_once(' ');
        let past = past.and_then(|(n, head)| Some((n.parse::<usize>().ok()?, head)));
        let (n, signed) = past.ok_or("the memory holds a line that cannot be read")?;
        if n > lines {
            return Err(format!(
                "this case had {n} lines already, and now it has {lines}"
            ));
        }
        if n == lines && signed != head {
            return Err(format!("line {n} of this case was another one"));
        }
    }
    Ok(())
}

pub struct Witness<'a> {
    pub name: &'a str,
    /// The private key of `ssh-keygen`.
    pub key: &'a Path,
    /// A folder with one file per case: what was signed about it.
    pub memory: &'a Path,
}

impl Witness<'_> {
    /// Sign what was asked, with the name and the clock of the witness. The answer is the words and the signature.
    pub fn sign(&self, asked: &str, now: &str) -> Result<String, String> {
        let asked = Statement::read(asked).ok_or("this is not a statement")?;
        let told = Statement {
            by: self.name.into(),
            at: now.into(),
            ..asked
        };
        let words = told.text();
        let failed = |e: std::io::Error| format!("the memory {}: {e}", self.memory.display());
        let mut folder = DirBuilder::new();
        folder
            .recursive(true)
            .mode(0o700)
            .create(self.memory)
            .map_err(failed)?;
        let mut how = OpenOptions::new();
        how.read(true).append(true).create(true).mode(0o600);
        let mut file = how.open(self.memory.join(&told.case)).map_err(failed)?;
        // Two questions at once would each be compared with the same past.
        file.lock().map_err(failed)?;
        let mut known = String::new();
        file.read_to_string(&mut known).map_err(failed)?;
        against(&known, told.lines, &told.head)?;
        let signature = self.signature(&words)?;
        let line = format!("{} {}\n", told.lines, told.head);
        if !known.ends_with(&line) {
            file.write_all(line.as_bytes())
                .and_then(|()| file.sync_all())
                .map_err(failed)?;
        }
        Ok(words + &signature)
    }

    /// `ssh-keygen` signs what it reads when it gets no file.
    fn signature(&self, words: &str) -> Result<String, String> {
        let failed = |e| format!("ssh-keygen: {e}");
        let mut asked = Command::new("ssh-keygen");
        asked
            .args(["-q", "-Y", "sign", "-n", NAMESPACE, "-f"])
            .arg(self.key);
        asked
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut asked = asked.spawn().map_err(failed)?;
        let _ = asked
            .stdin
            .take()
            .map(|mut to| to.write_all(words.as_bytes()));
        let out = asked.wait_with_output().map_err(failed)?;
        match out.status.success() {
            true => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
            false => Err(format!(
                "ssh-keygen: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )),
        }
    }
}
