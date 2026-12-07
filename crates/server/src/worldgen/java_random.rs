/// Exact port of `java.util.Random` (the 48-bit linear congruential generator
/// used by Minecraft's world generation).
const MULTIPLIER: i64 = 0x5DEECE66D;
const ADDEND: i64 = 0xB;
const MASK: i64 = (1i64 << 48) - 1;

#[derive(Clone, Debug)]
pub struct JavaRandom {
    seed: i64,
}

impl JavaRandom {
    pub fn new(seed: i64) -> Self {
        let mut r = Self { seed: 0 };
        r.set_seed(seed);
        r
    }

    pub fn set_seed(&mut self, seed: i64) {
        self.seed = (seed ^ MULTIPLIER) & MASK;
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.seed = self.seed.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
        (self.seed >> (48 - bits as i64)) as i32
    }

    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }

    pub fn next_boolean(&mut self) -> bool {
        self.next(1) != 0
    }

    pub fn next_int_bounded(&mut self, bound: i32) -> i32 {
        debug_assert!(bound > 0);
        if bound & (bound - 1) == 0 {
            return ((bound as i64 * self.next(31) as i64) >> 31) as i32;
        }

        loop {
            let bits = self.next(31);
            let value = bits % bound;
            // Java int arithmetic wraps; `bits + bound - 1` can overflow i32.
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }

    pub fn next_long(&mut self) -> i64 {
        let high = (self.next(32) as i64) << 32;
        high.wrapping_add(self.next(32) as i64)
    }

    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 / (1u32 << 24) as f32
    }

    pub fn next_double(&mut self) -> f64 {
        let high = (self.next(26) as i64) << 27;
        let low = self.next(27) as i64;
        (high + low) as f64 / (1i64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_java_random_sequence() {
        // First values produced by `new java.util.Random(0)`.
        let mut r = JavaRandom::new(0);
        assert_eq!(r.next_int(), -1155484576);
        assert_eq!(r.next_int(), -723955400);
        assert_eq!(r.next_int(), 1033096058);
    }

    #[test]
    fn bounded_int_handles_java_overflow() {
        // Force the next 31-bit draw to be i32::MAX by inverting one LCG step:
        // state1 = state0 * MULTIPLIER + ADDEND, and next(31) = state1 >> 17.
        const MULT: u64 = 0x5DEECE66D;
        const ADD: u64 = 0xB;
        const MASK_U: u64 = (1u64 << 48) - 1;
        let mut inv: u64 = 1;
        for _ in 0..6 {
            inv = inv.wrapping_mul(2u64.wrapping_sub(MULT.wrapping_mul(inv)));
        }
        inv &= MASK_U;
        let state1: u64 = 0x7FFF_FFFFu64 << 17;
        let state0 = state1.wrapping_sub(ADD).wrapping_mul(inv) & MASK_U;
        let mut r = JavaRandom::new((state0 ^ MULT) as i64);
        let bits = {
            let mut peek = r.clone();
            peek.next(31)
        };
        assert_eq!(bits, i32::MAX);
        let value = bits % 6;
        assert!(
            bits.checked_sub(value)
                .and_then(|v| v.checked_add(5))
                .is_none(),
            "test must exercise the overflowing rejection check"
        );
        let got = r.next_int_bounded(6);
        assert!((0..6).contains(&got));
    }
}
