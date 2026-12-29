//! The headphone jack: two outputs of the pulse-width modulator (PWM), fed from memory by the DMA controller
//! without the processor.

use super::gpio::{self, Function};
use super::{Register, barrier, delay, wait_for};
use chronosilt_core::sound::{Frame, SAMPLE_RATE};

/// Memory that the DMA controller reads: a fixed address in the part that `boot.s` leaves uncached, after the
/// buffer of `mailbox`. First its instructions, then the frames, which it plays in a loop.
const CONTROL: *mut u32 = 0x1001_0000 as *mut u32;
const RING: *mut [u32; 2] = 0x1001_0100 as *mut [u32; 2];
/// Frames in the loop: 171 ms.
const SIZE: usize = 8192;
/// Frames to keep ready, 50 ms: enough for the longest time between two calls of `fill`, and the delay of sounds.
const READY: usize = 2400;
/// Where to continue after `fill` came too late, in frames after the one that is playing.
const MARGIN: usize = 256;

/// The modulator counts to this for each frame, from a clock of 250 MHz.
const RANGE: u32 = (250_000_000 + SAMPLE_RATE / 2) / SAMPLE_RATE;
/// The level of silence.
const MIDDLE: f32 = RANGE as f32 / 2.0;

const CLOCK_CONTROL: Register = Register::new(0x10_10a0);
const CLOCK_DIVISOR: Register = Register::new(0x10_10a4);
/// Clock registers ignore writes without it.
const PASSWORD: u32 = 0x5a << 24;

const PWM: usize = 0x20_c000;
/// The input of the modulator, as the DMA controller sees it.
const PWM_INPUT: u32 = 0x7e20_c018;
/// The number of the PWM among the devices that ask the DMA controller for data.
const PWM_REQUEST: u32 = 5;

/// A channel that the VideoCore does not use.
const CHANNEL: usize = 5;
const DMA: usize = 0x7000 + CHANNEL * 0x100;
const DMA_SOURCE: Register = Register::new(DMA + 0x0c);

pub struct Output {
    /// The next frame to write.
    next: usize,
    /// What rounding left out of the last frame. Adding it to the next one makes the noise inaudible.
    error: Frame,
}

impl Output {
    /// Starts playing silence. Returns `None` if there is no sound hardware, as in an emulator.
    pub fn new() -> Option<Self> {
        CLOCK_CONTROL.write(PASSWORD | 1 << 5); // Stop
        wait_for(10_000, || CLOCK_CONTROL.read() & 1 << 7 == 0);
        CLOCK_DIVISOR.write(PASSWORD | 2 << 12); // Half of 500 MHz
        const SOURCE: u32 = 6; // PLLD
        CLOCK_CONTROL.write(PASSWORD | SOURCE);
        delay(10);
        CLOCK_CONTROL.write(PASSWORD | SOURCE | 1 << 4); // Start
        delay(100);

        let (control, status, requests) = (Register::new(PWM), Register::new(PWM + 4), Register::new(PWM + 8));
        control.write(0);
        delay(10);
        Register::new(PWM + 0x10).write(RANGE);
        Register::new(PWM + 0x20).write(RANGE);
        // Both channels on, taking turns to read the queue, which starts empty.
        control.write(1 | 1 << 5 | 1 << 6 | 1 << 8 | 1 << 13);
        delay(10);
        if status.read() & 1 << 1 == 0 {
            return None; // The queue has to be empty.
        }

        // A slow rise from 0 to the level of silence, instead of a loud click.
        for i in 0..SIZE {
            let part = f32::min(1.0, i as f32 / READY as f32);
            let level = (MIDDLE * part * part * (3.0 - 2.0 * part)) as u32;
            // SAFETY: inside the ring, which only this module uses.
            unsafe { RING.add(i).write_volatile([level; 2]) };
        }
        let instructions = [
            PWM_REQUEST << 16 | 1 << 8 | 1 << 6 | 1 << 3, // From memory, when the PWM asks for it
            bus_address(RING as usize),
            PWM_INPUT,
            (SIZE * size_of::<[u32; 2]>()) as u32,
            0,
            bus_address(CONTROL as usize), // Then the same again
            0,
            0,
        ];
        for (i, value) in instructions.into_iter().enumerate() {
            // SAFETY: as above, before the ring.
            unsafe { CONTROL.add(i).write_volatile(value) };
        }
        barrier();

        // Only now, so that no sound comes out of an output that is not ready.
        gpio::configure(40, Function::Alt0);
        gpio::configure(45, Function::Alt0);
        requests.write(1 << 31 | 7 << 8 | 7);
        let enabled = Register::new(0x7ff0);
        enabled.write(enabled.read() | 1 << CHANNEL);
        let dma = Register::new(DMA);
        dma.write(1 << 31); // Reset
        delay(10);
        Register::new(DMA + 4).write(bus_address(CONTROL as usize));
        barrier();
        dma.write(15 << 20 | 8 << 16 | 1); // Go, before most other users of the memory
        Some(Self { next: READY, error: [0.0; 2] })
    }

    /// Asks for the frames that are missing. Has to be called at least every 50 ms.
    pub fn fill(&mut self, mut render: impl FnMut(&mut [Frame])) {
        let playing = (DMA_SOURCE.read().wrapping_sub(bus_address(RING as usize)) / 8) as usize % SIZE;
        let mut ready = (self.next + SIZE - playing) % SIZE;
        if ready > READY {
            // It played past the last frame.
            self.next = (playing + MARGIN) % SIZE;
            ready = MARGIN;
        }
        let mut frames = [[0.0; 2]; 128];
        let mut missing = READY - ready;
        while missing > 0 {
            let count = missing.min(frames.len());
            render(&mut frames[..count]);
            for &[left, right] in &frames[..count] {
                // The first output, on pin 40, is the right side.
                let frame = [self.level(right, 0), self.level(left, 1)];
                // SAFETY: inside the ring, which only this module uses.
                unsafe { RING.add(self.next).write_volatile(frame) };
                self.next = (self.next + 1) % SIZE;
            }
            missing -= count;
        }
        barrier();
    }

    fn level(&mut self, value: f32, output: usize) -> u32 {
        let wanted = MIDDLE + value.clamp(-0.99, 0.99) * MIDDLE + self.error[output];
        let level = wanted as u32;
        self.error[output] = wanted - level as f32;
        level
    }
}

/// The address of some memory for the DMA controller, without the cache of the VideoCore.
fn bus_address(address: usize) -> u32 {
    address as u32 | 0xc000_0000
}
