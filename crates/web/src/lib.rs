//! The simulation as a WebAssembly module. `src/simulation.ts` is the other side of this interface.
//!
//! Functions only take and return numbers. Larger results are read by JavaScript from the module's memory,
//! at the address that a function returns; they are valid until the next call.
//!
//! The website runs a second instance of the module for the sound: see `sound.rs`.
//!
//! There is a single simulation, so JavaScript does not have to manage its lifetime.

#![cfg_attr(target_family = "wasm", no_std)]

extern crate alloc;

mod sound;

use alloc::vec::Vec;
use chronosilt_core::{Clock, Collisions, Metrics, Preset, Settings, Simulation, Tool, Viewport};
use core::cell::RefCell;

/// The allocator that the standard library uses on WebAssembly.
#[cfg(target_family = "wasm")]
#[global_allocator]
static ALLOCATOR: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

/// Stops the module: JavaScript gets a `WebAssembly.RuntimeError`.
#[cfg(target_family = "wasm")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

struct State {
    simulation: Simulation,
    clock: Clock,
    /// For each collision that started during the last step: agent index, x and y from 0 to 1, strength.
    hits: Vec<[f64; 4]>,
    metrics: Metrics,
    /// Wakes, as pairs of points in clip space.
    lines: Vec<[f32; 4]>,
    /// Agents: x and y in clip space, then glow.
    sparks: Vec<[f32; 3]>,
}

/// A value that is made the first time it is used.
struct Global<S>(RefCell<Option<S>>);
// SAFETY: the module has a single thread: it is not built with WebAssembly threads, and has no tests.
unsafe impl<S> Sync for Global<S> {}

impl<S> Global<S> {
    const fn new() -> Self {
        Self(RefCell::new(None))
    }

    fn with<T>(&self, new: impl FnOnce() -> S, f: impl FnOnce(&mut S) -> T) -> T {
        f(self.0.borrow_mut().get_or_insert_with(new))
    }
}

static STATE: Global<State> = Global::new();

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let new = || State {
        simulation: Simulation::new(Viewport::new(700.0, 700.0), 0),
        clock: Clock::default(),
        hits: Vec::new(),
        metrics: Metrics::default(),
        lines: Vec::new(),
        sparks: Vec::new(),
    };
    STATE.with(new, f)
}

/// Starts over with an empty world for a canvas of this size, in CSS pixels.
#[unsafe(no_mangle)]
pub extern "C" fn init(width: f64, height: f64, seed_high: u32, seed_low: u32) {
    let seed = (seed_high as u64) << 32 | seed_low as u64;
    with(|s| s.simulation = Simulation::new(Viewport::new(width, height), seed));
}

#[unsafe(no_mangle)]
pub extern "C" fn resize(width: f64, height: f64) {
    with(|s| s.simulation.resize(Viewport::new(width, height)));
}

#[unsafe(no_mangle)]
pub extern "C" fn cols() -> usize {
    with(|s| s.simulation.viewport().cols)
}

#[unsafe(no_mangle)]
pub extern "C" fn rows() -> usize {
    with(|s| s.simulation.viewport().rows)
}

/// `preset` and `tool` (below) are positions in the lists of `src/simulation.ts`.
#[unsafe(no_mangle)]
pub extern "C" fn reset(preset: u32, count: usize) {
    let preset = match preset {
        1 => Preset::BraidedHighway,
        2 => Preset::TwinVortices,
        3 => Preset::RadialBurst,
        _ => Preset::SpontaneousWhirlpools,
    };
    with(|s| s.simulation.reset(preset, count));
}

#[unsafe(no_mangle)]
pub extern "C" fn clear_sand() {
    with(|s| s.simulation.clear_sand());
}

#[unsafe(no_mangle)]
pub extern "C" fn set_agent_count(count: usize) {
    with(|s| s.simulation.set_agent_count(count));
}

/// `chime_radius` is the distance around a collision, in world units, where others are not reported, and
/// `chime_angle` the smallest angle of a collision, in radians.
#[unsafe(no_mangle)]
pub extern "C" fn configure(
    omega: f64,
    alpha: f64,
    decay: f64,
    tool: u32,
    brush: i32,
    chime_radius: f64,
    chime_angle: f64,
) {
    let tool = if tool == 1 { Tool::Spawn } else { Tool::Stir };
    let collisions = Collisions { radius: chime_radius, angle: chime_angle, ..Collisions::default() };
    with(|s| {
        if s.simulation.settings.collisions.radius != chime_radius {
            s.simulation.forget_collisions();
        }
        s.simulation.settings = Settings { omega, alpha, decay, tool, brush, collisions, ..Settings::default() };
    });
}

