//! 결정론적 삼각함수 — 정수 전용 CORDIC (33회 반복, Q32.32 정밀도 한계까지).
//!
//! 부동소수점이 단 한 번도 등장하지 않으므로 어떤 플랫폼에서도 비트 단위로
//! 동일하다. 모든 상수는 Q32.32 raw 정수로 임베드되어 있다 (생성식은 주석 참조).

use crate::Fx;

/// atan(2⁻ⁱ)·2³², i = 0..33. Q32.32 해상도(2⁻³²)에서 의미 있는 마지막 항까지.
/// 생성: `round(atan(2^-i) * 2^32)`.
const ATAN_TABLE: [i64; 33] = [
    3_373_259_426,
    1_991_351_318,
    1_052_175_346,
    534_100_635,
    268_086_748,
    134_174_063,
    67_103_403,
    33_553_749,
    16_777_131,
    8_388_597,
    4_194_303,
    2_097_152,
    1_048_576,
    524_288,
    262_144,
    131_072,
    65_536,
    32_768,
    16_384,
    8_192,
    4_096,
    2_048,
    1_024,
    512,
    256,
    128,
    64,
    32,
    16,
    8,
    4,
    2,
    1,
];

/// 회전 모드의 내부 정밀도 여유 비트 — x/y를 2²⁸배 스케일로 계산해
/// 시프트 절사 오차를 Q32.32 해상도 아래로 누른다.
const ROTATE_SCALE_SHIFT: u32 = 28;

/// CORDIC 게인 보정 시작값(내부 스케일): (1/A)·2⁶⁰, 1/A = Π cos(atan(2⁻ⁱ)).
/// 생성: `round(0.6072529350088814 * 2^60)`.
const CORDIC_START_X: i64 = 700_114_967_507_363_456;

/// 벡터링 모드 정밀도 하한: 진폭이 이보다 작으면 업스케일한다 (2⁴⁴).
const VECTOR_MIN_MAG: i64 = 1 << 44;
/// 벡터링 모드 오버플로 상한: 진폭이 이보다 크면 다운스케일한다 (2⁴⁶).
const VECTOR_MAX_MAG: i64 = 1 << 46;

/// 회전 모드: 단위 벡터를 각도 `z`(raw, |z| ≤ π/2 + ε)만큼 회전 → (cos, sin) raw.
fn cordic_rotate(mut z: i64) -> (i64, i64) {
    let mut x = CORDIC_START_X;
    let mut y = 0_i64;
    for (i, &atan) in ATAN_TABLE.iter().enumerate() {
        let dx = y >> i;
        let dy = x >> i;
        if z >= 0 {
            x -= dx;
            y += dy;
            z -= atan;
        } else {
            x += dx;
            y -= dy;
            z += atan;
        }
    }
    (x >> ROTATE_SCALE_SHIFT, y >> ROTATE_SCALE_SHIFT)
}

/// 벡터링 모드: 벡터 (x, y)를 x축으로 돌리며 누적한 각도(raw)를 반환.
/// 사전 조건: `x > 0`. 반환 범위 ≈ (-π/2, π/2).
fn cordic_vector(mut x: i64, mut y: i64) -> i64 {
    debug_assert!(x > 0, "cordic_vector: x must be positive");
    // 각도는 스케일 불변이므로 입력 진폭을 [2⁴⁴, 2⁴⁶) 대역으로 맞춘다:
    // 너무 크면 게인(≈1.65)·중간 합산이 오버플로하고,
    // 너무 작으면 시프트 절사로 각도 해상도가 무너진다.
    while x.abs() >= VECTOR_MAX_MAG || y.abs() >= VECTOR_MAX_MAG {
        x >>= 1;
        y >>= 1;
    }
    while x.abs() < VECTOR_MIN_MAG && y.abs() < VECTOR_MIN_MAG {
        x <<= 1;
        y <<= 1;
    }
    let mut z = 0_i64;
    for (i, &atan) in ATAN_TABLE.iter().enumerate() {
        let dx = y >> i;
        let dy = x >> i;
        if y >= 0 {
            x += dx;
            y -= dy;
            z += atan;
        } else {
            x -= dx;
            y += dy;
            z -= atan;
        }
    }
    z
}

impl Fx {
    /// 결정론적 sin/cos 동시 계산. 반환: `(sin, cos)`.
    ///
    /// 입력은 라디안이며 임의 크기를 허용한다 (내부에서 `[0, 2π)`로 축소).
    #[must_use]
    pub fn sin_cos(self) -> (Self, Self) {
        const HALF_PI_RAW: i64 = 6_746_518_852;
        const PI_RAW: i64 = 13_493_037_705;
        const TAU_RAW: i64 = 26_986_075_409;

        let raw = self.rem_euclid(Self::TAU).to_raw();
        // 사분면 매핑: CORDIC 수렴 범위(|z| ≲ 1.74 rad)에 들어가도록.
        let (z, negate) = if raw <= HALF_PI_RAW {
            (raw, false)
        } else if raw <= PI_RAW + HALF_PI_RAW {
            // sin(π+t) = -sin t, cos(π+t) = -cos t
            (raw - PI_RAW, true)
        } else {
            (raw - TAU_RAW, false)
        };
        let (c, s) = cordic_rotate(z);
        if negate {
            (Self::from_raw(-s), Self::from_raw(-c))
        } else {
            (Self::from_raw(s), Self::from_raw(c))
        }
    }

