//! demo_bounce — M3: 고정 타임스텝 ECS 시뮬레이션 + 스프라이트 렌더.
//!
//! 스모크 테스트: `NP_EXIT_AFTER_FRAMES=60 cargo run -p demo_bounce`

use np::prelude::*;

/// 위치 (미터).
struct Pos(FxVec2);
/// 이전 틱 위치 (렌더 보간용 준비 데이터).
struct PrevPos(FxVec2);
/// 속도 (미터/초).
struct Vel(FxVec2);
/// 스프라이트 반지름에 해당하는 한 변 크기 (미터).
struct Size(Fx);
/// 스프라이트 색.
struct Tint(Color);
/// 시뮬레이션 경계.
struct Bounds(FxRect);

fn movement(world: &mut World) {
    let dt = world.resource::<FixedTime>().expect("FixedTime").dt;
    let bounds = world.resource::<Bounds>().expect("Bounds").0;
    world.for_each::<(&mut Pos, &mut PrevPos, &mut Vel, &Size)>(|_, (pos, prev, vel, size)| {
        prev.0 = pos.0;
        pos.0 += vel.0 * dt;
        let radius = size.0 * Fx::HALF;

        let min_x = bounds.min.x + radius;
        let max_x = bounds.max.x - radius;
        if pos.0.x < min_x || pos.0.x > max_x {
            vel.0.x = -vel.0.x;
            pos.0.x = pos.0.x.clamp(min_x, max_x);
        }

        let min_y = bounds.min.y + radius;
        let max_y = bounds.max.y - radius;
        if pos.0.y < min_y || pos.0.y > max_y {
            vel.0.y = -vel.0.y;
            pos.0.y = pos.0.y.clamp(min_y, max_y);
        }
    });
}

fn player_input(world: &mut World) {
    let input = *world.resource::<TickInput>().expect("TickInput");
    let speed = Fx::from_int(3);
    world.for_each::<(&mut Vel,)>(|_, (vel,)| {
        if input.buttons.contains(Button::Action) {
            vel.0.x += Fx::from_int(input.buttons.axis_x() as i32) * speed;
            vel.0.y += Fx::from_int(input.buttons.axis_y() as i32) * speed;
        }
    });
}

fn extract_sprites(world: &mut World) {
    let mut sprites = Vec::new();
    world.for_each::<(&Pos, &Size, &Tint)>(|_, (pos, size, tint)| {
        sprites.push(Sprite::new(
            pos.0.x.to_f32(),
            pos.0.y.to_f32(),
            size.0.to_f32(),
            size.0.to_f32(),
            tint.0,
        ));
    });

    let mut frame = world.resource_mut::<FrameData>().expect("FrameData");
    frame.camera = Camera2D {
        center_x: 0.0,
        center_y: 0.0,
        pixels_per_unit: 72.0,
    };
    for sprite in sprites {
        frame.push_sprite(sprite);
    }
}

fn main() -> Result<(), AppError> {
    tracing_subscriber::fmt().init();

    let mut world = World::new();
    world.insert_resource(Bounds(FxRect::new(
        FxVec2::from_int(-8, -4),
        FxVec2::from_int(8, 4),
    )));
    spawn_ball(
        &mut world,
        FxVec2::from_int(-5, -2),
        FxVec2::new(Fx::from_ratio(11, 3), Fx::from_ratio(7, 3)),
        Color::rgba(0.95, 0.25, 0.20, 1.0),
    );
    spawn_ball(
        &mut world,
        FxVec2::from_int(3, 1),
        FxVec2::new(Fx::from_ratio(-13, 4), Fx::from_ratio(5, 2)),
        Color::rgba(0.20, 0.75, 0.95, 1.0),
    );
    spawn_ball(
        &mut world,
        FxVec2::from_int(0, 3),
        FxVec2::new(Fx::from_ratio(5, 2), Fx::from_ratio(-17, 5)),
        Color::rgba(0.95, 0.82, 0.22, 1.0),
    );

    let mut schedule = Schedule::new();
    schedule.add_system(Stage::FixedUpdate, "player_input", player_input);
    schedule.add_system(Stage::FixedUpdate, "movement", movement);
    schedule.add_system(Stage::Extract, "extract_sprites", extract_sprites);

    run_game(
        GameConfig {
            app: AppConfig {
                window: WindowConfig {
                    title: "neo-prism — demo_bounce (M3)".to_owned(),
                    width: 1280,
                    height: 720,
                },
                clear_color: Rgba::new(0.05, 0.06, 0.08, 1.0),
            },
            fixed: FixedStepConfig::default(),
            replay: ReplayMode::Live,
            shader_hot_reload: None,
        },
        world,
        schedule,
    )
    .map(|_| ())
}

fn spawn_ball(world: &mut World, pos: FxVec2, vel: FxVec2, tint: Color) {
    world.spawn((Pos(pos), PrevPos(pos), Vel(vel), Size(Fx::ONE), Tint(tint)));
}
