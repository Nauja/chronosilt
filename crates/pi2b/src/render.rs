//! The renderer: the shaders of `src/webglRenderer.ts`, evaluated on the CPU.
//!
//! The screen is drawn in tiles that do not depend on each other, so the four cores can share them. A tile
//! is small enough for the fast cache of a core.
//! Without zoom, 800x480 pixels over 150x90 cells make 16 pixels for every 3 cells on both axes: a tile is
//! 16 pixels high and holds exactly 3 rows of cells. With a zoom of 2, it is 32 pixels for the same 3 cells.
//!
//! What the shaders compute for each pixel comes from tables here, and the rest is in whole numbers: the
//! processor is much faster this way, and colors stay within a level or two.

use chronosilt_core::math::sqrtf;
use chronosilt_core::{Agent, Viewport};

pub const SCREEN_WIDTH: usize = 800;
pub const SCREEN_HEIGHT: usize = 480;
/// How much bigger everything is than on the website, 1 or 2. The world is smaller by as much.
pub const ZOOM: usize = 2;
pub const TILE_WIDTH: usize = 160;
pub const TILE_HEIGHT: usize = 16 * ZOOM;
/// Tiles in a row of the screen, and in total.
const TILES_ACROSS: usize = SCREEN_WIDTH / TILE_WIDTH;
pub const TILES: usize = TILES_ACROSS * (SCREEN_HEIGHT / TILE_HEIGHT);

/// The world: the part of what the website shows in fullscreen on this screen that is left by the zoom.
pub const WORLD: Viewport = {
    let full = Viewport::new(SCREEN_WIDTH as f64, SCREEN_HEIGHT as f64);
    Viewport {
        width: full.width / ZOOM as f64,
        height: full.height / ZOOM as f64,
        cols: full.cols / ZOOM,
        rows: full.rows / ZOOM,
    }
};
const _: () = assert!(ZOOM == 1 || ZOOM == 2);
const _: () = assert!(WORLD.cols * TILE_HEIGHT == SCREEN_WIDTH * GROUP && WORLD.rows * TILE_HEIGHT == SCREEN_HEIGHT * GROUP);
const _: () = assert!(TILE_WIDTH.is_multiple_of(TILE_HEIGHT) && SCREEN_WIDTH.is_multiple_of(TILE_WIDTH));

/// Pixels as `0x00BBGGRR`.
pub type Tile = [u32; TILE_WIDTH * TILE_HEIGHT];

const BACKGROUND: u32 = pack([6, 8, 15]);
/// Rows of cells per tile, and cells per as many pixels across.
const GROUP: usize = 3;
/// The pixels each cell of a group covers.
const SPANS: [core::ops::Range<usize>; GROUP] =
    if ZOOM == 1 { [0..5, 5..11, 11..16] } else { [0..11, 11..21, 21..32] };

/// Fixed-point numbers with this many fractional bits, for positions inside a cell.
const BITS: u32 = 16;
const ONE: i32 = 1 << BITS;
/// Position of a pixel's center inside its cell, from -1 to 1 (`v_local`), in fixed point.
const LOCAL: [i32; TILE_HEIGHT] = {
    let mut table = [0; TILE_HEIGHT];
    let mut i = 0;
    while i < TILE_HEIGHT {
        // (i + 0.5) * GROUP / TILE_HEIGHT cells.
        table[i] = ((2 * i + 1) * GROUP % (2 * TILE_HEIGHT)) as i32 * ONE / TILE_HEIGHT as i32 - ONE;
        i += 1;
    }
    table
};

/// Half the width of a stroke, in fixed point. Past it only the glow is left, and it is under half a color
/// level: 0.78 * 0.12 * exp(-4) * 255 = 0.44.
const STROKE: i32 = ONE / 5;
/// Fixed-point positions per entry of the stroke table, as a power of 2.
const STROKE_SHIFT: u32 = 4;
/// Length over which a stroke fades at its ends: 0.07.
const FADE: i32 = 7 * ONE / 100;
/// The opacity of a full stroke, in its table and at its ends.
const FULL: i32 = 1 << 12;

