# chronosilt-core

The simulation behind [Chrono Silt](https://nauja.github.io/chronosilt/): hundreds of agents that move together without ever seeing each other. Each one leaves its direction of travel in the sand and follows the directions it finds there, while every trace slowly rotates and fades.

This crate has no drawing or input: it gives you the agents and the sand, and you decide what to do with them. It is `no_std` and only needs an allocator, so it runs in browsers and on bare metal.

## Example

```rust
use chronosilt_core::{Clock, Preset, Simulation, Viewport};

// A world shaped like an 800x480 screen, and a seed for the random numbers.
let mut simulation = Simulation::new(Viewport::new(800.0, 480.0), 42);
simulation.reset(Preset::SpontaneousWhirlpools, 350);
simulation.settings.omega = 0.8; // Make the sand turn faster.

// For each frame: turn the elapsed time into steps, then draw.
let mut clock = Clock::default();
for _ in 0..clock.advance(1.0 / 30.0) {
    for hit in simulation.step() {
        println!("agent {} ran into a trail", hit.agent);
    }
}
for agent in &simulation.agents {
    let _position = (agent.x, agent.y);
}
let _sand: &[f32] = &simulation.field; // x and y of each cell, row by row
```

## Main types

| Type | Role |
|---|---|
| `Simulation` | The agents, the sand and the rules; also stirs, spawns agents and resizes the world |
| `Settings` | Trail rotation, steering strength, memory decay, noise and pointer tool |
| `Preset` | Starting layouts |
| `Viewport` | Size of the world and of its grid, from the size of the screen |
| `Clock` | Runs fixed steps from real time, whatever the frame rate |
| `Metrics` | Energy, directions and curl of the sand, for example to play it as sound |
| `sound::Mixer` | The sound of the website and the firmware, from recordings: an ambient chord that follows the sand, wind and chimes |

## Reproducible

The same seed and the same calls always give the same result, bit for bit: mathematical functions come from [`libm`](https://crates.io/crates/libm) instead of the platform.

The rules are explained in the [main README](https://github.com/Nauja/chronosilt#how-it-works) and in the [research paper](https://nauja.github.io/chronosilt/research-paper.pdf).

## License

[MIT](LICENSE)
