//! # np_physics — 결정론적 2D 물리 충돌 계층
//!
//! 이 크레이트의 책임: 고정소수점([`Fx`](np_math::Fx)) 기반 2D 충돌 감지,
//! broadphase/query, contact manifold, 물리 디버그 도형 데이터.
//!
//! 절대 규칙:
//! - **f32/f64 금지**. 시뮬레이션 물리는 [`Fx`](np_math::Fx)만 사용한다.
//! - 의존성은 [`np_math`]뿐이다. ECS/렌더/GPU/플랫폼/IO/시간/스레드를 모른다.
//! - 순회 순서가 결과에 영향을 주는 곳은 `Vec`/`BTree*` 기반으로 결정론을 유지한다.
//!
//! M6 범위는 P0-P1이다. 여기에는 AABB/Circle/Convex SAT 충돌, 균일 그리드
//! broadphase, overlap/raycast query, contact manifold와 persistent contact id,
//! 렌더러에 의존하지 않는 디버그 라인 프레임이 포함된다. M7에서 sequential impulse
//! 솔버, 마찰/반발, warm starting 캐시가 추가되었다.
#![deny(clippy::float_arithmetic)]

mod broadphase;
mod collision;
mod debug;
mod error;
mod shape;
mod solver;

pub use broadphase::{BodyId, BroadphasePair, Collider, ColliderRayHit, GridCoord, UniformGrid};
pub use collision::{
    ContactId, ContactManifold, ContactPair, ContactPoint, collide_colliders, collide_shapes,
    contacts_for_pairs,
};
pub use debug::{DebugColor, DebugFrame, DebugLine, PhysicsDebugRenderer};
pub use error::PhysicsError;
pub use shape::{Aabb, Circle, ConvexPolygon, Ray, RayHit, Shape};
pub use solver::{
    BodyKind, CachedImpulse, ContactKey, Material, PhysicsStepReport, PhysicsWorld, RigidBody,
    SolverConfig, WarmStartCache,
};
