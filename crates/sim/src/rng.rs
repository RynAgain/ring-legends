/// Xorshift generator so the simulation stays dependency-free and a seed
/// always replays the same world.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        let state = seed ^ 0x9E37_79B9_7F4A_7C15;
        Rng {
            state: if state == 0 { 1 } else { state },
        }
    }

    /// Like [`Rng::new`], but seeds that differ in a few bits, such as
    /// nearby ticks, start far apart.
    pub fn mixed(seed: u64) -> Rng {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng::new(z ^ (z >> 31))
    }

    /// The generator's whole state, for hashing a world.
    pub fn state(&self) -> u64 {
        self.state
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Uniform in `0.0..1.0`.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform in `min..max`. Returns `min` when the range is empty.
    pub fn range_i32(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            return min;
        }
        let span = (max - min) as u64;
        min + (self.next_u64() % span) as i32
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.next_f32() < p
    }
}

#[cfg(test)]
mod tests {
    use super::Rng;

    #[test]
    fn mixed_seeds_a_period_apart_reach_every_side_of_a_map() {
        let mut sides = [0; 4];
        for i in 0..20u64 {
            sides[Rng::mixed(3 + 2_000 * i).range_i32(0, 64) as usize / 16] += 1;
        }
        assert!(sides.iter().all(|&n| n >= 2), "{sides:?}");
    }
}
