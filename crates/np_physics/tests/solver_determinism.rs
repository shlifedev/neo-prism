//! Sequential impulse 솔버 600틱 결정론 골든 해시.

use np_math::{Fx, FxVec2};
use np_physics::{Aabb, BodyId, Material, PhysicsError, PhysicsWorld, RigidBody, SolverConfig};

struct Hasher(u64);

impl Hasher {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn write_u64(&mut self, value: u64) {
        for byte in value.to_le_bytes() {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }

    fn write_i64(&mut self, value: i64) {
        self.write_u64(value.cast_unsigned());
    }

    fn write_fx(&mut self, value: Fx) {
        self.write_i64(value.to_raw());
    }

    fn write_vec(&mut self, value: FxVec2) {
        self.write_fx(value.x);
        self.write_fx(value.y);
    }
}

fn must<T>(value: Result<T, PhysicsError>) -> T {
    match value {
        Ok(value) => value,
        Err(err) => panic!("{err}"),
    }
}

fn run_hash() -> u64 {
    let mut world = PhysicsWorld::new();
    must(world.push_body(RigidBody::static_body(
        BodyId(0),
        must(Aabb::new(
            FxVec2::new(Fx::ZERO, -Fx::HALF),
            FxVec2::new(Fx::from_int(20), Fx::HALF),
        )),
    )));
    for i in 0..10_u64 {
        let mut body = must(RigidBody::dynamic(
            BodyId(i + 1),
            must(Aabb::new(
                FxVec2::new(Fx::ZERO, Fx::HALF + Fx::from_int(i as i32)),
                FxVec2::splat(Fx::HALF),
            )),
            Fx::ONE,
            Material::default(),
        ));
        body.velocity.x = if i.is_multiple_of(2) {
            Fx::from_ratio(1, 20)
        } else {
            -Fx::from_ratio(1, 20)
        };
        must(world.push_body(body));
    }

    let config = SolverConfig::default();
    for _ in 0..600 {
        must(world.step(config));
    }

    let mut h = Hasher::new();
    for body in world.bodies() {
        h.write_u64(body.id.0);
        h.write_vec(body.shape.center());
        h.write_vec(body.velocity);
        h.write_fx(body.inverse_mass);
    }
    for (key, impulse) in world.warm_start_cache().iter() {
        h.write_u64(key.a.0);
        h.write_u64(key.b.0);
        h.write_u64(key.contact.raw());
        h.write_fx(impulse.normal);
        h.write_fx(impulse.tangent);
    }
    h.0
}

const GOLDEN: u64 = 0xded7_db28_f704_7624;

#[test]
fn solver_hash_matches_golden() {
    let actual = run_hash();
    assert_eq!(actual, run_hash());
    assert_eq!(actual, GOLDEN, "solver hash mismatch: {actual:#018x}");
}
