//! Sequential impulse 솔버와 warm starting 캐시.

use std::collections::{BTreeMap, BTreeSet};

use np_math::{Fx, FxVec2};

use crate::collision::contacts_for_pairs_with_index;
use crate::{
    BodyId, BroadphasePair, Collider, ContactId, ContactPair, PhysicsError, Shape, UniformGrid,
};

/// 물리 body 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BodyKind {
    /// 무한 질량 body. 중력/충격/위치 보정을 받지 않는다.
    Static,
    /// 유한 질량 body. 솔버가 속도와 위치를 갱신한다.
    Dynamic,
}

/// 접촉 재질 계수.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Material {
    /// 반발 계수. `0`이면 완전 비탄성, `1`이면 상대 normal 속도를 보존한다.
    pub restitution: Fx,
    /// 마찰 계수. tangent impulse 누적 한계는 `friction * normal_impulse`다.
    pub friction: Fx,
}

impl Material {
    /// 새 재질. 음수 입력은 0으로 클램프하고, 반발 계수는 1을 넘지 않게 한다.
    #[must_use]
    pub fn new(restitution: Fx, friction: Fx) -> Self {
        Self {
            restitution: restitution.clamp(Fx::ZERO, Fx::ONE),
            friction: friction.max(Fx::ZERO),
        }
    }
}

impl Default for Material {
    fn default() -> Self {
        Self::new(Fx::ZERO, Fx::from_ratio(3, 5))
    }
}

/// 솔버가 갱신하는 물리 body.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RigidBody {
    /// body id.
    pub id: BodyId,
    /// body 종류.
    pub kind: BodyKind,
    /// 월드 공간 충돌 도형.
    pub shape: Shape,
    /// 선속도.
    pub velocity: FxVec2,
    /// 질량 역수. Static body는 0이다.
    pub inverse_mass: Fx,
    /// 접촉 재질.
    pub material: Material,
}

impl RigidBody {
    /// Static body를 만든다.
    #[must_use]
    pub fn static_body(id: BodyId, shape: impl Into<Shape>) -> Self {
        Self {
            id,
            kind: BodyKind::Static,
            shape: shape.into(),
            velocity: FxVec2::ZERO,
            inverse_mass: Fx::ZERO,
            material: Material::default(),
        }
    }

    /// Dynamic body를 만든다.
    pub fn dynamic(
        id: BodyId,
        shape: impl Into<Shape>,
        mass: Fx,
        material: Material,
    ) -> Result<Self, PhysicsError> {
        if mass <= Fx::ZERO {
            return Err(PhysicsError::NonPositiveMass);
        }
        Ok(Self {
            id,
            kind: BodyKind::Dynamic,
            shape: shape.into(),
            velocity: FxVec2::ZERO,
            inverse_mass: Fx::ONE / mass,
            material,
        })
    }

    /// 역질량을 직접 지정하는 Dynamic body를 만든다.
    pub fn dynamic_with_inverse_mass(
        id: BodyId,
        shape: impl Into<Shape>,
        inverse_mass: Fx,
        material: Material,
    ) -> Result<Self, PhysicsError> {
        if inverse_mass < Fx::ZERO {
            return Err(PhysicsError::NegativeInverseMass);
        }
        Ok(Self {
            id,
            kind: if inverse_mass == Fx::ZERO {
                BodyKind::Static
            } else {
                BodyKind::Dynamic
            },
            shape: shape.into(),
            velocity: FxVec2::ZERO,
            inverse_mass,
            material,
        })
    }

    /// 이 body가 솔버에 의해 움직이는지 여부.
    #[must_use]
    pub fn is_dynamic(&self) -> bool {
        self.kind == BodyKind::Dynamic && self.inverse_mass > Fx::ZERO
    }

    /// 현재 도형으로 collider를 만든다.
    #[must_use]
    pub fn collider(&self) -> Collider {
        Collider::new(self.id, self.shape.clone())
    }

    /// body를 평행이동한다.
    pub fn translate_by(&mut self, offset: FxVec2) {
        if self.is_dynamic() {
            self.shape.translate_by(offset);
        }
    }
}

