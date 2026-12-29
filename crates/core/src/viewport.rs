use crate::math::floor;

/// Grid cells per world unit.
const M: f64 = 90.0;
/// Screen pixels per world unit, on screens where both sides are at least this long.
const UNIT: f64 = 700.0;

/// The size of the world, which follows the shape of the screen: its shortest side is at least 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
    pub cols: usize,
    pub rows: usize,
}

impl Viewport {
    /// The world for a screen of this size, in (CSS) pixels.
    pub const fn new(screen_width: f64, screen_height: f64) -> Self {
        let (w, h) = (screen_width.max(1.0), screen_height.max(1.0));
        let scale = f64::min(1.0, f64::min(w / UNIT, h / UNIT));
        let (width, height) = (w / (UNIT * scale), h / (UNIT * scale));
        Self { width, height, cols: cells(width), rows: cells(height) }
    }

    pub const fn cells(&self) -> usize {
        self.cols * self.rows
    }

    /// The column that contains `x`.
    pub(crate) fn col(&self, x: f64) -> i32 {
        floor(x / self.width * self.cols as f64)
    }

    /// The row that contains `y`.
    pub(crate) fn row(&self, y: f64) -> i32 {
        floor(y / self.height * self.rows as f64)
    }
}

const fn cells(length: f64) -> usize {
    let n = (length * M + 0.5) as usize;
    if n == 0 { 1 } else { n }
}
