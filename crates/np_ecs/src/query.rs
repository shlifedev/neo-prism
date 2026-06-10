//! 쿼리 — 컴포넌트 조합으로 엔티티를 순회한다.
//!
//! 안전성 설계: 렌딩 이터레이터의 unsafe를 피하기 위해 **콜백 방식**
//! (`World::for_each`)만 제공한다. 스토리지 가드(`Ref`/`RefMut`)를 순회 동안
//! 잡아두고, 각 항목은 가드의 재차용으로 꺼낸다 — 전부 safe Rust다.

use core::cell::{Ref, RefMut};

use crate::storage::SparseSet;
use crate::{Entity, World};

mod sealed {
    /// [`super::QueryParam`]/[`super::Query`]는 엔진 내부 배선 — 외부 구현 금지.
    pub trait Sealed {}
    impl<T: 'static> Sealed for &T {}
    impl<T: 'static> Sealed for &mut T {}
}

/// 읽기 스토리지 가드 (불투명 — 내부 표현은 비공개).
pub struct ReadGuard<'w, T>(Ref<'w, SparseSet<T>>);

/// 쓰기 스토리지 가드 (불투명 — 내부 표현은 비공개).
pub struct WriteGuard<'w, T>(RefMut<'w, SparseSet<T>>);

/// 쿼리의 파라미터 하나 — `&T`(읽기) 또는 `&mut T`(쓰기).
///
/// 이 trait은 sealed다: 구현은 `&T`/`&mut T`뿐이며 직접 구현할 수 없다.
pub trait QueryParam: sealed::Sealed {
    /// 순회 동안 잡아두는 스토리지 가드.
    type Guard<'w>;
    /// 콜백에 전달되는 항목 타입.
    type Item<'a>;

    /// 스토리지 차용. 스토리지 자체가 없으면(해당 컴포넌트가 한 번도 안 쓰임) None.
    fn acquire(world: &World) -> Option<Self::Guard<'_>>;
    /// 스토리지의 dense 길이.
    fn len(guard: &Self::Guard<'_>) -> usize;
    /// dense 순서 i번째 엔티티.
    fn entity_at(guard: &Self::Guard<'_>, i: usize) -> Entity;
    /// dense 순서 i번째 항목 (드라이버 경로).
    fn item_at<'a>(guard: &'a mut Self::Guard<'_>, i: usize) -> Self::Item<'a>;
    /// 엔티티로 항목 조회 (조인 경로). 없으면 None.
    fn item_for<'a>(guard: &'a mut Self::Guard<'_>, e: Entity) -> Option<Self::Item<'a>>;
}

impl<T: 'static> QueryParam for &T {
    type Guard<'w> = ReadGuard<'w, T>;
    type Item<'a> = &'a T;

    fn acquire(world: &World) -> Option<Self::Guard<'_>> {
        let cell = world.storage_cell::<T>()?;
        Some(ReadGuard(Ref::map(cell.borrow(), |s| {
            s.as_any()
                .downcast_ref::<SparseSet<T>>()
                .expect("storage type invariant")
        })))
    }

    fn len(guard: &Self::Guard<'_>) -> usize {
        guard.0.len()
    }

    fn entity_at(guard: &Self::Guard<'_>, i: usize) -> Entity {
        guard.0.entity_at(i)
    }

    fn item_at<'a>(guard: &'a mut Self::Guard<'_>, i: usize) -> Self::Item<'a> {
        guard.0.data_at(i)
    }

    fn item_for<'a>(guard: &'a mut Self::Guard<'_>, e: Entity) -> Option<Self::Item<'a>> {
        guard.0.get(e)
    }
}

impl<T: 'static> QueryParam for &mut T {
    type Guard<'w> = WriteGuard<'w, T>;
    type Item<'a> = &'a mut T;

    fn acquire(world: &World) -> Option<Self::Guard<'_>> {
        let cell = world.storage_cell::<T>()?;
        Some(WriteGuard(RefMut::map(cell.borrow_mut(), |s| {
            s.as_any_mut()
                .downcast_mut::<SparseSet<T>>()
                .expect("storage type invariant")
        })))
    }

    fn len(guard: &Self::Guard<'_>) -> usize {
        guard.0.len()
    }

    fn entity_at(guard: &Self::Guard<'_>, i: usize) -> Entity {
        guard.0.entity_at(i)
    }

    fn item_at<'a>(guard: &'a mut Self::Guard<'_>, i: usize) -> Self::Item<'a> {
        guard.0.data_at_mut(i)
    }

    fn item_for<'a>(guard: &'a mut Self::Guard<'_>, e: Entity) -> Option<Self::Item<'a>> {
        guard.0.get_mut(e)
    }
}

