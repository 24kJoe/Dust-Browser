//! Quick memory for many small things.
//!
//! Scripts, styles and boxes are made of millions of pieces of less than a hundred bytes, and the
//! heap of Windows takes as long to find room for each as it takes to use it. [`Memory`] hands out
//! pieces of fixed sizes instead: each thread keeps lists of free ones, and takes the next from
//! the list. Large pieces still come from the system.
//!
//! A program turns it on for all it does:
//!
//! ```
//! #[global_allocator]
//! static MEMORY: dust_memory::Memory = dust_memory::Memory;
//! ```
//!
//! Free pieces are kept for later. [`trim`] gives back what is not needed any more.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, UnsafeCell};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

/// Pieces are cut from blocks of this size, which also start at a multiple of it.
const BLOCK: usize = 64 * 1024;
/// Room at the start of each block for [`Head`].
const HEAD: usize = 64;
/// The largest piece that is not left to the system.
const LARGEST: usize = 4096;
/// Steps of 16 bytes up to 512, then four steps to each double.
const KINDS: usize = 32 + 12;
/// How many free pieces go from thread to thread at once.
const BATCH: u32 = 256;

fn kind_of(size: usize) -> usize {
    if size <= 512 {
        return size.saturating_sub(1) / 16;
    }
    let double = (size - 1).ilog2();
    32 + (double as usize - 9) * 4 + (((size - 1) >> (double - 2)) & 3)
}

const fn size_of_kind(kind: usize) -> usize {
    if kind < 32 { (kind + 1) * 16 } else { (5 + (kind - 32) % 4) << (7 + (kind - 32) / 4) }
}

const fn is_small(layout: &Layout) -> bool {
    layout.size() <= LARGEST && layout.align() <= 16
}

unsafe extern "system" {
    fn VirtualAlloc(at: *mut u8, size: usize, how: u32, protect: u32) -> *mut u8;
    fn VirtualFree(at: *mut u8, size: usize, how: u32) -> i32;
}

/// What is written into a free piece.
struct Free {
    next: *mut Free,
    /// The next batch, if this is the first piece of one.
    batch: *mut Free,
}

/// At the start of each block.
struct Head {
    pieces: u32,
    /// Only used while [`trim`] counts.
    free: u32,
    next: *mut Head,
}

/// Pieces of one size that belong to one thread.
struct Shelf {
    list: Cell<*mut Free>,
    count: Cell<u32>,
    /// A full batch, so that taking and giving back in turns stays here.
    spare: Cell<*mut Free>,
    /// The part of a block that was never used.
    fresh: Cell<*mut u8>,
    left: Cell<u32>,
}

impl Shelf {
    const EMPTY: Self = Self { list: Cell::new(null_mut()), count: Cell::new(0), spare: Cell::new(null_mut()), fresh: Cell::new(null_mut()), left: Cell::new(0) };
}

struct Shelves([Shelf; KINDS]);

thread_local! {
    static SHELVES: Shelves = const { Shelves([Shelf::EMPTY; KINDS]) };
}

/// Batches of one size that any thread can take.
struct Pool {
    locked: AtomicBool,
    batches: UnsafeCell<*mut Free>,
}

// SAFETY: `batches` is only touched by whoever holds the lock.
unsafe impl Sync for Pool {}

static POOLS: [Pool; KINDS] = [const { Pool { locked: AtomicBool::new(false), batches: UnsafeCell::new(null_mut()) } }; KINDS];

impl Pool {
    fn with<T>(&self, f: impl FnOnce(&mut *mut Free) -> T) -> T {
        while self.locked.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            std::thread::yield_now();
        }
        // SAFETY: the lock is held, and `f` never asks for memory.
        let result = f(unsafe { &mut *self.batches.get() });
        self.locked.store(false, Ordering::Release);
        result
    }

    /// Takes over a list of free pieces of this size.
    unsafe fn give(&self, list: *mut Free) {
        if !list.is_null() {
            // SAFETY: free pieces have room for the two pointers, and belong to the caller.
            self.with(|all| unsafe {
                (*list).batch = *all;
                *all = list;
            });
        }
    }

    fn take(&self) -> *mut Free {
        self.with(|all| {
            let first = *all;
            if !first.is_null() {
                // SAFETY: what is in the pool are free pieces.
                *all = unsafe { (*first).batch };
            }
            first
        })
    }
}

impl Shelf {
    #[inline]
    unsafe fn alloc(&self, kind: usize) -> *mut u8 {
        let first = self.list.get();
        if first.is_null() {
            return self.more(kind);
        }
        // SAFETY: the list has only free pieces of this thread.
        self.list.set(unsafe { (*first).next });
        self.count.set(self.count.get().saturating_sub(1));
        first.cast()
    }

