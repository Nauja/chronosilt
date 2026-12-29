//! Portable part of the Chrono Silt firmware: what it draws, and how it reads the finger.
//!
//! The simulation is in `crates/core`. `render` is a port of the shaders of `src/webglRenderer.ts`: keep it
//! in step with that file.
#![no_std]

mod font;
pub mod intro;
pub mod panel;
pub mod render;
pub mod touch;