/// Agent diameter in pixels: `Math.max(9, pixelWidth / 700 * 9)`, with the zoom.
const SPARK_SIZE: f32 = (ZOOM * SCREEN_WIDTH) as f32 / 700.0 * 9.0;
/// Fractional bits of positions around an agent.
const SPARK_BITS: u32 = 8;
/// Squared distances per entry of the agent table, as a power of 2.
const SPARK_SHIFT: u32 = 10 + 2 * (ZOOM as u32 - 1);
const SPARK_ENTRIES: usize = {
    let radius = SPARK_SIZE / 2.0 * (1 << SPARK_BITS) as f32;
    (radius * radius) as usize >> SPARK_SHIFT
};
/// Levels of light around a glowing agent.
const GLOW_LEVELS: usize = 1024;
/// How much larger an agent gets when it glows: `v_scale` goes from 1 to 5.
const GLOW_SIZE: f32 = 4.0;
/// Positions around a glowing agent, per pixel.
const GLOW_FIXED: i32 = 16;
/// Squared distances per entry of the table of distances, as a power of 2.
const GLOW_SHIFT: u32 = 8;
const GLOW_ENTRIES: usize = {
    let largest = SPARK_SIZE / 2.0 * (1.0 + GLOW_SIZE) * GLOW_FIXED as f32;
    ((largest * largest) as usize >> GLOW_SHIFT) + 1
};
/// Units of the table of distances, per pixel.
const DISTANCE_UNIT: f32 = 64.0;
/// Wake width in pixels: `pixelWidth / 700 * 1.5`, with the zoom, rounded as OpenGL does.
const WAKE_WIDTH: i32 = ((ZOOM * SCREEN_WIDTH) as f32 / 700.0 * 1.5 + 0.5) as i32;
/// The wake color, `vec4(0.98, 0.63, 0.13, 0.28)`, as the amount it adds to a pixel.
const WAKE: u32 = pack([quantize(0.98 * 0.28), quantize(0.63 * 0.28), quantize(0.13 * 0.28)]);

/// Where a tile is on the screen, in pixels.
pub const fn tile_position(index: usize) -> (usize, usize) {
    (index % TILES_ACROSS * TILE_WIDTH, index / TILES_ACROSS * TILE_HEIGHT)
}

pub struct Renderer {
    /// Opacity of a stroke by the distance to its middle line.
    stroke: [u16; (STROKE >> STROKE_SHIFT) as usize + 1],
    /// What an agent adds to a pixel, by the square of the distance to its center.
    spark: [u32; SPARK_ENTRIES],
    /// What the light around a glowing agent adds to a pixel, by its opacity.
    glow: [u32; GLOW_LEVELS + 1],
    /// Distances by their square.
    distances: [u16; GLOW_ENTRIES],
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    pub fn new() -> Self {
        // Each entry has the value of the middle of what it stands for.
        Self {
            stroke: core::array::from_fn(|i| {
                let across = (i as f32 + 0.5) * (1 << STROKE_SHIFT) as f32 / ONE as f32;
                let core = 1.0 - smoothstep(0.14, 0.19, across);
                // The shader also fades the glow along the stroke, but only past its ends.
                let glow = libm::expf(-across * 20.0);
                ((core + glow * 0.12) * FULL as f32 + 0.5) as u16
            }),
            spark: core::array::from_fn(|i| {
                let squared = (i as f32 + 0.5) * (1 << SPARK_SHIFT) as f32;
                spark(sqrtf(squared) / (1 << SPARK_BITS) as f32 / (SPARK_SIZE / 2.0), 0.0)
            }),
            // Past the edge of an agent that is not glowing, only this is left of the shader.
            glow: core::array::from_fn(|i| spark(1.0, i as f32 / GLOW_LEVELS as f32)),
            distances: core::array::from_fn(|i| {
                let squared = (i as f32 + 0.5) * (1 << GLOW_SHIFT) as f32;
                (sqrtf(squared) / GLOW_FIXED as f32 * DISTANCE_UNIT) as u16
            }),
        }
    }