/// 파라미터 튜플(1~4개)에 구현된 쿼리. [`World::for_each`]로 실행한다.
///
/// 첫 번째 파라미터의 스토리지가 순회를 주도(driver)한다 — 순회 순서는
/// 그 dense 배열 순서이고, 나머지 파라미터는 엔티티로 조인된다(inner join).
pub trait Query {
    /// 콜백에 전달되는 항목 튜플.
    type Item<'a>;

    /// 매칭되는 모든 엔티티를 방문한다.
    fn for_each(world: &World, f: impl FnMut(Entity, Self::Item<'_>));
}

impl<A: QueryParam> Query for (A,) {
    type Item<'a> = (A::Item<'a>,);

    fn for_each(world: &World, mut f: impl FnMut(Entity, Self::Item<'_>)) {
        let Some(mut ga) = A::acquire(world) else {
            return;
        };
        for i in 0..A::len(&ga) {
            let e = A::entity_at(&ga, i);
            f(e, (A::item_at(&mut ga, i),));
        }
    }
}

/// 2개 이상 파라미터 튜플의 Query 구현 매크로 — 첫 파라미터가 드라이버.
macro_rules! impl_query {
    ($a:ident, $($rest:ident),+) => {
        impl<$a: QueryParam, $($rest: QueryParam),+> Query for ($a, $($rest),+) {
            type Item<'b> = ($a::Item<'b>, $($rest::Item<'b>),+);

            #[allow(non_snake_case)]
            fn for_each(world: &World, mut f: impl FnMut(Entity, Self::Item<'_>)) {
                let Some(mut $a) = $a::acquire(world) else { return };
                $(let Some(mut $rest) = $rest::acquire(world) else { return };)+
                for i in 0..$a::len(&$a) {
                    let e = $a::entity_at(&$a, i);
                    // 조인: 하나라도 빠지면 건너뛴다
                    $(let Some($rest) = $rest::item_for(&mut $rest, e) else { continue };)+
                    let $a = $a::item_at(&mut $a, i);
                    f(e, ($a, $($rest),+));
                }
            }
        }
    };
}

impl_query!(A, B);
impl_query!(A, B, C);
impl_query!(A, B, C, D);

#[cfg(test)]
mod tests {
    use crate::World;

    #[derive(Debug, PartialEq)]
    struct Pos(i32);
    #[derive(Debug, PartialEq)]
    struct Vel(i32);
    struct Tag;

    #[test]
    fn join_and_mutate() {
        let mut w = World::new();
        let a = w.spawn((Pos(0), Vel(1)));
        let b = w.spawn((Pos(10), Vel(2)));
        let c = w.spawn((Pos(100),)); // Vel 없음 — 조인에서 제외

        let mut visited = Vec::new();
        w.for_each::<(&mut Pos, &Vel)>(|e, (pos, vel)| {
            pos.0 += vel.0;
            visited.push(e);
        });
        assert_eq!(visited, vec![a, b]);
        assert_eq!(w.get::<Pos>(a).map(|p| p.0), Some(1));
        assert_eq!(w.get::<Pos>(b).map(|p| p.0), Some(12));
        assert_eq!(w.get::<Pos>(c).map(|p| p.0), Some(100), "비매칭은 불변");
    }

    #[test]
    fn iteration_order_is_dense_order_of_first_param() {
        let mut w = World::new();
        let e0 = w.spawn((Pos(0), Tag));
        let e1 = w.spawn((Pos(1), Tag));
        let e2 = w.spawn((Pos(2), Tag));
        // e1 제거 → swap-remove로 Pos dense 순서는 [e0, e2]
        w.despawn(e1);

        let mut order = Vec::new();
        w.for_each::<(&Pos, &Tag)>(|e, _| order.push(e));
        assert_eq!(order, vec![e0, e2]);
    }

    #[test]
    fn single_param_query() {
        let mut w = World::new();
        w.spawn((Pos(1),));
        w.spawn((Pos(2),));
        let mut sum = 0;
        w.for_each::<(&Pos,)>(|_, (p,)| sum += p.0);
        assert_eq!(sum, 3);
    }

    #[test]
    fn missing_storage_is_empty_query() {
        let w = World::new();
        let mut called = false;
        w.for_each::<(&Pos, &Vel)>(|_, _| called = true);
        assert!(!called);
    }

    #[test]
    fn three_way_join() {
        let mut w = World::new();
        let a = w.spawn((Pos(1), Vel(2), Tag));
        w.spawn((Pos(3), Vel(4))); // Tag 없음
        let mut hits = Vec::new();
        w.for_each::<(&Tag, &Pos, &mut Vel)>(|e, (_, p, v)| {
            v.0 += p.0;
            hits.push(e);
        });
        assert_eq!(hits, vec![a]);
        assert_eq!(w.get::<Vel>(a).map(|v| v.0), Some(3));
    }

    #[test]
    #[should_panic(expected = "already")]
    fn same_type_twice_panics() {
        let mut w = World::new();
        w.spawn((Pos(1),));
        w.for_each::<(&mut Pos, &Pos)>(|_, _| {});
    }
}
