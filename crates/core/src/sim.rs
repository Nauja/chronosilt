//! The simulation itself.
//!
//! Agents use double precision and the sand is stored in single precision. `tests/reference.rs` checks
//! that results stay the same bit for bit: the order of operations matters.

use crate::math::{floor, hypot, sqrt, wrap, wrap_far};
use crate::{DT, Rng, Viewport};
use alloc::{vec, vec::Vec};
use core::f64::consts::PI;

/// Speed of agents, in world units per second.
pub const SPEED: f64 = 0.28;
const LOOK: f64 = 0.018;
/// How much of a cell an agent overwrites with its heading, from 0 to 1.
pub const ETA: f64 = 0.35;
/// Steering-rate cap (rad/s): keeps the turning radius SPEED / MAX_TURN at 2.5 grid cells or more.
pub const MAX_TURN: f64 = 0.4 * 90.0 * SPEED;


/// Most agents there can be.
pub const MAX_AGENTS: usize = 900;

/// Starting layout.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Preset {
    #[default]
    SpontaneousWhirlpools,
    BraidedHighway,
    TwinVortices,
    RadialBurst,
}

/// What dragging on the sand does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tool {
    /// Swirls the sand.
    #[default]
    Stir,
    /// Adds agents, in place of the oldest ones.
    Spawn,
}

/// Which collisions are reported. This has no effect on how agents move.
#[derive(Clone, Copy, Debug)]
pub struct Collisions {
    /// The weakest trail that an agent can run into, from 0 to 1.
    pub strength: f64,
    /// The smallest angle between an agent and the trail that it runs into, in radians.
    pub angle: f64,
    /// Hits this close to a collision that is still going belong to it, and are not reported.
    pub radius: f64,
    /// A collision ends after this many seconds without a hit.
    pub quiet: f64,
    /// A glowing agent fades over this many seconds: about the length of a chime.
    pub glow: f64,
}

impl Default for Collisions {
    fn default() -> Self {
        Self { strength: 0.25, angle: 50.0 * PI / 180.0, radius: 0.15, quiet: 0.6, glow: 1.2 }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// Trail rotation, in rad/s.
    pub omega: f64,
    /// Steering strength.
    pub alpha: f64,
    /// Memory decay: the part of a trace that is left after a step.
    pub decay: f64,
    /// Angular noise, in rad/s^(1/2).
    pub noise: f64,
    pub tool: Tool,
    /// Radius of the stir brush, in cells.
    pub brush: i32,
    pub collisions: Collisions,
}

impl Default for Settings {
    fn default() -> Self {
        Self { omega: 0.55, alpha: 4.5, decay: 0.988, noise: 0.15, tool: Tool::Stir, brush: 5, collisions: Collisions::default() }
    }
}

#[derive(Clone, Copy)]
pub struct Agent {
    pub x: f64,
    pub y: f64,
    pub psi: f64,
    /// Brightness of the glow, from 0 to 1.
    pub glow: f64,
    colliding: bool,
    trail_len: usize,
    trail: [(f64, f64); 4],
}

impl Agent {
    pub const fn new(x: f64, y: f64, psi: f64) -> Self {
        Self { x, y, psi, glow: 0.0, colliding: false, trail_len: 0, trail: [(0.0, 0.0); 4] }
    }

    fn random(rng: &mut Rng, v: &Viewport) -> Self {
        Self::new(rng.random() * v.width, rng.random() * v.height, rng.random() * PI * 2.0)
    }

    /// Previous positions, oldest first.
    pub fn trail(&self) -> &[(f64, f64)] {
        &self.trail[..self.trail_len]
    }

