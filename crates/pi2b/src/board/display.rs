//! The HDMI output: a double-buffered 800x480 framebuffer.

use super::{barrier, mailbox};
use chronosilt_pi2b::render::{SCREEN_HEIGHT, SCREEN_WIDTH, TILE_WIDTH, Tile, tile_position};

pub struct Display {
    framebuffer: *mut u32,
    /// Length of a line in memory, in pixels.
    stride: usize,
    swap_red_blue: bool,
    /// Which of the two buffers is not on screen.
    hidden: usize,
}

// SAFETY: the pointer is to the framebuffer, which any core may write; `draw_tile` states the conditions.
unsafe impl Sync for Display {}

impl Display {
    pub fn new() -> Option<Self> {
        let (width, height) = (SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32);
        let mut values = [
            [width, height],     // Physical size
            [width, height * 2], // Virtual size: two screens, one above the other
            [0, 0],              // Offset
            [32, 0],             // Bits per pixel
            [1, 0],              // Pixel order: red first
            [4096, 0],           // Allocate, with this alignment
            [0, 0],              // Get the length of a line
        ];
        let tags = [0x4_8003, 0x4_8004, 0x4_8009, 0x4_8005, 0x4_8006, 0x4_0001, 0x4_0008];
        mailbox::call_all(tags, &mut values);
        let [physical, virtual_size, _, depth, order, [address, size], pitch] = values;
        let usable = physical == [width, height]
            && virtual_size[1] >= height * 2
            && depth[0] == 32
            && address != 0
            && size >= pitch[0] * height * 2;
        usable.then_some(Self {
            // From a VideoCore address to a processor one.
            framebuffer: (address & 0x3fff_ffff) as *mut u32,
            stride: pitch[0] as usize / 4,
            swap_red_blue: order[0] == 0,
            hidden: 1,
        })
    }

    /// Copies a tile into the hidden buffer.
    ///
    /// # Safety
    /// No other core may be writing the same tile.
    pub unsafe fn draw_tile(&self, index: usize, tile: &mut Tile) {
        if self.swap_red_blue {
            for pixel in tile.iter_mut() {
                *pixel = pixel.swap_bytes() >> 8;
            }
        }
        let (x, y) = tile_position(index);
        let first = (self.hidden * SCREEN_HEIGHT + y) * self.stride + x;
        for (y, line) in tile.as_chunks::<TILE_WIDTH>().0.iter().enumerate() {
            // SAFETY: `new` checked that both buffers fit in the framebuffer; the caller has this tile to itself.
            unsafe { copy_line(line, self.framebuffer.add(first + y * self.stride)) };
        }
        barrier();
    }

    /// Shows the hidden buffer at the next vertical sync, and waits for it.
    pub fn show(&mut self) {
        mailbox::call(0x4_8009, [0, (self.hidden * SCREEN_HEIGHT) as u32]);
        self.hidden ^= 1;
        mailbox::call(0x4_800e, [0]);
    }
}

/// Copies a line in blocks of 64 bytes: the framebuffer is not cached, and is much faster to write this way.
///
/// # Safety
/// `to` must be valid for writing a line.
unsafe fn copy_line(line: &[u32; TILE_WIDTH], to: *mut u32) {
    const BLOCK: usize = 16;
    const _: () = assert!(TILE_WIDTH.is_multiple_of(BLOCK));
    // SAFETY: the loop reads and writes exactly one line.
    unsafe {
        core::arch::asm!(
            "2:",
            "pld [{from}, #128]",
            "vldmia {from}!, {{d0-d7}}",
            "subs {blocks}, {blocks}, #1",
            "vstmia {to}!, {{d0-d7}}",
            "bne 2b",
            from = inout(reg) line.as_ptr() => _,
            to = inout(reg) to => _,
            blocks = inout(reg) TILE_WIDTH / BLOCK => _,
            out("d0") _, out("d1") _, out("d2") _, out("d3") _,
            out("d4") _, out("d5") _, out("d6") _, out("d7") _,
            options(nostack),
        )
    };
}
