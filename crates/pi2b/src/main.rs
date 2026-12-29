//! Chrono Silt without an operating system, on a Raspberry Pi 2B with the Waveshare 5inch HDMI LCD.
#![cfg_attr(target_os = "none", no_std, no_main)]

#[cfg(target_os = "none")]
extern crate alloc;

#[cfg(target_os = "none")]
mod board;
#[cfg(target_os = "none")]
mod firmware;

#[cfg(not(target_os = "none"))]
fn main() {
    eprintln!("This is a Raspberry Pi firmware. Run ./make-sdcard.sh to build it.");
}
