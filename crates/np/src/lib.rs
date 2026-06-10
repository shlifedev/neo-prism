//! # np — neo-prism 우산 크레이트
//!
//! 게임은 이 크레이트 하나만 의존한다. 내부 크레이트 직접 의존은 금지 —
//! demos/가 이 규칙의 리트머스 시험지다.

pub use np_app as app;
pub use np_core as core;
pub use np_ecs as ecs;
pub use np_gpu as gpu;
pub use np_math as math;
pub use np_platform as platform;

pub mod prelude {
    //! 자주 쓰는 타입 일괄 임포트: `use np::prelude::*;`

    pub use np_app::{AppConfig, AppError, run};
    pub use np_ecs::{Commands, Entity, Events, Schedule, Stage, World};
    pub use np_gpu::Rgba;
    pub use np_math::{Fx, FxRect, FxVec2, Pcg32};
    pub use np_platform::WindowConfig;
}