    /// Draws one tile: sand, wakes and agents, all blended additively.
    pub fn draw_tile(&self, index: usize, field: &[f32], agents: &[Agent], out: &mut Tile) {
        out.fill(BACKGROUND);
        self.draw_sand(index, field, out);

        let (left, top) = tile_position(index);
        let local = |x: f64, y: f64| {
            let (x, y) = to_screen(x, y);
            (x - left as f32, y - top as f32)
        };
        // Nothing an agent draws is farther than this from it: its trail, or its halo.
        const REACH: f32 = 40.0;
        // The same in world units, around the tile.
        let around = |start: usize, size: usize, reach: f32, scale: f64| {
            (start as f64 - reach as f64) * scale..(start as f64 + size as f64 + reach as f64) * scale
        };
        let area = |reach: f32| {
            let (scale_x, scale_y) = (WORLD.width / SCREEN_WIDTH as f64, WORLD.height / SCREEN_HEIGHT as f64);
            (around(left, TILE_WIDTH, reach, scale_x), around(top, TILE_HEIGHT, reach, scale_y))
        };
        let (near, near_glowing) = (area(REACH), area(SPARK_SIZE / 2.0 * (1.0 + GLOW_SIZE)));
        for agent in agents {
            let (columns, rows) = if agent.glow > 0.0 { &near_glowing } else { &near };
            if !rows.contains(&agent.y) || !columns.contains(&agent.x) {
                continue;
            }
            let glow = agent.glow as f32;
            let at = local(agent.x, agent.y);
            // A trail never crosses an edge of the world, because agents drop theirs when they wrap around.
            let mut points = agent.trail().iter().map(|&(x, y)| local(x, y)).chain([at]);
            let mut from = points.next().unwrap_or(at);
            for to in points {
                draw_wake(from, to, out);
                from = to;
            }
            if glow > 0.0 {
                self.draw_glowing_spark(at, glow, out);
            } else {
                self.draw_spark(at, out);
            }
        }
    }

    /// `cellVertex` and `cellFragment`: one stroke per cell, along the stored direction and colored by it.
    fn draw_sand(&self, index: usize, field: &[f32], out: &mut Tile) {
        let (left, top) = tile_position(index);
        let first_col = left * GROUP / TILE_HEIGHT;
        for (row, rows) in SPANS.iter().enumerate() {
            let first = (top / TILE_HEIGHT * GROUP + row) * WORLD.cols + first_col;
            let cells = &field[first * 2..][..TILE_WIDTH * GROUP / TILE_HEIGHT * 2];
            for (col, &[mx, my]) in cells.as_chunks::<2>().0.iter().enumerate() {
                let strength = sqrtf(mx * mx + my * my);
                if strength <= 0.03 {
                    continue;
                }
                // The shader flips y twice, here and in `v_local`; working top-down needs neither.
                let (dx, dy) = (mx / strength, my / strength);
                let half_length = 0.92 * f32::min(1.0, strength * 1.2);
                let hue = libm::atan2f(my, mx) / core::f32::consts::TAU + 1.0;
                let color = hsl(hue - hue as i32 as f32, 0.85, 0.58);
                // The color of a full stroke, with 8 fractional bits.
                let full = 255.0 * 256.0 * f32::min(0.78, strength * 0.78);
                let color = color.map(|c| (c * full + 0.5) as u32);

                let fixed = |x: f32| (x * ONE as f32) as i32;
                let (dx, dy, half_length) = (fixed(dx), fixed(dy), fixed(half_length));
                let multiply = |a: i32, b: i32| ((a as i64 * b as i64) >> BITS) as i32;
                // Half the height of the box around the stroke.
                let reach_y = multiply(half_length, dy.abs()) + multiply(STROKE, dx.abs());

                let columns = &SPANS[col % GROUP];
                let line_left = col / GROUP * TILE_HEIGHT + columns.start;
                // The change from a pixel to the next one: 2 * GROUP / TILE_HEIGHT of a cell's half.
                let (step_along, step_across) = (dx * 6 / TILE_HEIGHT as i32, dy * 6 / TILE_HEIGHT as i32);
                // Most of a line is outside of the stroke. These give the part that is inside, in pixels.
                let inverse = |step: i32| if step == 0 { 1e9 } else { 1.0 / step as f32 };
                let (per_along, per_across) = (inverse(step_along), inverse(step_across));
                let part = |at: i32, half_size: i32, per_step: f32| {
                    let (a, b) = ((at - half_size) as f32 * per_step, (at + half_size) as f32 * per_step);
                    if a < b { (a, b) } else { (b, a) }
                };
                for y in rows.clone().filter(|&y| LOCAL[y].abs() < reach_y) {
                    let local_x = LOCAL[columns.start];
                    let mut along = multiply(local_x, dx) + multiply(LOCAL[y], dy);
                    let mut across = multiply(LOCAL[y], dx) - multiply(local_x, dy);
                    let (from_side, to_side) = part(across, STROKE, per_across);
                    let (from_end, to_end) = part(-along, half_length, per_along);
                    // One more pixel on each side, for rounding: the loop still checks them.
                    let first = (f32::max(from_side, from_end) as i32).saturating_sub(1).max(0);
                    let last = (f32::min(to_side, to_end) as i32).saturating_add(2).min(columns.len() as i32);
                    if first >= last {
                        continue;
                    }
                    along += first * step_along;
                    across -= first * step_across;
                    let line = &mut out[y * TILE_WIDTH + line_left..][first as usize..last as usize];
                    for pixel in line {
                        let to_end = half_length - along.abs();
                        let distance = across.abs();
                        along += step_along;
                        across -= step_across;
                        if to_end <= 0 || distance >= STROKE {
                            continue;
                        }
                        let mut opacity = self.stroke[(distance >> STROKE_SHIFT) as usize] as i32;
                        if to_end < FADE {
                            let t = to_end * FULL / FADE;
                            let ends = (((t * t) >> 12) * (3 * FULL - 2 * t)) >> 12;
                            opacity = (opacity * ends) >> 12;
                        }
                        // 8 fractional bits from the color and 12 from the opacity.
                        add(pixel, pack(color.map(|c| (c * opacity as u32 + (1 << 19)) >> 20)));
                    }
                }
            }
        }
    }