/// Adds the seconds elapsed since the last frame, and returns how many times to call `step`.
#[unsafe(no_mangle)]
pub extern "C" fn advance(elapsed: f64) -> usize {
    with(|s| s.clock.advance(elapsed))
}

/// Forgets the time that was not simulated yet.
#[unsafe(no_mangle)]
pub extern "C" fn pause() {
    with(|s| s.clock.reset());
}

/// Runs one step and returns how many collisions started: `hits` has them.
#[unsafe(no_mangle)]
pub extern "C" fn step() -> usize {
    with(|s| {
        let v = *s.simulation.viewport();
        s.hits.clear();
        let hits = s.simulation.step().iter();
        s.hits.extend(hits.map(|h| [h.agent as f64, h.x / v.width, h.y / v.height, h.strength]));
        s.hits.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hits() -> *const [f64; 4] {
    with(|s| s.hits.as_ptr())
}

/// Makes an agent glow, for a collision that plays a chime.
#[unsafe(no_mangle)]
pub extern "C" fn glow(agent: usize) {
    with(|s| {
        if let Some(agent) = s.simulation.agents.get_mut(agent) {
            agent.glow = 1.0;
        }
    });
}

/// Pointer positions go from 0 to 1 across the canvas.
#[unsafe(no_mangle)]
pub extern "C" fn pointer_down(x: f64, y: f64) {
    with(|s| {
        let v = *s.simulation.viewport();
        s.simulation.pointer_down(x * v.width, y * v.height);
    });
}

/// Returns the distance covered, as a part of the size of the canvas.
#[unsafe(no_mangle)]
pub extern "C" fn pointer_move(x: f64, y: f64) -> f64 {
    with(|s| {
        let v = *s.simulation.viewport();
        s.simulation.pointer_move(x * v.width, y * v.height)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn pointer_up() {
    with(|s| s.simulation.pointer_up());
}

/// The sand: `cols * rows` pairs of `f32`.
#[unsafe(no_mangle)]
pub extern "C" fn field() -> *const f32 {
    with(|s| s.simulation.field.as_ptr())
}

/// Eight `f64`: energy, north, east, south, west, curl, curl bias, area.
#[unsafe(no_mangle)]
pub extern "C" fn measure() -> *const Metrics {
    with(|s| {
        s.metrics = s.simulation.measure();
        &raw const s.metrics
    })
}

/// Prepares the vertices of the agents and their wakes, for `lines` and `sparks`.
#[unsafe(no_mangle)]
pub extern "C" fn build_vertices() {
    with(|s| {
        let v = *s.simulation.viewport();
        let clip = |(x, y): (f64, f64)| ((x / v.width * 2.0 - 1.0) as f32, (1.0 - y / v.height * 2.0) as f32);
        s.lines.clear();
        s.sparks.clear();
        for agent in &s.simulation.agents {
            let mut points = agent.trail().iter().copied().chain([(agent.x, agent.y)]);
            let mut a = points.next().unwrap_or_default();
            for b in points {
                // Resizing can leave the two ends of a segment on opposite edges of the world.
                if (a.0 - b.0).abs() <= v.width * 0.5 && (a.1 - b.1).abs() <= v.height * 0.5 {
                    let (from, to) = (clip(a), clip(b));
                    s.lines.push([from.0, from.1, to.0, to.1]);
                }
                a = b;
            }
            let (x, y) = clip((agent.x, agent.y));
            s.sparks.push([x, y, agent.glow as f32]);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn line_count() -> usize {
    with(|s| s.lines.len())
}

#[unsafe(no_mangle)]
pub extern "C" fn lines() -> *const [f32; 4] {
    with(|s| s.lines.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn spark_count() -> usize {
    with(|s| s.sparks.len())
}

#[unsafe(no_mangle)]
pub extern "C" fn sparks() -> *const [f32; 3] {
    with(|s| s.sparks.as_ptr())
}
