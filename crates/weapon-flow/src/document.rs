//! A program that reads a document for a case: bytes in on stdin, text out on stdout.
//!
//! It gets no path, a working folder that is not weapon's, almost nothing of the environment, and limits: it
//! can write no file, and its time on the processor and on the clock ends. It is in a process group of its
//! own, which is ended with it.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use rustix::process::{kill_process_group, Pid, Signal};
use weapon_arsenal::surroundings::{find, passed};
use weapon_cases::document::{self, version, Said, Went, UNTOLD};
use weapon_core::document::Reading;
use weapon_core::providers::Program;
use weapon_core::Danger;

/// The longest a program reads one document.
pub const LONGEST: Duration = Duration::from_secs(60);
/// The most it may say.
const LARGEST: u64 = 16 << 20;
/// The most of its stderr that is looked at.
const REASON: u64 = 2048;
const LOOK: Duration = Duration::from_millis(20);
/// No file is written and no core kept. A program that outlives weapon ends by its time on the processor.
const LIMITS: &str = "ulimit -t 60 && ulimit -f 0 && ulimit -c 0 && exec \"$@\"";

/// Ask the program for its version, and then to read. What went wrong is told in [`Said::went`].
pub fn read(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
    reading: &Reading,
    longest: Duration,
) -> Said {
    read_in(&passed(vars), reading, longest)
}

fn read_in(env: &[(String, String)], reading: &Reading, longest: Duration) -> Said {
    let asked = reading.document;
    let nothing = |went| Said {
        version: UNTOLD.into(),
        went,
        out: Vec::new(),
        err: String::new(),
    };
    let program = match find(&asked.program, env) {
        Ok(program) => program,
        Err(why) => return nothing(Went::Missing(why)),
    };
    let until = Instant::now() + longest;
    let run = |args: &[String], bytes: &[u8]| {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", LIMITS, "weapon", &program]).args(args);
        command
            .env_clear()
            .envs(env.iter().cloned())
            .current_dir("/");
        ran(command, reading, bytes, until)
            .unwrap_or_else(|e| nothing(Went::NotStarted(e.to_string())))
    };
    // It is part of what makes the reading repeatable, so without it nothing is read.
    let told = run(asked.version(), &[]);
    if !matches!(told.went, Went::Ended(Some(_))) {
        return told;
    }
    // pdftotext tells it on stderr.
    let version = version(&format!(
        "{} {}",
        String::from_utf8_lossy(&told.out),
        told.err
    ));
    Said {
        version,
        ..run(&asked.args, reading.bytes)
    }
}

fn ran(
    mut command: Command,
    reading: &Reading,
    bytes: &[u8],
    until: Instant,
) -> std::io::Result<Said> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    command.stderr(Stdio::piped()).process_group(0);
    // A server that is told to stop ends it.
    let (mut child, own) = reading.audit.own(&mut command)?;
    let input = child.stdin.take();
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let (to, heard) = channel();
    Ok(std::thread::scope(|all| {
        // One that ends before it has read everything says so with its code.
        all.spawn(move || input.map(|mut input| input.write_all(bytes)));
        let out = out.map(|o| Box::new(o) as Box<dyn Read + Send>);
        let err = err.map(|e| Box::new(e) as Box<dyn Read + Send>);
        all.spawn(move || to.send(first(out, LARGEST + 1)));
        let err = all.spawn(move || first(err, REASON));
        let (mut out, mut ended) = (None, None);
        let went = loop {
            match out {
                None => out = heard.recv_timeout(LOOK).ok(),
                Some(_) => std::thread::sleep(LOOK / 4),
            }
            if out
                .as_ref()
                .is_some_and(|o: &Vec<u8>| o.len() as u64 > LARGEST)
            {
                break Went::TooMuch;
            }
            if out.is_some() {
                own.ends();
                ended = child.try_wait().ok().flatten();
            }
            if let Some(status) = ended {
                break Went::Ended(status.code());
            }
            if reading.gone.load(Ordering::SeqCst) {
                break Went::Left;
            }
            if Instant::now() >= until {
                break Went::TooLong;
            }
        };
        if ended.is_none() {
            own.ends();
            end(&mut child);
        }
        let err = err.join().unwrap_or_default();
        Said {
            version: UNTOLD.into(),
            went,
            out: out.unwrap_or_default(),
            err: String::from_utf8_lossy(&err).into(),
        }
    }))
}

/// The first bytes. The rest is read too and forgotten, so that the program is not held up by a full pipe.
fn first(from: Option<Box<dyn Read + Send>>, most: u64) -> Vec<u8> {
    let mut kept = Vec::new();
    if let Some(mut from) = from {
        let _ = from.by_ref().take(most).read_to_end(&mut kept);
        // Of one that says too much nothing more is read, and it is ended.
        let rest = u64::MAX * u64::from(kept.len() as u64 <= LARGEST);
        let _ = std::io::copy(&mut from.take(rest), &mut std::io::sink());
    }
    kept
}

/// With all it started. It is not reaped yet, so its number is still its own.
fn end(child: &mut Child) {
    let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
    let _ = child.wait();
}