    /// `sparkFragment`, for an agent centered at a position in the tile.
    fn draw_spark(&self, (cx, cy): (f32, f32), out: &mut Tile) {
        const RADIUS: f32 = SPARK_SIZE / 2.0;
        let span = |c: f32, max: usize| {
            ceil(c - RADIUS - 0.5).max(0) as usize..(floor(c + RADIUS - 0.5) + 1).clamp(0, max as i32) as usize
        };
        const UNIT: f32 = (1 << SPARK_BITS) as f32;
        let (cx_fixed, cy_fixed) = (floor(cx * UNIT + 0.5), floor(cy * UNIT + 0.5));
        let offset = |i: usize, center: i32| ((i as i32) << SPARK_BITS) + (1 << (SPARK_BITS - 1)) - center;
        let columns = span(cx, TILE_WIDTH);
        for y in span(cy, TILE_HEIGHT) {
            let dy = offset(y, cy_fixed);
            for x in columns.clone() {
                let dx = offset(x, cx_fixed);
                if let Some(&color) = self.spark.get((dx * dx + dy * dy) as usize >> SPARK_SHIFT) {
                    add(&mut out[y * TILE_WIDTH + x], color);
                }
            }
        }
    }

    /// Same as `draw_spark`, for an agent that glows because its collision played a chime.
    fn draw_glowing_spark(&self, (cx, cy): (f32, f32), glow: f32, out: &mut Tile) {
        const RADIUS: f32 = SPARK_SIZE / 2.0;
        let scale = 1.0 + GLOW_SIZE * glow;
        let radius = RADIUS * scale;
        let span = |c: f32, max: usize| {
            // Both can be outside of the tile, on the same side.
            ceil(c - radius - 0.5).clamp(0, max as i32) as usize..(floor(c + radius - 0.5) + 1).clamp(0, max as i32) as usize
        };
        const FIXED: f32 = GLOW_FIXED as f32;
        const EDGE: i32 = (RADIUS * RADIUS * FIXED * FIXED) as i32;

        let (cx_fixed, cy_fixed) = (floor(cx * FIXED + 0.5), floor(cy * FIXED + 0.5));
        let offset = |i: usize, center: i32| i as i32 * GLOW_FIXED + GLOW_FIXED / 2 - center;
        // How much light is lost per unit of `distances`, and the most there is, with 12 fractional bits.
        let loss = (4096.0 * 4096.0 / (radius * DISTANCE_UNIT)) as i32;
        let most = (glow * 4096.0) as i32;
        let columns = span(cx, TILE_WIDTH);
        for y in span(cy, TILE_HEIGHT) {
            let dy = offset(y, cy_fixed);
            for (x, pixel) in columns.clone().zip(&mut out[y * TILE_WIDTH..][columns.clone()]) {
                let dx = offset(x, cx_fixed);
                let squared = dx * dx + dy * dy;
                if squared >= EDGE {
                    // Only light is left here. This is the same as below, in whole numbers.
                    let Some(&distance) = self.distances.get(squared as usize >> GLOW_SHIFT) else { continue };
                    let falloff = (4096 - ((distance as i32 * loss) >> 12)).max(0);
                    let light = (((falloff * falloff) >> 12) * most) >> 12;
                    add(pixel, self.glow[light as usize * GLOW_LEVELS / 4096]);
                } else {
                    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                    let r = sqrtf(dx * dx + dy * dy) / RADIUS;
                    let falloff = f32::max(0.0, 1.0 - r / scale);
                    add(pixel, spark(r, glow * falloff * falloff));
                }
            }
        }
    }
}

