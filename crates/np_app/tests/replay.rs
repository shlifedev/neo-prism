//! M3 리플레이 검증 — 같은 TickInput 기록을 재생하면 시뮬레이션 해시가 일치한다.

use np_app::FixedTime;
use np_ecs::{Schedule, Stage, World};
use np_input::{Button, InputState, Replay, ReplayPlayback, ReplayRecorder, TickInput};
use np_math::{Fx, FxVec2};

struct Pos(FxVec2);
struct Vel(FxVec2);

fn steering(world: &mut World) {
    let input = *world.resource::<TickInput>().expect("TickInput");
    let accel = Fx::from_ratio(1, 8);
    world.for_each::<(&mut Vel,)>(|_, (vel,)| {
        vel.0.x += Fx::from_int(input.buttons.axis_x() as i32) * accel;
        vel.0.y += Fx::from_int(input.buttons.axis_y() as i32) * accel;
    });
}

fn movement(world: &mut World) {
    let dt = world.resource::<FixedTime>().expect("FixedTime").dt;
    world.for_each::<(&mut Pos, &Vel)>(|_, (pos, vel)| {
        pos.0 += vel.0 * dt;
    });
}

fn make_world() -> World {
    let mut world = World::new();
    world.insert_resource(FixedTime {
        tick: 0,
        dt: Fx::from_ratio(1, 60),
    });
    world.insert_resource(TickInput::neutral(0));
    world.spawn((Pos(FxVec2::from_int(0, 0)), Vel(FxVec2::from_int(1, 0))));
    world.spawn((
        Pos(FxVec2::from_int(2, -1)),
        Vel(FxVec2::new(Fx::from_ratio(-1, 2), Fx::from_ratio(3, 2))),
    ));
    world
}

fn make_schedule() -> Schedule {
    let mut schedule = Schedule::new();
    schedule.add_system(Stage::FixedUpdate, "steering", steering);
    schedule.add_system(Stage::FixedUpdate, "movement", movement);
    schedule
}

fn scripted_input(tick: u64) -> TickInput {
    let mut state = InputState::new();
    state.set_button(Button::Right, tick < 30);
    state.set_button(Button::Up, tick.is_multiple_of(3));
    state.set_button(Button::Left, (30..45).contains(&tick));
    state.sample(tick)
}

fn record_run(ticks: u64) -> (u64, Replay) {
    let mut world = make_world();
    let mut schedule = make_schedule();
    let mut recorder = ReplayRecorder::new();
    for tick in 0..ticks {
        let input = scripted_input(tick);
        recorder.record(input);
        run_tick(&mut world, &mut schedule, tick, input);
    }
    (hash_world(&world), recorder.into_replay())
}

fn playback_run(ticks: u64, replay: Replay) -> u64 {
    let mut world = make_world();
    let mut schedule = make_schedule();
    let mut playback = ReplayPlayback::new(replay);
    for tick in 0..ticks {
        let input = playback.next_input(tick);
        run_tick(&mut world, &mut schedule, tick, input);
    }
    assert!(playback.is_finished());
    hash_world(&world)
}

fn run_tick(world: &mut World, schedule: &mut Schedule, tick: u64, input: TickInput) {
    world.insert_resource(input);
    world.insert_resource(FixedTime {
        tick,
        dt: Fx::from_ratio(1, 60),
    });
    schedule.run_stage(Stage::FixedUpdate, world);
    world.update_events();
}

struct Hasher(u64);

impl Hasher {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn write_u64(&mut self, value: u64) {
        for b in value.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }

    fn write_fx(&mut self, value: Fx) {
        self.write_u64(value.to_raw().cast_unsigned());
    }
}

fn hash_world(world: &World) -> u64 {
    let mut h = Hasher::new();
    world.for_each::<(&Pos, &Vel)>(|e, (pos, vel)| {
        h.write_u64(e.to_bits());
        h.write_fx(pos.0.x);
        h.write_fx(pos.0.y);
        h.write_fx(vel.0.x);
        h.write_fx(vel.0.y);
    });
    h.write_u64(world.entity_count() as u64);
    h.0
}

#[test]
fn replay_playback_hash_matches_recording() {
    let (record_hash, replay) = record_run(120);
    let replay_hash = playback_run(120, replay.clone());

    assert_eq!(record_hash, replay_hash);
    assert_eq!(replay.len(), 120);
    assert_eq!(replay.stable_hash(), 0xaf6e_b48d_d037_5ed2);
}
