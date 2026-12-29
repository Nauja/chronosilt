//! Random numbers, from the xorshift128+ generator.

pub struct Rng(u64, u64);

impl Rng {
    pub const fn new(seed: u64) -> Self {
        // SplitMix64 turns any seed, even zero, into a valid state.
        const fn mix(seed: u64, n: u64) -> u64 {
            let z = seed.wrapping_add(n.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }
        Self(mix(seed, 1), mix(seed, 2) | 1)
    }

    /// Uniform in `[0, 1)`.
    pub fn random(&mut self) -> f64 {
        let (mut a, b) = (self.0, self.1);
        a ^= a << 23;
        a ^= a >> 17;
        a ^= b ^ (b >> 26);
        self.0 = b;
        self.1 = a;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Standard normal variate, by the Box-Muller transform.
    pub fn gaussian(&mut self) -> f64 {
        let (mut u, mut v) = (0.0, 0.0);
        while u == 0.0 {
            u = self.random();
        }
        while v == 0.0 {
            v = self.random();
        }
        crate::math::sqrt(-2.0 * libm::log(u)) * libm::cos(2.0 * core::f64::consts::PI * v)
    }
}