/// Sequential impulse 솔버 설정.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SolverConfig {
    /// 고정 틱 시간.
    pub dt: Fx,
    /// 중력 가속도.
    pub gravity: FxVec2,
    /// broadphase 균일 그리드 셀 크기.
    pub grid_cell_size: Fx,
    /// velocity impulse 반복 횟수.
    pub velocity_iterations: u16,
    /// penetration 위치 보정 반복 횟수.
    pub position_iterations: u16,
    /// 이 값보다 빠르게 접근할 때만 restitution을 적용한다.
    pub restitution_threshold: Fx,
    /// penetration slop. 이 깊이 이하는 위치 보정을 생략한다.
    pub penetration_slop: Fx,
    /// penetration 위치 보정 비율.
    pub position_correction_percent: Fx,
}

impl Default for SolverConfig {
    fn default() -> Self {
        Self {
            dt: Fx::from_ratio(1, 60),
            gravity: FxVec2::new(Fx::ZERO, Fx::from_int(-10)),
            grid_cell_size: Fx::from_int(4),
            velocity_iterations: 12,
            position_iterations: 6,
            restitution_threshold: Fx::ONE,
            penetration_slop: Fx::from_ratio(1, 1000),
            position_correction_percent: Fx::from_ratio(4, 5),
        }
    }
}

/// Warm starting에 저장되는 누적 impulse.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct CachedImpulse {
    /// 누적 normal impulse.
    pub normal: Fx,
    /// 누적 tangent impulse.
    pub tangent: Fx,
}

/// Persistent contact 캐시 키.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContactKey {
    /// 첫 번째 body id.
    pub a: BodyId,
    /// 두 번째 body id.
    pub b: BodyId,
    /// contact feature id.
    pub contact: ContactId,
}

impl ContactKey {
    /// contact pair와 contact id로 키를 만든다.
    #[must_use]
    pub fn new(a: BodyId, b: BodyId, contact: ContactId) -> Self {
        if a <= b {
            Self { a, b, contact }
        } else {
            Self {
                a: b,
                b: a,
                contact,
            }
        }
    }
}

/// Warm starting impulse 캐시.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WarmStartCache {
    impulses: BTreeMap<ContactKey, CachedImpulse>,
}

impl WarmStartCache {
    /// 빈 캐시.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 캐시된 contact 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.impulses.len()
    }

    /// 캐시가 비어 있는지 여부.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.impulses.is_empty()
    }

    /// 모든 캐시를 지운다.
    pub fn clear(&mut self) {
        self.impulses.clear();
    }

    /// 특정 contact의 캐시값.
    #[must_use]
    pub fn get(&self, key: ContactKey) -> Option<CachedImpulse> {
        self.impulses.get(&key).copied()
    }

    /// 캐시 엔트리를 결정론적 키 순서로 순회한다.
    pub fn iter(&self) -> impl Iterator<Item = (ContactKey, CachedImpulse)> + '_ {
        self.impulses.iter().map(|(&key, &impulse)| (key, impulse))
    }

    fn replace_from_constraints(&mut self, constraints: &[ContactConstraint]) {
        let mut next = BTreeMap::new();
        for constraint in constraints {
            next.insert(
                constraint.key,
                CachedImpulse {
                    normal: constraint.normal_impulse,
                    tangent: constraint.tangent_impulse,
                },
            );
        }
        self.impulses = next;
    }
}

/// 한 물리 step 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhysicsStepReport {
    /// Broadphase 후보 pair.
    pub pairs: Vec<BroadphasePair>,
    /// Narrowphase contact pair.
    pub contacts: Vec<ContactPair>,
}

impl PhysicsStepReport {
    /// contact 수.
    #[must_use]
    pub fn contact_count(&self) -> usize {
        self.contacts.len()
    }
}

/// Headless 결정론 물리 월드.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhysicsWorld {
    bodies: Vec<RigidBody>,
    cache: WarmStartCache,
}

impl PhysicsWorld {
    /// 빈 물리 월드.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// body 목록에서 물리 월드를 만든다.
    pub fn with_bodies(bodies: Vec<RigidBody>) -> Result<Self, PhysicsError> {
        ensure_unique_body_ids(&bodies)?;
        Ok(Self {
            bodies,
            cache: WarmStartCache::new(),
        })
    }

