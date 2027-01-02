//! The lines a client of the MCP server sends, each with a bound, and how many of them are worked on at once.
//!
//! A client can send any number of bytes without an end of line, and any number of calls. Both would fill
//! the memory before weapon had looked at one of them.

use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// The most bytes of one line, as many as a request over HTTP may have.
pub(crate) const MOST: usize = 2 << 20;
/// How many calls are taken at once, those that wait among them, and how many bytes they have together.
pub(crate) const MOST_CALLS: usize = 32;
pub(crate) const MOST_BYTES: usize = 16 << 20;

/// One line of a client.
#[derive(Debug, PartialEq)]
pub(crate) enum Frame {
    Line(Vec<u8>),
    /// It had more bytes than [`MOST`]. They were read over and not kept.
    Large,
}

/// Reads the lines. What it has of a line stays when a read is dropped, so it may stand in a `select!`.
pub(crate) struct Frames<R> {
    from: BufReader<R>,
    line: Vec<u8>,
    large: bool,
}

impl<R: AsyncRead + Unpin> Frames<R> {
    pub(crate) fn new(from: R) -> Self {
        Self {
            from: BufReader::new(from),
            line: Vec::new(),
            large: false,
        }
    }

    /// The next line without its end, or nothing after the last one.
    pub(crate) async fn next(&mut self) -> std::io::Result<Option<Frame>> {
        loop {
            let some = self.from.fill_buf().await?;
            let (over, end) = (some.is_empty(), some.iter().position(|b| *b == b'\n'));
            let part = &some[..end.unwrap_or(some.len())];
            self.large |= self.line.len() + part.len() > MOST;
            match self.large {
                true => self.line = Vec::new(),
                false => self.line.extend_from_slice(part),
            }
            let used = part.len() + usize::from(end.is_some());
            self.from.consume(used);
            if over && self.line.is_empty() && !self.large {
                return Ok(None);
            }
            if over || end.is_some() {
                let line = std::mem::take(&mut self.line);
                let large = std::mem::take(&mut self.large);
                return Ok(Some(if large {
                    Frame::Large
                } else {
                    Frame::Line(line)
                }));
            }
        }
    }
}

/// The room for calls. What [`Room::enter`] gives holds a part of it until it is dropped.
pub(crate) struct Room {
    calls: Arc<Semaphore>,
    bytes: Arc<Semaphore>,
}

impl Room {
    pub(crate) fn new() -> Self {
        Self {
            calls: Arc::new(Semaphore::new(MOST_CALLS)),
            bytes: Arc::new(Semaphore::new(MOST_BYTES)),
        }
    }

    /// A place for a call of so many bytes, when there is one now.
    pub(crate) fn enter(&self, bytes: usize) -> Option<[OwnedSemaphorePermit; 2]> {
        // A line has no more than `MOST`.
        let bytes = self.bytes.clone().try_acquire_many_owned(bytes as u32);
        let call = self.calls.clone().try_acquire_owned();
        call.ok().zip(bytes.ok()).map(|(call, bytes)| [call, bytes])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    async fn all(text: Vec<u8>) -> Vec<Frame> {
        let (mut frames, mut all) = (Frames::new(&text[..]), Vec::new());
        while let Some(frame) = frames.next().await.unwrap() {
            all.push(frame);
        }
        all
    }

    fn line(text: &str) -> Frame {
        Frame::Line(text.into())
    }

    #[tokio::test]
    async fn a_line_over_the_bound_is_read_over_and_the_next_one_is_whole() {
        let just = "a".repeat(MOST);
        let told = all(format!("1\n\n{just}\n{just}b\n2\n").into_bytes()).await;
        assert!(told == [line("1"), line(""), line(&just), Frame::Large, line("2")]);
        // The last line may have no end.
        assert!(all(b"1\n2".to_vec()).await == [line("1"), line("2")]);
        assert!(all(format!("{just}b").into_bytes()).await == [Frame::Large]);
        assert!(all(Vec::new()).await.is_empty());
    }

    #[tokio::test]
    async fn a_read_that_is_dropped_loses_nothing() {
        let (mut client, server) = tokio::io::duplex(64);
        let mut frames = Frames::new(server);
        client.write_all(b"ab").await.unwrap();
        let soon = std::time::Duration::from_millis(50);
        assert!(tokio::time::timeout(soon, frames.next()).await.is_err());
        client.write_all(b"c\n").await.unwrap();
        assert_eq!(frames.next().await.unwrap(), Some(line("abc")));
    }

    /// A client whose end cannot be read.
    struct Broken;

    impl AsyncRead for Broken {
        fn poll_read(
            self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
            _: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Ready(Err(std::io::ErrorKind::BrokenPipe.into()))
        }
    }

    #[tokio::test]
    async fn a_client_that_cannot_be_read_is_an_error() {
        let why = Frames::new(Broken).next().await.unwrap_err();
        assert_eq!(why.kind(), std::io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn a_call_finds_room_by_number_and_by_bytes() {
        let room = Room::new();
        let mut held: Vec<_> = (0..MOST_CALLS).map(|_| room.enter(1).unwrap()).collect();
        assert!(room.enter(0).is_none());
        held.pop();
        // The one that was refused left nothing behind.
        held.push(room.enter(1).unwrap());
        held.clear();
        held.extend((0..8).map(|_| room.enter(MOST).unwrap()));
        assert!(room.enter(1).is_none());
        held.pop();
        assert!(room.enter(MOST).is_some());
    }
}
