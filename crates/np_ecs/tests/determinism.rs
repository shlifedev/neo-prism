//! 600틱 시뮬레이션 골든 해시 — ECS + 고정소수점 수학의 **결정론** 통합 증명.
//!
//! 스폰/디스폰 churn, 쿼리 순회, 커맨드, 이벤트, RNG가 모두 얽힌 시뮬레이션을
//! 600틱 돌린 뒤 월드 상태를 FNV-1a로 접는다. 이 해시는:
//! - 같은 프로세스에서 두 번 돌려도 같아야 하고 (구조적 결정론)
//! - macOS arm64 / Linux x86_64 / Windows x86_64에서 같아야 한다 (골든 상수, CI 검증)

use np_ecs::{Commands, Events, Schedule, Stage, World};
use np_math::{Fx, FxRect, FxVec2, Pcg32};

// ---------- 컴포넌트 ----------
struct Pos(FxVec2);
struct Vel(FxVec2);
struct Ttl(u32);

// ---------- 리소스 ----------
struct SimRng(Pcg32);
struct Bounds(FxRect);
struct Tick(u64);

// ---------- 이벤트 ----------
struct Bounce {
    entity_bits: u64,
}

const DT_NUM: i64 = 1;
const DT_DEN: i64 = 60;

fn movement(world: &mut World) {
    let dt = Fx::from_ratio(DT_NUM, DT_DEN);
    let bounds = world.resource::<Bounds>().expect("Bounds").0;
    let mut bounces = Vec::new();
    world.for_each::<(&mut Pos, &mut Vel)>(|e, (pos, vel)| {
        pos.0 += vel.0 * dt;
        let mut bounced = false;
        if pos.0.x < bounds.min.x || pos.0.x > bounds.max.x {
            vel.0.x = -vel.0.x;
            pos.0.x = pos.0.x.clamp(bounds.min.x, bounds.max.x);
            bounced = true;
        }
        if pos.0.y < bounds.min.y || pos.0.y > bounds.max.y {
            vel.0.y = -vel.0.y;
            pos.0.y = pos.0.y.clamp(bounds.min.y, bounds.max.y);
            bounced = true;
        }
        if bounced {
            bounces.push(Bounce {
                entity_bits: e.to_bits(),
            });
        }
    });
    for b in bounces {
        world.send_event(b);
    }
}

/// 이벤트 소비 — 바운스한 엔티티의 수명을 깎는다 (이벤트 경로도 결정론 검증에 포함).
fn on_bounce(world: &mut World) {
    let mut cmds = Commands::new();
    {
        let events = world.resource::<Events<Bounce>>().expect("events");
        for b in events.iter() {
            let e = np_ecs::Entity::from_bits(b.entity_bits);
            cmds.push(move |w| {
                if let Some(mut ttl) = w.get_mut::<Ttl>(e) {
                    ttl.0 = ttl.0.saturating_sub(2);
                }
            });
        }
    }
    cmds.apply(world);
}

fn decay(world: &mut World) {
    let mut cmds = Commands::new();
    world.for_each::<(&mut Ttl,)>(|e, (ttl,)| {
        ttl.0 = ttl.0.saturating_sub(1);
        if ttl.0 == 0 {
            cmds.despawn(e);
        }
    });
    cmds.apply(world);
}

/// 7틱마다 엔티티 3개 스폰 — 할당/재사용 경로를 계속 휘젓는다.
fn spawner(world: &mut World) {
    let tick = world.resource::<Tick>().expect("Tick").0;
    if !tick.is_multiple_of(7) {
        return;
    }
    let span = Fx::from_int(50);
    let vmax = Fx::from_int(20);
    let mut batch = Vec::new();
    {
        let mut rng = world.resource_mut::<SimRng>().expect("rng");
        for _ in 0..3 {
            let pos = FxVec2::new(
                rng.0.next_fx_range(-span, span),
                rng.0.next_fx_range(-span, span),
            );
            let vel = FxVec2::new(
                rng.0.next_fx_range(-vmax, vmax),
                rng.0.next_fx_range(-vmax, vmax),
            );
            let ttl = 30 + rng.0.next_below(120);
            batch.push((pos, vel, ttl));
        }
    }
    for (pos, vel, ttl) in batch {
        world.spawn((Pos(pos), Vel(vel), Ttl(ttl)));
    }
}

// ---------- 해시 ----------

struct Hasher(u64);

impl Hasher {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn write_u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }

    fn write_fx(&mut self, v: Fx) {
        self.write_u64(v.to_raw().cast_unsigned());
    }
}

fn run_sim(ticks: u64) -> u64 {
    let mut world = World::new();
    world.insert_resource(SimRng(Pcg32::new(0xDEAD_BEEF, 42)));
    world.insert_resource(Bounds(FxRect::new(
        FxVec2::from_int(-50, -50),
        FxVec2::from_int(50, 50),
    )));
    world.insert_resource(Tick(0));
    world.register_event::<Bounce>();

    let mut schedule = Schedule::new();
    schedule
        .add_system(Stage::FixedUpdate, "spawner", spawner)
        .add_system(Stage::FixedUpdate, "movement", movement)
        .add_system(Stage::FixedUpdate, "on_bounce", on_bounce)
        .add_system(Stage::FixedUpdate, "decay", decay);

    for t in 0..ticks {
        world.resource_mut::<Tick>().expect("Tick").0 = t;
        schedule.run_stage(Stage::FixedUpdate, &mut world);
        world.update_events();
    }

    // 상태 해시: dense 순서의 (엔티티, Pos, Vel) + Ttl + 카운트 + RNG 상태
    let mut h = Hasher::new();
    world.for_each::<(&Pos, &Vel)>(|e, (pos, vel)| {
        h.write_u64(e.to_bits());
        h.write_fx(pos.0.x);
        h.write_fx(pos.0.y);
        h.write_fx(vel.0.x);
        h.write_fx(vel.0.y);
    });
    world.for_each::<(&Ttl,)>(|e, (ttl,)| {
        h.write_u64(e.to_bits());
        h.write_u64(u64::from(ttl.0));
    });
    h.write_u64(world.entity_count() as u64);
    h.write_u64(u64::from(
        world.resource_mut::<SimRng>().expect("rng").0.next_u32(),
    ));
    h.0
}

/// 이 머신(macOS arm64)에서 생성된 골든 해시. 모든 플랫폼에서 동일해야 한다.
const GOLDEN: u64 = 0x88ab_ed9d_6175_0d1f;

#[test]
fn six_hundred_ticks_match_golden() {
    let actual = run_sim(600);
    assert_eq!(
        actual, GOLDEN,
        "결정론 해시 불일치! actual = {actual:#018x} — ECS/수학 동작이 변했거나 플랫폼 간 불일치다",
    );
}

#[test]
fn same_seed_twice_same_hash() {
    assert_eq!(run_sim(300), run_sim(300), "같은 시드는 같은 상태여야 한다");
}
