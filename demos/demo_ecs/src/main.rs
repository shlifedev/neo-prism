//! demo_ecs — M2: 헤드리스 ECS 시뮬레이션 (렌더링 없음, 텍스트 출력).
//!
//! 고정소수점 수학(np_math) + ECS(np_ecs)만으로 공 3개가 상자 안에서 튕기는
//! 결정론적 시뮬레이션을 10틱 돌리고 상태를 출력한다.
//! 같은 머신이든 다른 OS든 출력은 항상 같다.

use np::ecs::{Commands, Schedule, Stage, World};
use np::prelude::*;

/// 위치 (미터).
struct Pos(FxVec2);
/// 속도 (미터/초).
struct Vel(FxVec2);
/// 남은 수명 (틱). 0이 되면 despawn.
struct Ttl(u32);

/// 시뮬레이션 경계.
struct Bounds(FxRect);
/// 고정 틱 간격.
struct FixedDt(Fx);

fn movement(world: &mut World) {
    let dt = world.resource::<FixedDt>().expect("FixedDt").0;
    let bounds = world.resource::<Bounds>().expect("Bounds").0;
    world.for_each::<(&mut Pos, &mut Vel)>(|_, (pos, vel)| {
        pos.0 += vel.0 * dt;
        // 경계에서 반사
        if pos.0.x < bounds.min.x || pos.0.x > bounds.max.x {
            vel.0.x = -vel.0.x;
            pos.0.x = pos.0.x.clamp(bounds.min.x, bounds.max.x);
        }
        if pos.0.y < bounds.min.y || pos.0.y > bounds.max.y {
            vel.0.y = -vel.0.y;
            pos.0.y = pos.0.y.clamp(bounds.min.y, bounds.max.y);
        }
    });
}

fn decay(world: &mut World) {
    let mut cmds = Commands::new();
    world.for_each::<(&mut Ttl,)>(|e, (ttl,)| {
        ttl.0 -= 1;
        if ttl.0 == 0 {
            cmds.despawn(e);
        }
    });
    cmds.apply(world);
}

fn main() {
    let mut world = World::new();
    world.insert_resource(FixedDt(Fx::from_ratio(1, 60)));
    world.insert_resource(Bounds(FxRect::new(
        FxVec2::from_int(0, 0),
        FxVec2::from_int(10, 10),
    )));

    world.spawn((
        Pos(FxVec2::from_int(5, 5)),
        Vel(FxVec2::from_int(60, 30)),
        Ttl(8),
    ));
    world.spawn((Pos(FxVec2::from_int(1, 9)), Vel(FxVec2::from_int(-90, 12))));
    world.spawn((Pos(FxVec2::from_int(9, 1)), Vel(FxVec2::from_int(45, -75))));

    let mut schedule = Schedule::new();
    schedule.add_system(Stage::FixedUpdate, "movement", movement);
    schedule.add_system(Stage::FixedUpdate, "decay", decay);

    println!("demo_ecs — 결정론적 바운싱 시뮬레이션 (10틱, dt=1/60)");
    for tick in 1..=10_u32 {
        schedule.run_stage(Stage::FixedUpdate, &mut world);
        print!("tick {tick:2} | {}마리 |", world.entity_count());
        world.for_each::<(&Pos,)>(|e, (pos,)| {
            print!(" e{}=({}, {})", e.index(), pos.0.x, pos.0.y);
        });
        println!();
    }
}
