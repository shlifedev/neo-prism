//! demo_sprites — M4: 10k 스프라이트 인스턴싱 배칭 데모.
//!
//! 스모크 테스트: `NP_EXIT_AFTER_FRAMES=60 cargo run -p demo_sprites`

use np::prelude::*;

const COLS: i32 = 125;
const ROWS: i32 = 80;
const COUNT: i32 = COLS * ROWS;

struct Pos {
    x: f32,
    y: f32,
}

struct Size(f32);
struct Tint(Color);

fn extract_sprites(world: &mut World) {
    let mut sprites = Vec::with_capacity(COUNT as usize);
    world.for_each::<(&Pos, &Size, &Tint)>(|_, (pos, size, tint)| {
        sprites.push(Sprite::new(pos.x, pos.y, size.0, size.0, tint.0));
    });

    let mut frame = world.resource_mut::<FrameData>().expect("FrameData");
    frame.camera = Camera2D {
        center_x: 0.0,
        center_y: 0.0,
        pixels_per_unit: 22.0,
    };
    for sprite in sprites {
        frame.push_sprite(sprite);
    }
}

fn main() -> Result<(), AppError> {
    tracing_subscriber::fmt().init();

    let mut world = World::new();
    for y in 0..ROWS {
        for x in 0..COLS {
            let px = (x - COLS / 2) as f32 * 0.42;
            let py = (y - ROWS / 2) as f32 * 0.42;
            let r = 0.25 + (x % 17) as f32 / 24.0;
            let g = 0.30 + (y % 19) as f32 / 28.0;
            let b = 0.85 - ((x + y) % 13) as f32 / 32.0;
            world.spawn((
                Pos { x: px, y: py },
                Size(0.30),
                Tint(Color::rgba(r.min(1.0), g.min(1.0), b.max(0.15), 0.92)),
            ));
        }
    }

    let mut schedule = Schedule::new();
    schedule.add_system(Stage::Extract, "extract_sprites", extract_sprites);

    let report = run_game(
        GameConfig {
            app: AppConfig {
                window: WindowConfig {
                    title: "neo-prism — demo_sprites (M4 10k)".to_owned(),
                    width: 1280,
                    height: 720,
                },
                clear_color: Rgba::new(0.03, 0.035, 0.045, 1.0),
            },
            fixed: FixedStepConfig::default(),
            replay: ReplayMode::Live,
            shader_hot_reload: Some(ShaderHotReloadConfig::sprite_shader(
                "crates/np_gpu/src/shaders/sprite.wgsl",
            )),
        },
        world,
        schedule,
    )?;

    println!(
        "demo_sprites: frames={} ticks={} sprites={} batches={} draw_calls={}",
        report.frames_rendered,
        report.fixed_ticks,
        report.last_render_stats.sprite_count,
        report.last_render_stats.batch_count,
        report.last_render_stats.draw_calls,
    );
    Ok(())
}