/// The programs that read documents, with whether each can be started here.
pub fn programs(vars: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<Program> {
    let env = passed(vars);
    let one = |program: &'static document::Program| Program {
        name: &program.name,
        about: &program.about,
        active: false,
        leaves: "nothing; the document goes to a program on this machine, which opens no address",
        danger: Danger::Medium,
        missing: find(&program.name, &env).err(),
    };
    document::programs().iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;

    use weapon_core::audit::Audit;

    use super::*;

    /// A folder with a stand-in for pdftotext. Its first question is always for the version.
    fn stands(name: &str, script: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("weapon-read-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("pdftotext");
        let version = "[ \"$1\" = -v ] && { echo 'pdftotext version 7.1' >&2; exit 0; }";
        std::fs::write(&file, format!("#!/bin/sh\n{version}\n{script}\n")).unwrap();
        std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
        dir
    }

    fn read_from(dir: &Path, gone: bool, longest: Duration) -> Said {
        let path = format!("{}:/bin:/usr/bin", dir.display());
        let vars = [("PATH", path), ("SECRET", "seen".into())];
        let vars = vars.map(|(name, value)| (name.into(), value.into()));
        let reading = Reading {
            document: document::get("pdf").unwrap(),
            bytes: b"%PDF-one",
            audit: &Audit::new(dir.join("audit.jsonl")),
            gone: &AtomicBool::new(gone),
        };
        read(vars, &reading, longest)
    }

    fn said(name: &str, script: &str) -> Said {
        let dir = stands(name, script);
        let said = read_from(&dir, false, LONGEST);
        std::fs::remove_dir_all(dir).unwrap();
        said
    }

    #[test]
    fn a_program_gets_the_bytes_and_neither_a_secret_nor_a_folder() {
        let all = said(
            "gets",
            "cat; echo; echo \"$*|$SECRET|$(pwd)\"; echo why >&2",
        );
        assert_eq!(
            (all.version.as_str(), &all.went),
            ("7.1", &Went::Ended(Some(0)))
        );
        let out = String::from_utf8(all.out).unwrap();
        assert_eq!(out, "%PDF-one\n-layout -enc UTF-8 - -||/\n");
        assert_eq!(all.err, "why\n");
    }

    #[test]
    fn a_program_writes_no_file() {
        let dir = stands("writes", "echo it > \"$(dirname \"$0\")/left\"; echo $?");
        let said = read_from(&dir, false, LONGEST);
        let left = std::fs::read(dir.join("left")).unwrap_or_default();
        assert!(left.is_empty() && said.out != b"0\n", "{said:?}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_program_that_says_too_much_or_nothing_is_ended_with_all_it_started() {
        assert_eq!(said("much", "exec cat /dev/zero").went, Went::TooMuch);
        let dir = stands("long", "sleep 600 & echo $! >&2; wait");
        // A busy machine may need longer to start the shell, which then has said nothing yet.
        let tries = [2, 8, 32].map(Duration::from_secs).into_iter();
        let mut runs = tries.map(|longest| read_from(&dir, false, longest));
        let long = runs.find(|one| !one.err.is_empty()).unwrap();
        assert_eq!((&long.went, long.out.len()), (&Went::TooLong, 0));
        let started: i32 = long.err.trim().parse().unwrap();
        let started = Pid::from_raw(started).unwrap();
        let gone = || {
            std::thread::sleep(LOOK);
            rustix::process::test_kill_process(started).is_err()
        };
        assert!((0..1000).any(|_| gone()), "it still runs");
        // One that closed its output and goes on.
        std::fs::remove_dir_all(dir).unwrap();
        let dir = stands("closed", "exec >&- 2>&-; exec sleep 600");
        assert_eq!(
            read_from(&dir, false, Duration::from_secs(2)).went,
            Went::TooLong
        );
        assert_eq!(read_from(&dir, true, LONGEST).went, Went::Left);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn how_it_ended_is_told_and_so_is_that_it_is_not_there() {
        assert_eq!(said("code", "exit 3").went, Went::Ended(Some(3)));
        assert_eq!(said("signal", "kill -KILL $$").went, Went::Ended(None));
        let dir = stands("none", "");
        std::fs::remove_file(dir.join("pdftotext")).unwrap();
        let none = read_from(&dir, false, LONGEST);
        assert_eq!(none.version, UNTOLD);
        assert!(matches!(none.went, Went::Missing(why) if why.contains("pdftotext")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_starts_once_weapon_stops() {
        let dir = stands("stops", "cat");
        let audit = Audit::new(dir.join("audit.jsonl")).serving();
        audit.leave();
        let reading = Reading {
            document: document::get("html").unwrap(),
            bytes: b"<p>",
            audit: &audit,
            gone: &AtomicBool::new(false),
        };
        std::fs::rename(dir.join("pdftotext"), dir.join("pandoc")).unwrap();
        let vars = [(OsString::from("PATH"), dir.clone().into_os_string())];
        let said = read(vars, &reading, LONGEST);
        assert!(matches!(said.went, Went::NotStarted(why) if why.contains("stopping")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_program_that_is_not_there_says_so_among_the_providers() {
        let none = programs([(OsString::from("PATH"), OsString::from("/no/such/folder"))]);
        assert_eq!(none.len(), 4);
        for one in none {
            assert!(!one.active && one.leaves.starts_with("nothing;"));
            assert!(one.missing.unwrap().contains(one.name));
        }
    }
}
