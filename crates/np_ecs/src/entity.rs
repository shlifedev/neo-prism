//! 엔티티 핸들과 결정론적 할당자.

/// 엔티티 핸들 — `index`(슬롯)와 `generation`(재사용 세대)의 쌍.
///
/// `Copy`이며 8바이트. 엔티티가 despawn된 뒤 같은 슬롯이 재사용되면
/// generation이 올라가므로, 죽은 핸들로의 접근은 조용히 실패(`None`)한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Entity {
    index: u32,
    generation: u32,
}

impl Entity {
    /// 슬롯 인덱스.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.index
    }

    /// 재사용 세대.
    #[must_use]
    pub const fn generation(self) -> u32 {
        self.generation
    }

    /// 직렬화/해싱용 64비트 표현: `(generation << 32) | index`.
    #[must_use]
    pub const fn to_bits(self) -> u64 {
        ((self.generation as u64) << 32) | (self.index as u64)
    }

    /// [`Entity::to_bits`]의 역변환. 직렬화 복원 용도로만 사용할 것 —
    /// 임의 값으로 핸들을 위조하면 세대 검증이 무의미해진다.
    #[must_use]
    pub const fn from_bits(bits: u64) -> Self {
        Self {
            index: bits as u32,
            generation: (bits >> 32) as u32,
        }
    }
}

/// 결정론적 엔티티 할당자 — LIFO free-list.
#[derive(Debug, Default)]
pub(crate) struct Entities {
    /// 슬롯별 현재 세대. 슬롯이 살아 있으면 그 엔티티의 세대와 같다.
    generations: Vec<u32>,
    /// 비어 있는 슬롯 스택 (LIFO — 같은 연산 시퀀스 → 같은 재사용 순서).
    free: Vec<u32>,
    /// 살아 있는 엔티티 수.
    alive: usize,
}

impl Entities {
    pub(crate) fn spawn(&mut self) -> Entity {
        self.alive += 1;
        if let Some(index) = self.free.pop() {
            Entity {
                index,
                generation: self.generations[index as usize],
            }
        } else {
            let index = u32::try_from(self.generations.len())
                .expect("entity index overflow (u32::MAX entities)");
            self.generations.push(0);
            Entity {
                index,
                generation: 0,
            }
        }
    }

    /// 살아 있는 엔티티면 despawn하고 true. 죽은 핸들이면 false.
    pub(crate) fn despawn(&mut self, e: Entity) -> bool {
        if !self.is_alive(e) {
            return false;
        }
        self.generations[e.index as usize] = e.generation.wrapping_add(1);
        self.free.push(e.index);
        self.alive -= 1;
        true
    }

    pub(crate) fn is_alive(&self, e: Entity) -> bool {
        self.generations.get(e.index as usize) == Some(&e.generation)
    }

    pub(crate) fn alive_count(&self) -> usize {
        self.alive
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_despawn_generation() {
        let mut ents = Entities::default();
        let a = ents.spawn();
        assert_eq!((a.index(), a.generation()), (0, 0));
        assert!(ents.is_alive(a));
        assert!(ents.despawn(a));
        assert!(!ents.is_alive(a));
        assert!(!ents.despawn(a), "이중 despawn은 false");

        // 슬롯 재사용 — 세대가 올라가고 옛 핸들은 죽은 채로 남는다
        let b = ents.spawn();
        assert_eq!((b.index(), b.generation()), (0, 1));
        assert!(ents.is_alive(b));
        assert!(!ents.is_alive(a));
    }

    #[test]
    fn free_list_is_lifo() {
        let mut ents = Entities::default();
        let e0 = ents.spawn();
        let e1 = ents.spawn();
        let _e2 = ents.spawn();
        ents.despawn(e0);
        ents.despawn(e1);
        // 마지막에 풀린 슬롯(1)이 먼저 재사용된다
        assert_eq!(ents.spawn().index(), 1);
        assert_eq!(ents.spawn().index(), 0);
        assert_eq!(ents.alive_count(), 3);
    }

    #[test]
    fn bits_roundtrip() {
        let mut ents = Entities::default();
        ents.spawn();
        let a = ents.spawn();
        ents.despawn(a);
        let b = ents.spawn(); // index 1, gen 1
        assert_eq!(Entity::from_bits(b.to_bits()), b);
    }
}