    /// body를 추가한다.
    pub fn push_body(&mut self, body: RigidBody) -> Result<(), PhysicsError> {
        if self.bodies.iter().any(|existing| existing.id == body.id) {
            return Err(PhysicsError::DuplicateBodyId);
        }
        self.bodies.push(body);
        Ok(())
    }

    /// 모든 body.
    #[must_use]
    pub fn bodies(&self) -> &[RigidBody] {
        &self.bodies
    }

    /// 모든 body를 mutable로 반환한다.
    #[must_use]
    pub fn bodies_mut(&mut self) -> &mut [RigidBody] {
        &mut self.bodies
    }

    /// warm starting 캐시.
    #[must_use]
    pub fn warm_start_cache(&self) -> &WarmStartCache {
        &self.cache
    }

    /// warm starting 캐시를 mutable로 반환한다.
    #[must_use]
    pub fn warm_start_cache_mut(&mut self) -> &mut WarmStartCache {
        &mut self.cache
    }

    /// body id로 body를 조회한다.
    #[must_use]
    pub fn body(&self, id: BodyId) -> Option<&RigidBody> {
        self.bodies.iter().find(|body| body.id == id)
    }

    /// body id로 body를 mutable 조회한다.
    #[must_use]
    pub fn body_mut(&mut self, id: BodyId) -> Option<&mut RigidBody> {
        self.bodies.iter_mut().find(|body| body.id == id)
    }

    /// body 벡터 인덱스로 body를 조회한다.
    #[must_use]
    pub fn body_at(&self, index: usize) -> Option<&RigidBody> {
        self.bodies.get(index)
    }

    /// body 벡터 인덱스로 body를 mutable 조회한다.
    #[must_use]
    pub fn body_at_mut(&mut self, index: usize) -> Option<&mut RigidBody> {
        self.bodies.get_mut(index)
    }

    /// 한 고정 물리 step을 진행한다.
    pub fn step(&mut self, config: SolverConfig) -> Result<PhysicsStepReport, PhysicsError> {
        ensure_unique_body_ids(&self.bodies)?;
        let grid = UniformGrid::new(config.grid_cell_size)?;
        let index = body_index(&self.bodies);

        integrate_forces_and_positions(&mut self.bodies, config);

        let colliders = self
            .bodies
            .iter()
            .map(RigidBody::collider)
            .collect::<Vec<_>>();
        let pairs = grid.candidate_pairs(&colliders);
        let contacts = contacts_for_pairs_with_index(&colliders, &pairs, &index);
        let mut constraints = build_constraints(&self.bodies, &index, &contacts);

        warm_start(&mut self.bodies, &self.cache, &mut constraints);
        solve_velocity(
            &mut self.bodies,
            &mut constraints,
            config.velocity_iterations,
            config,
        );
        solve_positions(&mut self.bodies, grid, config);
        self.cache.replace_from_constraints(&constraints);

        Ok(PhysicsStepReport { pairs, contacts })
    }
}

#[derive(Debug, Clone, Copy)]
struct ContactConstraint {
    key: ContactKey,
    a_index: usize,
    b_index: usize,
    normal: FxVec2,
    tangent: FxVec2,
    penetration: Fx,
    friction: Fx,
    restitution: Fx,
    normal_impulse: Fx,
    tangent_impulse: Fx,
}

fn ensure_unique_body_ids(bodies: &[RigidBody]) -> Result<(), PhysicsError> {
    let mut seen = BTreeSet::new();
    for body in bodies {
        if !seen.insert(body.id) {
            return Err(PhysicsError::DuplicateBodyId);
        }
    }
    Ok(())
}

fn body_index(bodies: &[RigidBody]) -> BTreeMap<BodyId, usize> {
    let mut index = BTreeMap::new();
    for (i, body) in bodies.iter().enumerate() {
        index.insert(body.id, i);
    }
    index
}

fn integrate_forces_and_positions(bodies: &mut [RigidBody], config: SolverConfig) {
    for body in bodies {
        if body.is_dynamic() {
            body.velocity += config.gravity * config.dt;
            body.shape.translate_by(body.velocity * config.dt);
        }
    }
}

