//! 기본 충돌 도형과 raycast 타입.

use np_math::{Fx, FxRect, FxVec2};

use crate::PhysicsError;

/// 축 정렬 박스 충돌 도형.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Aabb {
    /// 중심점.
    pub center: FxVec2,
    /// 반너비/반높이. 각 성분은 0 이상이어야 한다.
    pub half_extents: FxVec2,
}

impl Aabb {
    /// 중심과 반너비/반높이로 AABB를 만든다.
    pub fn new(center: FxVec2, half_extents: FxVec2) -> Result<Self, PhysicsError> {
        if half_extents.x < Fx::ZERO || half_extents.y < Fx::ZERO {
            return Err(PhysicsError::NegativeHalfExtent);
        }
        Ok(Self {
            center,
            half_extents,
        })
    }

    /// 두 모서리에서 AABB를 만든다.
    pub fn from_min_max(min: FxVec2, max: FxVec2) -> Result<Self, PhysicsError> {
        Self::new((min + max) * Fx::HALF, (max - min) * Fx::HALF)
    }

    /// 두 점을 모두 포함하는 최소 AABB를 만든다.
    #[must_use]
    pub fn from_points(a: FxVec2, b: FxVec2) -> Self {
        let min = a.min(b);
        let max = a.max(b);
        Self {
            center: (min + max) * Fx::HALF,
            half_extents: (max - min) * Fx::HALF,
        }
    }

    /// [`FxRect`]에서 AABB를 만든다.
    #[must_use]
    pub fn from_rect(rect: FxRect) -> Self {
        Self {
            center: rect.center(),
            half_extents: rect.size() * Fx::HALF,
        }
    }

    /// 최소 모서리.
    #[must_use]
    pub fn min(self) -> FxVec2 {
        self.center - self.half_extents
    }

    /// 최대 모서리.
    #[must_use]
    pub fn max(self) -> FxVec2 {
        self.center + self.half_extents
    }

    /// [`FxRect`] 표현으로 반환한다.
    #[must_use]
    pub fn rect(self) -> FxRect {
        FxRect::new(self.min(), self.max())
    }

    /// AABB를 사방으로 확장한다.
    #[must_use]
    pub fn expand(self, margin: Fx) -> Self {
        let m = FxVec2::splat(margin.max(Fx::ZERO));
        Self {
            center: self.center,
            half_extents: self.half_extents + m,
        }
    }

    /// 평행이동한 AABB를 반환한다.
    #[must_use]
    pub fn translated(self, offset: FxVec2) -> Self {
        Self {
            center: self.center + offset,
            half_extents: self.half_extents,
        }
    }

    /// AABB를 제자리에서 평행이동한다.
    pub fn translate_by(&mut self, offset: FxVec2) {
        self.center += offset;
    }

    /// 점 포함 여부. 경계 접촉도 포함으로 본다.
    #[must_use]
    pub fn contains_point(self, point: FxVec2) -> bool {
        self.rect().contains_point(point)
    }

    /// 다른 AABB와의 겹침 여부. 경계 접촉도 겹침으로 본다.
    #[must_use]
    pub fn overlaps_aabb(self, other: Self) -> bool {
        self.rect().intersects(other.rect())
    }

    /// 이 AABB를 CCW 사각 polygon 정점으로 반환한다.
    #[must_use]
    pub fn vertices(self) -> [FxVec2; 4] {
        let min = self.min();
        let max = self.max();
        [
            FxVec2::new(min.x, min.y),
            FxVec2::new(max.x, min.y),
            FxVec2::new(max.x, max.y),
            FxVec2::new(min.x, max.y),
        ]
    }

    /// 레이와 AABB의 첫 교차점을 구한다.
    #[must_use]
    pub fn raycast(self, ray: Ray, max_distance: Fx) -> Option<RayHit> {
        raycast_aabb(self, ray, max_distance)
    }
}

/// 원 충돌 도형.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Circle {
    /// 중심점.
    pub center: FxVec2,
    /// 반지름. 0 이상이어야 한다.
    pub radius: Fx,
}

impl Circle {
    /// 중심과 반지름으로 원을 만든다.
    pub fn new(center: FxVec2, radius: Fx) -> Result<Self, PhysicsError> {
        if radius < Fx::ZERO {
            return Err(PhysicsError::NegativeRadius);
        }
        Ok(Self { center, radius })
    }

    /// 원을 감싸는 AABB.
    #[must_use]
    pub fn aabb(self) -> Aabb {
        Aabb {
            center: self.center,
            half_extents: FxVec2::splat(self.radius),
        }
    }