    #[cold]
    #[inline(never)]
    fn more(&self, kind: usize) -> *mut u8 {
        if self.left.get() == 0 {
            let mut batch = self.spare.replace(null_mut());
            if batch.is_null() {
                batch = POOLS[kind].take();
            }
            if !batch.is_null() {
                // SAFETY: a batch is a list of free pieces that nobody else has.
                self.list.set(unsafe { (*batch).next });
                self.count.set(BATCH - 1);
                return batch.cast();
            }
            // SAFETY: asks for new memory; the size is not zero.
            let block = unsafe { VirtualAlloc(null_mut(), BLOCK, 0x3000, 4) };
            if block.is_null() {
                return null_mut();
            }
            let pieces = ((BLOCK - HEAD) / size_of_kind(kind)) as u32;
            // SAFETY: the block is new, and large enough for its head.
            unsafe { block.cast::<Head>().write(Head { pieces, free: 0, next: null_mut() }) };
            self.fresh.set(block.wrapping_add(HEAD));
            self.left.set(pieces);
        }
        let piece = self.fresh.get();
        self.fresh.set(piece.wrapping_add(size_of_kind(kind)));
        self.left.set(self.left.get() - 1);
        piece
    }

    #[inline]
    unsafe fn free(&self, piece: *mut u8, kind: usize) {
        let piece = piece.cast::<Free>();
        // SAFETY: the caller gives the piece back, and it has room for a pointer.
        unsafe { (*piece).next = self.list.get() };
        self.list.set(piece);
        self.count.set(self.count.get() + 1);
        if self.count.get() >= BATCH {
            let old = self.spare.replace(self.list.replace(null_mut()));
            self.count.set(0);
            // SAFETY: the old spare is a list of free pieces of this size.
            unsafe { POOLS[kind].give(old) };
        }
    }

    /// Lets other threads have all that is free here.
    fn empty(&self, kind: usize) {
        while self.left.get() > 0 {
            let piece = self.fresh.get();
            self.fresh.set(piece.wrapping_add(size_of_kind(kind)));
            self.left.set(self.left.get() - 1);
            // SAFETY: this piece of the block was never handed out.
            unsafe { self.free(piece, kind) };
        }
        for list in [self.list.replace(null_mut()), self.spare.replace(null_mut())] {
            // SAFETY: both are lists of free pieces of this size.
            unsafe { POOLS[kind].give(list) };
        }
        self.count.set(0);
    }
}

impl Drop for Shelves {
    fn drop(&mut self) {
        self.0.iter().enumerate().for_each(|(kind, shelf)| shelf.empty(kind));
    }
}

/// The allocator. See the top of the crate.
pub struct Memory;

// SAFETY: small pieces are cut from blocks at multiples of 16 bytes, never overlap, and are only
// handed out again after they were given back. The size always tells which list one belongs to.
// Everything else goes to the system.
unsafe impl GlobalAlloc for Memory {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !is_small(&layout) {
            // SAFETY: passed on as it came.
            return unsafe { System.alloc(layout) };
        }
        let kind = kind_of(layout.size());
        // SAFETY: each thread only uses its own lists.
        SHELVES.try_with(|s| unsafe { s.0[kind].alloc(kind) }).unwrap_or_else(|_| {
            // The thread is ending, and its lists are gone.
            let last = Shelf::EMPTY;
            let piece = last.more(kind);
            last.empty(kind);
            piece
        })
    }

    #[inline]
    unsafe fn dealloc(&self, piece: *mut u8, layout: Layout) {
        if !is_small(&layout) {
            // SAFETY: passed on as it came.
            return unsafe { System.dealloc(piece, layout) };
        }
        let kind = kind_of(layout.size());
        // SAFETY: the piece came from `alloc` with the same layout.
        let given = SHELVES.try_with(|s| unsafe { s.0[kind].free(piece, kind) });
        if given.is_err() {
            // SAFETY: as above; a list of one.
            unsafe {
                (*piece.cast::<Free>()).next = null_mut();
                POOLS[kind].give(piece.cast());
            }
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: passed on as it came, or a new piece of that size.
        unsafe {
            if !is_small(&layout) {
                return System.alloc_zeroed(layout);
            }
            let piece = self.alloc(layout);
            if !piece.is_null() {
                piece.write_bytes(0, layout.size());
            }
            piece
        }
    }

    unsafe fn realloc(&self, piece: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller promises that the size with this alignment is a layout.
        unsafe {
            let new = Layout::from_size_align_unchecked(size, layout.align());
            match (is_small(&layout), is_small(&new)) {
                (false, false) => return System.realloc(piece, layout, size),
                (true, true) if kind_of(size) == kind_of(layout.size()) => return piece,
                _ => {}
            }
            let to = self.alloc(new);
            if !to.is_null() {
                to.copy_from_nonoverlapping(piece, layout.size().min(size));
                self.dealloc(piece, layout);
            }
            to
        }
    }
}

