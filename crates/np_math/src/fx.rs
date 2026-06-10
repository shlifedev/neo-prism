//! Q32.32 고정소수점 스칼라 [`Fx`].

use core::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Rem, Sub, SubAssign};

/// 내부 표현 — `fixed` 크레이트는 이 모듈 밖으로 새지 않는다.
type Inner = fixed::types::I32F32;

/// Q32.32 고정소수점 스칼라 — 시뮬레이션의 유일한 실수 타입.
///
/// i64 정수 연산만으로 계산되므로 모든 플랫폼/CPU에서 비트 단위로 동일하다.
/// 표현 범위 약 ±2.1×10⁹, 해상도 2⁻³² (≈2.3×10⁻¹⁰).
///
/// # 오버플로
///
/// 기본 연산자는 디버그 빌드에서 오버플로 시 패닉, 릴리스 빌드에서 wrapping —
/// 러스트 정수 기본 동작과 동일하며 둘 다 결정론적이다.
/// 제곱이 끼는 연산(`length` 등)은 |값| ≤ 46340 범위에서 안전하다.
/// 게임 월드 좌표는 이 범위(±46km, 미터 단위 기준) 안에 설계할 것.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fx(Inner);

impl Fx {
    /// 0.
    pub const ZERO: Self = Self::from_raw(0);
    /// 1.
    pub const ONE: Self = Self::from_raw(1 << 32);
    /// 2.
    pub const TWO: Self = Self::from_raw(2 << 32);
    /// 0.5.
    pub const HALF: Self = Self::from_raw(1 << 31);
    /// -1.
    pub const NEG_ONE: Self = Self::from_raw(-(1 << 32));
    /// π (raw = round(π·2³²)).
    pub const PI: Self = Self::from_raw(13_493_037_705);
    /// 2π.
    pub const TAU: Self = Self::from_raw(26_986_075_409);
    /// π/2.
    pub const HALF_PI: Self = Self::from_raw(6_746_518_852);
    /// √2.
    pub const SQRT_2: Self = Self::from_raw(6_074_001_000);
    /// 표현 가능한 최댓값 (≈2.1×10⁹).
    pub const MAX: Self = Self::from_raw(i64::MAX);
    /// 표현 가능한 최솟값.
    pub const MIN: Self = Self::from_raw(i64::MIN);
    /// 표현 가능한 최소 양수 (2⁻³²).
    pub const EPSILON: Self = Self::from_raw(1);

    /// raw 비트(Q32.32)에서 생성. 직렬화/테이블 임베딩용.
    #[must_use]
    pub const fn from_raw(raw: i64) -> Self {
        Self(Inner::from_bits(raw))
    }

    /// raw 비트(Q32.32) 반환. 직렬화/해싱용.
    #[must_use]
    pub const fn to_raw(self) -> i64 {
        self.0.to_bits()
    }

    /// 정수에서 생성.
    #[must_use]
    pub const fn from_int(v: i32) -> Self {
        Self::from_raw((v as i64) << 32)
    }

    /// 분수에서 생성: `from_ratio(1, 3)` = 1/3 (0 방향 절사).
    ///
    /// `den == 0`이면 debug_assert 후 0을 반환한다.
    #[must_use]
    pub const fn from_ratio(num: i64, den: i64) -> Self {
        debug_assert!(den != 0, "from_ratio: denominator is zero");
        if den == 0 {
            return Self::ZERO;
        }
        Self::from_raw((((num as i128) << 32) / (den as i128)) as i64)
    }

    /// 정수부 반환 (0 방향 절사).
    #[must_use]
    pub const fn to_int(self) -> i32 {
        (self.to_raw() >> 32) as i32 + ((self.to_raw() < 0 && self.frac_raw() != 0) as i32)
    }

    const fn frac_raw(self) -> i64 {
        self.to_raw() & 0xFFFF_FFFF
    }

    /// 렌더 경계 변환 — **시뮬레이션 코드에서 사용 금지.**
    /// np_app의 Extract 단계에서만 호출한다.
    #[must_use]
    #[allow(clippy::disallowed_types)]
    pub fn to_f32(self) -> f32 {
        self.0.to_num()
    }

