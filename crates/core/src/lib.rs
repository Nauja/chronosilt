//! The Chrono Silt simulation: agents that write their direction in sand that rotates and fades.
//!
//! The website (`crates/web`) and the Raspberry Pi firmware (`crates/pi2b`) both run this code, and add
//! their own drawing and input. The firmware also uses `sound`; the website has the Web Audio of browsers.
#![no_std]

extern crate alloc;

pub mod math;
mod metrics;
mod rng;
mod sim;
pub mod sound;
mod viewport;

pub use metrics::Metrics;
pub use rng::Rng;
pub use sim::{Agent, Collisions, ETA, Hit, MAX_AGENTS, MAX_TURN, Preset, SPEED, Settings, Simulation, Tool};
pub use viewport::Viewport;

/// Runs the examples of the README as tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

/// Duration of a simulation step, in seconds.
pub const DT: f64 = 0.016;

/// Most simulation steps to run in one frame; beyond this, a slow display drops time instead of catching up.
const MAX_STEPS: f64 = 5.0;

/// Turns real time into fixed steps, so that the speed does not depend on the display's refresh rate.
#[derive(Default)]
pub struct Clock {
    accumulator: f64,
}

impl Clock {
    /// Adds the seconds elapsed since the last frame, and returns how many steps to run.
    pub fn advance(&mut self, elapsed: f64) -> usize {
        self.accumulator = f64::min(self.accumulator + elapsed, MAX_STEPS * DT);
        let mut steps = 0;
        while self.accumulator >= DT {
            self.accumulator -= DT;
            steps += 1;
        }
        steps
    }

    /// Forgets the time that was not simulated yet.
    pub fn reset(&mut self) {
        self.accumulator = 0.0;
    }
}
