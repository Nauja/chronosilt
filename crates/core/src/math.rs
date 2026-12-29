//! Math functions that give the same results on every platform.

/// Square root, correctly rounded.
#[inline(always)]
pub fn sqrt(x: f64) -> f64 {
    #[cfg(target_arch = "arm")]
    {
        let r: f64;
        // SAFETY: a pure VFP instruction; the target always has double-precision VFP.
        unsafe { core::arch::asm!("vsqrt.f64 {0}, {1}", out(dreg) r, in(dreg) x, options(pure, nomem, nostack)) };
        r
    }
    #[cfg(not(target_arch = "arm"))]
    libm::sqrt(x)
}

#[inline(always)]
pub fn sqrtf(x: f32) -> f32 {
    #[cfg(target_arch = "arm")]
    {
        let r: f32;
        // SAFETY: as above.
        unsafe { core::arch::asm!("vsqrt.f32 {0}, {1}", out(sreg) r, in(sreg) x, options(pure, nomem, nostack)) };
        r
    }
    #[cfg(not(target_arch = "arm"))]
    libm::sqrtf(x)
}

/// Length of a vector, scaled and Kahan-compensated.
///
/// This is the algorithm of `Math.hypot` in Chrome, where the simulation was first written.
pub fn hypot(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    let max = if a > b { a } else { b };
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0, 0.0);
    for v in [a, b] {
        let n = v / max;
        let summand = n * n - compensation;
        let next = sum + summand;
        compensation = (next - sum) - summand;
        sum = next;
    }
    sqrt(sum) * max
}

/// Rounds down, for values that fit in an `i32`.
#[inline(always)]
pub fn floor(x: f64) -> i32 {
    let t = x as i32;
    if t as f64 > x { t - 1 } else { t }
}

/// Brings a coordinate back into the world, for `-size < value < size * 2`.
///
/// Rounds like `((value % size) + size) % size`, without the two slow remainders.
#[inline(always)]
pub fn wrap(value: f64, size: f64) -> f64 {
    let once = if value >= size { value - size } else { value };
    let v = once + size;
    if v >= size * 2.0 {
        v - size * 2.0
    } else if v >= size {
        v - size
    } else {
        v
    }
}

/// Same as `wrap`, for a coordinate that can be any distance away.
pub fn wrap_far(value: f64, size: f64) -> f64 {
    ((value % size) + size) % size
}

#[cfg(test)]
mod tests {
    #[test]
    fn wrap_rounds_like_remainders() {
        for size in [1.0, 800.0 / 480.0] {
            for i in -9999..20000 {
                let v = i as f64 / 10000.0 * size;
                assert_eq!(super::wrap(v, size), super::wrap_far(v, size), "{v} {size}");
            }
            for v in [-1e-17, -0.0, 0.0, size - 1e-16, size] {
                assert_eq!(super::wrap(v, size), super::wrap_far(v, size), "{v} {size}");
            }
        }
    }
}
