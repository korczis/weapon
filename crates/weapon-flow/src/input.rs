//! What a local program works on: a file that the user names, or what weapon gets on its stdin.
//!
//! The first process opens it, since it is the one that has the folder and the stdin of the user, and
//! hands the open file to the guard over the wire between the two. The program gets the bytes on its
//! own stdin and never a path.

use std::fs::File;
use std::io::{self, IoSlice, IoSliceMut, IsTerminal, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;

use rustix::io::{fcntl_setfd, FdFlags};
use rustix::net::{
    recvmsg, sendmsg, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags,
};
use weapon_arsenal::catalog::STDIN;

/// Open what a plan of this tool names as its input.
pub fn input(tool: &str, named: &str) -> Result<File, String> {
    open(tool, named, io::stdin())
}

fn open(tool: &str, named: &str, stdin: impl AsFd + IsTerminal) -> Result<File, String> {
    let file = if named == STDIN {
        piped(tool, stdin.is_terminal())?;
        stdin.as_fd().try_clone_to_owned().map(File::from)
    } else {
        File::open(named)
    };
    let file = file.map_err(|e| format!("the input {named}: {e}"))?;
    // It can be opened and not read, and the program would take it for an empty file.
    match file.metadata().is_ok_and(|of| of.is_dir()) {
        true => Err(format!("the input {named}: it is a folder")),
        false => Ok(file),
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
    let kept = fcntl_setfd(&file, FdFlags::CLOEXEC);
    kept.map(|()| file.into()).map_err(io::Error::from)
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

    #[test]
    fn an_input_is_opened_where_it_is_named() {
        let here = env!("CARGO_MANIFEST_DIR");
        let mut file = input("jq", &format!("{here}/Cargo.toml")).unwrap();
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        assert!(text.contains("weapon-flow"));
        let why = input("jq", here).unwrap_err();
        assert!(why.ends_with("it is a folder"), "{why}");
        let why = input("jq", "/nowhere/a.json").unwrap_err();
        assert!(why.starts_with("the input /nowhere/a.json: "), "{why}");
        let mut file = open("jq", STDIN, File::open("/dev/null").unwrap()).unwrap();
        assert_eq!(file.read(&mut [0]).unwrap(), 0);
        let why = open("jq", STDIN, File::open("/dev/ptmx").unwrap()).unwrap_err();
        assert!(why.contains("is a terminal"), "{why}");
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
        // Nothing was sent, and nobody waits for it.
        other.set_nonblocking(true).unwrap();
        let why = take(&other).unwrap_err();
        assert_eq!(why.kind(), io::ErrorKind::WouldBlock);
        drop(one);
        assert!(take(&other).is_err());
        assert!(hand(&other, &File::open("/dev/null").unwrap()).is_err());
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
