//! The boot animation: agents sweep across the screen and write the name in the sand, under the
//! project's ring of eight dots. Then the grains let go, and the simulation starts.
//!
//! It is drawn with the simulation's own sand and agents, so the title looks like what follows.

use crate::render::{WORLD, ZOOM};
use chronosilt_core::Agent;
use chronosilt_core::math::{floor, sqrt};
use core::f64::consts::{PI, TAU};

const COLS: usize = WORLD.cols;
const ROWS: usize = WORLD.rows;
/// How fast the picture turns, in rad/s: like the sand does by default.
const OMEGA: f64 = 0.55;

/// Length of the animation, in seconds.
pub const DURATION: f64 = 4.2;
/// When the agents have crossed the screen, and when the sand starts to scatter.
const WRITTEN: f64 = 1.5;
const SCATTER: f64 = 3.0;
/// Time a grain takes to appear or to vanish.
const GRAIN: f64 = 0.35;

/// One agent writes each row of the title.
pub const WRITERS: usize = GLYPH_ROWS * SCALE;

const GLYPH_ROWS: usize = 7;
/// Cells per dot of the font.
const SCALE: usize = 2 / ZOOM;
const TITLE_TOP: usize = 56 / ZOOM;
/// Width of the title in dots, and the cell it starts at.
const TITLE_WIDTH: usize = 60;
const TITLE_LEFT: usize = (COLS - TITLE_WIDTH * SCALE) / 2;
/// "CHRONO SILT".
#[rustfmt::skip]
const TITLE: [&[u8; TITLE_WIDTH]; GLYPH_ROWS] = [
    b" ###  #   # ####   ###  #   #  ###      #### ### #     #####",
    b"#   # #   # #   # #   # ##  # #   #    #      #  #       #  ",
    b"#     #   # #   # #   # ##  # #   #    #      #  #       #  ",
    b"#     ##### ####  #   # # # # #   #     ###   #  #       #  ",
    b"#     #   # # #   #   # #  ## #   #        #  #  #       #  ",
    b"#   # #   # #  #  #   # #  ## #   #        #  #  #       #  ",
    b" ###  #   # #   #  ###  #   #  ###     ####  ### #####   #  ",
];

/// The ring: center and radius in cells, and the radius of its dots.
const RING: (f64, f64, f64) = (COLS as f64 / 2.0, 33.0 / ZOOM as f64, 13.0 / ZOOM as f64);
const DOT: f64 = 2.9 / ZOOM as f64;

/// Draws the animation at `t` seconds into the sand and the writing agents.
pub fn draw(t: f64, field: &mut [f32], writers: &mut [Agent; WRITERS]) {
    for row in 0..ROWS {
        for col in 0..COLS {
            // Sand appears when the agents pass, and each grain leaves at its own time.
            let written = grain(t - crossing_time(col));
            let gone = grain(t - SCATTER - scatter_delay(col, row) * (DURATION - SCATTER - GRAIN));
            let shown = written * (1.0 - gone);
            let (strength, angle) = if shown > 0.0 { cell(col, row, t) } else { (0.0, 0.0) };
            // Grains spin as they leave.
            let angle = angle + gone * PI;
            let k = (row * COLS + col) * 2;
            field[k] = (strength * shown * libm::cos(angle)) as f32;
            field[k + 1] = (strength * shown * libm::sin(angle)) as f32;
        }
    }
    for (i, writer) in writers.iter_mut().enumerate() {
        // Uneven, like a flock; the last one crosses the right edge at `WRITTEN`.
        let lag = ((i * 5) % WRITERS) as f64 / WRITERS as f64 * 0.04;
        let y = (TITLE_TOP + i) as f64 + 0.5;
        let at = |t: f64| (front(t) - lag) * WORLD.width;
        *writer = Agent::new(at(t - 4.0 * 0.016), y / ROWS as f64 * WORLD.height, 0.0);
        for step in (0..4).rev() {
            writer.push_trail();
            writer.x = at(t - step as f64 * 0.016);
        }
    }
}

/// Strength and direction of the sand that makes up the picture.
fn cell(col: usize, row: usize, t: f64) -> (f64, f64) {
    if (TITLE_TOP..TITLE_TOP + WRITERS).contains(&row)
        && (TITLE_LEFT..TITLE_LEFT + TITLE_WIDTH * SCALE).contains(&col)
    {
        let (x, y) = (col - TITLE_LEFT, row - TITLE_TOP);
        let ink = TITLE[y / SCALE][x / SCALE] == b'#';
        // The direction goes once around over the title, for the full spectrum, and turns like the sand does.
        return (ink as u8 as f64, x as f64 / (TITLE_WIDTH * SCALE) as f64 * TAU + OMEGA * t);
    }
    let (dx, dy) = (col as f64 + 0.5 - RING.0, row as f64 + 0.5 - RING.1);
    let r = sqrt(dx * dx + dy * dy);
    if (r - RING.2).abs() > DOT {
        return (0.0, 0.0);
    }
    // Distance to the nearest of the eight dots, which turn with the sand.
    let around = libm::atan2(dy, dx);
    let turned = (around - OMEGA * t) / (TAU / 8.0);
    let dot = floor(turned + 0.5) as f64 * (TAU / 8.0) + OMEGA * t;
    let (ex, ey) = (dx - RING.2 * libm::cos(dot), dy - RING.2 * libm::sin(dot));
    ((DOT - sqrt(ex * ex + ey * ey)).clamp(0.0, 1.0), around + PI / 2.0)
}

/// How far across the screen the agents are: 0 is the left edge, 1 the right one.
fn front(t: f64) -> f64 {
    // From just outside the left edge to well outside the right one.
    t / WRITTEN * 1.06 - 0.02
}

fn crossing_time(col: usize) -> f64 {
    (col as f64 / COLS as f64 + 0.04) / 1.06 * WRITTEN
}

/// Eases from 0 to 1 over the time a grain takes to change.
fn grain(t: f64) -> f64 {
    let x = (t / GRAIN).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A fixed pseudo-random value from 0 to 1 for each cell.
fn scatter_delay(col: usize, row: usize) -> f64 {
    let h = (row * COLS + col) as u32;
    let h = (h ^ h >> 7).wrapping_mul(0x9e37_79b1);
    ((h ^ h >> 15).wrapping_mul(0x85eb_ca77) >> 16) as f64 / 65535.0
}
