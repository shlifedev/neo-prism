//! # np — neo-prism 우산 크레이트
//!
//! 게임은 이 크레이트 하나만 의존한다. 내부 크레이트 직접 의존은 금지 —
//! demos/가 이 규칙의 리트머스 시험지다.

pub use np_app as app;
pub use np_assets as assets;
pub use np_core as core;
pub use np_ecs as ecs;
pub use np_gpu as gpu;
pub use np_input as input;
pub use np_math as math;
pub use np_physics as physics;
pub use np_platform as platform;
pub use np_render as render;

pub mod prelude {
    //! 자주 쓰는 타입 일괄 임포트: `use np::prelude::*;`

    pub use np_app::{
        AppConfig, AppError, FixedStepConfig, FixedTime, GameConfig, GameRunReport, PointerState,
        ReplayMode, ShaderHotReloadConfig, run, run_game,
    };
    pub use np_assets::{
        Asset, AssetError, AssetEvent, AssetId, AssetServer, BytesAsset, Handle, TextAsset,
    };
    pub use np_ecs::{Commands, Entity, Events, Schedule, Stage, World};
    pub use np_gpu::Rgba;
    pub use np_input::{Button, ButtonSet, InputState, Replay, ReplayPlayback, TickInput};
    pub use np_math::{Fx, FxRect, FxVec2, Pcg32};
    pub use np_physics::{
        Aabb, BodyId, BodyKind, BroadphasePair, CachedImpulse, Circle, Collider, ColliderRayHit,
        ContactId, ContactKey, ContactManifold, ContactPair, ContactPoint, ConvexPolygon,
        DebugColor, DebugFrame, DebugLine, GridCoord, Material, PhysicsDebugRenderer, PhysicsError,
        PhysicsStepReport, PhysicsWorld, Ray, RayHit, RigidBody, Shape, SolverConfig, UniformGrid,
        WarmStartCache, collide_colliders, collide_shapes, contacts_for_pairs,
    };
    pub use np_platform::WindowConfig;
    pub use np_render::{
        AtlasRect, BlendMode, Camera2D, Color, FrameData, RenderStats, Sprite, TextureId,
    };
}
