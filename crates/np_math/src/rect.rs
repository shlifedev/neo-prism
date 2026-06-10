//! 축 정렬 사각형(AABB) [`FxRect`].

use crate::{Fx, FxVec2};

/// 축 정렬 사각형 — `min`/`max` 두 모서리로 표현 (경계 포함, closed).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct FxRect {
    /// 좌하단 모서리 (Y-up 기준).
    pub min: FxVec2,
    /// 우상단 모서리.
    pub max: FxVec2,
}

impl FxRect {
    /// 두 모서리로 생성. `min ≤ max`가 전제다 (debug_assert).
    #[must_use]
    pub fn new(min: FxVec2, max: FxVec2) -> Self {
        debug_assert!(min.x <= max.x && min.y <= max.y, "FxRect: min > max");
        Self { min, max }
    }

    /// 중심과 반너비/반높이로 생성.
    #[must_use]
    pub fn from_center_half_extents(center: FxVec2, half_extents: FxVec2) -> Self {
        Self {
            min: center - half_extents,
            max: center + half_extents,
        }
    }

    /// 너비.
    #[must_use]
    pub fn width(self) -> Fx {
        self.max.x - self.min.x
    }

    /// 높이.
    #[must_use]
    pub fn height(self) -> Fx {
        self.max.y - self.min.y
    }

    /// (너비, 높이).
    #[must_use]
    pub fn size(self) -> FxVec2 {
        self.max - self.min
    }

    /// 중심점.
    #[must_use]
    pub fn center(self) -> FxVec2 {
        (self.min + self.max) * Fx::HALF
    }

    /// 점 포함 검사 (경계 포함).
    #[must_use]
    pub fn contains_point(self, p: FxVec2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }

    /// 다른 사각형과의 겹침 검사 (경계 접촉도 겹침으로 본다).
    #[must_use]
    pub fn intersects(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
    }

    /// 두 사각형을 모두 덮는 최소 사각형.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// 사방으로 `margin`만큼 확장.
    #[must_use]
    pub fn expand(self, margin: Fx) -> Self {
        let m = FxVec2::splat(margin);
        Self {
            min: self.min - m,
            max: self.max + m,
        }
    }

    /// 평행이동.
    #[must_use]
    pub fn translate(self, offset: FxVec2) -> Self {
        Self {
            min: self.min + offset,
            max: self.max + offset,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> FxRect {
        FxRect::new(FxVec2::from_int(x0, y0), FxVec2::from_int(x1, y1))
    }

    #[test]
    fn size_and_center() {
        let r = rect(-2, -1, 4, 3);
        assert_eq!(r.width(), Fx::from_int(6));
        assert_eq!(r.height(), Fx::from_int(4));
        assert_eq!(r.center(), FxVec2::from_int(1, 1));
        let c = FxRect::from_center_half_extents(FxVec2::from_int(1, 1), FxVec2::from_int(3, 2));
        assert_eq!(c, r);
    }

    #[test]
    fn contains_and_intersects() {
        let r = rect(0, 0, 10, 10);
        assert!(r.contains_point(FxVec2::from_int(5, 5)));
        assert!(r.contains_point(FxVec2::from_int(0, 10))); // 경계 포함
        assert!(!r.contains_point(FxVec2::from_int(11, 5)));

        assert!(r.intersects(rect(5, 5, 15, 15)));
        assert!(r.intersects(rect(10, 0, 20, 10))); // 경계 접촉
        assert!(!r.intersects(rect(11, 0, 20, 10)));
    }

    #[test]
    fn union_expand_translate() {
        let r = rect(0, 0, 2, 2).union(rect(5, -1, 6, 1));
        assert_eq!(r, rect(0, -1, 6, 2));
        assert_eq!(rect(0, 0, 2, 2).expand(Fx::ONE), rect(-1, -1, 3, 3));
        assert_eq!(
            rect(0, 0, 2, 2).translate(FxVec2::from_int(3, 4)),
            rect(3, 4, 5, 6)
        );
    }
}
