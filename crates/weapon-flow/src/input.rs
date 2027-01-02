//! What a local program works on, a file that the user names or what weapon gets on its stdin, and the
//! file that it makes.
//!
//! The first process opens it, since it is the one that has the folder and the stdin of the user, and
//! hands the open file to the guard over the wire between the two. The program gets the bytes on its
//! own stdin, or the open file there when it has to jump back and forth in it, and never a path.

use std::fs::{File, OpenOptions};
use std::io::{self, IoSlice, IoSliceMut, IsTerminal, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::AsFd;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;

use rustix::io::{fcntl_setfd, FdFlags};
use rustix::net::{
    recvmsg, sendmsg, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags,
};
use weapon_arsenal::catalog::STDIN;
use weapon_arsenal::Plan;

/// Open what this plan names, if its program gets an input.
pub fn input(plan: &Plan) -> Result<Option<File>, String> {
    let Some(named) = &plan.input else {
        return Ok(None);
    };
    let file = if named == STDIN {
        let stdin = io::stdin();
        // One that is handed the file itself needs more than that, see below.
        piped(plan.tool, !plan.handed && stdin.is_terminal())?;
        stdin.as_fd().try_clone_to_owned().map(File::from)
    } else {
        File::open(named)
    };
    let file = file.map_err(|e| format!("the input {named}: {e}"))?;
    // It can be opened and not read, and the program would take it for an empty file.
    match file.metadata() {
        Ok(of) if of.is_dir() => Err(format!("the input {named}: it is a folder")),
        Ok(of) if plan.handed && !of.is_file() => Err(format!(
            "the input {named}: `{}` jumps back and forth in it, so it has to be a file and no pipe or \
             terminal; save it first",
            plan.tool
        )),
        _ => Ok(Some(file)),
    }
}

/// The file that weapon makes for a program.
pub struct Output {
    path: String,
    pub file: File,
}

/// Make the file that this plan names, if its program writes one. One that exists stays as it is, and so
/// does what a link points to.
pub fn output(plan: &Plan) -> Result<Option<Output>, String> {
    let Some(path) = plan.output.clone() else {
        return Ok(None);
    };
    let file = OpenOptions::new().write(true).create_new(true).open(&path);
    let file = file.map_err(|e| format!("the new file {path}: {e}"))?;
    Ok(Some(Output { path, file }))
}

impl Output {
    /// Remove it, because what it holds is not whole. Another one that took its name meanwhile stays.
    pub fn discard(self) {
        let of = |of: std::fs::Metadata| (of.dev(), of.ino());
        let ours = self.file.metadata().map(of).ok();
        if ours.is_some() && ours == std::fs::symlink_metadata(&self.path).map(of).ok() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Nobody who forgot the input should sit before a program that waits for it.
fn piped(tool: &str, terminal: bool) -> Result<(), String> {
    match terminal {
        true => Err(format!(
            "`{tool}` reads its input from stdin, and that is a terminal; pipe something into weapon, \
             name a file with input=FILE, or give it nothing with </dev/null"
        )),
        false => Ok(()),
    }
}

/// Send an open file to the process at the other end.
pub(crate) fn hand(wire: &UnixStream, file: &File) -> io::Result<()> {
    let files = [file.as_fd()];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut with = SendAncillaryBuffer::new(&mut space);
    with.push(SendAncillaryMessage::ScmRights(&files));
    sendmsg(wire, &[IoSlice::new(b"i")], &mut with, SendFlags::empty())?;
    Ok(())
}

/// Take the file that [`hand`] sent. It has to be the first thing that is read from the wire.
pub(crate) fn take(wire: &UnixStream) -> io::Result<File> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut with = RecvAncillaryBuffer::new(&mut space);
    let (mut byte, mut file) = ([0], None);
    let into = &mut [IoSliceMut::new(&mut byte)];
    recvmsg(wire, into, &mut with, RecvFlags::empty())?;
    let mut came = with.drain();
    while let Some(RecvAncillaryMessage::ScmRights(mut files)) = came.next() {
        file = files.next();
    }
    let file = file.ok_or_else(|| io::Error::other("its input did not arrive"))?;
    // The program gets the bytes and not this file.
    fcntl_setfd(&file, FdFlags::CLOEXEC)?;
    Ok(file.into())
}

/// Pass the input on. An error says that it could not be read; a program that reads no further is none.
pub(crate) fn feed(from: &mut dyn Read, to: &mut dyn Write) -> io::Result<()> {
    let mut some = vec![0; 1 << 16];
    loop {
        let read = from.read(&mut some)?;
        if read == 0 || to.write_all(&some[..read]).is_err() {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use weapon_arsenal::catalog::{get, Wrapped};

    fn plan(tool: &str, input: &str) -> Plan {
        let given = [("filter", "."), ("input", input)];
        Wrapped::plan(get(tool).unwrap(), None, &given, None).unwrap()
    }

    #[test]
    fn an_input_is_opened_where_it_is_named() {
        let here = env!("CARGO_MANIFEST_DIR");
        let file = input(&plan("jq", &format!("{here}/Cargo.toml"))).unwrap();
        let mut text = String::new();
        file.unwrap().read_to_string(&mut text).unwrap();
        assert!(text.contains("weapon-flow"));
        let why = input(&plan("jq", here)).unwrap_err();
        assert!(why.ends_with("it is a folder"), "{why}");
        let why = input(&plan("jq", "/nowhere/a.json")).unwrap_err();
        assert!(why.starts_with("the input /nowhere/a.json: "), "{why}");
        let none = Plan {
            input: None,
            ..plan("jq", "/nowhere")
        };
        assert!(input(&none).unwrap().is_none());
        assert!(piped("jq", false).is_ok());
        assert!(piped("jq", true).unwrap_err().contains("is a terminal"));
    }

    #[test]
    fn an_open_file_reaches_the_other_end_and_nothing_else_is_taken_for_it() {
        let (one, other) = UnixStream::pair().unwrap();
        hand(&one, &File::open("/dev/null").unwrap()).unwrap();
        let mut file = take(&other).unwrap();
        assert_eq!(file.read(&mut [0]).unwrap(), 0);
        (&one).write_all(b"x").unwrap();
        let why = take(&other).unwrap_err().to_string();
        assert_eq!(why, "its input did not arrive");
        drop(one);
        assert!(take(&other).is_err());
    }

    #[test]
    fn an_input_that_cannot_be_read_is_told() {
        let mut all = Vec::new();
        feed(&mut &b"[1]"[..], &mut all).unwrap();
        assert_eq!(all, b"[1]");
        // A program that reads no further is no error.
        feed(&mut &b"[1]"[..], &mut &mut [0u8; 1][..]).unwrap();
        let mut folder = File::open("/").unwrap();
        assert!(feed(&mut folder, &mut all).is_err());
    }
}