    /// 테스트/디버그 경계 변환 — **시뮬레이션 코드에서 사용 금지.**
    #[must_use]
    #[allow(clippy::disallowed_types)]
    pub fn to_f64(self) -> f64 {
        self.0.to_num()
    }

    /// 절댓값.
    #[must_use]
    pub fn abs(self) -> Self {
        Self(self.0.abs())
    }

    /// 부호: -1, 0, 1.
    #[must_use]
    pub fn signum(self) -> Self {
        Self(self.0.signum())
    }

    /// 두 값 중 작은 값.
    #[must_use]
    pub fn min(self, other: Self) -> Self {
        if self <= other { self } else { other }
    }

    /// 두 값 중 큰 값.
    #[must_use]
    pub fn max(self, other: Self) -> Self {
        if self >= other { self } else { other }
    }

    /// `[lo, hi]`로 클램프.
    #[must_use]
    pub fn clamp(self, lo: Self, hi: Self) -> Self {
        debug_assert!(lo <= hi, "clamp: lo > hi");
        self.max(lo).min(hi)
    }

    /// 내림 (−∞ 방향).
    #[must_use]
    pub fn floor(self) -> Self {
        Self(self.0.floor())
    }

    /// 올림 (+∞ 방향).
    #[must_use]
    pub fn ceil(self) -> Self {
        Self(self.0.ceil())
    }

    /// 반올림 (가까운 정수, 0.5는 0에서 먼 쪽).
    #[must_use]
    pub fn round(self) -> Self {
        Self(self.0.round())
    }

    /// 유클리드 나머지 — 결과는 항상 `[0, rhs)` (rhs > 0일 때). 각도 정규화용.
    #[must_use]
    pub fn rem_euclid(self, rhs: Self) -> Self {
        Self(self.0.rem_euclid(rhs.0))
    }

    /// 포화 덧셈 (오버플로 시 MAX/MIN으로 클램프).
    #[must_use]
    pub fn saturating_add(self, rhs: Self) -> Self {
        Self(self.0.saturating_add(rhs.0))
    }

    /// 포화 뺄셈.
    #[must_use]
    pub fn saturating_sub(self, rhs: Self) -> Self {
        Self(self.0.saturating_sub(rhs.0))
    }

    /// 포화 곱셈.
    #[must_use]
    pub fn saturating_mul(self, rhs: Self) -> Self {
        Self(self.0.saturating_mul(rhs.0))
    }

    /// 0으로 나누면 `None`을 반환하는 나눗셈.
    #[must_use]
    pub fn checked_div(self, rhs: Self) -> Option<Self> {
        self.0.checked_div(rhs.0).map(Self)
    }

    /// 선형 보간: `self + (other - self) * t`. `t`는 보통 `[0, 1]`.
    #[must_use]
    pub fn lerp(self, other: Self, t: Self) -> Self {
        self + (other - self) * t
    }

    /// 결정론적 제곱근 (정수 이진 isqrt 기반, 절사).
    ///
    /// 음수 입력은 debug_assert 후 0을 반환한다.
    #[must_use]
    pub fn sqrt(self) -> Self {
        let raw = self.to_raw();
        debug_assert!(raw >= 0, "sqrt of negative Fx");
        if raw <= 0 {
            return Self::ZERO;
        }
        // sqrt(v) where raw = v·2³² → 결과 raw = isqrt(v·2⁶⁴) = isqrt(raw·2³²).
        // raw ≤ i64::MAX이므로 (raw << 32)는 u128에 안전하게 들어간다.
        #[allow(clippy::cast_possible_truncation)]
        Self::from_raw(((raw as u128) << 32).isqrt() as i64)
    }
}

impl Add for Fx {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

impl Sub for Fx {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0)
    }
}

impl Mul for Fx {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self {
        Self(self.0 * rhs.0)
    }
}

impl Div for Fx {
    type Output = Self;
    fn div(self, rhs: Self) -> Self {
        Self(self.0 / rhs.0)
    }
}

