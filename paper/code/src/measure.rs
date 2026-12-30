//! What the paper measures.

use chronosilt_core::{Agent, math::hypot};
use std::f64::consts::PI;

pub struct Mean(f64, f64);

impl Mean {
    pub fn length(&self) -> f64 {
        hypot(self.0, self.1)
    }

    pub fn direction(&self) -> f64 {
        libm::atan2(self.1, self.0)
    }
}

/// Mean of `exp(i * harmonic * heading)`: polar order for 1, nematic order for 2.
pub fn order(agents: &[Agent], harmonic: f64) -> Mean {
    let (mut x, mut y) = (0.0, 0.0);
    for a in agents {
        x += libm::cos(harmonic * a.psi);
        y += libm::sin(harmonic * a.psi);
    }
    let n = agents.len() as f64;
    Mean(x / n, y / n)
}

/// Number of agents and sum of their headings, in a grid of boxes.
pub struct Boxes(Vec<(f64, f64, f64)>);

impl Boxes {
    pub fn new(agents: &[Agent], size: f64, side: usize) -> Self {
        let mut boxes = vec![(0.0, 0.0, 0.0); side * side];
        let index = |v: f64| ((v / size * side as f64) as usize).min(side - 1);
        for a in agents {
            let b = &mut boxes[index(a.y) * side + index(a.x)];
            b.0 += 1.0;
            b.1 += libm::cos(a.psi);
            b.2 += libm::sin(a.psi);
        }
        Self(boxes)
    }

    /// Mean alignment between two agents of the same box.
    pub fn local_order(&self) -> f64 {
        let shared = self.0.iter().filter(|b| b.0 > 1.0);
        let (sum, count) = shared.fold((0.0, 0.0), |(sum, count), &(n, x, y)| {
            (sum + (x * x + y * y - n) / (n * (n - 1.0)), count + 1.0)
        });
        if count > 0.0 { sum / count } else { 0.0 }
    }

    /// Variance-to-mean ratio of the number of agents: 1 for a Poisson distribution.
    pub fn clustering(&self) -> f64 {
        let boxes = self.0.len() as f64;
        let mean = self.0.iter().map(|b| b.0).sum::<f64>() / boxes;
        self.0.iter().map(|b| (b.0 - mean) * (b.0 - mean)).sum::<f64>() / boxes / mean
    }
}

/// Counts nonzero windings of the memory direction, in the field averaged over 5x5 cells.
pub fn vortices(field: &[f32], cols: usize, rows: usize) -> usize {
    const BLOCK: usize = 5;
    let (w, h) = (cols / BLOCK, rows / BLOCK);
    let mut angles = Vec::with_capacity(w * h);
    for j in 0..h {
        for i in 0..w {
            let (mut x, mut y) = (0.0, 0.0);
            for v in 0..BLOCK {
                for u in 0..BLOCK {
                    let k = ((j * BLOCK + v) * cols + i * BLOCK + u) * 2;
                    x += field[k] as f64;
                    y += field[k + 1] as f64;
                }
            }
            angles.push(libm::atan2(y, x));
        }
    }
    let winding = |i: usize, j: usize| -> f64 {
        let (right, down) = ((i + 1) % w, (j + 1) % h);
        let corners = [(i, j), (right, j), (right, down), (i, down), (i, j)].map(|(i, j)| angles[j * w + i]);
        corners.windows(2).map(|c| libm::remainder(c[1] - c[0], 2.0 * PI)).sum()
    };
    (0..w * h).filter(|n| winding(n % w, n / w).abs() > 3.0).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_vortex_and_its_opposite() {
        // The angle turns once around each of two points: on a periodic domain, windings add up to zero.
        let side = 90;
        let angle = |x: f64, y: f64| libm::atan2(y - 45.0, x - 22.0) - libm::atan2(y - 45.0, x - 67.0);
        let field: Vec<f32> = (0..side * side)
            .map(|k| angle((k % side) as f64 + 0.5, (k / side) as f64 + 0.5))
            .flat_map(|a| [libm::cos(a) as f32, libm::sin(a) as f32])
            .collect();
        assert_eq!(vortices(&field, side, side), 2);
        assert_eq!(vortices(&[1.0, 0.0].repeat(side * side), side, side), 0);
    }

    #[test]
    fn measures_known_states() {
        let line: Vec<_> = (0..100).map(|i| Agent::new(0.05, 0.05, if i % 2 == 0 { 0.0 } else { PI })).collect();
        assert!(order(&line, 1.0).length() < 1e-12);
        assert!((order(&line, 2.0).length() - 1.0).abs() < 1e-12);
        // All in one box of 100: mean 1, variance (99^2 + 99) / 100.
        assert!((Boxes::new(&line, 1.0, 10).clustering() - 99.0).abs() < 1e-9);
        let even: Vec<_> = (0..200).map(|i| Agent::new((i % 10) as f64 / 10.0 + 0.05, (i / 10 % 10) as f64 / 10.0 + 0.05, 1.0)).collect();
        let boxes = Boxes::new(&even, 1.0, 10);
        assert!(boxes.clustering() < 1e-12 && (boxes.local_order() - 1.0).abs() < 1e-12);
    }
}
