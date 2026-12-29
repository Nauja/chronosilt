//! The XPT2046 touch controller, on SPI0 with chip select 1.
//!
//! Its interrupt pin (GPIO 25) also tells when the screen is touched, but it misses light touches: the
//! pressure is measured instead.

use super::{Register, gpio, mailbox, wait_for};
use chronosilt_pi2b::touch::{HOLD, Reading, pressure, settle};

/// The controller accepts 2 MHz at most; slower is steadier.
const SPEED: u32 = 500_000;

const CONTROL: Register = Register::new(0x20_4000);
const FIFO: Register = Register::new(0x20_4004);
const DIVIDER: Register = Register::new(0x20_4008);

const CHIP_SELECT_1: u32 = 1;
const CLEAR: u32 = 3 << 4;
const ACTIVE: u32 = 1 << 7;
const DONE: u32 = 1 << 16;

/// Commands: 12-bit differential readings that leave the screen powered, so that the next one is steadier.
const READ_X: u8 = 0xd1;
const READ_Y: u8 = 0x91;
const READ_Z1: u8 = 0xb1;
const READ_Z2: u8 = 0xc1;
/// Any reading, then power down.
const SLEEP: u8 = 0xd0;

pub fn init() {
    // Pins: 7 is chip select 1, 9 MISO, 10 MOSI, 11 clock.
    for pin in [7, 9, 10, 11] {
        gpio::configure(pin, gpio::Function::Alt0);
    }
    let core = mailbox::clock_rate(mailbox::Clock::Core).filter(|&rate| rate > 0).unwrap_or(250_000_000);
    DIVIDER.write(core.div_ceil(SPEED).next_multiple_of(2));
}

/// Measures where and how hard the screen is touched.
pub fn read() -> Reading {
    let reading = measure().unwrap_or_default();
    convert(SLEEP);
    reading
}

fn measure() -> Option<Reading> {
    // The first reading after a pause is not reliable.
    convert(READ_Z1)?;
    // A light contact flickers: keep the best of a few tries.
    let mut best = 0;
    for _ in 0..3 {
        best = best.max(pressure(convert(READ_Z1)?, convert(READ_Z2)?));
    }
    let position = if best >= HOLD { read_position() } else { None };
    Some(Reading { pressure: best, position })
}

fn read_position() -> Option<(u16, u16)> {
    let axis = |command| {
        // Left over from the other axis.
        convert(command)?;
        settle(|| convert(command))
    };
    Some((axis(READ_X)?, axis(READ_Y)?))
}

/// One conversion: 8 bits out, then the 12-bit result in the next 16.
fn convert(command: u8) -> Option<u16> {
    CONTROL.write(CHIP_SELECT_1 | CLEAR | ACTIVE);
    // The FIFO holds 16 bytes, so 3 always fit.
    for byte in [command, 0, 0] {
        FIFO.write(byte as u32);
    }
    let done = wait_for(1_000, || CONTROL.read() & DONE != 0);
    let bytes = [FIFO.read(), FIFO.read(), FIFO.read()];
    CONTROL.write(CHIP_SELECT_1);
    done.then_some(((bytes[1] << 8 | bytes[2]) >> 3 & 0xfff) as u16)
}
