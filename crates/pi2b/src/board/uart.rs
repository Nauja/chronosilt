//! Log messages on the serial port: GPIO 14 (transmit), 115200 baud.

use super::{Register, gpio, mailbox, wait_for};
use core::fmt;

pub fn init() {
    let base = 0x20_1000;
    Register::new(base + 0x30).write(0);
    gpio::configure(14, gpio::Function::Alt0);
    mailbox::set_clock(mailbox::Clock::Uart, 48_000_000);
    // 48 MHz / (16 * 115200) = 26 + 3/64
    Register::new(base + 0x24).write(26);
    Register::new(base + 0x28).write(3);
    // 8 bits, FIFO; then enable, transmit only.
    Register::new(base + 0x2c).write(0x70);
    Register::new(base + 0x30).write(0x101);
}

pub struct Uart;

impl fmt::Write for Uart {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for byte in s.bytes() {
            wait_for(10_000, || Register::new(0x20_1018).read() & 1 << 5 == 0);
            Register::new(0x20_1000).write(byte as u32);
        }
        Ok(())
    }
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {{
        use core::fmt::Write;
        let _ = writeln!($crate::board::uart::Uart, $($arg)*);
    }};
}
