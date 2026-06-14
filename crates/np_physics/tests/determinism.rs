//! np_physics broadphase/contact/debug 추출 결정론 골든 해시 테스트.

use np_math::{Fx, FxVec2, Pcg32};
use np_physics::{
    Aabb, BodyId, Circle, Collider, PhysicsDebugRenderer, PhysicsError, UniformGrid,
    contacts_for_pairs,
};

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
    let mut rng = Pcg32::new(0x4E45_4F50_4859_5336, 2026);
    let mut colliders = Vec::new();
    for id in 0..128_u64 {
        let span = Fx::from_int(40);
        let center = FxVec2::new(
            rng.next_fx_range(-span, span),
            rng.next_fx_range(-span, span),
        );
        if id.is_multiple_of(3) {
            let radius = Fx::from_int(1 + rng.next_below(4) as i32);
            colliders.push(Collider::new(BodyId(id), must(Circle::new(center, radius))));
        } else {
            let half = FxVec2::new(
                Fx::from_int(1 + rng.next_below(5) as i32),
                Fx::from_int(1 + rng.next_below(5) as i32),
            );
            colliders.push(Collider::new(BodyId(id), must(Aabb::new(center, half))));
        }
    }

    let grid = must(UniformGrid::new(Fx::from_int(8)));
    let pairs = grid.candidate_pairs(&colliders);
    let contacts = contacts_for_pairs(&colliders, &pairs);
    let debug = PhysicsDebugRenderer::default().build(&colliders, &contacts);

    let mut h = Hasher::new();
    for pair in pairs {
        h.write_u64(pair.a.0);
        h.write_u64(pair.b.0);
    }
    for pair in contacts {
        h.write_u64(pair.a.0);
        h.write_u64(pair.b.0);
        h.write_vec(pair.manifold.normal);
        for point in pair.manifold.contacts() {
            h.write_vec(point.point);
            h.write_fx(point.penetration);
            h.write_u64(point.id.raw());
        }
    }
    for line in debug.lines() {
        h.write_vec(line.from);
        h.write_vec(line.to);
        h.write_u64(u64::from(line.color.r));
        h.write_u64(u64::from(line.color.g));
        h.write_u64(u64::from(line.color.b));
        h.write_u64(u64::from(line.color.a));
    }
    h.0
}

const GOLDEN: u64 = 0x8601_ea08_ab70_5111;

#[test]
fn physics_hash_is_deterministic() {
    let actual = run_hash();
    assert_eq!(actual, run_hash());
    assert_eq!(
        actual, GOLDEN,
        "결정론 해시 불일치! actual = {actual:#018x}"
    );
}
