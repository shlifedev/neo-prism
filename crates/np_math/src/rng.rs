//! 결정론적 의사난수 생성기 [`Pcg32`] (PCG-XSH-RR 64/32).
//!
//! 시드는 시뮬레이션 상태의 일부다 — 시뮬레이션 코드는 전역/OS 난수를 쓰지 않고
//! 반드시 월드에 저장된 `Pcg32` 인스턴스를 사용한다.

use crate::Fx;

const MULT: u64 = 6_364_136_223_846_793_005;

/// PCG-XSH-RR 64/32 — 작고 빠르고 결정론적인 RNG.
///
/// 레퍼런스: M.E. O'Neill, "PCG: A Family of Simple Fast Space-Efficient
/// Statistically Good Algorithms for Random Number Generation" (2014).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pcg32 {
    state: u64,
    inc: u64,
}

impl Pcg32 {
    /// 시드와 스트림 ID로 생성. 같은 (seed, stream)은 항상 같은 수열을 낸다.
    #[must_use]
    pub fn new(seed: u64, stream: u64) -> Self {
        let mut rng = Self {
            state: 0,
            inc: (stream << 1) | 1,
        };
        rng.step();
        rng.state = rng.state.wrapping_add(seed);
        rng.step();
        rng
    }

    fn step(&mut self) {
        self.state = self.state.wrapping_mul(MULT).wrapping_add(self.inc);
    }

    /// 다음 32비트 난수.
    #[must_use = "난수를 쓰지 않으면 상태만 진행된다"]
    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.step();
        #[allow(clippy::cast_possible_truncation)]
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        #[allow(clippy::cast_possible_truncation)]
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    /// 다음 64비트 난수 (32비트 두 번).
    #[must_use = "난수를 쓰지 않으면 상태만 진행된다"]
    pub fn next_u64(&mut self) -> u64 {
        let hi = u64::from(self.next_u32());
        let lo = u64::from(self.next_u32());
        (hi << 32) | lo
    }

    /// `[0, 1)` 균일 분포의 Fx (32비트 해상도).
    #[must_use = "난수를 쓰지 않으면 상태만 진행된다"]
    pub fn next_fx_unit(&mut self) -> Fx {
        // 32비트 난수를 그대로 소수부로: raw ∈ [0, 2³²) → 값 ∈ [0, 1)
        Fx::from_raw(i64::from(self.next_u32()))
    }

    /// `[0, n)` 균일 정수 (곱셈-시프트 축소).
    ///
    /// 미세한 편향이 있으나(≤ n/2³²) 게임 용도로 무시 가능하며 결정론적이다.
    /// `n == 0`이면 debug_assert 후 0을 반환한다.
    #[must_use = "난수를 쓰지 않으면 상태만 진행된다"]
    pub fn next_below(&mut self, n: u32) -> u32 {
        debug_assert!(n > 0, "next_below: n must be positive");
        if n == 0 {
            return 0;
        }
        #[allow(clippy::cast_possible_truncation)]
        let r = ((u64::from(self.next_u32()) * u64::from(n)) >> 32) as u32;
        r
    }

    /// `[min, max)` 균일 분포의 Fx.
    ///
    /// 범위 `max - min`이 Fx 표현 한계를 넘지 않아야 한다.
    #[must_use = "난수를 쓰지 않으면 상태만 진행된다"]
    pub fn next_fx_range(&mut self, min: Fx, max: Fx) -> Fx {
        debug_assert!(min <= max, "next_fx_range: min > max");
        min + (max - min) * self.next_fx_unit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PCG 논문의 pcg32-demo 표준 출력 (seed=42, stream=54)과 일치해야 한다 —
    /// 구현이 레퍼런스와 비트 단위로 같다는 증명.
    #[test]
    fn matches_reference_vectors() {
        let mut rng = Pcg32::new(42, 54);
        let expected: [u32; 6] = [
            0xa15c_02b7,
            0x7b47_f409,
            0xba1d_3330,
            0x83d2_f293,
            0xbfa4_784b,
            0xcbed_606e,
        ];
        for (i, &e) in expected.iter().enumerate() {
            assert_eq!(rng.next_u32(), e, "reference vector {i}");
        }
    }

    #[test]
    fn same_seed_same_sequence() {
        let mut a = Pcg32::new(7, 1);
        let mut b = Pcg32::new(7, 1);
        for _ in 0..100 {
            assert_eq!(a.next_u32(), b.next_u32());
        }
        // 다른 스트림은 다른 수열
        let mut c = Pcg32::new(7, 2);
        let first_b = Pcg32::new(7, 1).next_u32();
        assert_ne!(c.next_u32(), first_b);
    }

    #[test]
    fn fx_unit_in_range() {
        let mut rng = Pcg32::new(123, 0);
        for _ in 0..1000 {
            let v = rng.next_fx_unit();
            assert!(v >= Fx::ZERO && v < Fx::ONE, "v = {v}");
        }
    }

    #[test]
    fn next_below_in_range() {
        let mut rng = Pcg32::new(9, 9);
        for _ in 0..1000 {
            assert!(rng.next_below(7) < 7);
        }
    }

    #[test]
    fn fx_range_in_bounds() {
        let mut rng = Pcg32::new(5, 5);
        let lo = Fx::from_int(-10);
        let hi = Fx::from_int(10);
        for _ in 0..1000 {
            let v = rng.next_fx_range(lo, hi);
            assert!(v >= lo && v < hi, "v = {v}");
        }
    }
}
