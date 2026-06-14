//! 헤드리스 GPU 테스트 — 윈도우 없이 오프스크린 클리어 → readback 픽셀 검증.
//!
//! CI 매트릭스에서의 어댑터: Linux=lavapipe(소프트웨어 Vulkan), Windows=WARP(DX12),
//! macOS=Metal. 어댑터가 전혀 없으면 실패한다 — CI 셋업이 깨졌다는 뜻이다.

use np_gpu::{
    GpuContext, GpuSpriteBatch, GpuSpriteBatchKey, GpuSpriteFrame, GpuSpriteInstance,
    GpuSpriteTexture, Rgba,
};

/// 골든 이미지 비교와 동일한 허용 오차 (백엔드별 라운딩 차이 흡수).
const TOLERANCE: i16 = 2;

#[test]
fn offscreen_clear_readback_matches_color() {
    let gpu =
        GpuContext::new().expect("GPU 어댑터를 찾지 못함 — CI라면 lavapipe/WARP 셋업을 확인할 것");
    let (width, height) = (64u32, 32u32);
    let pixels = gpu
        .clear_offscreen(width, height, Rgba::new(0.2, 0.4, 0.6, 1.0))
        .expect("offscreen clear + readback");

    assert_eq!(pixels.len(), (width * height * 4) as usize);

    // Rgba8Unorm(비-sRGB)이므로 단순 스케일: round(0.2*255)=51, 102, 153, 255.
    let expected: [u8; 4] = [51, 102, 153, 255];
    for (i, px) in pixels.chunks_exact(4).enumerate() {
        for c in 0..4 {
            let diff = (i16::from(px[c]) - i16::from(expected[c])).abs();
            assert!(
                diff <= TOLERANCE,
                "pixel {i} channel {c}: got {}, expected {} (±{TOLERANCE})",
                px[c],
                expected[c],
            );
        }
    }
}

/// 행 패딩(256 배수 bytes_per_row) 처리 검증 — 너비가 64의 배수가 아닐 때.
#[test]
fn offscreen_clear_handles_row_padding() {
    let gpu =
        GpuContext::new().expect("GPU 어댑터를 찾지 못함 — CI라면 lavapipe/WARP 셋업을 확인할 것");
    let (width, height) = (33u32, 7u32); // 33*4=132 bytes → 256으로 패딩됨
    let pixels = gpu
        .clear_offscreen(width, height, Rgba::new(1.0, 0.0, 0.0, 1.0))
        .expect("offscreen clear + readback");

    assert_eq!(pixels.len(), (width * height * 4) as usize);
    for (i, px) in pixels.chunks_exact(4).enumerate() {
        assert_eq!(px, [255, 0, 0, 255], "pixel {i}");
    }
}

#[test]
fn offscreen_sprite_frame_matches_golden_pixels() {
    let gpu =
        GpuContext::new().expect("GPU 어댑터를 찾지 못함 — CI라면 lavapipe/WARP 셋업을 확인할 것");
    let (width, height) = (16u32, 16u32);
    let frame = GpuSpriteFrame::from_instances(vec![GpuSpriteInstance {
        center: [0.0, 0.0],
        half_size: [0.5, 0.5],
        uv_min: [0.0, 0.0],
        uv_max: [1.0, 1.0],
        color: [1.0, 0.0, 0.0, 1.0],
    }]);

    assert_eq!(frame.draw_calls(), 1);
    assert_eq!(frame.stats().sprite_count, 1);
    assert_eq!(frame.stats().batch_count, 1);
    let pixels = gpu
        .render_sprites_offscreen(width, height, Rgba::new(0.0, 0.0, 0.0, 1.0), &frame)
        .expect("offscreen sprite render + readback");

    assert_eq!(pixels.len(), (width * height * 4) as usize);
    assert_pixel_near(&pixels, width, 8, 8, [255, 0, 0, 255]);
    assert_pixel_near(&pixels, width, 0, 0, [0, 0, 0, 255]);
}