    /// 평행이동한 원을 반환한다.
    #[must_use]
    pub fn translated(self, offset: FxVec2) -> Self {
        Self {
            center: self.center + offset,
            radius: self.radius,
        }
    }

    /// 원을 제자리에서 평행이동한다.
    pub fn translate_by(&mut self, offset: FxVec2) {
        self.center += offset;
    }

    /// 점 포함 여부. 경계 접촉도 포함으로 본다.
    #[must_use]
    pub fn contains_point(self, point: FxVec2) -> bool {
        self.center.distance_squared(point) <= self.radius * self.radius
    }

    /// 다른 원과의 겹침 여부. 경계 접촉도 겹침으로 본다.
    #[must_use]
    pub fn overlaps_circle(self, other: Self) -> bool {
        let radius_sum = self.radius + other.radius;
        self.center.distance_squared(other.center) <= radius_sum * radius_sum
    }

    /// 레이와 원의 첫 교차점을 구한다.
    #[must_use]
    pub fn raycast(self, ray: Ray, max_distance: Fx) -> Option<RayHit> {
        raycast_circle(self, ray, max_distance)
    }
}

/// CCW 정점 순서의 convex polygon 충돌 도형.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConvexPolygon {
    vertices: Vec<FxVec2>,
}

impl ConvexPolygon {
    /// 정점 배열에서 convex polygon을 만든다.
    ///
    /// CW 입력은 내부적으로 CCW로 뒤집는다. 오목하거나 면적이 0인 입력은 에러다.
    pub fn new(mut vertices: Vec<FxVec2>) -> Result<Self, PhysicsError> {
        if vertices.len() < 3 {
            return Err(PhysicsError::TooFewVertices);
        }
        let area2 = signed_area2(&vertices);
        if area2 == Fx::ZERO {
            return Err(PhysicsError::DegeneratePolygon);
        }
        if area2 < Fx::ZERO {
            vertices.reverse();
        }
        validate_convex_ccw(&vertices)?;
        Ok(Self { vertices })
    }

    /// AABB와 같은 사각 polygon을 만든다.
    #[must_use]
    pub fn from_aabb(aabb: Aabb) -> Self {
        Self {
            vertices: aabb.vertices().to_vec(),
        }
    }

    /// 중심과 반너비/반높이로 사각 polygon을 만든다.
    pub fn from_box(center: FxVec2, half_extents: FxVec2) -> Result<Self, PhysicsError> {
        Ok(Self::from_aabb(Aabb::new(center, half_extents)?))
    }

    /// 정점 slice. 정점은 항상 CCW 순서다.
    #[must_use]
    pub fn vertices(&self) -> &[FxVec2] {
        &self.vertices
    }

    /// polygon을 감싸는 AABB.
    #[must_use]
    pub fn aabb(&self) -> Aabb {
        let mut min = self.vertices[0];
        let mut max = self.vertices[0];
        for &v in &self.vertices[1..] {
            min = min.min(v);
            max = max.max(v);
        }
        Aabb::from_points(min, max)
    }

    /// 평행이동한 polygon을 반환한다.
    #[must_use]
    pub fn translated(mut self, offset: FxVec2) -> Self {
        self.translate_by(offset);
        self
    }

    /// polygon을 제자리에서 평행이동한다.
    pub fn translate_by(&mut self, offset: FxVec2) {
        for vertex in &mut self.vertices {
            *vertex += offset;
        }
    }

    /// 점 포함 여부. 경계 접촉도 포함으로 본다.
    #[must_use]
    pub fn contains_point(&self, point: FxVec2) -> bool {
        for i in 0..self.vertices.len() {
            let a = self.vertices[i];
            let b = self.vertices[(i + 1) % self.vertices.len()];
            let inward = (b - a).perp();
            if (point - a).dot(inward) < Fx::ZERO {
                return false;
            }
        }
        true
    }

    /// 레이와 polygon의 첫 교차점을 구한다.
    #[must_use]
    pub fn raycast(&self, ray: Ray, max_distance: Fx) -> Option<RayHit> {
        raycast_polygon(self, ray, max_distance)
    }
}

/// 충돌 도형 enum.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Shape {
    /// 축 정렬 박스.
    Aabb(Aabb),
    /// 원.
    Circle(Circle),
    /// Convex polygon.
    Polygon(ConvexPolygon),
}

impl Shape {
    /// 도형의 bounding AABB.
    #[must_use]
    pub fn aabb(&self) -> Aabb {
        match self {
            Self::Aabb(aabb) => *aabb,
            Self::Circle(circle) => circle.aabb(),
            Self::Polygon(poly) => poly.aabb(),
        }
    }

