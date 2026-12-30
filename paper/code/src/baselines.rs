//! Simplified versions of existing models, which the paper compares with this work.

use chronosilt_core::math::{hypot, sqrt, wrap};
use chronosilt_core::{Agent, DT, MAX_TURN, Rng, SPEED, Settings};
use std::f64::consts::PI;

/// Agents steer like in this work, but toward the mean heading of their neighbors instead of the sand.
pub struct Vicsek {
    pub agents: Vec<Agent>,
    size: f64,
    /// Turning rate of every agent, in rad/s: not zero for the chiral type.
    spin: f64,
    settings: Settings,
    rng: Rng,
}

impl Vicsek {
    /// Agents see each other up to this distance.
    const RADIUS: f64 = 0.06;

    pub fn new(agents: Vec<Agent>, size: f64, spin: f64, settings: Settings, seed: u64) -> Self {
        Self { agents, size, spin, settings, rng: Rng::new(seed) }
    }

    pub fn step(&mut self) {
        let Self { agents, size, spin, settings, rng } = self;
        let headings: Vec<_> = agents.iter().map(|a| (libm::cos(a.psi), libm::sin(a.psi))).collect();
        let distance = |a: f64, b: f64| f64::min((a - b).abs(), *size - (a - b).abs());
        // All agents read the same headings: positions and headings only change after this.
        let turns: Vec<f64> = agents
            .iter()
            .zip(&headings)
            .map(|(a, (hx, hy))| {
                let (mut x, mut y, mut n) = (0.0, 0.0, 0.0);
                for (b, h) in agents.iter().zip(&headings) {
                    let (dx, dy) = (distance(a.x, b.x), distance(a.y, b.y));
                    if dx * dx + dy * dy < Self::RADIUS * Self::RADIUS {
                        x += h.0;
                        y += h.1;
                        n += 1.0;
                    }
                }
                // An agent always sees itself, so `n` is not zero.
                let (x, y) = (x / n, y / n);
                let angle = libm::atan2(hx * y - hy * x, hx * x + hy * y);
                (settings.alpha * hypot(x, y) * angle).clamp(-MAX_TURN, MAX_TURN)
            })
            .collect();
        for (a, turn) in agents.iter_mut().zip(turns) {
            a.psi += (turn + *spin) * DT + settings.noise * sqrt(DT) * rng.gaussian();
            advance(a, SPEED * DT, *size);
        }
    }
}

pub const PHYSARUM_AGENTS: usize = 6000;
/// Cells per side of the trail map.
pub const PHYSARUM_CELLS: usize = 200;

/// Agents follow the strongest scalar trail, after Jones (2010).
pub struct Physarum {
    pub agents: Vec<Agent>,
    pub trail: Vec<f32>,
    rng: Rng,
}

impl Physarum {
    const SENSOR_DISTANCE: f64 = 9.0 / PHYSARUM_CELLS as f64;
    const SENSOR_ANGLE: f64 = PI / 8.0;
    const TURN: f64 = PI / 4.0;
    const DEPOSIT: f32 = 5.0;
    const DECAY: f32 = 0.9;

    pub fn new(agents: Vec<Agent>, seed: u64) -> Self {
        Self { agents, trail: vec![0.0; PHYSARUM_CELLS * PHYSARUM_CELLS], rng: Rng::new(seed) }
    }

    pub fn step(&mut self) {
        let Self { agents, trail, rng } = self;
        for a in agents.iter_mut() {
            let sense = |angle: f64| {
                let (x, y) = (libm::cos(a.psi + angle), libm::sin(a.psi + angle));
                trail[cell(wrap(a.x + Self::SENSOR_DISTANCE * x, 1.0), wrap(a.y + Self::SENSOR_DISTANCE * y, 1.0))]
            };
            let (left, ahead, right) = (sense(-Self::SENSOR_ANGLE), sense(0.0), sense(Self::SENSOR_ANGLE));
            if ahead > left && ahead > right {
                // Keep going.
            } else if ahead < left && ahead < right {
                a.psi += if rng.random() < 0.5 { Self::TURN } else { -Self::TURN };
            } else if left < right {
                a.psi += Self::TURN;
            } else if right < left {
                a.psi -= Self::TURN;
            }
            advance(a, 1.0 / PHYSARUM_CELLS as f64, 1.0);
        }
        for a in agents.iter() {
            trail[cell(a.x, a.y)] += Self::DEPOSIT;
        }

        const N: usize = PHYSARUM_CELLS;
        let old = std::mem::take(trail);
        let near = |i: usize| [(i + N - 1) % N, i, (i + 1) % N];
        for y in 0..N {
            for x in 0..N {
                let sum: f32 = near(y).iter().flat_map(|y| near(x).map(|x| old[y * N + x])).sum();
                trail.push(sum / 9.0 * Self::DECAY);
            }
        }
    }
}

fn cell(x: f64, y: f64) -> usize {
    let index = |v: f64| ((v * PHYSARUM_CELLS as f64) as usize).min(PHYSARUM_CELLS - 1);
    index(y) * PHYSARUM_CELLS + index(x)
}

fn advance(a: &mut Agent, distance: f64, size: f64) {
    a.x = wrap(a.x + distance * libm::cos(a.psi), size);
    a.y = wrap(a.y + distance * libm::sin(a.psi), size);
}
