//! ECS 월드 — 엔티티, 컴포넌트 스토리지, 리소스의 컨테이너.

use core::any::{Any, TypeId};
use core::cell::{Ref, RefCell, RefMut};
use std::collections::BTreeMap;

use crate::entity::Entities;
use crate::query::Query;
use crate::storage::{AnyStorage, SparseSet};
use crate::{Bundle, Entity, Events};

/// ECS 월드. 시뮬레이션 상태 전체가 이 안에 있다.
///
/// # 차용 규칙
///
/// 컴포넌트/리소스 접근은 `RefCell` 런타임 검사를 거친다(v1 단일 스레드).
/// 같은 타입을 동시에 가변 차용하면 패닉한다 — 버그를 조용히 넘기지 않는다.
///
/// # 결정론
///
/// 타입 맵은 `BTreeMap<TypeId, _>`이다. `TypeId` 순서는 빌드마다 다를 수 있지만,
/// 이 맵을 순회하는 유일한 곳(despawn의 전 스토리지 제거)은 순서와 무관하게
/// 같은 상태에 도달한다. 시뮬레이션이 관측하는 순서는 전부 dense 배열 순서다.
#[derive(Default)]
pub struct World {
    entities: Entities,
    storages: BTreeMap<TypeId, RefCell<Box<dyn AnyStorage>>>,
    resources: BTreeMap<TypeId, RefCell<Box<dyn Any>>>,
    /// 등록 순서를 보존하는 이벤트 업데이트 훅 (결정적).
    event_updaters: Vec<(TypeId, EventUpdater)>,
}

/// 이벤트 타입별 버퍼 진행 함수 (모노모픽 함수 포인터).
type EventUpdater = fn(&World);

impl World {
    /// 빈 월드.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    // ---------- 엔티티 ----------

    /// 엔티티를 만들고 번들의 컴포넌트들을 붙인다.
    ///
    /// 단일 컴포넌트는 1-튜플로: `world.spawn((Pos(v),))`. 빈 엔티티는 `spawn(())`.
    pub fn spawn<B: Bundle>(&mut self, bundle: B) -> Entity {
        let e = self.entities.spawn();
        bundle.insert_into(self, e);
        e
    }

    /// 엔티티와 그 컴포넌트 전부를 제거한다. 죽은 핸들이면 false.
    pub fn despawn(&mut self, e: Entity) -> bool {
        if !self.entities.despawn(e) {
            return false;
        }
        for cell in self.storages.values() {
            cell.borrow_mut().remove_entity(e);
        }
        true
    }

    /// 핸들이 살아 있는가 (세대 검증).
    #[must_use]
    pub fn is_alive(&self, e: Entity) -> bool {
        self.entities.is_alive(e)
    }

    /// 살아 있는 엔티티 수.
    #[must_use]
    pub fn entity_count(&self) -> usize {
        self.entities.alive_count()
    }

    // ---------- 컴포넌트 ----------