    /// 도형의 대표 중심점. SAT normal 방향 보정에 사용한다.
    #[must_use]
    pub fn center(&self) -> FxVec2 {
        match self {
            Self::Aabb(aabb) => aabb.center,
            Self::Circle(circle) => circle.center,
            Self::Polygon(poly) => poly.aabb().center,
        }
    }

    /// 평행이동한 도형을 반환한다.
    #[must_use]
    pub fn translated(mut self, offset: FxVec2) -> Self {
        self.translate_by(offset);
        self
    }

    /// 도형을 제자리에서 평행이동한다.
    pub fn translate_by(&mut self, offset: FxVec2) {
        match self {
            Self::Aabb(aabb) => aabb.translate_by(offset),
            Self::Circle(circle) => circle.translate_by(offset),
            Self::Polygon(poly) => poly.translate_by(offset),
        }
    }

    /// 점 포함 여부. 경계 접촉도 포함으로 본다.
    #[must_use]
    pub fn contains_point(&self, point: FxVec2) -> bool {
        match self {
            Self::Aabb(aabb) => aabb.contains_point(point),
            Self::Circle(circle) => circle.contains_point(point),
            Self::Polygon(poly) => poly.contains_point(point),
        }
    }

    /// 레이와 도형의 첫 교차점을 구한다.
    #[must_use]
    pub fn raycast(&self, ray: Ray, max_distance: Fx) -> Option<RayHit> {
        match self {
            Self::Aabb(aabb) => aabb.raycast(ray, max_distance),
            Self::Circle(circle) => circle.raycast(ray, max_distance),
            Self::Polygon(poly) => poly.raycast(ray, max_distance),
        }
    }
}

impl From<Aabb> for Shape {
    fn from(value: Aabb) -> Self {
        Self::Aabb(value)
    }
}

impl From<Circle> for Shape {
    fn from(value: Circle) -> Self {
        Self::Circle(value)
    }
}

impl From<ConvexPolygon> for Shape {
    fn from(value: ConvexPolygon) -> Self {
        Self::Polygon(value)
    }
}

/// 정규화된 방향을 갖는 레이.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ray {
    /// 시작점.
    pub origin: FxVec2,
    /// 정규화된 방향.
    pub direction: FxVec2,
}

impl Ray {
    /// 시작점과 방향으로 레이를 만든다. 방향은 내부에서 정규화된다.
    pub fn new(origin: FxVec2, direction: FxVec2) -> Result<Self, PhysicsError> {
        let normalized = direction.normalize_or_zero();
        if normalized == FxVec2::ZERO {
            return Err(PhysicsError::ZeroRayDirection);
        }
        Ok(Self {
            origin,
            direction: normalized,
        })
    }
}

/// 레이 교차 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RayHit {
    /// 레이 시작점으로부터의 거리.
    pub distance: Fx,
    /// 교차점.
    pub point: FxVec2,
    /// 표면 법선. 도형 밖을 향한다.
    pub normal: FxVec2,
}

impl RayHit {
    /// 새 raycast hit.
    #[must_use]
    pub const fn new(distance: Fx, point: FxVec2, normal: FxVec2) -> Self {
        Self {
            distance,
            point,
            normal,
        }
    }
}

pub(crate) fn polygon_axes(vertices: &[FxVec2], axes: &mut Vec<FxVec2>) {
    for i in 0..vertices.len() {
        let edge = vertices[(i + 1) % vertices.len()] - vertices[i];
        let axis = edge.perp().normalize_or_zero();
        if axis != FxVec2::ZERO {
            axes.push(axis);
        }
    }
}

pub(crate) fn vertices_for_shape(shape: &Shape) -> Vec<FxVec2> {
    match shape {
        Shape::Aabb(aabb) => aabb.vertices().to_vec(),
        Shape::Circle(circle) => vec![circle.center],
        Shape::Polygon(poly) => poly.vertices().to_vec(),
    }
}

fn signed_area2(vertices: &[FxVec2]) -> Fx {
    let mut sum = Fx::ZERO;
    for i in 0..vertices.len() {
        sum += vertices[i].perp_dot(vertices[(i + 1) % vertices.len()]);
    }
    sum
}

