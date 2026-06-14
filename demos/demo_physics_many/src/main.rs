//! demo_physics_many — M7: 1500개 물리 엔티티 스트레스 데모.
//!
//! 스모크 테스트: `NP_EXIT_AFTER_FRAMES=60 cargo run -p demo_physics_many`
//! 성능 확인: `cargo run --release -p demo_physics_many`

use np::prelude::*;

const DYNAMIC_COUNT: u64 = 1_500;
const ADD_BATCH: u64 = 100;
const COLS: u64 = 60;
const BODY_HALF: Fx = Fx::from_ratio(9, 50);
const CAMERA_CENTER_X: f32 = 0.0;
const CAMERA_CENTER_Y: f32 = 7.5;
const CAMERA_PPU: f32 = 26.0;
const ADD_BUTTON_X: f32 = 21.3;
const ADD_BUTTON_Y: f32 = 23.0;
const ADD_BUTTON_W: f32 = 4.8;
const ADD_BUTTON_H: f32 = 1.35;

#[derive(Debug, Clone, Copy)]
struct BodyVisual {
    id: BodyId,
    body_index: usize,
    color: Color,
}

#[derive(Debug, Clone, Copy, Default)]
struct ManyStats {
    contacts: usize,
    cached_contacts: usize,
    pairs: usize,
    ticks: u64,
}

struct SpawnControl {
    next_id: u64,
    rng: Pcg32,
    added: u64,
}

impl Default for SpawnControl {
    fn default() -> Self {
        Self {
            next_id: 20_000,
            rng: Pcg32::new(0x4144_445F_424F_4459, 100),
            added: 0,
        }
    }
}

fn physics_step(world: &mut World) {
    let fixed = *world.resource::<FixedTime>().expect("FixedTime");
    let mut physics = world.resource_mut::<PhysicsWorld>().expect("PhysicsWorld");
    let report = physics
        .step(SolverConfig {
            dt: fixed.dt,
            gravity: FxVec2::new(Fx::ZERO, Fx::from_int(-12)),
            grid_cell_size: Fx::ONE,
            velocity_iterations: 4,
            position_iterations: 1,
            restitution_threshold: Fx::from_ratio(1, 3),
            penetration_slop: Fx::from_ratio(1, 500),
            position_correction_percent: Fx::from_ratio(3, 5),
        })
        .expect("physics step");
    let cached_contacts = physics.warm_start_cache().len();
    drop(physics);
    world.insert_resource(ManyStats {
        contacts: report.contact_count(),
        cached_contacts,
        pairs: report.pairs.len(),
        ticks: fixed.tick,
    });
}

fn add_objects_from_button(world: &mut World) {
    let pointer = *world.resource::<PointerState>().expect("PointerState");
    if !pointer.left_pressed || !add_button_contains(pointer) {
        return;
    }

    let mut additions = Vec::with_capacity(ADD_BATCH as usize);
    {
        let mut control = world.resource_mut::<SpawnControl>().expect("SpawnControl");
        for _ in 0..ADD_BATCH {
            additions.push(next_dynamic_body(&mut control));
        }
        control.added += ADD_BATCH;
    }

    let mut visuals = Vec::with_capacity(additions.len());
    {
        let mut physics = world.resource_mut::<PhysicsWorld>().expect("PhysicsWorld");
        for (body, color) in additions {
            let id = body.id;
            physics.push_body(body).expect("added physics body");
            let body_index = physics.bodies().len() - 1;
            visuals.push(BodyVisual {
                id,
                body_index,
                color,
            });
        }
    }

    for visual in visuals {
        world.spawn((visual,));
    }
}

fn extract_sprites(world: &mut World) {
    let physics = world.resource::<PhysicsWorld>().expect("PhysicsWorld");
    let stats = *world.resource::<ManyStats>().expect("ManyStats");
    let pointer = *world.resource::<PointerState>().expect("PointerState");
    let added = world
        .resource::<SpawnControl>()
        .map(|control| control.added)
        .unwrap_or(0);
    let mut sprites = Vec::with_capacity(physics.bodies().len() + 96);

    for body in physics.bodies() {
        if body.id.0 < 10_000 {
            push_static_sprite(&mut sprites, body);
        }
    }

    let mut visuals = Vec::with_capacity(DYNAMIC_COUNT as usize);
    world.for_each::<(&BodyVisual,)>(|_, (visual,)| {
        visuals.push(*visual);
    });
    for visual in visuals {
        if let Some(body) = physics.body_at(visual.body_index) {
            debug_assert_eq!(body.id, visual.id);
            let bounds = body.shape.aabb();
            let size = bounds.half_extents * Fx::TWO;
            sprites.push(
                Sprite::new(
                    bounds.center.x.to_f32(),
                    bounds.center.y.to_f32(),
                    size.x.to_f32(),
                    size.y.to_f32(),
                    visual.color,
                )
                .with_layer(1),
            );
        }
    }

    push_stat_bars(&mut sprites, stats);
    push_add_button(&mut sprites, pointer, added);

    let mut frame = world.resource_mut::<FrameData>().expect("FrameData");
    frame.camera = Camera2D {
        center_x: CAMERA_CENTER_X,
        center_y: CAMERA_CENTER_Y,
        pixels_per_unit: CAMERA_PPU,
    };
    for sprite in sprites {
        frame.push_sprite(sprite);
    }
}

