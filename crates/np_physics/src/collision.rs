//! SAT narrowphase와 contact manifold.

use std::collections::BTreeMap;

use np_math::{Fx, FxVec2};

use crate::{Aabb, BodyId, Circle, Collider, ConvexPolygon, Shape};

/// Persistent contact id.
///
/// 같은 두 도형이 같은 feature 조합으로 계속 접촉하면 프레임이 바뀌어도 같은 raw 값을
/// 유지한다. M7 solver의 warm starting 키로 사용할 수 있다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContactId(u64);

impl ContactId {
    /// 두 feature id에서 contact id를 만든다.
    #[must_use]
    pub const fn from_features(a_feature: u32, b_feature: u32) -> Self {
        Self(((a_feature as u64) << 32) | b_feature as u64)
    }

    /// raw id 비트.
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// 접촉점 하나.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContactPoint {
    /// 월드 공간 접촉점.
    pub point: FxVec2,
    /// 접촉 normal 방향 침투 깊이.
    pub penetration: Fx,
    /// persistent contact id.
    pub id: ContactId,
}

/// 두 도형 사이의 contact manifold.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContactManifold {
    /// A에서 B를 향하는 contact normal.
    pub normal: FxVec2,
    contacts: Vec<ContactPoint>,
}

impl ContactManifold {
    /// 새 contact manifold.
    #[must_use]
    pub fn new(normal: FxVec2, contacts: Vec<ContactPoint>) -> Self {
        Self { normal, contacts }
    }

    /// 접촉점 목록.
    #[must_use]
    pub fn contacts(&self) -> &[ContactPoint] {
        &self.contacts
    }

    /// normal을 뒤집은 manifold.
    #[must_use]
    pub fn flipped(mut self) -> Self {
        self.normal = -self.normal;
        self
    }
}

/// 두 collider 사이의 contact 결과.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContactPair {
    /// 첫 번째 body id.
    pub a: BodyId,
    /// 두 번째 body id.
    pub b: BodyId,
    /// 접촉 manifold. normal은 `a`에서 `b`를 향한다.
    pub manifold: ContactManifold,
}

/// 두 도형의 충돌 여부와 contact manifold를 계산한다.
#[must_use]
pub fn collide_shapes(a: &Shape, b: &Shape) -> Option<ContactManifold> {
    collide_sat(a, b)
}

/// 두 collider의 충돌 여부와 contact pair를 계산한다.
#[must_use]
pub fn collide_colliders(a: &Collider, b: &Collider) -> Option<ContactPair> {
    if a.id == b.id {
        return None;
    }
    collide_shapes(&a.shape, &b.shape).map(|manifold| ContactPair {
        a: a.id,
        b: b.id,
        manifold,
    })
}

/// Broadphase pair 목록을 exact contact 목록으로 좁힌다.
#[must_use]
pub fn contacts_for_pairs(
    colliders: &[Collider],
    pairs: &[crate::BroadphasePair],
) -> Vec<ContactPair> {
    let mut index = BTreeMap::new();
    for (collider_index, collider) in colliders.iter().enumerate() {
        index.insert(collider.id, collider_index);
    }
    contacts_for_pairs_with_index(colliders, pairs, &index)
}

pub(crate) fn contacts_for_pairs_with_index(
    colliders: &[Collider],
    pairs: &[crate::BroadphasePair],
    index: &BTreeMap<BodyId, usize>,
) -> Vec<ContactPair> {
    let mut contacts = Vec::new();
    for pair in pairs {
        let Some(&a_index) = index.get(&pair.a) else {
            continue;
        };
        let Some(&b_index) = index.get(&pair.b) else {
            continue;
        };
        if let Some(contact) = collide_colliders(&colliders[a_index], &colliders[b_index]) {
            contacts.push(contact);
        }
    }
    contacts.sort_by_key(|pair| (pair.a, pair.b));
    contacts
}

#[derive(Debug, Clone, Copy)]
struct Projection {
    min: Fx,
    max: Fx,
}

impl Projection {
    fn overlap(self, other: Self) -> Option<Fx> {
        let lo = self.min.max(other.min);
        let hi = self.max.min(other.max);
        if hi < lo { None } else { Some(hi - lo) }
    }
}

#[derive(Debug, Clone, Copy)]
struct Support {
    point: FxVec2,
    feature: u32,
}

const FEATURE_CIRCLE: u32 = 1;
const FEATURE_AABB_BASE: u32 = 100;
const FEATURE_POLYGON_BASE: u32 = 10_000;

fn collide_sat(a: &Shape, b: &Shape) -> Option<ContactManifold> {
    let mut axes = axes_for_pair(a, b);
    if axes.is_empty() {
        axes.push(FxVec2::X);
    }

    let center_delta = b.center() - a.center();
    let mut best_axis = FxVec2::ZERO;
    let mut best_overlap = Fx::MAX;

    for axis in axes {
        let normalized = axis.normalize_or_zero();
        if normalized == FxVec2::ZERO {
            continue;
        }
        let projection_a = project_shape(a, normalized);
        let projection_b = project_shape(b, normalized);
        let overlap = projection_a.overlap(projection_b)?;
        if overlap < best_overlap {
            best_overlap = overlap;
            best_axis = if center_delta.dot(normalized) < Fx::ZERO {
                -normalized
            } else {
                normalized
            };
        }
    }

    if best_axis == FxVec2::ZERO {
        best_axis = FxVec2::X;
    }
    let support_a = support_point(a, best_axis);
    let support_b = support_point(b, -best_axis);
    let point = (support_a.point + support_b.point) * Fx::HALF;
    let contact = ContactPoint {
        point,
        penetration: best_overlap,
        id: ContactId::from_features(support_a.feature, support_b.feature),
    };
    Some(ContactManifold::new(best_axis, vec![contact]))
}

