//! 헤드리스 GPU 테스트 — 윈도우 없이 오프스크린 클리어 → readback 픽셀 검증.
//!
//! CI 매트릭스에서의 어댑터: Linux=lavapipe(소프트웨어 Vulkan), Windows=WARP(DX12),
//! macOS=Metal. 어댑터가 전혀 없으면 실패한다 — CI 셋업이 깨졌다는 뜻이다.

use np_gpu::{GpuContext, Rgba};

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
