//! 컴포넌트 번들 — `spawn`에 넘기는 컴포넌트 묶음.

use crate::{Entity, World};

/// 한 번에 붙일 컴포넌트 묶음. 튜플(0~8개)에 구현되어 있다.
///
/// 컴포넌트는 **튜플 순서대로** 삽입된다 (결정적).
pub trait Bundle {
    /// 번들의 모든 컴포넌트를 엔티티에 붙인다.
    fn insert_into(self, world: &mut World, e: Entity);
}

impl Bundle for () {
    fn insert_into(self, _world: &mut World, _e: Entity) {}
}

macro_rules! impl_bundle {
    ($($name:ident : $idx:tt),+) => {
        impl<$($name: 'static),+> Bundle for ($($name,)+) {
            fn insert_into(self, world: &mut World, e: Entity) {
                $(world.insert(e, self.$idx);)+
            }
        }
    };
}

impl_bundle!(A: 0);
impl_bundle!(A: 0, B: 1);
impl_bundle!(A: 0, B: 1, C: 2);
impl_bundle!(A: 0, B: 1, C: 2, D: 3);
impl_bundle!(A: 0, B: 1, C: 2, D: 3, E: 4);
impl_bundle!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5);
impl_bundle!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6);
impl_bundle!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7);
