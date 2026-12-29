//! GPIO pins.

use super::{Register, delay};

#[derive(Clone, Copy)]
#[repr(u32)]
pub enum Function {
    Output = 1,
    Alt0 = 4,
}

/// The green activity LED of the Raspberry Pi 2B.
const LED: usize = 47;

pub fn configure(pin: usize, function: Function) {
    let select = Register::new(0x20_0000 + pin / 10 * 4);
    let shift = pin % 10 * 3;
    select.write(select.read() & !(7 << shift) | (function as u32) << shift);
}

/// Blinks the activity LED forever, to tell that the firmware stopped.
pub fn blink_forever() -> ! {
    configure(LED, Function::Output);
    let (set, clear) = (Register::new(0x20_0020), Register::new(0x20_002c));
    loop {
        set.write(1 << (LED - 32));
        delay(150_000);
        clear.write(1 << (LED - 32));
        delay(150_000);
    }
}
