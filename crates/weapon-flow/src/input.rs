//! What a local program works on: a file that the user names, or what weapon gets on its stdin.
//!
//! The first process opens it, since it is the one that has the folder and the stdin of the user, and
//! hands the open file to the guard over the wire between the two. The program gets the bytes on its
//! own stdin and never a path.
//!
//! Over MCP there is no file: the caller sends the text itself. The server hands over the reading end of a
//! pipe, with the number of bytes to come, because jq would take an input that broke off for a whole one.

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

/// What a program reads, and how many bytes that is, where the one who hands it over knows.
#[derive(Debug)]
pub struct Input {
    pub file: File,
    pub bytes: Option<u64>,
}

/// Open what a plan of this tool names as its input.
pub fn input(tool: &str, named: &str) -> Result<Input, String> {
    let file = open(tool, named, io::stdin())?;
    Ok(Input { file, bytes: None })
}

/// What the server handed over on stdin, which is a socket. What follows on it says that somebody waits.
pub fn handed() -> Result<Input, String> {
    arrived(io::stdin())
}

fn arrived(stdin: impl AsFd) -> Result<Input, String> {
    let wire = stdin.as_fd().try_clone_to_owned().map(UnixStream::from);
    wire.and_then(|wire| take(&wire)).map_err(|e| e.to_string())
}

/// How many bytes one message has: a mark and the number of bytes to come.
const MESSAGE: usize = 9;
/// The number where nobody knows it.
const UNKNOWN: u64 = u64::MAX;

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
pub fn hand(wire: &UnixStream, input: &Input) -> io::Result<()> {
    let files = [input.file.as_fd()];
    let mut message = [b'i'; MESSAGE];
    message[1..].copy_from_slice(&input.bytes.unwrap_or(UNKNOWN).to_le_bytes());
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut with = SendAncillaryBuffer::new(&mut space);
    with.push(SendAncillaryMessage::ScmRights(&files));
    sendmsg(
        wire,
        &[IoSlice::new(&message)],
        &mut with,
        SendFlags::empty(),
    )?;
    Ok(())
}

/// Take the file that [`hand`] sent. It has to be the first thing that is read from the wire.
pub(crate) fn take(wire: &UnixStream) -> io::Result<Input> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut with = RecvAncillaryBuffer::new(&mut space);
    let (mut message, mut file) = ([0; MESSAGE], None);
    let into = &mut [IoSliceMut::new(&mut message)];
    recvmsg(wire, into, &mut with, RecvFlags::empty())?;
    let mut came = with.drain();
    while let Some(RecvAncillaryMessage::ScmRights(mut files)) = came.next() {
        file = files.next();
    }
    let file = file.ok_or_else(|| io::Error::other("its input did not arrive"))?;
    // The program gets the bytes and not this file.
    let kept = fcntl_setfd(&file, FdFlags::CLOEXEC);
    let mut bytes = [0; 8];
    bytes.copy_from_slice(&message[1..]);
    let bytes = Some(u64::from_le_bytes(bytes)).filter(|n| *n != UNKNOWN);
    let file = file.into();
    kept.map(|()| Input { file, bytes })
        .map_err(io::Error::from)
}

/// Pass the input on. An error says that it could not be read, or that it ended before the bytes that were
/// told; a program that reads no further is none.
pub(crate) fn feed(from: &mut dyn Read, told: Option<u64>, to: &mut dyn Write) -> io::Result<()> {
    let mut some = vec![0; 1 << 16];
    let mut left = told.unwrap_or(UNKNOWN);
    while left > 0 {
        let most = some.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        let read = from.read(&mut some[..most])?;
        if read == 0 {
            let short = told.map(|all| format!("{left} of its {all} bytes did not come"));
            return short.map_or(Ok(()), |why| Err(io::Error::other(why)));
        }
        if to.write_all(&some[..read]).is_err() {
            break;
        }
        left -= read as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_input_is_opened_where_it_is_named() {
        let here = env!("CARGO_MANIFEST_DIR");
        let mut file = input("jq", &format!("{here}/Cargo.toml")).unwrap().file;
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
        let null = |bytes| Input {
            file: File::open("/dev/null").unwrap(),
            bytes,
        };
        for bytes in [None, Some(0), Some(1 << 40)] {
            hand(&one, &null(bytes)).unwrap();
            let mut input = arrived(&other).unwrap();
            assert_eq!(input.file.read(&mut [0]).unwrap(), 0);
            assert_eq!(input.bytes, bytes);
        }
        (&one).write_all(b"x").unwrap();
        let why = arrived(&other).unwrap_err();
        assert_eq!(why, "its input did not arrive");
        // No socket, as when somebody at a shell plays the server.
        assert!(arrived(File::open("/dev/null").unwrap()).is_err());
        // Nothing was sent, and nobody waits for it.
        other.set_nonblocking(true).unwrap();
        let why = take(&other).unwrap_err();
        assert_eq!(why.kind(), io::ErrorKind::WouldBlock);
        // Shut and not only dropped: a program that another test starts may hold a copy for a moment.
        one.shutdown(std::net::Shutdown::Both).unwrap();
        assert!(take(&other).is_err());
        assert!(hand(&other, &null(None)).is_err());
    }

    #[test]
    fn an_input_is_whole_when_all_that_was_told_has_come() {
        let fed = |told| {
            let mut all = Vec::new();
            let done = feed(&mut &b"[1,2]"[..], Some(told), &mut all);
            (done.map_err(|e| e.to_string()), all.len())
        };
        assert_eq!(fed(5), (Ok(()), 5));
        // Nothing behind it is read, so nobody waits for an end that somebody else holds open.
        assert_eq!(fed(3), (Ok(()), 3));
        assert_eq!(fed(0), (Ok(()), 0));
        let short = "2 of its 7 bytes did not come";
        assert_eq!(fed(7), (Err(short.into()), 5));
    }

    #[test]
    fn an_input_that_cannot_be_read_is_told() {
        let mut all = Vec::new();
        feed(&mut &b"[1]"[..], None, &mut all).unwrap();
        assert_eq!(all, b"[1]");
        // A program that reads no further is no error, also where more was told.
        for told in [None, Some(3), Some(9)] {
            feed(&mut &b"[1]"[..], told, &mut &mut [0u8; 1][..]).unwrap();
        }
        let mut folder = File::open("/").unwrap();
        assert!(feed(&mut folder, None, &mut all).is_err());
    }
}