/// Gives blocks back to the system that nothing is in any more. What other threads keep for
/// themselves stays with them. Takes some milliseconds after a large page.
pub fn trim() {
    let _ = SHELVES.try_with(|s| s.0.iter().enumerate().for_each(|(kind, shelf)| shelf.empty(kind)));
    for pool in &POOLS {
        let mut unused: *mut Head = null_mut();
        pool.with(|all| {
            let head = |piece: *mut Free| ((piece as usize) & !(BLOCK - 1)) as *mut Head;
            let (mut batch, mut first) = (*all, null_mut::<Free>());
            // One long list of all, while counting how many are free in each block.
            // SAFETY: free pieces belong to the pool, and each lies in a block with a head.
            unsafe {
                while !batch.is_null() {
                    let (mut piece, later) = (batch, (*batch).batch);
                    while !piece.is_null() {
                        let next = (*piece).next;
                        (*head(piece)).free += 1;
                        (*piece).next = first;
                        (first, piece) = (piece, next);
                    }
                    batch = later;
                }
                *all = null_mut();
                let (mut kept, mut count) = (null_mut::<Free>(), 0);
                while !first.is_null() {
                    let next = (*first).next;
                    let block = head(first);
                    if (*block).free < (*block).pieces {
                        (*first).next = kept;
                        kept = first;
                        count += 1;
                        if count == BATCH || next.is_null() {
                            (*kept).batch = *all;
                            (*all, kept, count) = (kept, null_mut(), 0);
                        }
                    } else if (*block).next.is_null() {
                        // The last one of the list stands for the end.
                        (*block).next = if unused.is_null() { block } else { unused };
                        unused = block;
                    }
                    first = next;
                }
                if !kept.is_null() {
                    (*kept).batch = *all;
                    *all = kept;
                }
                let mut batch = *all;
                while !batch.is_null() {
                    let mut piece = batch;
                    while !piece.is_null() {
                        (*head(piece)).free = 0;
                        piece = (*piece).next;
                    }
                    batch = (*batch).batch;
                }
            }
        });
        while !unused.is_null() {
            // SAFETY: every piece of the block was free, and none is in a list any more.
            unsafe {
                let next = (*unused).next;
                let block = unused;
                unused = if next == block { null_mut() } else { next };
                VirtualFree(block.cast(), 0, 0x8000);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[global_allocator]
    static MEMORY: Memory = Memory;

    #[test]
    fn sizes_fit() {
        for size in 1..=LARGEST {
            let kind = kind_of(size);
            assert!(size_of_kind(kind) >= size && (kind == 0 || size_of_kind(kind - 1) < size), "{size}");
        }
        assert_eq!((kind_of(LARGEST), size_of_kind(KINDS - 1)), (KINDS - 1, LARGEST));
    }

    #[test]
    fn nothing_gets_mixed_up() {
        let work = |seed: usize| {
            let mut kept: Vec<Vec<u8>> = Vec::new();
            let mut x = seed;
            for i in 0..60_000usize {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let size = (x >> 33) % if i % 9 == 0 { 6000 } else { 200 };
                let mark = (size ^ seed) as u8;
                let mut new = vec![mark; size / 2];
                new.resize(size, mark);
                if kept.len() < 3000 {
                    kept.push(new);
                } else {
                    let at = (x >> 20) % kept.len();
                    let old = std::mem::replace(&mut kept[at], new);
                    assert!(old.iter().all(|&b| b == (old.len() ^ seed) as u8));
                }
                if i % 20_000 == 0 {
                    trim();
                }
            }
            kept
        };
        // Whatever one thread made, another gives back.
        let all: Vec<_> = (1..5).map(|seed| std::thread::spawn(move || (seed, work(seed)))).collect();
        for thread in all {
            let (seed, kept) = thread.join().unwrap();
            assert!(kept.iter().all(|v| v.iter().all(|&b| b == (v.len() ^ seed) as u8)));
        }
        trim();
        assert_eq!(work(9).len(), 3000);
    }
}
