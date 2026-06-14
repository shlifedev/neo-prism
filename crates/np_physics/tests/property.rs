//! np_physics broadphase/query randomized property tests.

use std::collections::BTreeSet;

use np_math::{Fx, FxVec2, Pcg32};
use np_physics::{
    Aabb, BodyId, BroadphasePair, Circle, Collider, PhysicsError, Shape, UniformGrid,
    collide_colliders,
};

fn must<T>(value: Result<T, PhysicsError>) -> T {
    match value {
        Ok(value) => value,
        Err(err) => panic!("{err}"),
    }
}

fn random_aabb(rng: &mut Pcg32) -> Aabb {
    let span = Fx::from_int(64);
    let center = FxVec2::new(
        rng.next_fx_range(-span, span),
        rng.next_fx_range(-span, span),
    );
    let hx = Fx::from_int(1 + rng.next_below(5) as i32);
    let hy = Fx::from_int(1 + rng.next_below(5) as i32);
    must(Aabb::new(center, FxVec2::new(hx, hy)))
}

fn random_collider(rng: &mut Pcg32, id: u64) -> Collider {
    if rng.next_below(2) == 0 {
        Collider::new(BodyId(id), random_aabb(rng))
    } else {
        let aabb = random_aabb(rng);
        Collider::new(
            BodyId(id),
            must(Circle::new(aabb.center, aabb.half_extents.x)),
        )
    }
}

fn brute_pairs(colliders: &[Collider]) -> Vec<BroadphasePair> {
    let mut pairs = BTreeSet::new();
    for i in 0..colliders.len() {
        for j in (i + 1)..colliders.len() {
            if colliders[i].aabb().overlaps_aabb(colliders[j].aabb()) {
                pairs.insert(BroadphasePair::new(colliders[i].id, colliders[j].id));
            }
        }
    }
    pairs.into_iter().collect()
}

#[test]
fn uniform_grid_pairs_match_bruteforce_aabb_overlap() {
    let grid = must(UniformGrid::new(Fx::from_int(8)));
    let mut rng = Pcg32::new(0x5048_5953_4943_5331, 6);
    for round in 0..64_u64 {
        let mut colliders = Vec::new();
        for id in 0..96_u64 {
            colliders.push(random_collider(&mut rng, round * 1000 + id));
        }
        assert_eq!(grid.candidate_pairs(&colliders), brute_pairs(&colliders));
    }
}

#[test]
fn overlap_shape_matches_bruteforce_exact_overlap() {
    let grid = must(UniformGrid::new(Fx::from_int(8)));
    let mut rng = Pcg32::new(0x5048_5953_4943_5332, 6);
    for round in 0..48_u64 {
        let mut colliders = Vec::new();
        for id in 0..80_u64 {
            colliders.push(random_collider(&mut rng, round * 1000 + id));
        }
        let query = Shape::from(random_aabb(&mut rng));
        let mut brute = Vec::new();
        let query_collider = Collider::new(BodyId(u64::MAX), query.clone());
        for collider in &colliders {
            if collide_colliders(&query_collider, collider).is_some() {
                brute.push(collider.id);
            }
        }
        brute.sort();
        assert_eq!(grid.overlap_shape(&colliders, &query), brute);
    }
}