    /// Records the current position, forgetting the oldest one when the trail is full.
    pub fn push_trail(&mut self) {
        if self.trail_len == self.trail.len() {
            self.trail.copy_within(1.., 0);
            self.trail_len -= 1;
        }
        self.trail[self.trail_len] = (self.x, self.y);
        self.trail_len += 1;
    }
}

/// The start of a collision: a stream of agents that runs into a trail that crosses its path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Index of the agent that hit first.
    pub agent: usize,
    pub x: f64,
    pub y: f64,
    /// Harder collisions are closer to 1.
    pub strength: f64,
}

struct Collision {
    x: f64,
    y: f64,
    last: f64,
}

pub struct Simulation {
    pub settings: Settings,
    /// The sand: x and y of each cell, row by row.
    pub field: Vec<f32>,
    /// From the oldest to the newest.
    pub agents: Vec<Agent>,
    /// The number of agents asked for, which spawning does not exceed.
    agent_count: usize,
    viewport: Viewport,
    rng: Rng,
    /// Seconds simulated so far.
    time: f64,
    /// Per-cell heading sums and agent counts for the current step's deposits.
    deposit_sum: Vec<f32>,
    deposit_count: Vec<u32>,
    touched: Vec<usize>,
    collisions: Vec<Collision>,
    hits: Vec<Hit>,
    /// Where the pointer was, while it is down.
    brush: Option<(f64, f64)>,
}

impl Simulation {
    /// Clear sand and no agents. Call `reset` to add some.
    pub fn new(viewport: Viewport, seed: u64) -> Self {
        let cells = viewport.cells();
        Self {
            settings: Settings::default(),
            field: vec![0.0; cells * 2],
            agents: Vec::with_capacity(MAX_AGENTS),
            agent_count: 0,
            viewport,
            rng: Rng::new(seed),
            time: 0.0,
            deposit_sum: vec![0.0; cells * 2],
            deposit_count: vec![0; cells],
            touched: Vec::with_capacity(MAX_AGENTS),
            collisions: Vec::with_capacity(64),
            hits: Vec::with_capacity(64),
            brush: None,
        }
    }

    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    /// Starts over from a preset, with this many agents.
    pub fn reset(&mut self, preset: Preset, count: usize) {
        self.field.fill(0.0);
        self.forget_collisions();
        self.agents.clear();
        self.agent_count = count.min(MAX_AGENTS);
        let (v, rng) = (&self.viewport, &mut self.rng);
        for i in 0..self.agent_count {
            let mut agent = Agent::random(rng, v);
            let even = i % 2 == 0;
            match preset {
                Preset::SpontaneousWhirlpools => {}
                Preset::BraidedHighway => {
                    let (lane, heading) = if even { (0.43, 0.0) } else { (0.57, PI) };
                    agent.x = rng.random() * v.width;
                    agent.y = lane * v.height + (rng.random() - 0.5) * 0.05;
                    agent.psi = heading + (rng.random() - 0.5) * 0.25;
                }
                Preset::TwinVortices => {
                    let (cx, turn) = if even { (0.34, PI * 0.5) } else { (0.66, -PI * 0.5) };
                    let a = rng.random() * PI * 2.0;
                    let r = 0.04 + rng.random() * 0.14;
                    agent.x = wrap(cx * v.width + libm::cos(a) * r, v.width);
                    agent.y = wrap(v.height * 0.5 + libm::sin(a) * r, v.height);
                    agent.psi = a + turn;
                }
                Preset::RadialBurst => {
                    let a = i as f64 / count as f64 * PI * 2.0 + (rng.random() - 0.5) * 0.1;
                    let r = rng.random() * 0.03;
                    agent.x = v.width * 0.5 + libm::cos(a) * r;
                    agent.y = v.height * 0.5 + libm::sin(a) * r;
                    agent.psi = a;
                }
            }
            self.agents.push(agent);
        }
    }

    /// Ends the collisions that are still going. To call after a change of `Collisions::radius`: those of a smaller
    /// radius are close together, and would silence most of the world with a larger one.
    pub fn forget_collisions(&mut self) {
        self.collisions.clear();
    }

    pub fn clear_sand(&mut self) {
        self.field.fill(0.0);
    }

