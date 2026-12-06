/// Bit-exact Mulberry32 deterministic PRNG matching `createPrng` in TypeScript.
#[derive(Debug, Clone)]
pub struct MulberryPrng {
    state: u32,
}

impl MulberryPrng {
    pub fn new(seed: u32) -> Self {
        let s = if seed == 0 { 1 } else { seed };
        Self { state: s }
    }

    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6d2b79f5);
        let mut t = (self.state ^ (self.state >> 15)).wrapping_mul(1 | self.state);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        let u = t ^ (t >> 14);
        (u as f64) / 4294967296.0
    }
}

pub fn create_prng(seed: u32) -> MulberryPrng {
    MulberryPrng::new(seed)
}

pub fn generate_gaussian_noise(n: usize, seed: u32) -> Vec<f64> {
    let mut rand = MulberryPrng::new(seed);
    let mut out = vec![0.0; n];
    let two_pi = std::f64::consts::TAU;
    let mut i = 0;
    while i < n {
        let u1 = rand.next_f64().max(1e-12);
        let u2 = rand.next_f64();
        let mag = (-2.0 * u1.ln()).sqrt();
        let ang = two_pi * u2;
        out[i] = mag * ang.cos();
        if i + 1 < n {
            out[i + 1] = mag * ang.sin();
        }
        i += 2;
    }
    out
}
