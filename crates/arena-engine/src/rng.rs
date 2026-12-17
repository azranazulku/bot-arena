/// The SplitMix64 pseudorandom generator.
///
/// It is small, fast and fully specified, so a seed gives the same sequence everywhere.
/// It is not cryptographically secure.
#[derive(Debug, Clone)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Creates one of several independent generators for the same seed.
    pub fn stream(seed: u64, stream: u64) -> Self {
        let base = Self::new(seed).next_u64();
        Self::new(Self::new(base ^ stream).next_u64())
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Returns a value in `0..bound`, or 0 if `bound` is 0.
    pub fn below(&mut self, bound: u8) -> u8 {
        // Scaling the high bits avoids division; the bias is negligible for small bounds.
        ((u64::from(self.next_u32()) * u64::from(bound)) >> 32) as u8
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_reference_sequence() {
        let mut rng = Rng::new(1_234_567);
        for expected in [
            6_457_827_717_110_365_317,
            3_203_168_211_198_807_973,
            9_817_491_932_198_370_423,
            4_593_380_528_125_082_431,
            16_408_922_859_458_223_821,
        ] {
            assert_eq!(rng.next_u64(), expected);
        }
    }

    #[test]
    fn streams_are_reproducible_and_differ() {
        let first = |seed, stream| Rng::stream(seed, stream).next_u64();
        assert_eq!(first(1, 0), first(1, 0));
        assert_ne!(first(1, 0), first(1, 1));
        assert_ne!(first(1, 0), first(2, 0));
    }

    #[test]
    fn below_covers_exactly_the_range() {
        let mut rng = Rng::new(1);
        let mut seen = [false; 6];
        for _ in 0..1000 {
            let value = rng.below(5);
            *seen.get_mut(usize::from(value)).unwrap() = true;
        }
        assert_eq!(seen, [true, true, true, true, true, false]);
        assert_eq!(rng.below(0), 0);
    }
}
