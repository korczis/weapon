//! How much memory a thread holds. A script runs on a thread of its own, so this is what the script
//! holds: also what Rhai counts nowhere, such as the names in a map.
//!
//! It is the one unsafe part of the bounds of a script, and small for that reason: each call goes to
//! the allocator of the system, and a number of the thread goes up or down with it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

#[global_allocator]
static ALL: Counting = Counting;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
}

/// Bytes that this thread asked for, less those it gave back. Below zero when it gives back what
/// another one asked for.
pub(crate) fn held() -> isize {
    HELD.with(Cell::get)
}

/// Do something that counts for nobody, such as giving an event to another thread, which keeps it.
pub(crate) fn aside<T>(work: impl FnOnce() -> T) -> T {
    let before = held();
    let done = work();
    HELD.with(|h| h.set(before));
    done
}

fn count(more: usize, less: usize) {
    // No size is above `isize::MAX`: a `Layout` cannot be made of one.
    let change = more as isize - less as isize;
    HELD.with(|h| h.set(h.get().wrapping_add(change)));
}

// SAFETY: every call is handed to `System` with what came, and its answer is given back unchanged. The
// number is a `Cell` made at compile time that needs no drop, so touching it allocates nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size(), 0);
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(layout.size(), 0);
        System.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        count(0, layout.size());
        System.dealloc(at, layout);
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(size, layout.size());
        System.realloc(at, layout, size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_thread_holds_is_counted() {
        let start = held();
        let mut bytes = vec![0_u8; 1000];
        assert_eq!(held() - start, 1000);
        bytes.reserve_exact(4000);
        assert_eq!(held() - start, 5000);
        drop(bytes);
        assert_eq!(held(), start);
        let kept = aside(|| Vec::<u8>::with_capacity(700));
        assert_eq!(held(), start);
        // Another thread has a number of its own.
        std::thread::spawn(move || drop(kept)).join().unwrap();
        assert!((held() - start).abs() < 700);
    }
}