#[test]
fn sprite_frame_stats_count_explicit_batches() {
    let frame = GpuSpriteFrame::from_parts(
        vec![
            GpuSpriteInstance {
                center: [-0.5, 0.0],
                half_size: [0.1, 0.1],
                uv_min: [0.0, 0.0],
                uv_max: [1.0, 1.0],
                color: [1.0, 0.0, 0.0, 1.0],
            },
            GpuSpriteInstance {
                center: [0.5, 0.0],
                half_size: [0.1, 0.1],
                uv_min: [0.0, 0.0],
                uv_max: [1.0, 1.0],
                color: [0.0, 1.0, 0.0, 1.0],
            },
        ],
        vec![
            GpuSpriteBatch {
                key: GpuSpriteBatchKey {
                    texture_id: 1,
                    ..Default::default()
                },
                start: 0,
                count: 1,
            },
            GpuSpriteBatch {
                key: GpuSpriteBatchKey {
                    texture_id: 2,
                    ..Default::default()
                },
                start: 1,
                count: 1,
            },
        ],
    );

    let stats = frame.stats();
    assert_eq!(stats.sprite_count, 2);
    assert_eq!(stats.batch_count, 2);
    assert_eq!(stats.draw_calls, 2);
}

#[test]
fn offscreen_sprite_uses_texture_atlas_uvs() {
    let gpu =
        GpuContext::new().expect("GPU 어댑터를 찾지 못함 — CI라면 lavapipe/WARP 셋업을 확인할 것");
    let texture = GpuSpriteTexture {
        id: 7,
        width: 2,
        height: 1,
        rgba: vec![
            255, 0, 0, 255, // left: red
            0, 0, 255, 255, // right: blue
        ],
    };
    let frame = GpuSpriteFrame::from_parts(
        vec![
            GpuSpriteInstance {
                center: [-0.5, 0.0],
                half_size: [0.25, 0.5],
                uv_min: [0.0, 0.0],
                uv_max: [0.5, 1.0],
                color: [1.0, 1.0, 1.0, 1.0],
            },
            GpuSpriteInstance {
                center: [0.5, 0.0],
                half_size: [0.25, 0.5],
                uv_min: [0.5, 0.0],
                uv_max: [1.0, 1.0],
                color: [1.0, 1.0, 1.0, 1.0],
            },
        ],
        vec![GpuSpriteBatch {
            key: GpuSpriteBatchKey {
                texture_id: 7,
                ..Default::default()
            },
            start: 0,
            count: 2,
        }],
    );

    let pixels = gpu
        .render_sprites_offscreen_with_textures(
            16,
            8,
            Rgba::new(0.0, 0.0, 0.0, 1.0),
            &frame,
            &[texture],
        )
        .expect("offscreen sprite atlas render + readback");
    assert_pixel_near(&pixels, 16, 4, 4, [255, 0, 0, 255]);
    assert_pixel_near(&pixels, 16, 12, 4, [0, 0, 255, 255]);
}

#[test]
fn sprite_shader_validation_reports_invalid_wgsl() {
    let gpu =
        GpuContext::new().expect("GPU 어댑터를 찾지 못함 — CI라면 lavapipe/WARP 셋업을 확인할 것");
    assert!(
        gpu.validate_sprite_shader(include_str!("../src/shaders/sprite.wgsl"))
            .is_ok()
    );
    assert!(gpu.validate_sprite_shader("this is not wgsl").is_err());
}

fn assert_pixel_near(pixels: &[u8], width: u32, x: u32, y: u32, expected: [u8; 4]) {
    let offset = ((y * width + x) * 4) as usize;
    let px = &pixels[offset..offset + 4];
    for c in 0..4 {
        let diff = (i16::from(px[c]) - i16::from(expected[c])).abs();
        assert!(
            diff <= TOLERANCE,
            "pixel ({x}, {y}) channel {c}: got {}, expected {} (±{TOLERANCE})",
            px[c],
            expected[c],
        );
    }
}
