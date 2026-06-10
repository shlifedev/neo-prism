//! 더블 버퍼 이벤트 큐.

/// 타입 `T`의 이벤트 큐 (더블 버퍼).
///
/// 수명 규칙: 틱 N에 보낸 이벤트는 **틱 N(보낸 뒤)과 틱 N+1**에 읽히고,
/// 그 다음 [`Events::update`]에서 버려진다. update는 게임 루프가 틱마다
/// 한 번 호출한다 ([`crate::World::update_events`] 경유).
///
/// 이벤트는 보낸 순서대로 읽힌다 (결정적).
#[derive(Debug)]
pub struct Events<T> {
    previous: Vec<T>,
    current: Vec<T>,
}

impl<T> Default for Events<T> {
    fn default() -> Self {
        Self {
            previous: Vec::new(),
            current: Vec::new(),
        }
    }
}

impl<T> Events<T> {
    /// 이벤트를 보낸다.
    pub fn send(&mut self, event: T) {
        self.current.push(event);
    }

    /// 아직 살아 있는 이벤트 전부 — 이전 틱 분량 먼저, 보낸 순서대로.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.previous.iter().chain(self.current.iter())
    }

    /// 살아 있는 이벤트 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.previous.len() + self.current.len()
    }

    /// 이벤트가 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.previous.is_empty() && self.current.is_empty()
    }

    /// 버퍼를 한 틱 진행: 이전 틱 분량을 버리고 현재 분량을 이전으로 옮긴다.
    pub fn update(&mut self) {
        core::mem::swap(&mut self.previous, &mut self.current);
        self.current.clear();
    }

    /// 모든 이벤트를 즉시 버린다.
    pub fn clear(&mut self) {
        self.previous.clear();
        self.current.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::World;

    #[test]
    fn two_tick_lifetime() {
        let mut ev = Events::<i32>::default();
        ev.send(1);
        assert_eq!(ev.iter().copied().collect::<Vec<_>>(), vec![1], "보낸 틱");
        ev.update();
        ev.send(2);
        assert_eq!(
            ev.iter().copied().collect::<Vec<_>>(),
            vec![1, 2],
            "다음 틱: 이전 분량 먼저"
        );
        ev.update();
        assert_eq!(
            ev.iter().copied().collect::<Vec<_>>(),
            vec![2],
            "두 틱 뒤 소멸"
        );
        ev.update();
        assert!(ev.is_empty());
    }

    #[test]
    fn world_integration() {
        #[derive(Debug, PartialEq)]
        struct Hit(u32);

        let mut w = World::new();
        w.register_event::<Hit>();
        w.register_event::<Hit>(); // 중복 등록은 no-op

        w.send_event(Hit(7));
        {
            let events = w.resource::<Events<Hit>>().expect("events");
            assert_eq!(events.len(), 1);
        }
        w.update_events();
        w.update_events();
        let events = w.resource::<Events<Hit>>().expect("events");
        assert!(events.is_empty());
    }
}