impl Rem for Fx {
    type Output = Self;
    fn rem(self, rhs: Self) -> Self {
        Self(self.0 % rhs.0)
    }
}

impl Neg for Fx {
    type Output = Self;
    fn neg(self) -> Self {
        Self(-self.0)
    }
}

impl AddAssign for Fx {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl SubAssign for Fx {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl MulAssign for Fx {
    fn mul_assign(&mut self, rhs: Self) {
        *self = *self * rhs;
    }
}

impl DivAssign for Fx {
    fn div_assign(&mut self, rhs: Self) {
        *self = *self / rhs;
    }
}

impl core::fmt::Display for Fx {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_arithmetic() {
        let a = Fx::from_int(6);
        let b = Fx::from_int(4);
        assert_eq!(a + b, Fx::from_int(10));
        assert_eq!(a - b, Fx::from_int(2));
        assert_eq!(a * b, Fx::from_int(24));
        assert_eq!(a / b, Fx::from_ratio(3, 2));
        assert_eq!(-a, Fx::from_int(-6));
    }

    #[test]
    fn ratio_and_int_roundtrip() {
        assert_eq!(Fx::from_ratio(1, 2), Fx::HALF);
        assert_eq!(Fx::from_ratio(7, 1), Fx::from_int(7));
        assert_eq!(Fx::from_int(-3).to_int(), -3);
        assert_eq!(Fx::from_ratio(-7, 2).to_int(), -3); // 0 방향 절사
        assert_eq!(Fx::from_ratio(7, 2).to_int(), 3);
    }

    #[test]
    fn sqrt_exact_squares() {
        assert_eq!(Fx::from_int(0).sqrt(), Fx::ZERO);
        assert_eq!(Fx::from_int(1).sqrt(), Fx::ONE);
        assert_eq!(Fx::from_int(4).sqrt(), Fx::TWO);
        assert_eq!(Fx::from_int(144).sqrt(), Fx::from_int(12));
        // 0.25의 제곱근 = 0.5
        assert_eq!(Fx::from_ratio(1, 4).sqrt(), Fx::HALF);
    }

    #[test]
    fn sqrt_consistency() {
        // sqrt(2)² ≈ 2 (절사 오차 ≤ 2⁻³¹ 수준)
        let r = Fx::TWO.sqrt();
        let diff = (r * r - Fx::TWO).abs();
        assert!(diff <= Fx::from_raw(4), "diff raw = {}", diff.to_raw());
        // 상수와 일치
        assert!((r - Fx::SQRT_2).abs() <= Fx::from_raw(2));
    }

    #[test]
    fn rounding_ops() {
        let v = Fx::from_ratio(7, 2); // 3.5
        assert_eq!(v.floor(), Fx::from_int(3));
        assert_eq!(v.ceil(), Fx::from_int(4));
        assert_eq!(v.round(), Fx::from_int(4));
        let n = Fx::from_ratio(-7, 2); // -3.5
        assert_eq!(n.floor(), Fx::from_int(-4));
        assert_eq!(n.ceil(), Fx::from_int(-3));
    }

    #[test]
    fn rem_euclid_wraps_negative() {
        let a = -Fx::PI;
        let w = a.rem_euclid(Fx::TAU);
        assert!(w >= Fx::ZERO && w < Fx::TAU);
        assert_eq!(w, Fx::TAU - Fx::PI);
    }

    #[test]
    fn lerp_endpoints() {
        let a = Fx::from_int(10);
        let b = Fx::from_int(20);
        assert_eq!(a.lerp(b, Fx::ZERO), a);
        assert_eq!(a.lerp(b, Fx::ONE), b);
        assert_eq!(a.lerp(b, Fx::HALF), Fx::from_int(15));
    }

    #[test]
    fn saturating_ops() {
        assert_eq!(Fx::MAX.saturating_add(Fx::ONE), Fx::MAX);
        assert_eq!(Fx::MIN.saturating_sub(Fx::ONE), Fx::MIN);
        assert_eq!(Fx::MAX.saturating_mul(Fx::TWO), Fx::MAX);
        assert_eq!(Fx::ONE.checked_div(Fx::ZERO), None);
    }
}
