//! The bound on the memory of a program that a caller over MCP started.
//!
//! Linux bounds the address space of the process before it becomes the program, and the run does not start
//! where that fails. macOS refuses such a bound, so there the guard reads the memory of the group every now
//! and then. A program that grows fast passes the bound between two looks.

use std::io;

use rustix::process::Pid;

/// Bound the address space of a process, and by that of every program it becomes.
#[cfg(target_os = "linux")]
pub(crate) fn bound(process: Pid, most: u64) -> io::Result<()> {
    use rustix::process::{prlimit, Resource, Rlimit};
    let most = Rlimit {
        current: Some(most),
        maximum: Some(most),
    };
    let bound = prlimit(Some(process), Resource::As, most);
    bound
        .map(drop)
        .map_err(|e| io::Error::other(format!("its memory cannot be bounded: {e}")))
}

/// Why the program has to be stopped, if its group has more than this. Linux needs no such look.
#[cfg(target_os = "linux")]
pub(crate) fn passed(_: Pid, _: u64) -> Option<String> {
    None
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn bound(_: Pid, _: u64) -> io::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn passed(group: Pid, most: u64) -> Option<String> {
    let mut ps = std::process::Command::new("/bin/ps");
    let ps = ps
        .env_clear()
        .args(["-o", "rss=", "-g", &group.to_string()]);
    judged(ps.output(), most)
}

/// What `ps` told of the group, one number of KiB a line. It tells nothing of a group that is gone. What
/// cannot be read is no bound, so the program is stopped as well.
#[cfg(any(test, not(target_os = "linux")))]
fn judged(told: io::Result<std::process::Output>, most: u64) -> Option<String> {
    let sum = told.ok().and_then(|told| {
        let text = String::from_utf8_lossy(&told.stdout);
        let each = text.split_whitespace().map(|n| n.parse::<u64>().ok());
        let sum: Option<u64> = each.sum();
        sum.filter(|_| told.stderr.is_empty() && told.status.code().is_some())
    });
    match sum {
        None => Some("stopped, its memory cannot be read".into()),
        Some(kib) if kib > most >> 10 => Some(format!(
            "stopped, it took too much memory, more than {} MiB",
            most >> 20
        )),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Output};

    fn sh(script: &str) -> io::Result<Output> {
        Command::new("/bin/sh").args(["-c", script]).output()
    }

    #[test]
    fn the_memory_of_a_group_is_summed_and_what_cannot_be_read_stops_it() {
        let judged = |told| judged(told, 1 << 30);
        assert_eq!(judged(sh("echo ' 1024'; echo 1047552")), None);
        let much = judged(sh("echo ' 1024'; echo 1047553"));
        assert_eq!(
            much.as_deref(),
            Some("stopped, it took too much memory, more than 1024 MiB")
        );
        // The group is gone.
        assert_eq!(judged(sh("exit 1")), None);
        for told in [
            sh("echo x"),
            sh("echo 1; echo no >&2"),
            sh("echo 1; kill -9 $$"),
            Err(io::ErrorKind::NotFound.into()),
        ] {
            let why = judged(told);
            assert_eq!(why.as_deref(), Some("stopped, its memory cannot be read"));
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_process_gets_its_bound_and_one_that_is_gone_is_an_error() {
        let mut shell = Command::new("/bin/sh");
        let shell = shell.args(["-c", "read -r go; ulimit -v"]);
        let shell = shell.stdin(std::process::Stdio::piped());
        let mut shell = shell.stdout(std::process::Stdio::piped()).spawn().unwrap();
        let pid = Pid::from_child(&shell);
        bound(pid, 1 << 30).unwrap();
        assert_eq!(passed(pid, 0), None);
        drop(shell.stdin.take());
        let told = shell.wait_with_output().unwrap().stdout;
        assert_eq!(told, b"1048576\n");
        let why = bound(pid, 1 << 30).unwrap_err().to_string();
        assert!(why.starts_with("its memory cannot be bounded"), "{why}");
    }

    #[test]
    #[cfg(not(target_os = "linux"))]
    fn the_memory_of_a_running_group_is_read() {
        use std::os::unix::process::CommandExt;
        let mut sleep = Command::new("/bin/sleep");
        let mut sleep = sleep.arg("60").process_group(0).spawn().unwrap();
        let group = Pid::from_child(&sleep);
        bound(group, 1).unwrap();
        assert_eq!(passed(group, 1 << 30), None);
        assert!(passed(group, 1 << 10).unwrap().contains("more than"));
        sleep.kill().unwrap();
        sleep.wait().unwrap();
        assert_eq!(passed(group, 1 << 10), None);
    }
}