    /// Adds or removes agents, keeping the sand.
    pub fn set_agent_count(&mut self, count: usize) {
        let count = count.min(MAX_AGENTS);
        self.agent_count = count;
        while self.agents.len() < count {
            self.agents.push(Agent::random(&mut self.rng, &self.viewport));
        }
        self.agents.truncate(count);
    }

    /// Changes the size of the world, keeping its content centered.
    pub fn resize(&mut self, next: Viewport) {
        let previous = core::mem::replace(&mut self.viewport, next);
        if next == previous {
            return;
        }
        let offset_x = (next.width - previous.width) * 0.5;
        let offset_y = (next.height - previous.height) * 0.5;
        let mut field = vec![0.0; next.cells() * 2];
        for y in 0..next.rows {
            for x in 0..next.cols {
                let wx = (x as f64 + 0.5) / next.cols as f64 * next.width - offset_x;
                let wy = (y as f64 + 0.5) / next.rows as f64 * next.height - offset_y;
                if !(0.0..previous.width).contains(&wx) || !(0.0..previous.height).contains(&wy) {
                    continue;
                }
                let col = (previous.col(wx) as usize).min(previous.cols - 1);
                let row = (previous.row(wy) as usize).min(previous.rows - 1);
                let (from, to) = ((row * previous.cols + col) * 2, (y * next.cols + x) * 2);
                field[to..to + 2].copy_from_slice(&self.field[from..from + 2]);
            }
        }
        self.field = field;
        self.deposit_sum = vec![0.0; next.cells() * 2];
        self.deposit_count = vec![0; next.cells()];

        let moved = |x: f64, y: f64| (wrap_far(x + offset_x, next.width), wrap_far(y + offset_y, next.height));
        for agent in &mut self.agents {
            (agent.x, agent.y) = moved(agent.x, agent.y);
            for point in &mut agent.trail[..agent.trail_len] {
                *point = moved(point.0, point.1);
            }
        }
    }

