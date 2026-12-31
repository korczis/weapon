//! What waits for the reader of a socket. The one who writes waits as soon as too much stands there, in
//! frames or in bytes: a frame may hold a whole answer of a scanner, so a number of frames alone would
//! bound no memory.

use std::sync::Arc;

use serde_json::Value;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{channel, Receiver, Sender};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// The most frames that wait.
const FRAMES: usize = 256;
/// The most bytes that wait. A larger frame waits alone.
const BYTES: usize = 1 << 20;

/// One frame as it goes out.
pub struct Frame {
    text: String,
    /// The id of the run or of the follow whose last word this is.
    pub ends: Option<Value>,
    /// Its place among the bytes that wait, given back when it was sent.
    _place: Option<OwnedSemaphorePermit>,
}

impl Frame {
    pub fn new(said: Value) -> Self {
        let last = ["result", "error", "followed"];
        let ends = last.iter().any(|t| said["type"] == *t);
        Self {
            text: said.to_string(),
            ends: ends.then(|| said["id"].clone()),
            _place: None,
        }
    }

    /// Its text, which it then no longer has.
    pub fn text(&mut self) -> String {
        std::mem::take(&mut self.text)
    }
}

/// The side that writes; `false` means that nobody reads any more.
#[derive(Clone)]
pub struct Tell {
    to: Sender<Frame>,
    room: Arc<Semaphore>,
    /// The runtime of the reader. A script writes from a thread of its own, which has none.
    runtime: Handle,
}

impl Tell {
    pub async fn send(&self, said: Value) -> bool {
        let mut frame = Frame::new(said);
        let size = frame.text.len().min(BYTES) as u32;
        let Ok(place) = self.room.clone().acquire_many_owned(size).await else {
            return false;
        };
        frame._place = Some(place);
        self.to.send(frame).await.is_ok()
    }

    /// The same from any thread that may wait.
    pub fn blocking_send(&self, said: Value) -> bool {
        self.runtime.block_on(self.send(said))
    }
}

/// The side that reads. When it goes, whoever waits for room is told so.
pub struct Told {
    from: Receiver<Frame>,
    room: Arc<Semaphore>,
}

impl Told {
    pub async fn recv(&mut self) -> Option<Frame> {
        self.from.recv().await
    }
}

impl Drop for Told {
    fn drop(&mut self) {
        self.room.close();
    }
}

/// Both sides, made where the reader runs.
pub fn outbox() -> (Tell, Told) {
    let (to, from) = channel(FRAMES);
    let room = Arc::new(Semaphore::new(BYTES));
    let tell = Tell {
        to,
        room: room.clone(),
        runtime: Handle::current(),
    };
    (tell, Told { from, room })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;
    use tokio::time::timeout;

    /// Whether one more frame finds room without a reader.
    async fn fits(tell: &Tell, frame: &Value) -> bool {
        let sent = timeout(Duration::from_millis(200), tell.send(frame.clone()));
        sent.await.is_ok()
    }

    #[tokio::test]
    async fn what_waits_is_bounded_in_frames_and_in_bytes() {
        let small = json!({ "type": "print" });
        let big = json!({ "type": "event", "data": "x".repeat(BYTES / 4) });
        let huge = json!({ "type": "event", "data": "x".repeat(4 * BYTES) });
        for (frame, most) in [(&small, FRAMES), (&big, 3), (&huge, 1)] {
            let (tell, mut told) = outbox();
            for _ in 0..most {
                assert!(fits(&tell, frame).await);
            }
            assert!(!fits(&tell, frame).await);
            // A frame that was read still counts until it was sent.
            let read = told.recv().await.unwrap();
            assert_eq!(fits(&tell, frame).await, most == FRAMES);
            drop(read);
            assert_eq!(fits(&tell, frame).await, most != FRAMES);
        }
    }

    /// A script runs on a thread that knows nothing of the server's runtime.
    #[tokio::test]
    async fn a_thread_without_a_runtime_may_write() {
        let (tell, mut told) = outbox();
        let wrote = std::thread::spawn(move || tell.blocking_send(json!({ "type": "print" })));
        assert!(told.recv().await.is_some());
        assert!(wrote.join().unwrap());
    }

    #[tokio::test]
    async fn whoever_waits_for_room_learns_that_the_reader_is_gone() {
        let (tell, told) = outbox();
        let huge = json!({ "data": "x".repeat(2 * BYTES) });
        assert!(tell.send(huge.clone()).await);
        let waits = tokio::task::spawn_blocking(move || tell.blocking_send(huge));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!waits.is_finished());
        drop(told);
        assert!(!waits.await.unwrap());
    }

    #[test]
    fn a_frame_knows_whose_last_word_it_is() {
        for (kind, last) in [("result", true), ("followed", true), ("at", false)] {
            let mut frame = Frame::new(json!({ "type": kind, "id": 7 }));
            assert_eq!(frame.ends.take().is_some_and(|id| id == 7), last);
            assert!(frame.text().contains(kind) && frame.text().is_empty());
        }
    }
}
