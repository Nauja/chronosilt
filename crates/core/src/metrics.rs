use crate::Simulation;

/// The state of the sand as a whole. The website plays it as an ambient chord.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Metrics {
    pub energy: f64,
    /// How much of the sand points north, east, south and west.
    pub quadrants: [f64; 4],
    pub curl: f64,
    /// Which way the sand turns, from -1 to 1.
    pub curl_bias: f64,
    /// Size of the world. The same agents leave weaker sand in a larger one: `energy` and `quadrants` are averages.
    pub area: f64,
}

impl Simulation {
    pub fn measure(&self) -> Metrics {
        let v = self.viewport();
        let (cols, rows) = (v.cols, v.rows);
        let f = |k: usize| self.field[k] as f64;
        let (mut energy, mut curl_abs, mut curl_signed) = (0.0, 0.0, 0.0);
        let mut quadrants = [0.0; 4];
        for y in 0..rows {
            let up_row = if y == 0 { rows - 1 } else { y - 1 };
            let down_row = if y + 1 == rows { 0 } else { y + 1 };
            for x in 0..cols {
                let i = (y * cols + x) * 2;
                let (mx, my) = (f(i), f(i + 1));
                energy += mx * mx + my * my;
                for (sum, part) in quadrants.iter_mut().zip([-my, mx, my, -mx]) {
                    *sum += f64::max(0.0, part);
                }
                let left = (y * cols + if x == 0 { cols - 1 } else { x - 1 }) * 2 + 1;
                let right = (y * cols + if x + 1 == cols { 0 } else { x + 1 }) * 2 + 1;
                let (up, down) = ((up_row * cols + x) * 2, (down_row * cols + x) * 2);
                let curl = 0.5
                    * (cols as f64 / v.width * (f(right) - f(left)) - rows as f64 / v.height * (f(down) - f(up)));
                curl_abs += curl.abs();
                curl_signed += curl;
            }
        }
        let count = v.cells() as f64;
        Metrics {
            energy: energy / count,
            quadrants: quadrants.map(|sum| f64::min(1.0, sum * 4.0 / count)),
            curl: 1.0 - libm::exp(-(curl_abs / count) / 8.0),
            curl_bias: if curl_abs > 0.0 { curl_signed / curl_abs } else { 0.0 },
            area: v.width * v.height,
        }
    }
}