    /// Runs one step of `DT` seconds. Returns the collisions that started during it.
    pub fn step(&mut self) -> &[Hit] {
        let v = self.viewport;
        let (cols, rows) = (v.cols, v.rows);
        let Settings { omega, alpha, decay, noise, collisions, .. } = self.settings;
        let f = &mut self.field[..];
        let noise_scale = noise * sqrt(DT);

        self.time += DT;
        let now = self.time;
        self.collisions.retain(|c| now - c.last < collisions.quiet);
        self.hits.clear();

        // Agents update simultaneously: all of them read the same field, and deposits are only applied after this loop.
        for (index, a) in self.agents.iter_mut().enumerate() {
            a.glow = f64::max(0.0, a.glow - DT / collisions.glow);
            let (hx, hy) = (libm::cos(a.psi), libm::sin(a.psi));
            let (px, py) = (wrap(a.x + LOOK * hx, v.width), wrap(a.y + LOOK * hy, v.height));
            let (gx, gy) = (px / v.width * cols as f64 - 0.5, py / v.height * rows as f64 - 0.5);
            let (x0, y0) = (floor(gx), floor(gy));
            let (fx, fy) = (gx - x0 as f64, gy - y0 as f64);
            let (ix0, ix1) = (wrap_cell(x0, cols), wrap_cell(x0 + 1, cols));
            let (iy0, iy1) = (wrap_cell(y0, rows), wrap_cell(y0 + 1, rows));
            let corners = [
                ((iy0 * cols + ix0) * 2, (1.0 - fx) * (1.0 - fy)),
                ((iy0 * cols + ix1) * 2, fx * (1.0 - fy)),
                ((iy1 * cols + ix0) * 2, (1.0 - fx) * fy),
                ((iy1 * cols + ix1) * 2, fx * fy),
            ];
            let (mut sx, mut sy) = (0.0, 0.0);
            for (k, w) in corners {
                sx += f[k] as f64 * w;
                sy += f[k + 1] as f64 * w;
            }

            let mag = hypot(sx, sy);
            let noise = self.rng.gaussian() * noise_scale;
            if mag > 1e-4 {
                let dp = libm::atan2(hx * sy - hy * sx, hx * sx + hy * sy);
                a.psi += (alpha * mag * dp).clamp(-MAX_TURN, MAX_TURN) * DT + noise;
                let angle = dp.abs();
                if mag > collisions.strength && angle > collisions.angle {
                    if !a.colliding {
                        a.colliding = true;
                        if is_new_collision(&mut self.collisions, collisions.radius, (a.x, a.y), now, &v) {
                            self.hits.push(Hit { agent: index, x: a.x, y: a.y, strength: mag * angle / PI });
                        }
                    }
                } else if angle < collisions.angle * 0.4 {
                    a.colliding = false;
                }
            } else {
                a.psi += noise;
            }
            a.psi = libm::atan2(libm::sin(a.psi), libm::cos(a.psi));

            let (nhx, nhy) = (libm::cos(a.psi), libm::sin(a.psi));
            let (next_x, next_y) = (a.x + SPEED * nhx * DT, a.y + SPEED * nhy * DT);
            if !(0.0..v.width).contains(&next_x) || !(0.0..v.height).contains(&next_y) {
                a.trail_len = 0;
            } else {
                a.push_trail();
            }
            a.x = wrap(next_x, v.width);
            a.y = wrap(next_y, v.height);

            let cell = v.row(a.y) as usize * cols + v.col(a.x) as usize;
            // Rounding can put an agent on the far edge just past the last cell: it skips this deposit.
            if let Some(count) = self.deposit_count.get_mut(cell) {
                if *count == 0 {
                    self.touched.push(cell);
                }
                *count += 1;
                let sum = &mut self.deposit_sum[cell * 2..cell * 2 + 2];
                sum[0] = (sum[0] as f64 + nhx) as f32;
                sum[1] = (sum[1] as f64 + nhy) as f32;
            }
        }

        // n agents in a cell deposit their mean heading with the strength of n successive deposits, whatever their order.
        for cell in self.touched.drain(..) {
            let k = cell * 2;
            let n = self.deposit_count[cell] as f64;
            let rate = 1.0 - libm::pow(1.0 - ETA, n);
            for i in [k, k + 1] {
                let old = f[i] as f64;
                f[i] = (old + rate * (self.deposit_sum[i] as f64 / n - old)) as f32;
                self.deposit_sum[i] = 0.0;
            }
            let mm = hypot(f[k] as f64, f[k + 1] as f64);
            if mm > 1.0 {
                f[k] = (f[k] as f64 / mm) as f32;
                f[k + 1] = (f[k + 1] as f64 / mm) as f32;
            }
            self.deposit_count[cell] = 0;
        }

        let (c, s) = (libm::cos(omega * DT), libm::sin(omega * DT));
        for m in f.as_chunks_mut::<2>().0 {
            let (x, y) = (m[0] as f64, m[1] as f64);
            let (rx, ry) = (decay * (x * c - y * s), decay * (x * s + y * c));
            *m = if rx * rx + ry * ry < 1e-6 { [0.0; 2] } else { [rx as f32, ry as f32] };
        }
        &self.hits
    }

    /// Puts the pointer down at a position in world units, and applies the current tool there.
    pub fn pointer_down(&mut self, x: f64, y: f64) {
        self.brush = Some((x, y));
        self.paint(x, y, 0.0, 0.0);
    }

    /// Drags the pointer, if it is down, applying the current tool.
    /// Returns the distance covered, as a part of the size of the world.
    pub fn pointer_move(&mut self, x: f64, y: f64) -> f64 {
        let Some((last_x, last_y)) = self.brush.replace((x, y)) else {
            self.brush = None;
            return 0.0;
        };
        let v = self.viewport;
        let (dx, dy) = (shortest(x - last_x, v.width), shortest(y - last_y, v.height));
        self.paint(x, y, dx, dy);
        hypot(dx / v.width, dy / v.height)
    }

