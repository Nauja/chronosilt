//! The boot animation: agents sweep across the screen and write the name in the sand, under the
//! project's ring of eight dots. Each letter rings a chime, that makes an agent glow, then
//! turns into the title of the website. In the end the title fades while the ring scatters,
//! and the simulation starts.
//!
//! It is drawn with the simulation's own sand and agents, so the title looks like what follows.

use crate::panel::{Color, blend};
use crate::render::{
    SCREEN_HEIGHT, SCREEN_WIDTH, TILE_HEIGHT, TILE_WIDTH, Tile, WORLD, ZOOM, tile_position,
};
use chronosilt_core::Agent;
use chronosilt_core::math::{floor, sqrt};
use core::f64::consts::{PI, TAU};

const COLS: usize = WORLD.cols;
const ROWS: usize = WORLD.rows;
/// How fast the picture turns, in rad/s: like the sand does by default.
const OMEGA: f64 = 0.55;

/// Length of the animation, in seconds.
pub const DURATION: f64 = 4.6;
/// When the agents have crossed the screen, and when the title starts to fade and the ring to scatter.
const WRITTEN: f64 = 2.0;
const SCATTER: f64 = 3.4;
/// Time a grain takes to appear or to vanish.
const GRAIN: f64 = 0.35;
/// Time from when the agents pass until the sand turns into the title of the website, and how long that takes.
const TURN_DELAY: f64 = 0.55;
const TURN: f64 = 0.45;
/// Time the title takes to fade.
const FADE: f64 = 0.8;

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

/// A chime of the jingle, when the agents pass a letter.
pub struct Note {
    /// The middle of the letter, in dots from the left of the title.
    letter: usize,
    /// Pitches that ring together, in semitones from the recording.
    pub pitches: &'static [i8],
}

/// The tune goes up with each word, and ends on a chord.
const JINGLE: [Note; 10] = [
    Note {
        letter: 2,
        pitches: &[-12],
    },
    Note {
        letter: 8,
        pitches: &[-8],
    },
    Note {
        letter: 14,
        pitches: &[-5],
    },
    Note {
        letter: 20,
        pitches: &[-1],
    },
    Note {
        letter: 26,
        pitches: &[-5],
    },
    Note {
        letter: 32,
        pitches: &[2],
    },
    Note {
        letter: 41,
        pitches: &[-1],
    },
    Note {
        letter: 46,
        pitches: &[2],
    },
    Note {
        letter: 51,
        pitches: &[6],
    },
    Note {
        letter: 57,
        pitches: &[-12, -5, 0, 4, 7, 12],
    },
];
/// Time an agent glows for a note.
const GLOW: f64 = 0.45;

impl Note {
    fn col(&self) -> usize {
        TITLE_LEFT + self.letter * SCALE
    }

    /// Where it rings, from the left of the screen (0) to the right (1).
    pub fn x(&self) -> f64 {
        self.col() as f64 / COLS as f64
    }

    fn time(&self) -> f64 {
        crossing_time(self.col())
    }
}

/// The notes that start from one moment until another, in seconds.
pub fn notes(from: f64, to: f64) -> impl Iterator<Item = &'static Note> {
    JINGLE
        .iter()
        .filter(move |note| (from..to).contains(&note.time()))
}

/// How much a writer glows: notes light one each, and the final chord lights them all.
fn glow(writer: usize, t: f64) -> f64 {
    let lit = JINGLE
        .iter()
        .enumerate()
        .filter(|(i, note)| note.pitches.len() > 1 || i * 3 % WRITERS == writer);
    lit.map(|(_, note)| t - note.time())
        .filter(|age| (0.0..GLOW).contains(age))
        .map(|age| (1.0 - age / GLOW) * (1.0 - age / GLOW))
        .fold(0.0, f64::max)
}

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
            let is_title = (TITLE_TOP..TITLE_TOP + WRITERS).contains(&row);
            let turned = if is_title {
                turned((col as f64 + 0.5) / COLS as f64, t)
            } else {
                0.0
            };
            let shown = written * (1.0 - gone) * (1.0 - turned);
            let (strength, angle) = if shown > 0.0 {
                cell(col, row, t)
            } else {
                (0.0, 0.0)
            };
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
        writer.glow = glow(i, t);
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
        return (
            ink as u8 as f64,
            x as f64 / (TITLE_WIDTH * SCALE) as f64 * TAU + OMEGA * t,
        );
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
    (
        (DOT - sqrt(ex * ex + ey * ey)).clamp(0.0, 1.0),
        around + PI / 2.0,
    )
}

/// The title of the website, over the sand.
#[derive(Clone, Copy)]
pub struct Title {
    /// Seconds since the start of the animation.
    pub time: f64,
}

