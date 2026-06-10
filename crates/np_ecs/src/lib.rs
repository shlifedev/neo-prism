//! # np_ecs — neo-prism 자작 ECS (sparse-set)
//!
//! 이 크레이트의 책임: 엔티티/컴포넌트 스토리지, 쿼리, 리소스, 이벤트,
//! 커맨드 버퍼, 스테이지 스케줄. **게임 코드가 직접 쓰는 API**이므로
//! 이 크레이트의 표면이 곧 엔진의 정체성이다.
//!
//! ## 결정론 계약
//!
//! 같은 연산 시퀀스는 어떤 플랫폼에서도 같은 상태를 만든다:
//! - 엔티티 할당은 LIFO free-list — 결정적
//! - 컴포넌트 순회는 dense 배열 순서 — 결정적 (swap-remove로 순서가 바뀌어도
//!   "같은 연산 → 같은 순서")
//! - 커맨드는 삽입 순서대로 적용, 시스템은 등록 순서대로 실행
//! - 내부에 HashMap 순회/시간/IO/스레드가 없다 (타입 맵은 `BTreeMap<TypeId>`)
//!
//! ## 차용(borrow) 규칙
//!
//! 스토리지는 `RefCell`로 보호된다 (v1은 단일 스레드). 같은 컴포넌트 타입을
//! 동시에 가변 차용하면(예: 쿼리에 `&mut T`를 두 번) 즉시 패닉한다 —
//! 조용한 데이터 경쟁 대신 시끄러운 실패를 선택했다.
//!
//! ## 구조 변경은 커맨드로
//!
//! 쿼리 순회 중에는 spawn/despawn이 불가능하다(`&World`만 주어진다).
//! [`Commands`]에 쌓아 두고 순회가 끝난 뒤 `apply`로 일괄 적용한다.
//!
//! 절대 의존하면 안 되는 것: OS, IO, 시간, 스레드, 렌더링.
#![deny(clippy::float_arithmetic)]

mod bundle;
mod commands;
mod entity;
mod events;
mod query;
mod schedule;
mod storage;
mod world;

pub use bundle::Bundle;
pub use commands::Commands;
pub use entity::Entity;
pub use events::Events;
pub use query::{Query, QueryParam};
pub use schedule::{Schedule, Stage};
pub use world::World;
