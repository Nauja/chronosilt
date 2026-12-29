//! Shares the drawing of a frame between the four cores.

use super::{barrier, display::Display, wait_for};
use chronosilt_core::Agent;
use chronosilt_pi2b::intro::Title;
use chronosilt_pi2b::panel::{Caption, View};
use chronosilt_pi2b::render::{Renderer, TILE_HEIGHT, TILE_WIDTH, TILES, Tile};
use core::arch::asm;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicUsize, Ordering::*};

const HELPERS: usize = 3;

struct Frame {
    renderer: *const Renderer,
    field: *const [f32],
    agents: *const [Agent],
    panel: Option<*const View>,
    caption: Option<*const Caption>,
    title: Option<Title>,
    display: *const Display,
}

struct Shared(UnsafeCell<Option<Frame>>);
// SAFETY: core 0 only writes the frame while no helper is drawing; see `draw`.
unsafe impl Sync for Shared {}

static FRAME: Shared = Shared(UnsafeCell::new(None));
/// Number of the current frame. Helpers start drawing when it changes.
static NUMBER: AtomicUsize = AtomicUsize::new(0);
static NEXT_TILE: AtomicUsize = AtomicUsize::new(0);
/// Helpers that are waiting for the next frame.
static IDLE: AtomicUsize = AtomicUsize::new(0);

/// Wakes the other three cores. Returns whether they all came.
pub fn start() -> bool {
    unsafe extern "C" {
        fn _start();
        fn release_cores();
    }
    // SAFETY: the page table is written and the statics are cleared: that is what they wait for.
    unsafe { release_cores() };
    for core in 1..=HELPERS {
        // The firmware keeps them waiting for an address in their third mailbox.
        let mailbox = (0x4000_008c + 0x10 * core) as *mut u32;
        // SAFETY: a register of the BCM2836, mapped as device memory by `boot.s`.
        unsafe { mailbox.write_volatile(_start as *const () as u32) };
    }
    notify();
    wait_for(1_000_000, || IDLE.load(Acquire) == HELPERS)
}

/// What to draw over the simulation.
#[derive(Clone, Copy, Default)]
pub struct Overlay<'a> {
    pub panel: Option<&'a View>,
    pub caption: Option<&'a Caption>,
    pub title: Option<Title>,
}

/// Draws a frame into the hidden buffer of the display, using all cores. This one first does something else
/// `meanwhile`.
pub fn draw<T>(
    renderer: &Renderer,
    (field, agents): (&[f32], &[Agent]),
    overlay: Overlay,
    display: &Display,
    meanwhile: impl FnOnce() -> T,
) -> T {
    // SAFETY: `start` and the end of this function wait for all helpers to be idle, and they stay so
    // until the number changes.
    unsafe {
        *FRAME.0.get() = Some(Frame {
            renderer,
            field,
            agents,
            panel: overlay.panel.map(|panel| panel as *const View),
            caption: overlay.caption.map(|caption| caption as *const Caption),
            title: overlay.title,
            display,
        })
    };
    NEXT_TILE.store(0, Relaxed);
    IDLE.store(0, Relaxed);
    NUMBER.fetch_add(1, Release);
    notify();
    let result = meanwhile();
    draw_tiles();
    while IDLE.load(Acquire) != HELPERS {
        wait();
    }
    result
}

#[unsafe(no_mangle)]
extern "C" fn secondary_main(_core: usize) -> ! {
    // No frame is drawn before all helpers are idle, so none can be missed.
    let mut seen = NUMBER.load(Acquire);
    loop {
        IDLE.fetch_add(1, Release);
        notify();
        while NUMBER.load(Acquire) == seen {
            wait();
        }
        seen = seen.wrapping_add(1);
        draw_tiles();
    }
}

fn draw_tiles() {
    // SAFETY: the frame is set before the number changes, and does not change until all helpers are idle.
    let Some(frame) = (unsafe { &*FRAME.0.get() }) else { return };
    // SAFETY: `draw` borrows them all until all helpers are idle.
    let (field, agents, display) = unsafe { (&*frame.field, &*frame.agents, &*frame.display) };
    // SAFETY: as above.
    let renderer = unsafe { &*frame.renderer };
    // SAFETY: as above.
    let panel = frame.panel.map(|panel| unsafe { &*panel });
    // SAFETY: as above.
    let caption = frame.caption.map(|caption| unsafe { &*caption });
    let mut tile: Tile = [0; TILE_WIDTH * TILE_HEIGHT];
    loop {
        let index = NEXT_TILE.fetch_add(1, Relaxed);
        if index >= TILES {
            return;
        }
        if !panel.is_some_and(|panel| panel.hides(index)) {
            renderer.draw_tile(index, field, agents, &mut tile);
        }
        if let Some(panel) = panel {
            panel.draw_tile(index, &mut tile);
        }
        if let Some(title) = frame.title {
            title.draw_tile(index, &mut tile);
        }
        if let Some(caption) = caption {
            caption.draw_tile(index, &mut tile);
        }
        // SAFETY: the counter gives each tile to a single core.
        unsafe { display.draw_tile(index, &mut tile) };
    }
}

/// Sleeps until another core calls `notify`, or for no reason.
fn wait() {
    // SAFETY: only pauses the core.
    unsafe { asm!("wfe", options(nomem, nostack, preserves_flags)) };
}

fn notify() {
    barrier();
    // SAFETY: only wakes the other cores.
    unsafe { asm!("sev", options(nomem, nostack, preserves_flags)) };
}
