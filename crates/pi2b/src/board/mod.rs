//! The Raspberry Pi 2B, without an operating system.

pub mod cores;
pub mod display;
pub mod gpio;
mod heap;
pub mod mailbox;
pub mod sound;
pub mod touch;
pub mod uart;

core::arch::global_asm!(include_str!("boot.s"));

/// Where the BCM2836 maps its peripherals.
const PERIPHERALS: usize = 0x3f00_0000;

/// A 32-bit hardware register.
#[derive(Clone, Copy)]
struct Register(*mut u32);

impl Register {
    const fn new(offset: usize) -> Self {
        Self((PERIPHERALS + offset) as *mut u32)
    }

    fn read(self) -> u32 {
        // SAFETY: every register in this module is a valid peripheral address, mapped as device memory.
        unsafe { self.0.read_volatile() }
    }

    fn write(self, value: u32) {
        // SAFETY: as above.
        unsafe { self.0.write_volatile(value) }
    }
}

/// Waits until all previous memory accesses are visible to the other cores and to the hardware.
pub fn barrier() {
    // SAFETY: a barrier has no other effect.
    unsafe { core::arch::asm!("dsb", options(nostack, preserves_flags)) };
}

/// Microseconds since power-on. Wraps after 71 minutes: only subtract, with `wrapping_sub`.
pub fn micros() -> u32 {
    Register::new(0x3004).read()
}

pub fn delay(duration: u32) {
    let start = micros();
    while micros().wrapping_sub(start) < duration {}
}

/// Polls until `done`, for up to `timeout` microseconds. Returns whether it was.
fn wait_for(timeout: u32, mut done: impl FnMut() -> bool) -> bool {
    let start = micros();
    while !done() {
        if micros().wrapping_sub(start) > timeout {
            return false;
        }
    }
    true
}

/// A seed from the hardware random number generator, so that no two runs are alike.
pub fn random_seed() -> u64 {
    let (control, status, data) = (Register::new(0x10_4000), Register::new(0x10_4004), Register::new(0x10_4008));
    // The first numbers are not random enough: the hardware discards this many.
    status.write(0x4_0000);
    control.write(1);
    let word = || {
        // The clock is a fair substitute if the generator does not answer.
        if wait_for(500_000, || status.read() >> 24 != 0) { data.read() } else { micros() }
    };
    (word() as u64) << 32 | word() as u64
}