fn push_add_button(sprites: &mut Vec<Sprite>, pointer: PointerState, added: u64) {
    let hover = add_button_contains(pointer);
    let color = if hover && pointer.left_down {
        Color::rgba(0.25, 0.68, 0.90, 1.0)
    } else if hover {
        Color::rgba(0.34, 0.78, 0.95, 1.0)
    } else {
        Color::rgba(0.20, 0.58, 0.78, 1.0)
    };
    sprites.push(
        Sprite::new(
            ADD_BUTTON_X,
            ADD_BUTTON_Y,
            ADD_BUTTON_W,
            ADD_BUTTON_H,
            color,
        )
        .with_layer(4),
    );
    sprites.push(
        Sprite::new(
            ADD_BUTTON_X,
            ADD_BUTTON_Y,
            ADD_BUTTON_W * 0.46,
            ADD_BUTTON_H * 0.13,
            Color::WHITE,
        )
        .with_layer(5),
    );
    sprites.push(
        Sprite::new(
            ADD_BUTTON_X,
            ADD_BUTTON_Y,
            ADD_BUTTON_H * 0.13,
            ADD_BUTTON_H * 0.55,
            Color::WHITE,
        )
        .with_layer(5),
    );

    let marker_count = (added / ADD_BATCH).min(16);
    for i in 0..marker_count {
        sprites.push(
            Sprite::new(
                ADD_BUTTON_X - 2.0 + i as f32 * 0.25,
                ADD_BUTTON_Y - 0.95,
                0.13,
                0.13,
                Color::rgba(0.85, 0.94, 0.38, 1.0),
            )
            .with_layer(5),
        );
    }
}

fn add_button_contains(pointer: PointerState) -> bool {
    let Some((x, y)) = pointer_world(pointer) else {
        return false;
    };
    (ADD_BUTTON_X - ADD_BUTTON_W * 0.5..=ADD_BUTTON_X + ADD_BUTTON_W * 0.5).contains(&x)
        && (ADD_BUTTON_Y - ADD_BUTTON_H * 0.5..=ADD_BUTTON_Y + ADD_BUTTON_H * 0.5).contains(&y)
}

fn pointer_world(pointer: PointerState) -> Option<(f32, f32)> {
    if pointer.viewport_width == 0 || pointer.viewport_height == 0 {
        return None;
    }
    let half_w = pointer.viewport_width as f32 * 0.5;
    let half_h = pointer.viewport_height as f32 * 0.5;
    let x = CAMERA_CENTER_X + (pointer.x as f32 - half_w) / CAMERA_PPU;
    let y = CAMERA_CENTER_Y - (pointer.y as f32 - half_h) / CAMERA_PPU;
    Some((x, y))
}

fn push_static_sprite(sprites: &mut Vec<Sprite>, body: &RigidBody) {
    let bounds = body.shape.aabb();
    let size = bounds.half_extents * Fx::TWO;
    sprites.push(
        Sprite::new(
            bounds.center.x.to_f32(),
            bounds.center.y.to_f32(),
            size.x.to_f32(),
            size.y.to_f32(),
            Color::rgba(0.22, 0.25, 0.30, 1.0),
        )
        .with_layer(0),
    );
}

fn push_stat_bars(sprites: &mut Vec<Sprite>, stats: ManyStats) {
    push_meter(
        sprites,
        -20.0,
        23.0,
        (stats.pairs / 16).min(80),
        Color::rgba(0.94, 0.55, 0.20, 0.95),
    );
    push_meter(
        sprites,
        -20.0,
        22.25,
        (stats.contacts / 16).min(80),
        Color::rgba(0.26, 0.82, 0.96, 0.95),
    );
    push_meter(
        sprites,
        -20.0,
        21.5,
        (stats.cached_contacts / 16).min(80),
        Color::rgba(0.72, 0.88, 0.30, 0.95),
    );
    push_meter(
        sprites,
        -20.0,
        20.75,
        (usize::try_from(stats.ticks).unwrap_or(0) / 4).min(80),
        Color::rgba(0.74, 0.58, 0.95, 0.95),
    );
}