fn build_constraints(
    bodies: &[RigidBody],
    index: &BTreeMap<BodyId, usize>,
    contacts: &[ContactPair],
) -> Vec<ContactConstraint> {
    let mut constraints = Vec::new();
    for pair in contacts {
        let Some(&a_index) = index.get(&pair.a) else {
            continue;
        };
        let Some(&b_index) = index.get(&pair.b) else {
            continue;
        };
        let inv_mass_sum = bodies[a_index].inverse_mass + bodies[b_index].inverse_mass;
        if inv_mass_sum == Fx::ZERO {
            continue;
        }
        let friction = combine_friction(bodies[a_index].material, bodies[b_index].material);
        let restitution = combine_restitution(bodies[a_index].material, bodies[b_index].material);
        for contact in pair.manifold.contacts() {
            constraints.push(ContactConstraint {
                key: ContactKey::new(pair.a, pair.b, contact.id),
                a_index,
                b_index,
                normal: pair.manifold.normal,
                tangent: pair.manifold.normal.perp(),
                penetration: contact.penetration,
                friction,
                restitution,
                normal_impulse: Fx::ZERO,
                tangent_impulse: Fx::ZERO,
            });
        }
    }
    constraints.sort_by_key(|constraint| constraint.key);
    constraints
}

fn combine_friction(a: Material, b: Material) -> Fx {
    (a.friction + b.friction) * Fx::HALF
}

fn combine_restitution(a: Material, b: Material) -> Fx {
    a.restitution.max(b.restitution)
}

fn warm_start(
    bodies: &mut [RigidBody],
    cache: &WarmStartCache,
    constraints: &mut [ContactConstraint],
) {
    for constraint in constraints {
        let Some(cached) = cache.get(constraint.key) else {
            continue;
        };
        constraint.normal_impulse = cached.normal.max(Fx::ZERO);
        let max_friction = constraint.friction * constraint.normal_impulse;
        constraint.tangent_impulse = cached.tangent.clamp(-max_friction, max_friction);
        let impulse = constraint.normal * constraint.normal_impulse
            + constraint.tangent * constraint.tangent_impulse;
        apply_impulse(bodies, constraint.a_index, constraint.b_index, impulse);
    }
}

fn solve_velocity(
    bodies: &mut [RigidBody],
    constraints: &mut [ContactConstraint],
    iterations: u16,
    config: SolverConfig,
) {
    for _ in 0..iterations {
        for constraint in constraints.iter_mut() {
            let inv_mass_sum =
                bodies[constraint.a_index].inverse_mass + bodies[constraint.b_index].inverse_mass;
            if inv_mass_sum == Fx::ZERO {
                continue;
            }
            let relative_velocity =
                bodies[constraint.b_index].velocity - bodies[constraint.a_index].velocity;
            let normal_velocity = relative_velocity.dot(constraint.normal);
            let restitution_velocity = if normal_velocity < -config.restitution_threshold {
                -normal_velocity * constraint.restitution
            } else {
                Fx::ZERO
            };
            let normal_delta = -(normal_velocity - restitution_velocity) / inv_mass_sum;
            let old_normal = constraint.normal_impulse;
            constraint.normal_impulse = (old_normal + normal_delta).max(Fx::ZERO);
            let applied_normal = constraint.normal_impulse - old_normal;
            apply_impulse(
                bodies,
                constraint.a_index,
                constraint.b_index,
                constraint.normal * applied_normal,
            );

            let relative_velocity =
                bodies[constraint.b_index].velocity - bodies[constraint.a_index].velocity;
            let tangent_velocity = relative_velocity.dot(constraint.tangent);
            let tangent_delta = -tangent_velocity / inv_mass_sum;
            let old_tangent = constraint.tangent_impulse;
            let max_tangent = constraint.friction * constraint.normal_impulse;
            constraint.tangent_impulse =
                (old_tangent + tangent_delta).clamp(-max_tangent, max_tangent);
            let applied_tangent = constraint.tangent_impulse - old_tangent;
            apply_impulse(
                bodies,
                constraint.a_index,
                constraint.b_index,
                constraint.tangent * applied_tangent,
            );
        }
    }
}

