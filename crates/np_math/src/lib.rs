//! # np_math — 결정론적 시뮬레이션 수학 (Q32.32 고정소수점)
//!
//! 이 크레이트의 책임: 시뮬레이션(게임플레이/물리)이 사용하는 모든 수학.
//! 정수 연산만 사용하므로 OS/CPU와 무관하게 **비트 단위로 동일한 결과**를 내며,
//! 이것이 크로스플랫폼 락스텝 멀티플레이의 전제다.
//!
//! 절대 규칙:
//! - **f32/f64 금지** (clippy disallowed-types + `deny(float_arithmetic)`로 강제).
//!   유일한 예외는 렌더 경계로 나가는 변환 메서드([`Fx::to_f32`])뿐이다.
//! - OS/IO/시간/스레드 의존 금지 — 이 크레이트는 100% 순수 계산이다.
//! - 외부 의존성은 `fixed`(검증된 고정소수점 산술) 하나뿐이며, 타입은
//!   [`Fx`] facade 뒤에 격리되어 밖으로 새지 않는다.
#![deny(clippy::float_arithmetic)]

mod fx;
mod rect;
mod rng;
mod trig;
mod vec2;

pub use fx::Fx;
pub use rect::FxRect;
pub use rng::Pcg32;
pub use vec2::FxVec2;