fn push_meter(sprites: &mut Vec<Sprite>, x: f32, y: f32, count: usize, color: Color) {
    for i in 0..count {
        sprites.push(
            Sprite::new(x + i as f32 * 0.24, y, 0.16, 0.45, color)
                .with_layer(3)
                .with_blend(BlendMode::Alpha),
        );
    }
}

fn main() -> Result<(), AppError> {
    tracing_subscriber::fmt().init();

    let mut ecs = World::new();
    let mut physics = PhysicsWorld::new();
    add_static_arena(&mut physics);
    spawn_dynamic_field(&mut ecs, &mut physics);
    ecs.insert_resource(physics);
    ecs.insert_resource(ManyStats::default());
    ecs.insert_resource(SpawnControl::default());

    let mut schedule = Schedule::new();
    schedule.add_system(
        Stage::Update,
        "add_objects_from_button",
        add_objects_from_button,
    );
    schedule.add_system(Stage::FixedUpdate, "physics_step", physics_step);
    schedule.add_system(Stage::Extract, "extract_sprites", extract_sprites);

    let report = run_game(
        GameConfig {
            app: AppConfig {
                window: WindowConfig {
                    title: "neo-prism — demo_physics_many (1500 bodies)".to_owned(),
                    width: 1440,
                    height: 900,
                },
                clear_color: Rgba::new(0.045, 0.05, 0.058, 1.0),
            },
            fixed: FixedStepConfig {
                tick_hz: 60,
                max_steps_per_frame: 2,
                max_frame_time: std::time::Duration::from_millis(100),
            },
            replay: ReplayMode::Live,
            shader_hot_reload: Some(ShaderHotReloadConfig::sprite_shader(
                "crates/np_gpu/src/shaders/sprite.wgsl",
            )),
        },
        ecs,
        schedule,
    )?;

    println!(
        "demo_physics_many: frames={} ticks={} sprites={} batches={} draw_calls={} dynamic_bodies={}",
        report.frames_rendered,
        report.fixed_ticks,
        report.last_render_stats.sprite_count,
        report.last_render_stats.batch_count,
        report.last_render_stats.draw_calls,
        DYNAMIC_COUNT,
    );
    Ok(())
}

fn add_static_arena(world: &mut PhysicsWorld) {
    let material = Material::new(Fx::from_ratio(1, 10), Fx::from_ratio(4, 5));
    let statics = [
        (
            0_u64,
            FxVec2::new(Fx::ZERO, -Fx::HALF),
            FxVec2::new(Fx::from_int(24), Fx::HALF),
        ),
        (
            1,
            FxVec2::new(Fx::from_int(-24), Fx::from_int(10)),
            FxVec2::new(Fx::HALF, Fx::from_int(12)),
        ),
        (
            2,
            FxVec2::new(Fx::from_int(24), Fx::from_int(10)),
            FxVec2::new(Fx::HALF, Fx::from_int(12)),
        ),
        (
            3,
            FxVec2::new(Fx::from_int(-9), Fx::from_int(5)),
            FxVec2::new(Fx::from_int(3), Fx::from_ratio(1, 5)),
        ),
        (
            4,
            FxVec2::new(Fx::from_int(8), Fx::from_int(9)),
            FxVec2::new(Fx::from_int(4), Fx::from_ratio(1, 5)),
        ),
        (
            5,
            FxVec2::new(Fx::from_int(-2), Fx::from_int(13)),
            FxVec2::new(Fx::from_int(5), Fx::from_ratio(1, 5)),
        ),
    ];
    for (id, center, half) in statics {
        let mut body = RigidBody::static_body(BodyId(id), Aabb::new(center, half).expect("static"));
        body.material = material;
        world.push_body(body).expect("static body");
    }
}

