//! Requests to the VideoCore firmware, which owns the display and the clocks. Core 0 only.

use super::{Register, barrier, wait_for};

/// The request buffer: a fixed address in the memory that `boot.s` leaves uncached, above the firmware
/// and far below the VideoCore's own memory.
const BUFFER: *mut u32 = 0x1000_0000 as *mut u32;
/// Channel for requests made of property tags.
const CHANNEL: u32 = 8;

#[derive(Clone, Copy)]
#[repr(u32)]
pub enum Clock {
    Uart = 2,
    Arm = 3,
    Core = 4,
}

/// Sends one property tag and returns its reply, or `None` if the firmware does not know the tag.
pub fn call<const N: usize>(tag: u32, values: [u32; N]) -> Option<[u32; N]> {
    let mut replies = [values];
    call_all([tag], &mut replies).then_some(replies[0])
}

/// Sends several tags at once and overwrites their values with the replies.
/// Returns whether all of them were answered.
pub fn call_all<const N: usize, const TAGS: usize>(tags: [u32; TAGS], values: &mut [[u32; N]; TAGS]) -> bool {
    // SAFETY: the buffer is only used here, by core 0, and is mapped as uncached normal memory.
    let write = |i: usize, value: u32| unsafe { BUFFER.add(i).write_volatile(value) };
    let read = |i: usize| unsafe { BUFFER.add(i).read_volatile() };

    let size = 3 + TAGS * (3 + N);
    write(0, size as u32 * 4);
    write(1, 0);
    let start = |i: usize| 2 + i * (3 + N);
    for (i, (tag, values)) in tags.iter().zip(values.iter()).enumerate() {
        write(start(i), *tag);
        write(start(i) + 1, N as u32 * 4);
        write(start(i) + 2, 0);
        for (j, value) in values.iter().enumerate() {
            write(start(i) + 3 + j, *value);
        }
    }
    write(size - 1, 0);
    barrier();

    let (inbox, inbox_status) = (Register::new(0xb880), Register::new(0xb898));
    let (outbox, outbox_status) = (Register::new(0xb8a0), Register::new(0xb8b8));
    // The VideoCore sees memory at 0xc0000000 without its cache.
    let message = BUFFER as u32 | 0xc000_0000 | CHANNEL;
    let answered = wait_for(1_000_000, || outbox_status.read() & 1 << 31 == 0)
        && {
            outbox.write(message);
            wait_for(1_000_000, || inbox_status.read() & 1 << 30 == 0 && inbox.read() == message)
        };
    barrier();
    if !answered || read(1) != 0x8000_0000 {
        return false;
    }
    let mut known = true;
    for (i, values) in values.iter_mut().enumerate() {
        known &= read(start(i) + 2) & 1 << 31 != 0;
        for (j, value) in values.iter_mut().enumerate() {
            *value = read(start(i) + 3 + j);
        }
    }
    known
}

pub fn clock_rate(clock: Clock) -> Option<u32> {
    call(0x3_0002, [clock as u32, 0]).map(|reply| reply[1])
}

pub fn set_clock(clock: Clock, rate: u32) {
    call(0x3_8002, [clock as u32, rate, 0]);
}

/// The processor starts at a reduced speed, and stays there unless asked.
pub fn run_at_full_speed() {
    if let Some([_, max]) = call(0x3_0004, [Clock::Arm as u32, 0]) {
        set_clock(Clock::Arm, max);
    }
}
