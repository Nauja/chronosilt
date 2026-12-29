//! Memory for the simulation, which allocates what it needs when it is created.

use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const SIZE: usize = 4 << 20;

/// Hands out memory from start to end, and never takes it back.
#[repr(align(16))]
struct Heap {
    memory: UnsafeCell<[u8; SIZE]>,
    used: AtomicUsize,
}

// SAFETY: the counter never gives the same bytes twice.
unsafe impl Sync for Heap {}

#[global_allocator]
static HEAP: Heap = Heap { memory: UnsafeCell::new([0; SIZE]), used: AtomicUsize::new(0) };

// SAFETY: blocks are inside `memory`, aligned and do not overlap.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let base = self.memory.get() as usize;
        let start = |used: usize| (base + used).next_multiple_of(layout.align()) - base;
        let end = |used: usize| Some(start(used) + layout.size()).filter(|&end| end <= SIZE);
        match self.used.try_update(Relaxed, Relaxed, end) {
            // SAFETY: `end` checked that the block is inside.
            Ok(used) => unsafe { self.memory.get().cast::<u8>().add(start(used)) },
            Err(_) => core::ptr::null_mut(),
        }
    }

    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {}
}