fn spawn_dynamic_field(ecs: &mut World, physics: &mut PhysicsWorld) {
    let mut rng = Pcg32::new(0x5048_5953_4D41_4E59, 1_500);
    let material = Material::new(Fx::from_ratio(1, 20), Fx::from_ratio(3, 5));
    for i in 0..DYNAMIC_COUNT {
        let col = i % COLS;
        let row = i / COLS;
        let jitter_x = rng.next_fx_range(-Fx::from_ratio(1, 12), Fx::from_ratio(1, 12));
        let jitter_y = rng.next_fx_range(-Fx::from_ratio(1, 14), Fx::from_ratio(1, 14));
        let x = Fx::from_int(col as i32) * Fx::from_ratio(4, 5) - Fx::from_int(24) + jitter_x;
        let y = Fx::from_int(3) + Fx::from_int(row as i32) * Fx::from_ratio(7, 10) + jitter_y;
        let id = BodyId(10_000 + i);
        let half = if i.is_multiple_of(5) {
            FxVec2::new(BODY_HALF, Fx::from_ratio(13, 50))
        } else {
            FxVec2::splat(BODY_HALF)
        };
        let mut body = RigidBody::dynamic(
            id,
            Aabb::new(FxVec2::new(x, y), half).expect("dynamic shape"),
            Fx::ONE,
            material,
        )
        .expect("dynamic body");
        body.velocity = FxVec2::new(
            rng.next_fx_range(-Fx::from_ratio(3, 2), Fx::from_ratio(3, 2)),
            rng.next_fx_range(-Fx::HALF, Fx::HALF),
        );
        physics.push_body(body).expect("physics body");
        let body_index = physics.bodies().len() - 1;
        ecs.spawn((BodyVisual {
            id,
            body_index,
            color: dynamic_color(i),
        },));
    }
}

fn next_dynamic_body(control: &mut SpawnControl) -> (RigidBody, Color) {
    let id = BodyId(control.next_id);
    control.next_id += 1;
    let x = control
        .rng
        .next_fx_range(Fx::from_int(-18), Fx::from_int(18));
    let y = control
        .rng
        .next_fx_range(Fx::from_int(20), Fx::from_int(24));
    let half = if id.0.is_multiple_of(4) {
        FxVec2::new(BODY_HALF, Fx::from_ratio(13, 50))
    } else {
        FxVec2::splat(BODY_HALF)
    };
    let mut body = RigidBody::dynamic(
        id,
        Aabb::new(FxVec2::new(x, y), half).expect("added shape"),
        Fx::ONE,
        Material::new(Fx::from_ratio(1, 20), Fx::from_ratio(3, 5)),
    )
    .expect("added dynamic body");
    body.velocity = FxVec2::new(
        control
            .rng
            .next_fx_range(-Fx::from_ratio(3, 2), Fx::from_ratio(3, 2)),
        control
            .rng
            .next_fx_range(-Fx::from_ratio(1, 4), Fx::from_ratio(1, 2)),
    );
    (body, dynamic_color(id.0))
}

fn dynamic_color(index: u64) -> Color {
    let n = index as u32;
    let r = 0.24 + (n.wrapping_mul(47) % 53) as f32 / 100.0;
    let g = 0.36 + (n.wrapping_mul(31) % 49) as f32 / 100.0;
    let b = 0.50 + (n.wrapping_mul(59) % 45) as f32 / 100.0;
    Color::rgba(r.min(0.86), g.min(0.90), b.min(0.94), 0.96)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_fifteen_hundred_ecs_and_physics_entities() {
        let mut ecs = World::new();
        let mut physics = PhysicsWorld::new();
        add_static_arena(&mut physics);
        spawn_dynamic_field(&mut ecs, &mut physics);

        let dynamic_bodies = physics
            .bodies()
            .iter()
            .filter(|body| body.is_dynamic())
            .count();
        assert_eq!(ecs.entity_count() as u64, DYNAMIC_COUNT);
        assert_eq!(dynamic_bodies as u64, DYNAMIC_COUNT);
    }

    #[test]
    fn add_button_click_spawns_batch() {
        let mut ecs = World::new();
        let mut physics = PhysicsWorld::new();
        add_static_arena(&mut physics);
        spawn_dynamic_field(&mut ecs, &mut physics);
        ecs.insert_resource(physics);
        ecs.insert_resource(SpawnControl::default());
        ecs.insert_resource(PointerState {
            x: 1274,
            y: 47,
            viewport_width: 1440,
            viewport_height: 900,
            left_down: true,
            left_pressed: true,
            left_released: false,
        });

        let before = ecs.entity_count();
        add_objects_from_button(&mut ecs);
        let physics = ecs.resource::<PhysicsWorld>().expect("PhysicsWorld");
        let dynamic_bodies = physics
            .bodies()
            .iter()
            .filter(|body| body.is_dynamic())
            .count();
        assert_eq!(ecs.entity_count(), before + ADD_BATCH as usize);
        assert_eq!(dynamic_bodies as u64, DYNAMIC_COUNT + ADD_BATCH);
    }
}
