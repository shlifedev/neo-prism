//! Sequential impulse 솔버 안정성 테스트.

use np_math::{Fx, FxVec2};
use np_physics::{Aabb, BodyId, Material, PhysicsError, PhysicsWorld, RigidBody, SolverConfig};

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

fn stack_world() -> PhysicsWorld {
    let mut world = PhysicsWorld::new();
    must(world.push_body(RigidBody::static_body(
        BodyId(0),
        must(Aabb::new(
            FxVec2::new(Fx::ZERO, -Fx::HALF),
            FxVec2::new(Fx::from_int(20), Fx::HALF),
        )),
    )));
    for i in 0..10_u64 {
        must(world.push_body(box_body(
            i + 1,
            FxVec2::new(Fx::ZERO, Fx::HALF + Fx::from_int(i as i32)),
        )));
    }
    world
}

#[test]
fn ten_box_stack_remains_stable_for_six_hundred_ticks() {
    let mut world = stack_world();
    let config = SolverConfig::default();
    for _ in 0..600 {
        must(world.step(config));
    }

    for i in 0..10_u64 {
        let Some(body) = world.body(BodyId(i + 1)) else {
            panic!("box missing");
        };
        let center = body.shape.center();
        let expected_y = Fx::HALF + Fx::from_int(i as i32);
        assert!(
            center.y >= expected_y - Fx::from_ratio(1, 4),
            "box {i} sank too far: y={}",
            center.y
        );
        assert!(
            center.y <= expected_y + Fx::from_ratio(1, 2),
            "box {i} drifted too high: y={}",
            center.y
        );
        assert!(
            body.velocity.y.abs() <= Fx::from_ratio(1, 3),
            "box {i} vertical velocity too large: vy={}",
            body.velocity.y
        );
        assert!(
            body.velocity.x.abs() <= Fx::from_ratio(1, 100),
            "box {i} horizontal velocity too large: vx={}",
            body.velocity.x
        );
    }
    assert!(world.warm_start_cache().len() >= 10);
}