/// `sparkFragment` at a distance `r` from the center, with this much light there.
fn spark(r: f32, glow: f32) -> u32 {
    let halo = (1.0 - smoothstep(0.08, 1.0, r)) * 0.22;
    let core = 1.0 - smoothstep(0.22, 0.34, r);
    let alpha = halo.max(core).max(glow);
    let mix = |edge: f32, center: f32, light: f32| {
        let color = edge + (center - edge) * core;
        quantize((color + (light - color) * glow * (1.0 - core)) * alpha)
    };
    pack([mix(0.98, 1.0, 1.0), mix(0.63, 0.985, 0.8), mix(0.13, 0.92, 0.4)])
}

/// `lineFragment`: a segment. Its last pixels are left to the next segment, as on a GPU.
fn draw_wake((x0, y0): (f32, f32), (x1, y1): (f32, f32), out: &mut Tile) {
    let steep = (y1 - y0).abs() > (x1 - x0).abs();
    // Walk pixel centers along the longer axis, `a`; `b` is the other one.
    let (a0, b0, a1, b1) = if steep { (y0, x0, y1, x1) } else { (x0, y0, x1, y1) };
    let (size_a, size_b) =
        if steep { (TILE_HEIGHT, TILE_WIDTH) } else { (TILE_WIDTH, TILE_HEIGHT) };
    let (first, last) = if a0 <= a1 {
        (ceil(a0 - 0.5), ceil(a1 - 0.5))
    } else {
        (floor(a1 - 0.5) + 1, floor(a0 - 0.5) + 1)
    };
    let pixels = first.max(0)..last.min(size_a as i32);
    if pixels.is_empty() {
        return;
    }
    let slope = (b1 - b0) / (a1 - a0);
    for a in pixels {
        let first_b = floor(b0 + (a as f32 + 0.5 - a0) * slope - (WAKE_WIDTH - 1) as f32 / 2.0);
        for b in first_b.max(0)..(first_b + WAKE_WIDTH).min(size_b as i32) {
            let (x, y) = if steep { (b, a) } else { (a, b) };
            add(&mut out[y as usize * TILE_WIDTH + x as usize], WAKE);
        }
    }
}

/// World to pixel coordinates.
fn to_screen(x: f64, y: f64) -> (f32, f32) {
    const SCALE_X: f64 = SCREEN_WIDTH as f64 / WORLD.width;
    const SCALE_Y: f64 = SCREEN_HEIGHT as f64 / WORLD.height;
    ((x * SCALE_X) as f32, (y * SCALE_Y) as f32)
}

#[inline(always)]
fn hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let channel = |t: f32| {
        let t = if t < 0.0 {
            t + 1.0
        } else if t > 1.0 {
            t - 1.0
        } else {
            t
        };
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 1.0 / 2.0 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0)]
}

#[inline(always)]
fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    // The limits are constants, so this division is done by the compiler.
    let t = ((x - from) * (1.0 / (to - from))).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A 0 to 1 color component as an 8-bit one.
const fn quantize(c: f32) -> u32 {
    (c * 255.0 + 0.5) as u32
}

