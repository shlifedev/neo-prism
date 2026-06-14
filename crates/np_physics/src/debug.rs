//! 렌더러에 의존하지 않는 물리 디버그 라인 데이터.

use np_math::{Fx, FxVec2};

use crate::{Collider, ContactPair, Shape};

/// 디버그 라인 색상. sRGBA 8비트 채널이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DebugColor {
    /// 빨강.
    pub r: u8,
    /// 초록.
    pub g: u8,
    /// 파랑.
    pub b: u8,
    /// 알파.
    pub a: u8,
}

impl DebugColor {
    /// 흰색.
    pub const WHITE: Self = Self::rgba(255, 255, 255, 255);
    /// 초록색 collider 라인.
    pub const COLLIDER: Self = Self::rgba(70, 220, 120, 255);
    /// 노란색 contact normal 라인.
    pub const CONTACT: Self = Self::rgba(255, 214, 80, 255);

    /// 새 색상.
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// 디버그 선분 하나.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DebugLine {
    /// 시작점.
    pub from: FxVec2,
    /// 끝점.
    pub to: FxVec2,
    /// 색상.
    pub color: DebugColor,
}

/// 물리 디버그 한 프레임.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct DebugFrame {
    lines: Vec<DebugLine>,
}

impl DebugFrame {
    /// 빈 디버그 프레임.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 모든 라인.
    #[must_use]
    pub fn lines(&self) -> &[DebugLine] {
        &self.lines
    }

    /// 라인 하나를 추가한다.
    pub fn push_line(&mut self, from: FxVec2, to: FxVec2, color: DebugColor) {
        self.lines.push(DebugLine { from, to, color });
    }

    /// AABB 외곽선을 추가한다.
    pub fn push_aabb(&mut self, aabb: crate::Aabb, color: DebugColor) {
        let vertices = aabb.vertices();
        self.push_closed_polyline(&vertices, color);
    }

    /// 원 외곽선을 추가한다.
    pub fn push_circle(&mut self, circle: crate::Circle, segments: u8, color: DebugColor) {
        let segments = segments.max(3);
        let mut points = Vec::new();
        let step = Fx::TAU / Fx::from_int(i32::from(segments));
        for index in 0..segments {
            let angle = step * Fx::from_int(i32::from(index));
            let (sin, cos) = angle.sin_cos();
            points.push(circle.center + FxVec2::new(cos, sin) * circle.radius);
        }
        self.push_closed_polyline(&points, color);
    }

    /// Convex polygon 외곽선을 추가한다.
    pub fn push_polygon(&mut self, polygon: &crate::ConvexPolygon, color: DebugColor) {
        self.push_closed_polyline(polygon.vertices(), color);
    }

    fn push_closed_polyline(&mut self, points: &[FxVec2], color: DebugColor) {
        if points.len() < 2 {
            return;
        }
        for i in 0..points.len() {
            self.push_line(points[i], points[(i + 1) % points.len()], color);
        }
    }
}

/// 물리 상태를 디버그 라인 프레임으로 추출하는 순수 데이터 빌더.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PhysicsDebugRenderer {
    /// 원 외곽선 segment 수.
    pub circle_segments: u8,
}

impl Default for PhysicsDebugRenderer {
    fn default() -> Self {
        Self {
            circle_segments: 16,
        }
    }
}

impl PhysicsDebugRenderer {
    /// collider와 contact를 디버그 라인 프레임으로 변환한다.
    #[must_use]
    pub fn build(self, colliders: &[Collider], contacts: &[ContactPair]) -> DebugFrame {
        let mut frame = DebugFrame::new();
        for collider in colliders {
            match &collider.shape {
                Shape::Aabb(aabb) => frame.push_aabb(*aabb, DebugColor::COLLIDER),
                Shape::Circle(circle) => {
                    frame.push_circle(*circle, self.circle_segments, DebugColor::COLLIDER);
                }
                Shape::Polygon(poly) => frame.push_polygon(poly, DebugColor::COLLIDER),
            }
        }
        for pair in contacts {
            for contact in pair.manifold.contacts() {
                let length = contact.penetration.max(Fx::from_ratio(1, 8));
                frame.push_line(
                    contact.point,
                    contact.point + pair.manifold.normal * length,
                    DebugColor::CONTACT,
                );
            }
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Aabb, BodyId, Circle, Collider, ContactPoint};

    fn must<T>(value: Result<T, crate::PhysicsError>) -> T {
        match value {
            Ok(value) => value,
            Err(err) => panic!("{err}"),
        }
    }

    #[test]
    fn builds_debug_lines_for_colliders_and_contacts() {
        let colliders = vec![
            Collider::new(
                BodyId(1),
                must(Aabb::new(FxVec2::ZERO, FxVec2::from_int(1, 1))),
            ),
            Collider::new(
                BodyId(2),
                must(Circle::new(FxVec2::from_int(3, 0), Fx::ONE)),
            ),
        ];
        let contacts = vec![ContactPair {
            a: BodyId(1),
            b: BodyId(2),
            manifold: crate::ContactManifold::new(
                FxVec2::X,
                vec![ContactPoint {
                    point: FxVec2::from_int(1, 0),
                    penetration: Fx::HALF,
                    id: crate::ContactId::from_features(1, 2),
                }],
            ),
        }];
        let frame = PhysicsDebugRenderer::default().build(&colliders, &contacts);
        assert_eq!(frame.lines().len(), 21);
    }
}
