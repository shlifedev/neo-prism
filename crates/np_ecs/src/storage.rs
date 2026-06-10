//! 컴포넌트 스토리지 — sparse-set.

use core::any::Any;

use crate::Entity;

/// sparse 배열에서 "비어 있음"을 뜻하는 표지값.
const INVALID: u32 = u32::MAX;

/// 컴포넌트 타입 `T`의 sparse-set 스토리지.
///
/// - `sparse[엔티티 index]` → dense 인덱스 (또는 INVALID)
/// - `entities`/`data`는 같은 길이의 dense 배열 — 순회는 이 순서를 따른다
/// - 삭제는 swap-remove: 순서가 바뀌지만 "같은 연산 시퀀스 → 같은 순서"이므로
///   결정론 계약은 유지된다
pub(crate) struct SparseSet<T> {
    sparse: Vec<u32>,
    entities: Vec<Entity>,
    data: Vec<T>,
}

impl<T> Default for SparseSet<T> {
    fn default() -> Self {
        Self {
            sparse: Vec::new(),
            entities: Vec::new(),
            data: Vec::new(),
        }
    }
}

impl<T> SparseSet<T> {
    fn dense_index_of(&self, e: Entity) -> Option<usize> {
        let s = *self.sparse.get(e.index() as usize)?;
        if s == INVALID {
            return None;
        }
        let idx = s as usize;
        // 같은 슬롯이 재사용된 옛 핸들을 거른다 (세대 검증).
        (self.entities[idx] == e).then_some(idx)
    }

    /// 삽입. 이미 있으면 교체하고 이전 값을 돌려준다.
    pub(crate) fn insert(&mut self, e: Entity, value: T) -> Option<T> {
        if let Some(idx) = self.dense_index_of(e) {
            return Some(core::mem::replace(&mut self.data[idx], value));
        }
        let slot = e.index() as usize;
        if slot >= self.sparse.len() {
            self.sparse.resize(slot + 1, INVALID);
        }
        let dense = u32::try_from(self.entities.len()).expect("dense index overflow");
        self.sparse[slot] = dense;
        self.entities.push(e);
        self.data.push(value);
        None
    }

    /// 제거 (swap-remove). 없으면 None.
    pub(crate) fn remove(&mut self, e: Entity) -> Option<T> {
        let idx = self.dense_index_of(e)?;
        self.sparse[e.index() as usize] = INVALID;
        let value = self.data.swap_remove(idx);
        self.entities.swap_remove(idx);
        // 끝에서 옮겨온 엔티티의 sparse 갱신
        if let Some(moved) = self.entities.get(idx) {
            self.sparse[moved.index() as usize] = u32::try_from(idx).expect("dense index overflow");
        }
        Some(value)
    }

    pub(crate) fn get(&self, e: Entity) -> Option<&T> {
        self.dense_index_of(e).map(|i| &self.data[i])
    }

    pub(crate) fn get_mut(&mut self, e: Entity) -> Option<&mut T> {
        self.dense_index_of(e).map(|i| &mut self.data[i])
    }

    pub(crate) fn contains(&self, e: Entity) -> bool {
        self.dense_index_of(e).is_some()
    }

    pub(crate) fn len(&self) -> usize {
        self.entities.len()
    }

    /// dense 순서 i번째 엔티티.
    pub(crate) fn entity_at(&self, i: usize) -> Entity {
        self.entities[i]
    }

    /// dense 순서 i번째 데이터.
    pub(crate) fn data_at(&self, i: usize) -> &T {
        &self.data[i]
    }

    /// dense 순서 i번째 데이터 (가변).
    pub(crate) fn data_at_mut(&mut self, i: usize) -> &mut T {
        &mut self.data[i]
    }
}

/// 타입 소거된 스토리지 — World가 컴포넌트 타입을 모른 채 despawn을 전파할 때 쓴다.
pub(crate) trait AnyStorage: Any {
    /// 이 스토리지에서 엔티티의 컴포넌트를 제거한다 (없으면 no-op).
    fn remove_entity(&mut self, e: Entity);
    /// 다운캐스트용.
    fn as_any(&self) -> &dyn Any;
    /// 다운캐스트용 (가변).
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: 'static> AnyStorage for SparseSet<T> {
    fn remove_entity(&mut self, e: Entity) {
        self.remove(e);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::World;

    /// World를 통해 실제 엔티티 핸들을 얻는 헬퍼.
    fn entities(n: usize) -> (World, Vec<Entity>) {
        let mut w = World::new();
        let es = (0..n).map(|_| w.spawn(())).collect();
        (w, es)
    }

    #[test]
    fn insert_get_replace() {
        let (_w, es) = entities(2);
        let mut set = SparseSet::default();
        assert_eq!(set.insert(es[0], 10), None);
        assert_eq!(set.insert(es[1], 20), None);
        assert_eq!(set.get(es[0]), Some(&10));
        assert_eq!(set.insert(es[0], 11), Some(10), "교체는 이전 값을 반환");
        assert_eq!(set.get(es[0]), Some(&11));
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn swap_remove_fixes_sparse() {
        let (_w, es) = entities(3);
        let mut set = SparseSet::default();
        set.insert(es[0], 'a');
        set.insert(es[1], 'b');
        set.insert(es[2], 'c');
        // 가운데 제거 → 마지막('c')이 그 자리로 이동
        assert_eq!(set.remove(es[1]), Some('b'));
        assert_eq!(set.len(), 2);
        assert_eq!(set.get(es[2]), Some(&'c'));
        assert_eq!(set.entity_at(1), es[2]);
        assert_eq!(set.remove(es[1]), None, "이중 제거는 None");
    }

    #[test]
    fn stale_generation_is_rejected() {
        let mut w = World::new();
        let old = w.spawn(());
        w.despawn(old);
        let fresh = w.spawn(()); // 같은 슬롯, 새 세대

        let mut set = SparseSet::default();
        set.insert(fresh, 99);
        assert_eq!(set.get(old), None, "옛 세대 핸들은 거부");
        assert_eq!(set.get(fresh), Some(&99));
        assert_eq!(set.remove(old), None);
    }
}