fn solve_positions(bodies: &mut [RigidBody], grid: UniformGrid, config: SolverConfig) {
    for _ in 0..config.position_iterations {
        let colliders = bodies.iter().map(RigidBody::collider).collect::<Vec<_>>();
        let pairs = grid.candidate_pairs(&colliders);
        let index = body_index(bodies);
        let contacts = contacts_for_pairs_with_index(&colliders, &pairs, &index);
        let constraints = build_constraints(bodies, &index, &contacts);
        let mut corrected = false;
        for constraint in constraints {
            let inv_mass_a = bodies[constraint.a_index].inverse_mass;
            let inv_mass_b = bodies[constraint.b_index].inverse_mass;
            let inv_mass_sum = inv_mass_a + inv_mass_b;
            if inv_mass_sum == Fx::ZERO {
                continue;
            }
            let penetration = (constraint.penetration - config.penetration_slop).max(Fx::ZERO);
            if penetration == Fx::ZERO {
                continue;
            }
            corrected = true;
            let correction = constraint.normal
                * (penetration / inv_mass_sum * config.position_correction_percent);
            if bodies[constraint.a_index].is_dynamic() {
                bodies[constraint.a_index]
                    .shape
                    .translate_by(-(correction * inv_mass_a));
            }
            if bodies[constraint.b_index].is_dynamic() {
                bodies[constraint.b_index]
                    .shape
                    .translate_by(correction * inv_mass_b);
            }
        }
        if !corrected {
            break;
        }
    }
}

fn apply_impulse(bodies: &mut [RigidBody], a_index: usize, b_index: usize, impulse: FxVec2) {
    let inv_mass_a = bodies[a_index].inverse_mass;
    let inv_mass_b = bodies[b_index].inverse_mass;
    if bodies[a_index].is_dynamic() {
        bodies[a_index].velocity -= impulse * inv_mass_a;
    }
    if bodies[b_index].is_dynamic() {
        bodies[b_index].velocity += impulse * inv_mass_b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Aabb;

    fn must<T>(value: Result<T, PhysicsError>) -> T {
        match value {
            Ok(value) => value,
            Err(err) => panic!("{err}"),
        }
    }

    fn box_body(id: u64, center: FxVec2) -> RigidBody {
        must(RigidBody::dynamic(
            BodyId(id),
            must(Aabb::new(center, FxVec2::splat(Fx::HALF))),
            Fx::ONE,
            Material::default(),
        ))
    }

    #[test]
    fn dynamic_body_falls_without_contacts() {
        let mut world = PhysicsWorld::new();
        must(world.push_body(box_body(1, FxVec2::from_int(0, 10))));
        must(world.step(SolverConfig::default()));
        let Some(body) = world.body(BodyId(1)) else {
            panic!("body missing");
        };
        assert!(body.velocity.y < Fx::ZERO);
        assert!(body.shape.center().y < Fx::from_int(10));
    }

    #[test]
    fn static_ground_stops_dynamic_box() {
        let mut world = PhysicsWorld::new();
        must(world.push_body(RigidBody::static_body(
            BodyId(0),
            must(Aabb::new(
                FxVec2::new(Fx::ZERO, -Fx::HALF),
                FxVec2::new(Fx::from_int(20), Fx::HALF),
            )),
        )));
        must(world.push_body(box_body(1, FxVec2::new(Fx::ZERO, Fx::HALF))));
        for _ in 0..120 {
            must(world.step(SolverConfig::default()));
        }
        let Some(body) = world.body(BodyId(1)) else {
            panic!("body missing");
        };
        assert!(body.shape.center().y >= Fx::from_ratio(49, 100));
        assert!(body.velocity.y.abs() <= Fx::from_ratio(1, 10));
        assert!(!world.warm_start_cache().is_empty());
    }

    #[test]
    fn friction_reduces_lateral_velocity() {
        let mut world = PhysicsWorld::new();
        must(world.push_body(RigidBody::static_body(
            BodyId(0),
            must(Aabb::new(
                FxVec2::new(Fx::ZERO, -Fx::HALF),
                FxVec2::new(Fx::from_int(20), Fx::HALF),
            )),
        )));
        let mut body = box_body(1, FxVec2::new(Fx::ZERO, Fx::HALF));
        body.velocity.x = Fx::from_int(5);
        must(world.push_body(body));
        must(world.step(SolverConfig::default()));
        let Some(body) = world.body(BodyId(1)) else {
            panic!("body missing");
        };
        assert!(body.velocity.x < Fx::from_int(5));
    }
}
