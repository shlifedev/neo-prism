//! # np_input — 틱 입력과 리플레이
//!
//! 이 크레이트의 책임: 플랫폼 raw 입력 상태를 고정 틱 시뮬레이션이 소비하는
//! [`TickInput`]으로 변환하고, 틱별 입력 기록/재생을 제공한다.
//!
//! 절대 규칙: OS/시간/IO에 접근하지 않는다. 입력은 호출자가 전달한 버튼 상태와
//! 재생 로그에서만 온다.
#![deny(clippy::float_arithmetic)]

/// 시뮬레이션이 인식하는 디지털 버튼.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    /// 왼쪽 이동.
    Left,
    /// 오른쪽 이동.
    Right,
    /// 위쪽 이동.
    Up,
    /// 아래쪽 이동.
    Down,
    /// 주 액션.
    Action,
    /// 취소/메뉴.
    Cancel,
}

impl Button {
    const fn bit(self) -> u16 {
        match self {
            Self::Left => 1 << 0,
            Self::Right => 1 << 1,
            Self::Up => 1 << 2,
            Self::Down => 1 << 3,
            Self::Action => 1 << 4,
            Self::Cancel => 1 << 5,
        }
    }
}

/// 버튼 눌림 상태 비트셋.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ButtonSet {
    bits: u16,
}

impl ButtonSet {
    /// 빈 버튼셋.
    pub const EMPTY: Self = Self { bits: 0 };

    /// raw 비트에서 버튼셋을 만든다. 알 수 없는 상위 비트는 버린다.
    #[must_use]
    pub const fn from_bits(bits: u16) -> Self {
        Self {
            bits: bits & 0x003f,
        }
    }

    /// raw 비트를 반환한다. 리플레이 직렬화/해싱에 사용한다.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.bits
    }

    /// 버튼이 눌려 있는가.
    #[must_use]
    pub const fn contains(self, button: Button) -> bool {
        self.bits & button.bit() != 0
    }

    /// 버튼 상태를 설정한다.
    pub fn set(&mut self, button: Button, pressed: bool) {
        if pressed {
            self.bits |= button.bit();
        } else {
            self.bits &= !button.bit();
        }
    }

    /// X축 입력: 왼쪽=-1, 오른쪽=1, 둘 다/없음=0.
    #[must_use]
    pub const fn axis_x(self) -> i8 {
        (self.contains(Button::Right) as i8) - (self.contains(Button::Left) as i8)
    }

    /// Y축 입력: 아래=-1, 위=1, 둘 다/없음=0.
    #[must_use]
    pub const fn axis_y(self) -> i8 {
        (self.contains(Button::Up) as i8) - (self.contains(Button::Down) as i8)
    }
}

/// 현재 프레임의 raw 입력 상태. 고정 틱마다 [`TickInput`]으로 샘플링한다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InputState {
    buttons: ButtonSet,
}

impl InputState {
    /// 빈 입력 상태.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buttons: ButtonSet::EMPTY,
        }
    }

    /// 버튼 상태를 반영한다.
    pub fn set_button(&mut self, button: Button, pressed: bool) {
        self.buttons.set(button, pressed);
    }

    /// 현재 버튼셋.
    #[must_use]
    pub const fn buttons(&self) -> ButtonSet {
        self.buttons
    }

    /// 현재 상태를 특정 틱의 입력으로 샘플링한다.
    #[must_use]
    pub const fn sample(&self, tick: u64) -> TickInput {
        TickInput {
            tick,
            buttons: self.buttons,
        }
    }
}

/// 고정 틱 하나에 주입되는 결정론적 입력.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TickInput {
    /// 입력이 적용될 틱 번호.
    pub tick: u64,
    /// 해당 틱에서 눌린 버튼들.
    pub buttons: ButtonSet,
}

impl TickInput {
    /// 버튼이 하나도 눌리지 않은 입력.
    #[must_use]
    pub const fn neutral(tick: u64) -> Self {
        Self {
            tick,
            buttons: ButtonSet::EMPTY,
        }
    }

