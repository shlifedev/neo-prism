//! demo_physics — M7: 고정소수점 물리 스택 + 스프라이트 렌더.
//!
//! 스모크 테스트: `NP_EXIT_AFTER_FRAMES=60 cargo run -p demo_physics`

use np::prelude::*;

/// 데모 런타임 통계.
#[derive(Debug, Clone, Copy, Default)]
struct DemoStats {
    contacts: usize,
    cached_contacts: usize,
}

fn physics_step(world: &mut World) {
    let fixed = *world.resource::<FixedTime>().expect("FixedTime");
    let mut physics = world.resource_mut::<PhysicsWorld>().expect("PhysicsWorld");
    let report = physics
        .step(SolverConfig {
            dt: fixed.dt,
            gravity: FxVec2::new(Fx::ZERO, Fx::from_int(-10)),
            grid_cell_size: Fx::from_int(4),
            velocity_iterations: 14,
            position_iterations: 8,
            restitution_threshold: Fx::ONE,
            penetration_slop: Fx::from_ratio(1, 1000),
            position_correction_percent: Fx::from_ratio(4, 5),
        })
        .expect("physics step");
    let cached_contacts = physics.warm_start_cache().len();
    drop(physics);
    world.insert_resource(DemoStats {
        contacts: report.contact_count(),
        cached_contacts,
    });
}

fn extract_sprites(world: &mut World) {
    let physics = world.resource::<PhysicsWorld>().expect("PhysicsWorld");
    let stats = *world.resource::<DemoStats>().expect("DemoStats");
    let mut sprites = Vec::new();

    for body in physics.bodies() {
        let bounds = body.shape.aabb();
        let center = bounds.center;
        let size = bounds.half_extents * Fx::TWO;
        let color = if body.id == BodyId(0) {
            Color::rgba(0.24, 0.28, 0.34, 1.0)
        } else {
            box_color(body.id)
        };
        sprites.push(
            Sprite::new(
                center.x.to_f32(),
                center.y.to_f32(),
                size.x.to_f32(),
                size.y.to_f32(),
                color,
            )
            .with_layer(1),
        );
    }

    push_contact_meter(&mut sprites, stats);

    let mut frame = world.resource_mut::<FrameData>().expect("FrameData");
    frame.camera = Camera2D {
        center_x: 0.0,
        center_y: 5.0,
        pixels_per_unit: 54.0,
    };
    for sprite in sprites {
        frame.push_sprite(sprite);
    }
}

fn push_contact_meter(sprites: &mut Vec<Sprite>, stats: DemoStats) {
    let contacts = stats.contacts.min(24);
    for i in 0..contacts {
        sprites.push(
            Sprite::new(
                -10.5 + i as f32 * 0.22,
                11.0,
                0.16,
                0.55,
                Color::rgba(0.98, 0.75, 0.22, 0.95),
            )
            .with_layer(2),
        );
    }
    let cached = stats.cached_contacts.min(24);
    for i in 0..cached {
        sprites.push(
            Sprite::new(
                -10.5 + i as f32 * 0.22,
                10.3,
                0.16,
                0.55,
                Color::rgba(0.24, 0.78, 0.96, 0.95),
            )
            .with_layer(2),
        );
    }
}

fn box_color(id: BodyId) -> Color {
    let n = id.0 as u32;
    let r = 0.38 + (n.wrapping_mul(37) % 47) as f32 / 100.0;
    let g = 0.34 + (n.wrapping_mul(53) % 41) as f32 / 100.0;
    let b = 0.42 + (n.wrapping_mul(29) % 39) as f32 / 100.0;
    Color::rgba(r.min(0.92), g.min(0.86), b.min(0.88), 1.0)
}

fn main() -> Result<(), AppError> {
    tracing_subscriber::fmt().init();

    let mut ecs = World::new();
    ecs.insert_resource(make_physics_world());
    ecs.insert_resource(DemoStats::default());

    let mut schedule = Schedule::new();
    schedule.add_system(Stage::FixedUpdate, "physics_step", physics_step);
    schedule.add_system(Stage::Extract, "extract_sprites", extract_sprites);

    let report = run_game(
        GameConfig {
            app: AppConfig {
                window: WindowConfig {
                    title: "neo-prism — demo_physics (M7 stack)".to_owned(),
                    width: 1280,
                    height: 720,
                },
                clear_color: Rgba::new(0.055, 0.06, 0.07, 1.0),
            },
            fixed: FixedStepConfig::default(),
            replay: ReplayMode::Live,
            shader_hot_reload: Some(ShaderHotReloadConfig::sprite_shader(
                "crates/np_gpu/src/shaders/sprite.wgsl",
            )),
        },
        ecs,
        schedule,
    )?;

    println!(
        "demo_physics: frames={} ticks={} sprites={} batches={} draw_calls={}",
        report.frames_rendered,
        report.fixed_ticks,
        report.last_render_stats.sprite_count,
        report.last_render_stats.batch_count,
        report.last_render_stats.draw_calls,
    );
    Ok(())
}

fn make_physics_world() -> PhysicsWorld {
    let mut world = PhysicsWorld::new();
    world
        .push_body(RigidBody::static_body(
            BodyId(0),
            Aabb::new(
                FxVec2::new(Fx::ZERO, -Fx::HALF),
                FxVec2::new(Fx::from_int(18), Fx::HALF),
            )
            .expect("ground"),
        ))
        .expect("ground body");

    for i in 0..10_u64 {
        let x = if i.is_multiple_of(2) {
            -Fx::from_ratio(1, 8)
        } else {
            Fx::from_ratio(1, 8)
        };
        let y = Fx::from_int(2) + Fx::from_int(i as i32) + Fx::HALF;
        let mut body = RigidBody::dynamic(
            BodyId(i + 1),
            Aabb::new(FxVec2::new(x, y), FxVec2::splat(Fx::HALF)).expect("box"),
            Fx::ONE,
            Material::new(Fx::ZERO, Fx::from_ratio(7, 10)),
        )
        .expect("dynamic body");
        body.velocity.x = if i.is_multiple_of(2) {
            Fx::from_ratio(1, 20)
        } else {
            -Fx::from_ratio(1, 20)
        };
        world.push_body(body).expect("box body");
    }
    world
}
