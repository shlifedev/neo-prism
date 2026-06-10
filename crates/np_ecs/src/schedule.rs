//! 스테이지 기반 시스템 스케줄 — 명시적 등록 순서, 단일 스레드, 결정적.

use crate::World;

/// 표준 실행 스테이지. 게임 루프(np_app)가 이 순서로 구동한다:
///
/// `Startup`(1회) → 매 프레임 `Input` → `FixedUpdate`(×n, 고정 틱) →
/// `Update` → `Extract` → `Render`.
///
/// **시뮬레이션 상태를 바꾸는 시스템은 반드시 `FixedUpdate`에 둔다** —
/// 결정론 계약은 고정 틱에만 적용된다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    /// 시작 시 1회.
    Startup,
    /// 프레임 시작: 입력 수집 → `TickInput` 변환.
    Input,
    /// 고정 틱 시뮬레이션 (결정론 영역).
    FixedUpdate,
    /// 가변 프레임 갱신 (카메라, UI 등 — 비결정론 허용).
    Update,
    /// 시뮬레이션(Fx) → 렌더(f32) 추출.
    Extract,
    /// 렌더 제출.
    Render,
}

struct SystemEntry {
    stage: Stage,
    name: &'static str,
    func: Box<dyn FnMut(&mut World)>,
}

/// 시스템 레지스트리. 같은 스테이지 안에서는 **등록 순서대로** 실행된다.
#[derive(Default)]
pub struct Schedule {
    systems: Vec<SystemEntry>,
}

impl Schedule {
    /// 빈 스케줄.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 시스템을 등록한다. `name`은 디버깅/추적용.
    pub fn add_system(
        &mut self,
        stage: Stage,
        name: &'static str,
        func: impl FnMut(&mut World) + 'static,
    ) -> &mut Self {
        self.systems.push(SystemEntry {
            stage,
            name,
            func: Box::new(func),
        });
        self
    }

    /// 해당 스테이지의 시스템들을 등록 순서대로 실행한다.
    pub fn run_stage(&mut self, stage: Stage, world: &mut World) {
        for entry in &mut self.systems {
            if entry.stage == stage {
                (entry.func)(world);
            }
        }
    }

    /// 해당 스테이지에 등록된 시스템 이름들 (등록 순서).
    #[must_use]
    pub fn system_names(&self, stage: Stage) -> Vec<&'static str> {
        self.systems
            .iter()
            .filter(|s| s.stage == stage)
            .map(|s| s.name)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log(Vec<&'static str>);

    #[test]
    fn runs_in_registration_order_within_stage() {
        let mut world = World::new();
        world.insert_resource(Log::default());

        let mut schedule = Schedule::new();
        schedule
            .add_system(Stage::FixedUpdate, "first", |w: &mut World| {
                w.resource_mut::<Log>().expect("log").0.push("first");
            })
            .add_system(Stage::Update, "other_stage", |w: &mut World| {
                w.resource_mut::<Log>().expect("log").0.push("other");
            })
            .add_system(Stage::FixedUpdate, "second", |w: &mut World| {
                w.resource_mut::<Log>().expect("log").0.push("second");
            });

        schedule.run_stage(Stage::FixedUpdate, &mut world);
        assert_eq!(
            world.resource::<Log>().expect("log").0,
            vec!["first", "second"],
            "같은 스테이지는 등록 순서, 다른 스테이지는 미실행"
        );

        schedule.run_stage(Stage::Update, &mut world);
        assert_eq!(
            world.resource::<Log>().expect("log").0,
            vec!["first", "second", "other"]
        );

        assert_eq!(
            schedule.system_names(Stage::FixedUpdate),
            vec!["first", "second"]
        );
    }
}