impl Title {
    /// The opacity of each pixel: "CHRONO SILT" in the font of the website, drawn by Chrome.
    const IMAGE: &[u8] = include_bytes!("title.pgm").split_at(Self::HEADER.len()).1;
    const HEADER: &[u8] = b"P5\n640 61\n255\n";
    const WIDTH: usize = 640;
    const HEIGHT: usize = 61;
    /// In the middle of the screen, and of the height of the letters of sand.
    const LEFT: usize = (SCREEN_WIDTH - Self::WIDTH) / 2;
    const TOP: usize = (2 * TITLE_TOP + WRITERS) * SCREEN_HEIGHT / ROWS / 2 - Self::HEIGHT / 2;
    /// Where the second word starts.
    const SILT: usize = 426;
    pub const WHITE: Color = Color(232, 237, 246);
    pub const GOLD: Color = Color(234, 174, 53);

    /// The opacity of the title at `x`, from the left of the screen (0) to the right (1).
    pub fn opacity(&self, x: f64) -> f64 {
        turned(x, self.time) * (1.0 - smooth((self.time - SCATTER) / FADE))
    }

    /// Draws the part of the title that is in one tile.
    pub fn draw_tile(&self, index: usize, out: &mut Tile) {
        let (left, top) = tile_position(index);
        let rows = top.max(Self::TOP)..(top + TILE_HEIGHT).min(Self::TOP + Self::HEIGHT);
        let columns = left.max(Self::LEFT)..(left + TILE_WIDTH).min(Self::LEFT + Self::WIDTH);
        if rows.is_empty() {
            return;
        }
        for x in columns {
            let opacity = self.opacity((x as f64 + 0.5) / SCREEN_WIDTH as f64) as f32;
            if opacity == 0.0 {
                continue;
            }
            let column = x - Self::LEFT;
            let color = if column < Self::SILT {
                Self::WHITE
            } else {
                Self::GOLD
            };
            for y in rows.clone() {
                let ink = Self::IMAGE[(y - Self::TOP) * Self::WIDTH + column] as f32 / 255.0;
                blend(
                    &mut out[(y - top) * TILE_WIDTH + x - left],
                    color,
                    ink * opacity,
                );
            }
        }
    }
}
const _: () = assert!(Title::IMAGE.len() == Title::WIDTH * Title::HEIGHT);

/// How much the sand at `x` (0 to 1) has turned into the title of the website.
fn turned(x: f64, t: f64) -> f64 {
    let since = t - (x + 0.04) / 1.06 * WRITTEN - TURN_DELAY;
    smooth(since / TURN)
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
    smooth(t / GRAIN)
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A fixed pseudo-random value from 0 to 1 for each cell.
fn scatter_delay(col: usize, row: usize) -> f64 {
    let h = (row * COLS + col) as u32;
    let h = (h ^ h >> 7).wrapping_mul(0x9e37_79b1);
    ((h ^ h >> 15).wrapping_mul(0x85eb_ca77) >> 16) as f64 / 65535.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::TILES;

    #[test]
    fn each_letter_rings_once_while_agents_glow() {
        let mut field = [0.0; COLS * ROWS * 2];
        let mut writers = [Agent::new(0.0, 0.0, 0.0); WRITERS];
        let (mut count, mut last) = (0, 0.0);
        for frame in 1..=(DURATION * 60.0) as usize {
            let t = frame as f64 / 60.0;
            draw(t, &mut field, &mut writers);
            for note in notes(last, t) {
                count += 1;
                let glowing = writers.iter().filter(|writer| writer.glow > 0.8);
                assert!(
                    glowing.clone().count() >= if note.pitches.len() > 1 { WRITERS } else { 1 }
                );
                // They are at the letter.
                assert!(
                    glowing
                        .into_iter()
                        .all(|writer| (writer.x / WORLD.width - note.x()).abs() < 0.06)
                );
            }
            last = t;
        }
        assert_eq!(count, "CHRONOSILT".len());
        assert!(writers.iter().all(|writer| writer.glow == 0.0));
    }

    #[test]
    fn the_title_replaces_the_sand_and_leaves() {
        let ink = |time: f64| {
            let mut tile = [0; TILE_WIDTH * TILE_HEIGHT];
            (0..TILES)
                .map(|index| {
                    tile.fill(0);
                    Title { time }.draw_tile(index, &mut tile);
                    tile.iter().filter(|&&pixel| pixel != 0).count()
                })
                .sum::<usize>()
        };
        let sand = |time: f64| {
            let mut field = [0.0; COLS * ROWS * 2];
            draw(time, &mut field, &mut [Agent::new(0.0, 0.0, 0.0); WRITERS]);
            field[TITLE_TOP * COLS * 2..]
                .iter()
                .filter(|v| **v != 0.0)
                .count()
        };
        assert_eq!(ink(0.3), 0);
        assert!(sand(1.0) > 0);
        assert!(ink(SCATTER) > 10_000);
        assert_eq!(sand(SCATTER), 0);
        // It does not turn back into sand.
        assert!(ink(SCATTER + 0.3) > 10_000);
        assert_eq!(sand(SCATTER + 0.3), 0);
        assert_eq!((ink(DURATION), sand(DURATION)), (0, 0));
    }
}