    /// 리플레이/테스트용 안정 해시를 갱신한다.
    #[must_use]
    pub const fn stable_hash(self, seed: u64) -> u64 {
        let mut h = seed ^ self.tick;
        h = h.wrapping_mul(0x1000_0000_01b3);
        h ^= self.buttons.bits() as u64;
        h.wrapping_mul(0x1000_0000_01b3)
    }
}

/// 틱 입력 기록.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replay {
    inputs: Vec<TickInput>,
}

impl Replay {
    /// 빈 리플레이.
    #[must_use]
    pub const fn new() -> Self {
        Self { inputs: Vec::new() }
    }

    /// 입력을 끝에 추가한다.
    pub fn push(&mut self, input: TickInput) {
        self.inputs.push(input);
    }

    /// 기록된 입력들.
    #[must_use]
    pub fn inputs(&self) -> &[TickInput] {
        &self.inputs
    }

    /// 기록된 틱 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inputs.len()
    }

    /// 기록이 비었는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inputs.is_empty()
    }

    /// 리플레이 전체의 안정 해시.
    #[must_use]
    pub fn stable_hash(&self) -> u64 {
        self.inputs
            .iter()
            .fold(0xcbf2_9ce4_8422_2325, |h, input| input.stable_hash(h))
    }
}

/// 입력을 순서대로 기록하는 도우미.
#[derive(Debug, Clone, Default)]
pub struct ReplayRecorder {
    replay: Replay,
}

impl ReplayRecorder {
    /// 빈 기록기를 만든다.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            replay: Replay::new(),
        }
    }

    /// 입력을 기록한다.
    pub fn record(&mut self, input: TickInput) {
        self.replay.push(input);
    }

    /// 누적된 리플레이를 읽는다.
    #[must_use]
    pub const fn replay(&self) -> &Replay {
        &self.replay
    }

    /// 기록기를 소비해 리플레이를 반환한다.
    #[must_use]
    pub fn into_replay(self) -> Replay {
        self.replay
    }
}

/// 기록된 입력을 틱 순서대로 재생한다.
#[derive(Debug, Clone)]
pub struct ReplayPlayback {
    replay: Replay,
    cursor: usize,
}

impl ReplayPlayback {
    /// 리플레이 재생기를 만든다.
    #[must_use]
    pub const fn new(replay: Replay) -> Self {
        Self { replay, cursor: 0 }
    }

    /// 다음 입력을 반환한다. 기록이 끝났으면 해당 틱의 중립 입력을 반환한다.
    #[must_use]
    pub fn next_input(&mut self, tick: u64) -> TickInput {
        let Some(input) = self.replay.inputs.get(self.cursor).copied() else {
            return TickInput::neutral(tick);
        };
        self.cursor += 1;
        debug_assert_eq!(input.tick, tick, "replay tick mismatch");
        input
    }

    /// 기록 끝에 도달했는가.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.cursor >= self.replay.inputs.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_axes_are_deterministic() {
        let mut set = ButtonSet::EMPTY;
        set.set(Button::Right, true);
        set.set(Button::Up, true);
        assert_eq!(set.axis_x(), 1);
        assert_eq!(set.axis_y(), 1);
        set.set(Button::Left, true);
        assert_eq!(set.axis_x(), 0);
        assert_eq!(ButtonSet::from_bits(u16::MAX).bits(), 0x003f);
    }

    #[test]
    fn record_and_playback_roundtrip() {
        let mut state = InputState::new();
        let mut recorder = ReplayRecorder::new();
        for tick in 0..4 {
            state.set_button(Button::Action, tick % 2 == 0);
            recorder.record(state.sample(tick));
        }

        let replay = recorder.into_replay();
        let hash = replay.stable_hash();
        let mut playback = ReplayPlayback::new(replay.clone());
        let played = (0..4)
            .map(|tick| playback.next_input(tick))
            .collect::<Vec<_>>();

        assert!(playback.is_finished());
        assert_eq!(played, replay.inputs());
        assert_eq!(replay.stable_hash(), hash);
    }
}