    /// 결정론적 사인.
    #[must_use]
    pub fn sin(self) -> Self {
        self.sin_cos().0
    }

    /// 결정론적 코사인.
    #[must_use]
    pub fn cos(self) -> Self {
        self.sin_cos().1
    }

    /// 결정론적 atan2 — `(y, x)` 벡터의 각도, 반환 범위 `(-π, π]`.
    ///
    /// `atan2(0, 0)`은 0으로 정의한다.
    #[must_use]
    pub fn atan2(y: Self, x: Self) -> Self {
        const HALF_PI_RAW: i64 = 6_746_518_852;

        let xr = x.to_raw();
        let yr = y.to_raw();
        if xr == 0 {
            return match yr {
                0 => Self::ZERO,
                _ if yr > 0 => Self::from_raw(HALF_PI_RAW),
                _ => Self::from_raw(-HALF_PI_RAW),
            };
        }
        if xr > 0 {
            Self::from_raw(cordic_vector(xr, yr))
        } else {
            // atan2(y, x<0) = ±π + atan(y/x), atan(y/x) = V(-x, -y)
            let t = cordic_vector(-xr, -yr);
            if yr >= 0 {
                Self::PI + Self::from_raw(t)
            } else {
                -Self::PI + Self::from_raw(t)
            }
        }
    }

    /// 결정론적 아크탄젠트: `atan(v) = atan2(v, 1)`.
    #[must_use]
    pub fn atan(self) -> Self {
        Self::atan2(self, Self::ONE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 허용 오차: CORDIC 33회 + 시프트 절사 누적 ≈ 수십 raw 단위 (≈10⁻⁸).
    const TOL: i64 = 64;

    fn assert_close(a: Fx, b: Fx, what: &str) {
        let diff = (a - b).abs().to_raw();
        assert!(diff <= TOL, "{what}: diff raw = {diff}");
    }

    #[test]
    fn sin_cos_key_angles() {
        assert_close(Fx::ZERO.sin(), Fx::ZERO, "sin 0");
        assert_close(Fx::ZERO.cos(), Fx::ONE, "cos 0");
        assert_close(Fx::HALF_PI.sin(), Fx::ONE, "sin π/2");
        assert_close(Fx::HALF_PI.cos(), Fx::ZERO, "cos π/2");
        assert_close(Fx::PI.sin(), Fx::ZERO, "sin π");
        assert_close(Fx::PI.cos(), Fx::NEG_ONE, "cos π");
        assert_close(Fx::TAU.sin(), Fx::ZERO, "sin 2π");
        assert_close(Fx::TAU.cos(), Fx::ONE, "cos 2π");
        // sin(π/6) = 0.5
        let sixth = Fx::PI / Fx::from_int(6);
        assert_close(sixth.sin(), Fx::HALF, "sin π/6");
    }

    #[test]
    fn pythagorean_identity() {
        // 0..2π 균일 샘플에서 sin² + cos² = 1
        for i in 0..64 {
            let a = Fx::TAU * Fx::from_ratio(i, 64);
            let (s, c) = a.sin_cos();
            let one = s * s + c * c;
            assert_close(one, Fx::ONE, "sin²+cos²");
        }
    }

    #[test]
    fn negative_and_large_angles() {
        // 주기성: sin(x) = sin(x + 2π) = sin(x - 2π)
        let x = Fx::from_ratio(7, 5); // 1.4 rad
        assert_close((x + Fx::TAU).sin(), x.sin(), "sin x+2π");
        assert_close((x - Fx::TAU).sin(), x.sin(), "sin x-2π");
        assert_close((-x).sin(), -x.sin(), "sin -x = -sin x");
        assert_close((-x).cos(), x.cos(), "cos -x = cos x");
    }

    #[test]
    fn atan2_key_directions() {
        let one = Fx::ONE;
        assert_close(Fx::atan2(Fx::ZERO, one), Fx::ZERO, "atan2 +x");
        assert_close(Fx::atan2(one, Fx::ZERO), Fx::HALF_PI, "atan2 +y");
        assert_close(Fx::atan2(-one, Fx::ZERO), -Fx::HALF_PI, "atan2 -y");
        assert_close(Fx::atan2(Fx::ZERO, -one), Fx::PI, "atan2 -x");
        // 대각선: atan2(1, 1) = π/4
        let quarter_pi = Fx::PI / Fx::from_int(4);
        assert_close(Fx::atan2(one, one), quarter_pi, "atan2 π/4");
        assert_close(Fx::atan2(-one, one), -quarter_pi, "atan2 -π/4");
        assert_eq!(Fx::atan2(Fx::ZERO, Fx::ZERO), Fx::ZERO, "atan2 원점");
    }

    #[test]
    fn atan2_roundtrip_with_sin_cos() {
        // 각도 → (cos, sin) → atan2 → 같은 각도
        for i in -31..32 {
            let a = Fx::PI * Fx::from_ratio(i, 32);
            let (s, c) = a.sin_cos();
            assert_close(Fx::atan2(s, c), a, "atan2 왕복");
        }
    }

    #[test]
    fn atan2_large_magnitude_inputs() {
        // 프리스케일 경로: 큰 좌표에서도 각도가 맞아야 한다
        let big = Fx::from_int(40_000);
        let quarter_pi = Fx::PI / Fx::from_int(4);
        assert_close(Fx::atan2(big, big), quarter_pi, "atan2 큰 입력");
        assert_close(Fx::atan2(-big, -big), -Fx::PI + quarter_pi, "atan2 큰 음수");
    }
}
