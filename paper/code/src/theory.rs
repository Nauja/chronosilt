//! Mean-field theory of the paper.

use crate::DENSITY;
use chronosilt_core::{DT, ETA, MAX_TURN, Settings, Viewport, math::hypot};

/// Rate at which agents rewrite the sand, in 1/s.
fn kappa() -> f64 {
    let cells = Viewport::new(crate::UNIT, crate::UNIT).cells();
    ETA * DENSITY as f64 / cells as f64 / DT
}

/// Rate at which the memory changes, by fading and by being rewritten, in 1/s.
fn gamma(decay: f64) -> f64 {
    -libm::log(decay) / DT + kappa()
}

/// Collective rotation rate of the ordered state, in rad/s.
pub fn rotation(&Settings { omega, alpha, decay, .. }: &Settings) -> f64 {
    let gamma = gamma(decay);
    let turn = |rate: f64| {
        let lag = omega - rate;
        f64::min(alpha * kappa() / hypot(gamma, lag) * libm::atan2(lag, gamma), MAX_TURN)
    };
    last_true(0.0, omega, |rate| turn(rate) > rate)
}

/// Noise above which the disordered state is stable.
pub fn critical_noise(&Settings { omega, alpha, decay, .. }: &Settings) -> f64 {
    let gamma = gamma(decay);
    let unstable = |d: f64| {
        let ratio = omega / (gamma + d);
        d * gamma * (1.0 + ratio * ratio) < alpha * kappa()
    };
    libm::sqrt(2.0 * last_true(1e-6, 50.0, unstable))
}

/// Where a condition that holds at `low` stops holding, by bisection.
fn last_true(mut low: f64, mut high: f64, condition: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..99 {
        let middle = (low + high) / 2.0;
        if condition(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_the_values_of_the_paper() {
        let close = |a: f64, b: f64, error: f64| assert!((a - b).abs() < error, "{a} {b}");
        close(rotation(&Settings::default()), 0.326, 5e-4);
        for (omega, noise) in [(0.0, 2.24), (0.55, 2.22), (1.5, 2.09)] {
            close(critical_noise(&Settings { omega, ..Settings::default() }), noise, 5e-3);
        }
        // For slow precession, the ratio of the two rates has a closed form.
        let ratio = 4.5 * kappa() / (4.5 * kappa() + gamma(0.988) * gamma(0.988));
        close(rotation(&Settings { omega: 1e-3, ..Settings::default() }) / 1e-3, ratio, 1e-5);
    }
}