const fn pack([r, g, b]: [u32; 3]) -> u32 {
    r | g << 8 | b << 16
}

/// `blendFunc(SRC_ALPHA, ONE)`, with the color already multiplied by its alpha: adds each component, up to 255.
#[inline(always)]
fn add(pixel: &mut u32, color: u32) {
    #[cfg(target_arch = "arm")]
    // SAFETY: a pure instruction that all ARMv7-A processors have.
    unsafe {
        core::arch::asm!("uqadd8 {0}, {0}, {1}", inout(reg) *pixel, in(reg) color, options(pure, nomem, nostack))
    };
    #[cfg(not(target_arch = "arm"))]
    {
        let (a, b) = (pixel.to_le_bytes(), color.to_le_bytes());
        *pixel = u32::from_le_bytes(core::array::from_fn(|i| a[i].saturating_add(b[i])));
    }
}

fn floor(x: f32) -> i32 {
    let t = x as i32;
    if t as f32 > x { t - 1 } else { t }
}

fn ceil(x: f32) -> i32 {
    -floor(-x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_and_wakes_continue_across_tiles() {
        // An agent on the corner of four tiles, that adds the same light as one in the middle of a tile.
        let renderer = Renderer::new();
        let field = [0.0; WORLD.cols * WORLD.rows * 2];
        let light = |x: usize, y: usize| {
            let at = |x: f64| x / SCREEN_WIDTH as f64 * WORLD.width;
            let mut agent = Agent::new(at(x as f64 - 8.0), at(y as f64 - 8.0), 0.0);
            agent.push_trail();
            (agent.x, agent.y) = (at(x as f64), at(y as f64));
            let mut tile = [0; TILE_WIDTH * TILE_HEIGHT];
            let mut sum = 0;
            for index in 0..TILES {
                renderer.draw_tile(index, &field, &[agent], &mut tile);
                sum += tile.iter().map(|p| (p & 255) - 6).sum::<u32>();
            }
            sum
        };
        let middle = light(TILE_WIDTH * 3 / 2, TILE_HEIGHT * 5 / 2);
        assert!(middle > 1000);
        assert_eq!(light(TILE_WIDTH * 2, TILE_HEIGHT * 3), middle);
    }

    #[test]
    fn glowing_agents_match_the_shader() {
        let renderer = Renderer::new();
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        for glow in [0.001, 0.3, 1.0] {
            let (cx, cy) = (83.3, 15.8);
            let mut tile = [0; TILE_WIDTH * TILE_HEIGHT];
            renderer.draw_glowing_spark((cx, cy), glow, &mut tile);
            for (i, pixel) in tile.iter().enumerate() {
                let (x, y) = ((i % TILE_WIDTH) as f32 + 0.5 - cx, (i / TILE_WIDTH) as f32 + 0.5 - cy);
                let scale = 1.0 + 4.0 * glow;
                let r = sqrtf(x * x + y * y) / (SPARK_SIZE / 2.0);
                let halo = (1.0 - smoothstep(0.08, 1.0, r)) * 0.22;
                let core = 1.0 - smoothstep(0.22, 0.34, r);
                let falloff = f32::max(0.0, 1.0 - r / scale);
                let light = glow * falloff * falloff;
                let alpha = halo.max(core).max(light);
                let colors = [(0.98, 1.0, 1.0), (0.63, 0.985, 0.8), (0.13, 0.92, 0.4)];
                for ((edge, center, lit), byte) in colors.into_iter().zip(pixel.to_le_bytes()) {
                    let expected = mix(mix(edge, center, core), lit, light * (1.0 - core)) * alpha * 255.0;
                    assert!((expected - byte as f32).abs() < 2.5, "{glow} {i}: {expected} {byte}");
                }
            }
        }
    }

    #[test]
    fn glowing_agents_can_be_anywhere() {
        let renderer = Renderer::new();
        let mut tile = [0; TILE_WIDTH * TILE_HEIGHT];
        for x in -60..TILE_WIDTH as i32 + 60 {
            for y in -60..TILE_HEIGHT as i32 + 60 {
                for glow in [0.01, 0.6, 1.0] {
                    renderer.draw_glowing_spark((x as f32 + 0.3, y as f32 + 0.6), glow, &mut tile);
                }
            }
        }
    }
}
