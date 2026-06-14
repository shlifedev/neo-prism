//! 균일 그리드 broadphase와 overlap/raycast query.

use std::collections::{BTreeMap, BTreeSet};

use np_math::{Fx, FxVec2};

use crate::{Aabb, PhysicsError, Ray, RayHit, Shape, collide_colliders};

/// 물리 body 식별자.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyId(pub u64);

/// Broadphase에 등록되는 collider.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Collider {
    /// body id.
    pub id: BodyId,
    /// 충돌 도형.
    pub shape: Shape,
}

impl Collider {
    /// 새 collider.
    #[must_use]
    pub fn new(id: BodyId, shape: impl Into<Shape>) -> Self {
        Self {
            id,
            shape: shape.into(),
        }
    }

    /// collider의 bounding AABB.
    #[must_use]
    pub fn aabb(&self) -> Aabb {
        self.shape.aabb()
    }
}

/// Broadphase 후보 pair. `a <= b`로 정규화된다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BroadphasePair {
    /// 첫 번째 body id.
    pub a: BodyId,
    /// 두 번째 body id.
    pub b: BodyId,
}

impl BroadphasePair {
    /// body id 두 개에서 정렬된 pair를 만든다.
    #[must_use]
    pub fn new(a: BodyId, b: BodyId) -> Self {
        if a <= b {
            Self { a, b }
        } else {
            Self { a: b, b: a }
        }
    }
}

/// Collider raycast 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColliderRayHit {
    /// 맞은 body id.
    pub body: BodyId,
    /// 도형 내부 raycast hit.
    pub hit: RayHit,
}

/// 결정론적 균일 그리드 broadphase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UniformGrid {
    /// 셀 한 변 길이.
    pub cell_size: Fx,
}

impl UniformGrid {
    /// 셀 크기로 균일 그리드를 만든다.
    pub fn new(cell_size: Fx) -> Result<Self, PhysicsError> {
        if cell_size <= Fx::ZERO {
            return Err(PhysicsError::NonPositiveCellSize);
        }
        Ok(Self { cell_size })
    }

    /// 점이 속한 셀 좌표를 반환한다.
    #[must_use]
    pub fn cell_for_point(self, point: FxVec2) -> GridCoord {
        GridCoord {
            x: (point.x / self.cell_size).floor().to_int(),
            y: (point.y / self.cell_size).floor().to_int(),
        }
    }

