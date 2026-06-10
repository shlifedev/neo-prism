//! 2D 고정소수점 벡터 [`FxVec2`].

use core::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

use crate::Fx;

/// 2D 고정소수점 벡터 — 시뮬레이션의 위치/속도/방향 타입.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct FxVec2 {
    /// X 성분.
    pub x: Fx,
    /// Y 성분.
    pub y: Fx,
}

impl FxVec2 {
    /// (0, 0).
    pub const ZERO: Self = Self::new(Fx::ZERO, Fx::ZERO);
    /// (1, 1).
    pub const ONE: Self = Self::new(Fx::ONE, Fx::ONE);
    /// 단위 X축 (1, 0).
    pub const X: Self = Self::new(Fx::ONE, Fx::ZERO);
    /// 단위 Y축 (0, 1).
    pub const Y: Self = Self::new(Fx::ZERO, Fx::ONE);

    /// 새 벡터.
    #[must_use]
    pub const fn new(x: Fx, y: Fx) -> Self {
        Self { x, y }
    }

    /// 정수 성분에서 생성.
    #[must_use]
    pub const fn from_int(x: i32, y: i32) -> Self {
        Self::new(Fx::from_int(x), Fx::from_int(y))
    }

    /// 두 성분이 같은 벡터.
    #[must_use]
    pub const fn splat(v: Fx) -> Self {
        Self::new(v, v)
    }

    /// 내적.
    #[must_use]
    pub fn dot(self, rhs: Self) -> Fx {
        self.x * rhs.x + self.y * rhs.y
    }

    /// 2D 외적(perp dot): `self.x·rhs.y - self.y·rhs.x`. 부호가 회전 방향을 준다.
    #[must_use]
    pub fn perp_dot(self, rhs: Self) -> Fx {
        self.x * rhs.y - self.y * rhs.x
    }

    /// 길이 제곱. 성분 |값| ≤ 46340 범위에서 오버플로 없이 안전하다.
    #[must_use]
    pub fn length_squared(self) -> Fx {
        self.dot(self)
    }

    /// 길이 (결정론적 sqrt).
    #[must_use]
    pub fn length(self) -> Fx {
        self.length_squared().sqrt()
    }

    /// 두 점 사이 거리.
    #[must_use]
    pub fn distance(self, other: Self) -> Fx {
        (other - self).length()
    }

    /// 두 점 사이 거리 제곱.
    #[must_use]
    pub fn distance_squared(self, other: Self) -> Fx {
        (other - self).length_squared()
    }

    /// 단위 벡터로 정규화. 길이가 0이면 ZERO를 반환한다.
    #[must_use]
    pub fn normalize_or_zero(self) -> Self {
        let len = self.length();
        if len == Fx::ZERO {
            Self::ZERO
        } else {
            self / len
        }
    }

    /// 반시계 90° 회전: `(-y, x)`.
    #[must_use]
    pub fn perp(self) -> Self {
        Self::new(-self.y, self.x)
    }

    /// 각도(라디안)만큼 반시계 회전 (결정론적 sin/cos).
    #[must_use]
    pub fn rotate(self, angle: Fx) -> Self {
        let (s, c) = angle.sin_cos();
        Self::new(self.x * c - self.y * s, self.x * s + self.y * c)
    }

    /// 벡터의 각도: `atan2(y, x)`, 범위 `(-π, π]`.
    #[must_use]
    pub fn angle(self) -> Fx {
        Fx::atan2(self.y, self.x)
    }

    /// 선형 보간.
    #[must_use]
    pub fn lerp(self, other: Self, t: Fx) -> Self {
        Self::new(self.x.lerp(other.x, t), self.y.lerp(other.y, t))
    }

    /// 성분별 최솟값.
    #[must_use]
    pub fn min(self, other: Self) -> Self {
        Self::new(self.x.min(other.x), self.y.min(other.y))
    }

    /// 성분별 최댓값.
    #[must_use]
    pub fn max(self, other: Self) -> Self {
        Self::new(self.x.max(other.x), self.y.max(other.y))
    }

    /// 성분별 절댓값.
    #[must_use]
    pub fn abs(self) -> Self {
        Self::new(self.x.abs(), self.y.abs())
    }
}

impl Add for FxVec2 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for FxVec2 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Neg for FxVec2 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

impl Mul<Fx> for FxVec2 {
    type Output = Self;
    fn mul(self, rhs: Fx) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Div<Fx> for FxVec2 {
    type Output = Self;
    fn div(self, rhs: Fx) -> Self {
        Self::new(self.x / rhs, self.y / rhs)
    }
}

impl AddAssign for FxVec2 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl SubAssign for FxVec2 {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl MulAssign<Fx> for FxVec2 {
    fn mul_assign(&mut self, rhs: Fx) {
        *self = *self * rhs;
    }
}

impl DivAssign<Fx> for FxVec2 {
    fn div_assign(&mut self, rhs: Fx) {
        *self = *self / rhs;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOL: i64 = 64;

    fn assert_close(a: Fx, b: Fx, what: &str) {
        let diff = (a - b).abs().to_raw();
        assert!(diff <= TOL, "{what}: diff raw = {diff}");
    }

    #[test]
    fn arithmetic_and_dot() {
        let a = FxVec2::from_int(3, 4);
        let b = FxVec2::from_int(1, 2);
        assert_eq!(a + b, FxVec2::from_int(4, 6));
        assert_eq!(a - b, FxVec2::from_int(2, 2));
        assert_eq!(a * Fx::TWO, FxVec2::from_int(6, 8));
        assert_eq!(a.dot(b), Fx::from_int(11));
        assert_eq!(a.perp_dot(b), Fx::from_int(2));
    }

    #[test]
    fn length_345() {
        let v = FxVec2::from_int(3, 4);
        assert_eq!(v.length_squared(), Fx::from_int(25));
        assert_eq!(v.length(), Fx::from_int(5));
    }

    #[test]
    fn normalize() {
        let v = FxVec2::from_int(10, 0).normalize_or_zero();
        assert_eq!(v, FxVec2::X);
        assert_eq!(FxVec2::ZERO.normalize_or_zero(), FxVec2::ZERO);
        let d = FxVec2::from_int(3, -7).normalize_or_zero();
        assert_close(d.length(), Fx::ONE, "정규화 길이");
    }

    #[test]
    fn rotate_quarter_turn() {
        let v = FxVec2::X.rotate(Fx::HALF_PI);
        assert_close(v.x, Fx::ZERO, "rotate x");
        assert_close(v.y, Fx::ONE, "rotate y");
        // perp는 90° 회전과 같다
        let p = FxVec2::from_int(2, 5).perp();
        assert_eq!(p, FxVec2::from_int(-5, 2));
    }

    #[test]
    fn angle_of_axes() {
        assert_close(FxVec2::X.angle(), Fx::ZERO, "angle +x");
        assert_close(FxVec2::Y.angle(), Fx::HALF_PI, "angle +y");
        assert_close((-FxVec2::X).angle(), Fx::PI, "angle -x");
    }
}