    pub fn pointer_up(&mut self) {
        self.brush = None;
    }

    fn paint(&mut self, x: f64, y: f64, dx: f64, dy: f64) {
        match self.settings.tool {
            Tool::Stir => self.stir(x, y, dx, dy),
            Tool::Spawn => self.spawn(x, y, dx, dy),
        }
    }

    /// Adds a few agents around a point, that go the way the pointer moved. They replace the oldest ones.
    fn spawn(&mut self, x: f64, y: f64, dx: f64, dy: f64) {
        let count = self.agent_count.min(4);
        let (v, rng) = (&self.viewport, &mut self.rng);
        let heading = if hypot(dx, dy) > 1e-4 { libm::atan2(dy, dx) } else { rng.random() * PI * 2.0 };
        let excess = (self.agents.len() + count).saturating_sub(self.agent_count);
        self.agents.drain(..excess);
        for _ in 0..count {
            // The pointer can be dragged far outside of the screen.
            let x = wrap_far(x + (rng.random() - 0.5) * 0.02, v.width);
            let y = wrap_far(y + (rng.random() - 0.5) * 0.02, v.height);
            self.agents.push(Agent::new(x, y, heading + (rng.random() - 0.5) * 0.4));
        }
    }

    /// Swirls the sand around a point, and pushes it the way the pointer moved.
    fn stir(&mut self, x: f64, y: f64, dx: f64, dy: f64) {
        let (v, f, radius) = (&self.viewport, &mut self.field, self.settings.brush);
        let (cu, cv) = (v.col(x), v.row(y));
        let (impulse_x, impulse_y) = (dx / v.width * 18.0, dy / v.height * 18.0);
        for dv in -radius..=radius {
            for du in -radius..=radius {
                let (offset_x, offset_y) = (du as f64, dv as f64);
                let dist = hypot(offset_x, offset_y);
                if dist == 0.0 || dist > radius as f64 {
                    continue;
                }
                let k = (wrap_cell(cv + dv, v.rows) * v.cols + wrap_cell(cu + du, v.cols)) * 2;
                let (tx, ty) = (-offset_y / dist + impulse_x, offset_x / dist + impulse_y);
                let t_len = match hypot(tx, ty) {
                    0.0 => 1.0,
                    len => len,
                };
                let strength = (1.0 - dist / (radius as f64 + 1.0)) * 0.65;
                let mut mx = f[k] as f64 + tx / t_len * strength;
                let mut my = f[k + 1] as f64 + ty / t_len * strength;
                let len = hypot(mx, my);
                if len > 1.0 {
                    mx /= len;
                    my /= len;
                }
                f[k] = mx as f32;
                f[k + 1] = my as f32;
            }
        }
    }
}

/// Adds a hit to the collisions around it that are still going, or starts a new one.
fn is_new_collision(collisions: &mut Vec<Collision>, radius: f64, (x, y): (f64, f64), now: f64, v: &Viewport) -> bool {
    let mut known = false;
    for c in collisions.iter_mut() {
        let (dx, dy) = ((x - c.x).abs(), (y - c.y).abs());
        if hypot(f64::min(dx, v.width - dx), f64::min(dy, v.height - dy)) < radius {
            c.last = now;
            known = true;
        }
    }
    if !known {
        collisions.push(Collision { x, y, last: now });
    }
    !known
}

fn wrap_cell(i: i32, n: usize) -> usize {
    i.rem_euclid(n as i32) as usize
}

/// The shorter way around for a displacement on an axis that wraps.
fn shortest(d: f64, size: f64) -> f64 {
    if d > size * 0.5 {
        d - size
    } else if d < -size * 0.5 {
        d + size
    } else {
        d
    }
}