fn validate_convex_ccw(vertices: &[FxVec2]) -> Result<(), PhysicsError> {
    for i in 0..vertices.len() {
        let a = vertices[i];
        let b = vertices[(i + 1) % vertices.len()];
        let c = vertices[(i + 2) % vertices.len()];
        let edge = b - a;
        if edge.length_squared() == Fx::ZERO {
            return Err(PhysicsError::DegenerateEdge);
        }
        if edge.perp_dot(c - b) < Fx::ZERO {
            return Err(PhysicsError::NonConvexPolygon);
        }
    }
    Ok(())
}

fn raycast_aabb(aabb: Aabb, ray: Ray, max_distance: Fx) -> Option<RayHit> {
    if max_distance < Fx::ZERO {
        return None;
    }
    if aabb.contains_point(ray.origin) {
        return Some(RayHit::new(Fx::ZERO, ray.origin, FxVec2::ZERO));
    }

    let min = aabb.min();
    let max = aabb.max();
    let mut t_min = Fx::ZERO;
    let mut t_max = max_distance;
    let mut normal = FxVec2::ZERO;

    if !update_slab(
        ray.origin.x,
        ray.direction.x,
        min.x,
        max.x,
        -FxVec2::X,
        FxVec2::X,
        &mut t_min,
        &mut t_max,
        &mut normal,
    ) {
        return None;
    }
    if !update_slab(
        ray.origin.y,
        ray.direction.y,
        min.y,
        max.y,
        -FxVec2::Y,
        FxVec2::Y,
        &mut t_min,
        &mut t_max,
        &mut normal,
    ) {
        return None;
    }

    let point = ray.origin + ray.direction * t_min;
    Some(RayHit::new(t_min, point, normal))
}

#[allow(clippy::too_many_arguments)]
fn update_slab(
    origin: Fx,
    direction: Fx,
    min: Fx,
    max: Fx,
    min_normal: FxVec2,
    max_normal: FxVec2,
    t_min: &mut Fx,
    t_max: &mut Fx,
    normal: &mut FxVec2,
) -> bool {
    if direction == Fx::ZERO {
        return origin >= min && origin <= max;
    }
    let t1 = (min - origin) / direction;
    let t2 = (max - origin) / direction;
    let (near, far, near_normal) = if t1 <= t2 {
        (t1, t2, min_normal)
    } else {
        (t2, t1, max_normal)
    };
    if near > *t_min {
        *t_min = near;
        *normal = near_normal;
    }
    *t_max = (*t_max).min(far);
    *t_min <= *t_max
}

fn raycast_circle(circle: Circle, ray: Ray, max_distance: Fx) -> Option<RayHit> {
    if max_distance < Fx::ZERO {
        return None;
    }
    let offset = ray.origin - circle.center;
    let c = offset.dot(offset) - circle.radius * circle.radius;
    if c <= Fx::ZERO {
        let normal = offset.normalize_or_zero();
        return Some(RayHit::new(Fx::ZERO, ray.origin, normal));
    }
    let b = offset.dot(ray.direction);
    if b > Fx::ZERO {
        return None;
    }
    let discriminant = b * b - c;
    if discriminant < Fx::ZERO {
        return None;
    }
    let distance = -b - discriminant.sqrt();
    if distance < Fx::ZERO || distance > max_distance {
        return None;
    }
    let point = ray.origin + ray.direction * distance;
    let normal = (point - circle.center).normalize_or_zero();
    Some(RayHit::new(distance, point, normal))
}

fn raycast_polygon(poly: &ConvexPolygon, ray: Ray, max_distance: Fx) -> Option<RayHit> {
    if max_distance < Fx::ZERO {
        return None;
    }
    if poly.contains_point(ray.origin) {
        return Some(RayHit::new(Fx::ZERO, ray.origin, FxVec2::ZERO));
    }

    let mut t_enter = Fx::ZERO;
    let mut t_exit = max_distance;
    let mut normal = FxVec2::ZERO;
    for i in 0..poly.vertices.len() {
        let a = poly.vertices[i];
        let b = poly.vertices[(i + 1) % poly.vertices.len()];
        let inward = (b - a).perp().normalize_or_zero();
        if inward == FxVec2::ZERO {
            continue;
        }
        let distance = (ray.origin - a).dot(inward);
        let denom = ray.direction.dot(inward);
        if denom == Fx::ZERO {
            if distance < Fx::ZERO {
                return None;
            }
            continue;
        }
        let t = -distance / denom;
        if denom > Fx::ZERO {
            if t > t_enter {
                t_enter = t;
                normal = -inward;
            }
        } else {
            t_exit = t_exit.min(t);
        }
        if t_enter > t_exit {
            return None;
        }
    }

    let point = ray.origin + ray.direction * t_enter;
    Some(RayHit::new(t_enter, point, normal))
}
