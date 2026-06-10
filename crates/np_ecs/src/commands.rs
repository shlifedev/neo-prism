//! 커맨드 버퍼 — 쿼리 순회 중 쌓아 두는 지연 구조 변경.

use crate::{Bundle, Entity, World};

type Op = Box<dyn FnOnce(&mut World)>;

/// 지연 구조 변경 버퍼.
///
/// 쿼리 순회 중에는 `&World`뿐이라 spawn/despawn이 불가능하다.
/// 여기에 쌓아 두고, 순회가 끝난 뒤 [`Commands::apply`]로 **삽입 순서대로**
/// 일괄 적용한다 (결정적).
///
/// ```
/// # use np_ecs::{Commands, World};
/// # struct Ttl(u32);
/// # let mut world = World::new();
/// # world.spawn((Ttl(0),));
/// let mut cmds = Commands::new();
/// world.for_each::<(&Ttl,)>(|e, (ttl,)| {
///     if ttl.0 == 0 {
///         cmds.despawn(e);
///     }
/// });
/// cmds.apply(&mut world);
/// ```
#[derive(Default)]
pub struct Commands {
    ops: Vec<Op>,
}

impl Commands {
    /// 빈 버퍼.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 쌓인 커맨드 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// 버퍼가 비어 있는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// 적용 시 엔티티를 스폰한다.
    pub fn spawn<B: Bundle + 'static>(&mut self, bundle: B) {
        self.ops.push(Box::new(move |world| {
            world.spawn(bundle);
        }));
    }

    /// 적용 시 엔티티를 despawn한다 (이미 죽었으면 no-op).
    pub fn despawn(&mut self, e: Entity) {
        self.ops.push(Box::new(move |world| {
            world.despawn(e);
        }));
    }

    /// 적용 시 컴포넌트를 붙인다 (엔티티가 죽었으면 no-op).
    pub fn insert<T: 'static>(&mut self, e: Entity, component: T) {
        self.ops.push(Box::new(move |world| {
            if world.is_alive(e) {
                world.insert(e, component);
            }
        }));
    }

    /// 적용 시 컴포넌트를 뗀다.
    pub fn remove<T: 'static>(&mut self, e: Entity) {
        self.ops.push(Box::new(move |world| {
            world.remove::<T>(e);
        }));
    }

    /// 임의의 지연 작업을 쌓는다.
    pub fn push(&mut self, op: impl FnOnce(&mut World) + 'static) {
        self.ops.push(Box::new(op));
    }

    /// 쌓인 커맨드를 삽입 순서대로 적용하고 버퍼를 비운다.
    pub fn apply(&mut self, world: &mut World) {
        for op in self.ops.drain(..) {
            op(world);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Hp(i32);

    #[test]
    fn apply_in_insertion_order() {
        let mut w = World::new();
        let e = w.spawn((Hp(1),));
        let mut cmds = Commands::new();
        // 같은 엔티티에 insert → remove 순서: 최종적으로 없어야 한다
        cmds.insert(e, Hp(2));
        cmds.remove::<Hp>(e);
        assert_eq!(cmds.len(), 2);
        cmds.apply(&mut w);
        assert!(w.get::<Hp>(e).is_none());
        assert!(cmds.is_empty(), "apply 후 버퍼는 빈다");
    }

    #[test]
    fn spawn_despawn_via_commands() {
        let mut w = World::new();
        let victim = w.spawn((Hp(0),));
        let mut cmds = Commands::new();
        cmds.spawn((Hp(10),));
        cmds.despawn(victim);
        cmds.apply(&mut w);
        assert_eq!(w.entity_count(), 1);
        assert_eq!(w.count::<Hp>(), 1);
        assert!(!w.is_alive(victim));
    }

    #[test]
    fn ops_on_dead_entity_are_noop() {
        let mut w = World::new();
        let e = w.spawn((Hp(1),));
        w.despawn(e);
        let mut cmds = Commands::new();
        cmds.insert(e, Hp(9));
        cmds.despawn(e);
        cmds.apply(&mut w); // 패닉 없이 무시
        assert_eq!(w.entity_count(), 0);
    }
}
