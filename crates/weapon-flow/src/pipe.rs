//! Reads what a program wrote, line by line, without waiting for ever.

use std::io::{self, BufRead, Read};
use std::os::fd::AsFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rustix::event::{poll, PollFd, PollFlags, Timespec};

/// The longest line; a longer one is told in pieces.
pub(crate) const LONGEST: u64 = 1 << 16;
/// The most that is read after the end. A pipe holds less.
const REST: usize = 1 << 20;
/// How often an idle pipe is asked whether the run is over.
const PAUSE: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 100_000_000,
};

/// The reading end of a pipe. It ends with the run, also when a process that left the group of
/// the program still holds the other end.
pub struct Pipe<T> {
    from: T,
    over: Arc<AtomicBool>,
    rest: usize,
}

impl<T> Pipe<T> {
    pub fn new(from: T, over: &Arc<AtomicBool>) -> Self {
        let over = over.clone();
        let rest = REST;
        Self { from, over, rest }
    }
}

impl<T: Read + AsFd> Read for Pipe<T> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        loop {
            // Asked before the pipe is, so what was written before the end is still found.
            let over = self.over.load(Ordering::SeqCst);
            let mut asked = [PollFd::new(&self.from, PollFlags::IN)];
            let ready = rustix::io::retry_on_intr(|| poll(&mut asked, Some(&PAUSE)))? > 0;
            if over && (!ready || self.rest == 0) {
                return Ok(0);
            }
            if ready {
                let read = self.from.read(into)?;
                self.rest = self.rest.saturating_sub(if over { read } else { 0 });
                return Ok(read);
            }
        }
    }
}

/// The next line without its end. Bytes that are no UTF-8 are replaced, since a registry may
/// answer in any encoding. One with more bytes than `longest` comes in pieces.
pub fn line(from: &mut dyn BufRead, longest: u64) -> io::Result<Option<String>> {
    let mut bytes = Vec::new();
    if from.take(longest).read_until(b'\n', &mut bytes)? == 0 {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(Some(text.trim_end_matches(['\r', '\n']).into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn what_was_written_before_the_end_is_read_and_no_more() {
        let over = Arc::new(AtomicBool::new(true));
        let (from, mut to) = std::os::unix::net::UnixStream::pair().unwrap();
        to.write_all(b"left").unwrap();
        // The other end stays open, as with a process that escaped.
        let mut text = String::new();
        let mut pipe = Pipe::new(from, &over);
        pipe.read_to_string(&mut text).unwrap();
        assert_eq!(text, "left");
        assert_eq!(pipe.rest, REST - 4);
        to.write_all(b"more").unwrap();
        pipe.rest = 0;
        assert_eq!(pipe.read(&mut [0; 9]).unwrap(), 0);
    }

    #[test]
    fn a_long_line_comes_in_pieces() {
        let text = format!("{}b\r\n\n", "a".repeat(LONGEST as usize));
        let mut from = text.as_bytes();
        let mut next = || line(&mut from, LONGEST).unwrap();
        assert_eq!(next().unwrap().len(), LONGEST as usize);
        assert_eq!(next().as_deref(), Some("b"));
        assert_eq!(next().as_deref(), Some(""));
        assert_eq!(next(), None);
    }
}