fn axes_for_pair(a: &Shape, b: &Shape) -> Vec<FxVec2> {
    let mut axes = Vec::new();
    push_shape_axes(a, &mut axes);
    push_shape_axes(b, &mut axes);

    match (a, b) {
        (Shape::Circle(ca), Shape::Circle(cb)) => {
            let axis = cb.center - ca.center;
            axes.push(if axis == FxVec2::ZERO {
                FxVec2::X
            } else {
                axis
            });
        }
        (Shape::Circle(circle), other) => push_circle_vertex_axis(*circle, other, &mut axes),
        (other, Shape::Circle(circle)) => push_circle_vertex_axis(*circle, other, &mut axes),
        _ => {}
    }
    axes
}

fn push_shape_axes(shape: &Shape, axes: &mut Vec<FxVec2>) {
    match shape {
        Shape::Aabb(_) => {
            axes.push(FxVec2::X);
            axes.push(FxVec2::Y);
        }
        Shape::Circle(_) => {}
        Shape::Polygon(poly) => crate::shape::polygon_axes(poly.vertices(), axes),
    }
}

fn push_circle_vertex_axis(circle: Circle, other: &Shape, axes: &mut Vec<FxVec2>) {
    let vertices = crate::shape::vertices_for_shape(other);
    let mut best = FxVec2::ZERO;
    let mut best_dist = Fx::MAX;
    for vertex in vertices {
        let delta = vertex - circle.center;
        let dist = delta.length_squared();
        if dist < best_dist {
            best_dist = dist;
            best = delta;
        }
    }
    if best == FxVec2::ZERO {
        best = other.center() - circle.center;
    }
    if best != FxVec2::ZERO {
        axes.push(best);
    }
}

fn project_shape(shape: &Shape, axis: FxVec2) -> Projection {
    match shape {
        Shape::Circle(circle) => {
            let center = circle.center.dot(axis);
            Projection {
                min: center - circle.radius,
                max: center + circle.radius,
            }
        }
        _ => {
            let min = support_point(shape, -axis).point.dot(axis);
            let max = support_point(shape, axis).point.dot(axis);
            Projection { min, max }
        }
    }
}

fn support_point(shape: &Shape, direction: FxVec2) -> Support {
    match shape {
        Shape::Aabb(aabb) => support_aabb(*aabb, direction),
        Shape::Circle(circle) => Support {
            point: circle.center + direction.normalize_or_zero() * circle.radius,
            feature: FEATURE_CIRCLE,
        },
        Shape::Polygon(poly) => support_polygon(poly, direction),
    }
}

fn support_aabb(aabb: Aabb, direction: FxVec2) -> Support {
    let min = aabb.min();
    let max = aabb.max();
    let use_max_x = direction.x >= Fx::ZERO;
    let use_max_y = direction.y >= Fx::ZERO;
    let x = if use_max_x { max.x } else { min.x };
    let y = if use_max_y { max.y } else { min.y };
    let feature = FEATURE_AABB_BASE + u32::from(use_max_x) + (u32::from(use_max_y) << 1);
    Support {
        point: FxVec2::new(x, y),
        feature,
    }
}

fn support_polygon(poly: &ConvexPolygon, direction: FxVec2) -> Support {
    let mut best_index = 0_usize;
    let mut best_point = poly.vertices()[0];
    let mut best_dot = best_point.dot(direction);
    for (index, &point) in poly.vertices().iter().enumerate().skip(1) {
        let dot = point.dot(direction);
        if dot > best_dot {
            best_index = index;
            best_point = point;
            best_dot = dot;
        }
    }
    let feature_index = if best_index > u32::MAX as usize {
        u32::MAX
    } else {
        best_index as u32
    };
    let feature = FEATURE_POLYGON_BASE + feature_index;
    Support {
        point: best_point,
        feature,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Aabb, Circle, ConvexPolygon};

    fn must<T>(value: Result<T, crate::PhysicsError>) -> T {
        match value {
            Ok(value) => value,
            Err(err) => panic!("{err}"),
        }
    }

    #[test]
    fn circle_circle_contact_is_stable() {
        let a = Shape::from(must(Circle::new(FxVec2::from_int(0, 0), Fx::from_int(2))));
        let b = Shape::from(must(Circle::new(FxVec2::from_int(3, 0), Fx::from_int(2))));
        let first = collide_shapes(&a, &b);
        let second = collide_shapes(&a, &b);
        let (Some(first), Some(second)) = (first, second) else {
            panic!("expected contact");
        };
        assert_eq!(first.normal, FxVec2::X);
        assert_eq!(first.contacts()[0].penetration, Fx::ONE);
        assert_eq!(first.contacts()[0].id, second.contacts()[0].id);
    }

    #[test]
    fn separated_shapes_do_not_collide() {
        let a = Shape::from(must(Aabb::new(
            FxVec2::from_int(0, 0),
            FxVec2::from_int(1, 1),
        )));
        let b = Shape::from(must(Circle::new(FxVec2::from_int(10, 0), Fx::ONE)));
        assert!(collide_shapes(&a, &b).is_none());
    }

    #[test]
    fn polygon_sat_contact() {
        let a = Shape::from(must(ConvexPolygon::from_box(
            FxVec2::from_int(0, 0),
            FxVec2::from_int(2, 2),
        )));
        let b = Shape::from(must(ConvexPolygon::from_box(
            FxVec2::from_int(3, 0),
            FxVec2::from_int(2, 1),
        )));
        let Some(contact) = collide_shapes(&a, &b) else {
            panic!("expected contact");
        };
        assert_eq!(contact.normal, FxVec2::X);
        assert_eq!(contact.contacts()[0].penetration, Fx::ONE);
    }
}