    /// 컴포넌트를 붙인다. 이미 있으면 교체하고 이전 값을 돌려준다.
    /// 죽은 엔티티면 debug_assert 후 값을 버리고 None.
    pub fn insert<T: 'static>(&mut self, e: Entity, value: T) -> Option<T> {
        debug_assert!(self.is_alive(e), "insert on dead entity");
        if !self.is_alive(e) {
            return None;
        }
        let cell = self
            .storages
            .entry(TypeId::of::<T>())
            .or_insert_with(|| RefCell::new(Box::new(SparseSet::<T>::default())));
        let mut storage = cell.borrow_mut();
        let set = storage
            .as_any_mut()
            .downcast_mut::<SparseSet<T>>()
            .expect("storage type invariant");
        set.insert(e, value)
    }

    /// 컴포넌트를 떼어내 돌려준다. 없으면 None.
    pub fn remove<T: 'static>(&mut self, e: Entity) -> Option<T> {
        let cell = self.storages.get(&TypeId::of::<T>())?;
        let mut storage = cell.borrow_mut();
        let set = storage
            .as_any_mut()
            .downcast_mut::<SparseSet<T>>()
            .expect("storage type invariant");
        set.remove(e)
    }

    /// 컴포넌트 읽기 차용. 같은 타입이 가변 차용 중이면 패닉.
    #[must_use]
    pub fn get<T: 'static>(&self, e: Entity) -> Option<Ref<'_, T>> {
        let cell = self.storages.get(&TypeId::of::<T>())?;
        Ref::filter_map(cell.borrow(), |s| {
            s.as_any()
                .downcast_ref::<SparseSet<T>>()
                .and_then(|set| set.get(e))
        })
        .ok()
    }

    /// 컴포넌트 가변 차용. 같은 타입이 이미 차용 중이면 패닉.
    #[must_use]
    pub fn get_mut<T: 'static>(&self, e: Entity) -> Option<RefMut<'_, T>> {
        let cell = self.storages.get(&TypeId::of::<T>())?;
        RefMut::filter_map(cell.borrow_mut(), |s| {
            s.as_any_mut()
                .downcast_mut::<SparseSet<T>>()
                .and_then(|set| set.get_mut(e))
        })
        .ok()
    }

    /// 엔티티가 해당 컴포넌트를 갖고 있는가.
    #[must_use]
    pub fn has<T: 'static>(&self, e: Entity) -> bool {
        self.with_storage::<T, _>(|set| set.contains(e))
            .unwrap_or(false)
    }

    /// 해당 컴포넌트를 가진 엔티티 수.
    #[must_use]
    pub fn count<T: 'static>(&self) -> usize {
        self.with_storage::<T, _>(SparseSet::len).unwrap_or(0)
    }

    fn with_storage<T: 'static, R>(&self, f: impl FnOnce(&SparseSet<T>) -> R) -> Option<R> {
        let cell = self.storages.get(&TypeId::of::<T>())?;
        let storage = cell.borrow();
        let set = storage
            .as_any()
            .downcast_ref::<SparseSet<T>>()
            .expect("storage type invariant");
        Some(f(set))
    }

    /// 쿼리용 내부 접근자.
    pub(crate) fn storage_cell<T: 'static>(&self) -> Option<&RefCell<Box<dyn AnyStorage>>> {
        self.storages.get(&TypeId::of::<T>())
    }

    // ---------- 쿼리 ----------

    /// 쿼리에 매칭되는 모든 엔티티를 dense 순서로 방문한다.
    ///
    /// 첫 번째 파라미터가 순회를 주도(driver)하므로, **가장 희소한 컴포넌트를
    /// 앞에 쓰는 것**이 빠르다. 순회 중 구조 변경은 불가 — [`crate::Commands`] 사용.
    ///
    /// ```
    /// # use np_ecs::World;
    /// # struct Pos(i32); struct Vel(i32);
    /// # let mut world = World::new();
    /// # world.spawn((Pos(0), Vel(1)));
    /// world.for_each::<(&mut Pos, &Vel)>(|e, (pos, vel)| {
    ///     pos.0 += vel.0;
    /// });
    /// ```
    pub fn for_each<Q: Query>(&self, f: impl FnMut(Entity, Q::Item<'_>)) {
        Q::for_each(self, f);
    }

    // ---------- 리소스 ----------

    /// 리소스를 넣는다. 이미 있으면 교체하고 이전 값을 돌려준다.
    pub fn insert_resource<T: 'static>(&mut self, value: T) -> Option<T> {
        let prev = self.remove_resource::<T>();
        self.resources
            .insert(TypeId::of::<T>(), RefCell::new(Box::new(value)));
        prev
    }

    /// 리소스를 꺼내 돌려준다.
    pub fn remove_resource<T: 'static>(&mut self) -> Option<T> {
        let cell = self.resources.remove(&TypeId::of::<T>())?;
        let boxed = cell.into_inner();
        boxed.downcast::<T>().map(|b| *b).ok()
    }

    /// 리소스 읽기 차용.
    #[must_use]
    pub fn resource<T: 'static>(&self) -> Option<Ref<'_, T>> {
        let cell = self.resources.get(&TypeId::of::<T>())?;
        Ref::filter_map(cell.borrow(), |b| b.downcast_ref::<T>()).ok()
    }

    /// 리소스 가변 차용.
    #[must_use]
    pub fn resource_mut<T: 'static>(&self) -> Option<RefMut<'_, T>> {
        let cell = self.resources.get(&TypeId::of::<T>())?;
        RefMut::filter_map(cell.borrow_mut(), |b| b.downcast_mut::<T>()).ok()
    }

    // ---------- 이벤트 ----------

    /// 이벤트 타입을 등록한다 — `Events<T>` 리소스가 생기고,
    /// [`World::update_events`]가 이 타입의 버퍼를 돌리게 된다.
    pub fn register_event<T: 'static>(&mut self) {
        if self.resource::<Events<T>>().is_some() {
            return;
        }
        self.insert_resource(Events::<T>::default());
        self.event_updaters
            .push((TypeId::of::<T>(), update_events_of::<T>));
    }

    /// 이벤트를 보낸다. 미등록 타입이면 debug_assert 후 무시.
    pub fn send_event<T: 'static>(&self, event: T) {
        match self.resource_mut::<Events<T>>() {
            Some(mut events) => events.send(event),
            None => debug_assert!(false, "send_event: unregistered event type"),
        }
    }

    /// 등록된 모든 이벤트 버퍼를 한 틱 진행시킨다 (등록 순서 — 결정적).
    /// 게임 루프가 틱마다 한 번 호출한다.
    pub fn update_events(&mut self) {
        for &(_, updater) in &self.event_updaters {
            updater(self);
        }
    }
}