    /// AABB가 덮는 셀 목록을 결정론적 순서로 반환한다.
    #[must_use]
    pub fn cells_for_aabb(self, aabb: Aabb) -> Vec<GridCoord> {
        let min = self.cell_for_point(aabb.min());
        let max = self.cell_for_point(aabb.max());
        let mut cells = Vec::new();
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                cells.push(GridCoord { x, y });
            }
        }
        cells
    }

    /// 그리드 broadphase 후보 pair를 계산한다.
    ///
    /// 같은 셀에 들어온 후보를 다시 AABB로 필터링하므로 반환값은 brute force AABB
    /// overlap pair와 같아야 한다.
    #[must_use]
    pub fn candidate_pairs(self, colliders: &[Collider]) -> Vec<BroadphasePair> {
        let index = self.build_index(colliders);
        let mut pairs = Vec::new();
        for indices in index.cells.values() {
            for left in 0..indices.len() {
                for right in (left + 1)..indices.len() {
                    let a = &colliders[indices[left]];
                    let b = &colliders[indices[right]];
                    if a.id == b.id {
                        continue;
                    }
                    if a.aabb().overlaps_aabb(b.aabb()) {
                        pairs.push(BroadphasePair::new(a.id, b.id));
                    }
                }
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        pairs
    }

    /// AABB와 bounding box가 겹치는 collider id를 반환한다.
    #[must_use]
    pub fn overlap_aabb(self, colliders: &[Collider], query: Aabb) -> Vec<BodyId> {
        let index = self.build_index(colliders);
        let mut hits = BTreeSet::new();
        for cell in self.cells_for_aabb(query) {
            if let Some(indices) = index.cells.get(&cell) {
                for &index in indices {
                    let collider = &colliders[index];
                    if collider.aabb().overlaps_aabb(query) {
                        hits.insert(collider.id);
                    }
                }
            }
        }
        hits.into_iter().collect()
    }

    /// 주어진 도형과 정확히 겹치는 collider id를 반환한다.
    #[must_use]
    pub fn overlap_shape(self, colliders: &[Collider], query: &Shape) -> Vec<BodyId> {
        let index = self.build_index(colliders);
        let query_bounds = query.aabb();
        let query_collider = Collider::new(BodyId(u64::MAX), query.clone());
        let mut hits = BTreeSet::new();
        for cell in self.cells_for_aabb(query_bounds) {
            if let Some(indices) = index.cells.get(&cell) {
                for &index in indices {
                    let collider = &colliders[index];
                    if collide_colliders(&query_collider, collider).is_some() {
                        hits.insert(collider.id);
                    }
                }
            }
        }
        hits.into_iter().collect()
    }

    /// collider들에 대한 첫 raycast hit를 반환한다.
    ///
    /// 동일 거리 hit는 작은 [`BodyId`]가 우선한다.
    #[must_use]
    pub fn raycast(
        self,
        colliders: &[Collider],
        ray: Ray,
        max_distance: Fx,
    ) -> Option<ColliderRayHit> {
        if max_distance < Fx::ZERO {
            return None;
        }
        let end = ray.origin + ray.direction * max_distance;
        let bounds = Aabb::from_points(ray.origin, end).expand(Fx::EPSILON);
        let index = self.build_index(colliders);
        let mut candidate_indices = BTreeSet::new();
        for cell in self.cells_for_aabb(bounds) {
            if let Some(indices) = index.cells.get(&cell) {
                candidate_indices.extend(indices.iter().copied());
            }
        }

        let mut best = None;
        for index in candidate_indices {
            let collider = &colliders[index];
            let Some(hit) = collider.shape.raycast(ray, max_distance) else {
                continue;
            };
            let candidate = ColliderRayHit {
                body: collider.id,
                hit,
            };
            if should_replace_hit(best, candidate) {
                best = Some(candidate);
            }
        }
        best
    }

    fn build_index(self, colliders: &[Collider]) -> GridIndex {
        let mut cells: BTreeMap<GridCoord, Vec<usize>> = BTreeMap::new();
        for (index, collider) in colliders.iter().enumerate() {
            for cell in self.cells_for_aabb(collider.aabb()) {
                cells.entry(cell).or_default().push(index);
            }
        }
        GridIndex { cells }
    }
}

fn should_replace_hit(best: Option<ColliderRayHit>, candidate: ColliderRayHit) -> bool {
    match best {
        None => true,
        Some(best) => {
            candidate.hit.distance < best.hit.distance
                || (candidate.hit.distance == best.hit.distance && candidate.body < best.body)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
/// 정수 그리드 셀 좌표.
pub struct GridCoord {
    /// X 셀 좌표.
    pub x: i32,
    /// Y 셀 좌표.
    pub y: i32,
}

struct GridIndex {
    cells: BTreeMap<GridCoord, Vec<usize>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Aabb, Circle};

    fn must<T>(value: Result<T, crate::PhysicsError>) -> T {
        match value {
            Ok(value) => value,
            Err(err) => panic!("{err}"),
        }
    }

    #[test]
    fn cells_cover_negative_coordinates() {
        let grid = must(UniformGrid::new(Fx::from_int(4)));
        assert_eq!(
            grid.cell_for_point(FxVec2::from_int(-1, -1)),
            GridCoord { x: -1, y: -1 }
        );
        assert_eq!(
            grid.cell_for_point(FxVec2::from_int(0, 0)),
            GridCoord { x: 0, y: 0 }
        );
    }

    #[test]
    fn query_and_raycast_are_deterministic() {
        let grid = must(UniformGrid::new(Fx::from_int(4)));
        let colliders = vec![
            Collider::new(
                BodyId(2),
                must(Aabb::new(FxVec2::from_int(5, 0), FxVec2::from_int(1, 1))),
            ),
            Collider::new(
                BodyId(1),
                must(Circle::new(FxVec2::from_int(2, 0), Fx::ONE)),
            ),
        ];
        let query = must(Aabb::new(FxVec2::from_int(0, 0), FxVec2::from_int(3, 3)));
        assert_eq!(grid.overlap_aabb(&colliders, query), vec![BodyId(1)]);

        let ray = must(Ray::new(FxVec2::from_int(-5, 0), FxVec2::X));
        let Some(hit) = grid.raycast(&colliders, ray, Fx::from_int(20)) else {
            panic!("expected hit");
        };
        assert_eq!(hit.body, BodyId(1));
        assert_eq!(hit.hit.distance, Fx::from_int(6));
    }
}