fn update_events_of<T: 'static>(world: &World) {
    if let Some(mut events) = world.resource_mut::<Events<T>>() {
        events.update();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Hp(i32);
    #[derive(Debug, PartialEq)]
    struct Name(&'static str);

    #[test]
    fn spawn_insert_get() {
        let mut w = World::new();
        let e = w.spawn((Hp(100), Name("hero")));
        assert_eq!(w.get::<Hp>(e).map(|h| h.0), Some(100));
        assert_eq!(w.get::<Name>(e).map(|n| n.0), Some("hero"));
        assert!(w.has::<Hp>(e));
        assert_eq!(w.count::<Hp>(), 1);

        w.get_mut::<Hp>(e).expect("hp").0 -= 30;
        assert_eq!(w.get::<Hp>(e).map(|h| h.0), Some(70));
    }

    #[test]
    fn despawn_removes_all_components() {
        let mut w = World::new();
        let e = w.spawn((Hp(1), Name("x")));
        assert!(w.despawn(e));
        assert!(!w.is_alive(e));
        assert!(w.get::<Hp>(e).is_none());
        assert_eq!(w.count::<Hp>(), 0);
        assert!(!w.despawn(e), "이중 despawn");
    }

    #[test]
    fn stale_handle_after_slot_reuse() {
        let mut w = World::new();
        let old = w.spawn((Hp(1),));
        w.despawn(old);
        let fresh = w.spawn((Hp(2),));
        assert_eq!(fresh.index(), old.index(), "슬롯 재사용");
        assert!(w.get::<Hp>(old).is_none(), "옛 핸들은 새 데이터를 못 본다");
        assert_eq!(w.get::<Hp>(fresh).map(|h| h.0), Some(2));
        assert_eq!(w.remove::<Hp>(old), None);
    }

    #[test]
    fn insert_replaces_and_returns_previous() {
        let mut w = World::new();
        let e = w.spawn((Hp(1),));
        assert_eq!(w.insert(e, Hp(5)), Some(Hp(1)));
        assert_eq!(w.remove::<Hp>(e), Some(Hp(5)));
        assert_eq!(w.remove::<Hp>(e), None);
    }

    #[test]
    fn resources_roundtrip() {
        struct Gravity(i32);
        let mut w = World::new();
        assert!(w.resource::<Gravity>().is_none());
        w.insert_resource(Gravity(-10));
        assert_eq!(w.resource::<Gravity>().map(|g| g.0), Some(-10));
        w.resource_mut::<Gravity>().expect("gravity").0 = -20;
        assert_eq!(w.remove_resource::<Gravity>().map(|g| g.0), Some(-20));
        assert!(w.resource::<Gravity>().is_none());
    }

    #[test]
    #[should_panic(expected = "already")]
    fn conflicting_borrow_panics_loudly() {
        let mut w = World::new();
        let e = w.spawn((Hp(1),));
        let _a = w.get_mut::<Hp>(e);
        let _b = w.get::<Hp>(e); // 같은 타입 동시 차용 → 패닉
    }
}
