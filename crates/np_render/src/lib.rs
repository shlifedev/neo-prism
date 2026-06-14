//! # np_render — 렌더 프레임 데이터와 스프라이트 배칭
//!
//! 이 크레이트의 책임: ECS와 무관한 렌더 입력 데이터([`FrameData`])를 정의하고,
//! 월드 좌표 스프라이트를 GPU가 소비할 수 있는 배치로 변환한다.
//!
//! 절대 규칙: ECS를 의존하지 않는다. 시뮬레이션의 `Fx`에서 렌더 `f32`로 넘어오는
//! 변환은 호출자(np_app의 Extract 단계)가 수행한다.

use np_gpu::{
    GpuBlendMode, GpuRenderStats, GpuSpriteBatch, GpuSpriteBatchKey, GpuSpriteFrame,
    GpuSpriteInstance,
};

/// 선형 RGBA 색상.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    /// 빨강.
    pub r: f32,
    /// 초록.
    pub g: f32,
    /// 파랑.
    pub b: f32,
    /// 알파.
    pub a: f32,
}

impl Color {
    /// 흰색.
    pub const WHITE: Self = Self::rgba(1.0, 1.0, 1.0, 1.0);
    /// 검정.
    pub const BLACK: Self = Self::rgba(0.0, 0.0, 0.0, 1.0);

    /// 새 RGBA 색을 만든다.
    #[must_use]
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

/// 렌더러 내부 텍스처 슬롯. 0은 기본 흰색 텍스처다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextureId(pub u32);

impl TextureId {
    /// 색상만 쓰는 기본 흰색 텍스처 슬롯.
    pub const WHITE: Self = Self(0);
}

/// 스프라이트 블렌딩 모드.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BlendMode {
    /// 알파 블렌딩.
    #[default]
    Alpha,
    /// 불투명 렌더링.
    Opaque,
}

impl BlendMode {
    fn to_gpu(self) -> GpuBlendMode {
        match self {
            Self::Alpha => GpuBlendMode::Alpha,
            Self::Opaque => GpuBlendMode::Opaque,
        }
    }
}

/// 텍스처 아틀라스 내 UV 사각형.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtlasRect {
    /// 왼쪽 U 좌표.
    pub u0: f32,
    /// 아래쪽 V 좌표.
    pub v0: f32,
    /// 오른쪽 U 좌표.
    pub u1: f32,
    /// 위쪽 V 좌표.
    pub v1: f32,
}

impl AtlasRect {
    /// 전체 텍스처.
    pub const FULL: Self = Self::new(0.0, 0.0, 1.0, 1.0);

    /// 새 UV 사각형.
    #[must_use]
    pub const fn new(u0: f32, v0: f32, u1: f32, v1: f32) -> Self {
        Self { u0, v0, u1, v1 }
    }
}

impl Default for AtlasRect {
    fn default() -> Self {
        Self::FULL
    }
}

/// 렌더 배칭 통계.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RenderStats {
    /// 스프라이트 수.
    pub sprite_count: u32,
    /// 배치 수.
    pub batch_count: u32,
    /// 드로콜 수.
    pub draw_calls: u32,
}

impl From<GpuRenderStats> for RenderStats {
    fn from(stats: GpuRenderStats) -> Self {
        Self {
            sprite_count: stats.sprite_count,
            batch_count: stats.batch_count,
            draw_calls: stats.draw_calls,
        }
    }
}

/// 2D 카메라. 월드 Y-up, 단위는 미터다.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera2D {
    /// 화면 중심의 월드 X 좌표.
    pub center_x: f32,
    /// 화면 중심의 월드 Y 좌표.
    pub center_y: f32,
    /// 월드 1단위가 차지하는 픽셀 수.
    pub pixels_per_unit: f32,
}

impl Default for Camera2D {
    fn default() -> Self {
        Self {
            center_x: 0.0,
            center_y: 0.0,
            pixels_per_unit: 64.0,
        }
    }
}

/// 축 정렬 2D 스프라이트.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprite {
    /// 중심 X 좌표(월드 단위).
    pub x: f32,
    /// 중심 Y 좌표(월드 단위).
    pub y: f32,
    /// 너비(월드 단위).
    pub width: f32,
    /// 높이(월드 단위).
    pub height: f32,
    /// 색상.
    pub color: Color,
    /// 낮을수록 먼저 그려지는 레이어.
    pub layer: i16,
    /// 텍스처 슬롯.
    pub texture: TextureId,
    /// 텍스처 내 UV 사각형.
    pub uv: AtlasRect,
    /// 블렌딩 모드.
    pub blend: BlendMode,
}

impl Sprite {
    /// 새 스프라이트를 만든다.
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32, color: Color) -> Self {
        Self {
            x,
            y,
            width,
            height,
            color,
            layer: 0,
            texture: TextureId::WHITE,
            uv: AtlasRect::FULL,
            blend: BlendMode::Alpha,
        }
    }

    /// 레이어를 설정한 복사본을 반환한다.
    #[must_use]
    pub const fn with_layer(mut self, layer: i16) -> Self {
        self.layer = layer;
        self
    }

    /// 텍스처 슬롯을 설정한 복사본을 반환한다.
    #[must_use]
    pub const fn with_texture(mut self, texture: TextureId) -> Self {
        self.texture = texture;
        self
    }

    /// UV 사각형을 설정한 복사본을 반환한다.
    #[must_use]
    pub const fn with_uv(mut self, uv: AtlasRect) -> Self {
        self.uv = uv;
        self
    }

    /// 블렌딩 모드를 설정한 복사본을 반환한다.
    #[must_use]
    pub const fn with_blend(mut self, blend: BlendMode) -> Self {
        self.blend = blend;
        self
    }
}

/// 한 프레임을 그리는 데 필요한 ECS-독립 렌더 데이터.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrameData {
    /// 현재 카메라.
    pub camera: Camera2D,
    sprites: Vec<Sprite>,
}

impl FrameData {
    /// 빈 프레임 데이터.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 스프라이트 목록을 비운다. 카메라는 유지한다.
    pub fn clear_sprites(&mut self) {
        self.sprites.clear();
    }

    /// 스프라이트를 추가한다.
    pub fn push_sprite(&mut self, sprite: Sprite) {
        self.sprites.push(sprite);
    }

    /// 현재 스프라이트 목록.
    #[must_use]
    pub fn sprites(&self) -> &[Sprite] {
        &self.sprites
    }

    /// GPU 렌더러가 소비할 인스턴스 배치를 만든다.
    #[must_use]
    pub fn build_gpu_frame(&self, viewport_width: u32, viewport_height: u32) -> GpuSpriteFrame {
        SpriteBatcher::build(self, viewport_width, viewport_height)
    }

    /// 현재 스프라이트 목록의 배칭 통계를 계산한다.
    #[must_use]
    pub fn stats(&self) -> RenderStats {
        SpriteBatcher::stats(self)
    }
}

/// 스프라이트를 단일 인스턴스 배치로 변환하는 빌더.
pub struct SpriteBatcher;

impl SpriteBatcher {
    /// `FrameData`의 스프라이트를 레이어 순서로 정렬해 GPU 인스턴스를 만든다.
    #[must_use]
    pub fn build(frame: &FrameData, viewport_width: u32, viewport_height: u32) -> GpuSpriteFrame {
        let width = viewport_width.max(1) as f32;
        let height = viewport_height.max(1) as f32;
        let half_width = width * 0.5;
        let half_height = height * 0.5;
        let ppu = frame.camera.pixels_per_unit.max(0.000_001);

        let mut ordered = sorted_sprites(frame);

        let mut batches = Vec::new();
        let mut current_key = None;
        let mut current_start = 0_u32;
        let mut instances = Vec::with_capacity(ordered.len());
        for (_, sprite) in ordered.drain(..) {
            let key = batch_key(sprite);
            if current_key.is_some_and(|prev| prev != key) {
                batches.push(GpuSpriteBatch {
                    key: current_key.expect("current batch key"),
                    start: current_start,
                    count: u32::try_from(instances.len()).expect("sprite count overflow")
                        - current_start,
                });
                current_start = u32::try_from(instances.len()).expect("sprite count overflow");
            }
            current_key = Some(key);
            instances.push({
                let center_x = (sprite.x - frame.camera.center_x) * ppu / half_width;
                let center_y = (sprite.y - frame.camera.center_y) * ppu / half_height;
                let half_size_x = sprite.width.abs() * ppu / width;
                let half_size_y = sprite.height.abs() * ppu / height;
                GpuSpriteInstance {
                    center: [center_x, center_y],
                    half_size: [half_size_x, half_size_y],
                    uv_min: [sprite.uv.u0, sprite.uv.v0],
                    uv_max: [sprite.uv.u1, sprite.uv.v1],
                    color: sprite.color.to_array(),
                }
            });
        }
        if let Some(key) = current_key {
            batches.push(GpuSpriteBatch {
                key,
                start: current_start,
                count: u32::try_from(instances.len()).expect("sprite count overflow")
                    - current_start,
            });
        }
        GpuSpriteFrame::from_parts(instances, batches)
    }

    /// 배칭 통계를 계산한다.
    #[must_use]
    pub fn stats(frame: &FrameData) -> RenderStats {
        let mut batch_count = 0_u32;
        let mut current_key = None;
        for (_, sprite) in sorted_sprites(frame) {
            let key = batch_key(sprite);
            if current_key.is_none_or(|prev| prev != key) {
                batch_count += 1;
                current_key = Some(key);
            }
        }
        RenderStats {
            sprite_count: u32::try_from(frame.sprites.len()).expect("sprite count overflow"),
            batch_count,
            draw_calls: batch_count,
        }
    }
}

fn sorted_sprites(frame: &FrameData) -> Vec<(usize, &Sprite)> {
    let mut ordered = frame.sprites.iter().enumerate().collect::<Vec<_>>();
    ordered.sort_by_key(|(index, sprite)| (sprite.layer, *index));
    ordered
}

fn batch_key(sprite: &Sprite) -> GpuSpriteBatchKey {
    GpuSpriteBatchKey {
        texture_id: sprite.texture.0,
        blend_mode: sprite.blend.to_gpu(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_one_instanced_batch() {
        let mut frame = FrameData::new();
        frame.camera = Camera2D {
            center_x: 0.0,
            center_y: 0.0,
            pixels_per_unit: 10.0,
        };
        frame.push_sprite(Sprite::new(0.0, 0.0, 2.0, 4.0, Color::WHITE));
        let gpu = frame.build_gpu_frame(100, 200);
        assert_eq!(gpu.instances().len(), 1);
        assert_eq!(gpu.draw_calls(), 1);
        assert_eq!(gpu.batches().len(), 1);
        assert_eq!(frame.stats().draw_calls, 1);
        assert_eq!(gpu.instances()[0].center, [0.0, 0.0]);
        assert_eq!(gpu.instances()[0].half_size, [0.2, 0.2]);
    }

    #[test]
    fn layer_sort_is_stable_for_equal_layers() {
        let mut frame = FrameData::new();
        frame.push_sprite(Sprite::new(2.0, 0.0, 1.0, 1.0, Color::WHITE).with_layer(1));
        frame.push_sprite(Sprite::new(1.0, 0.0, 1.0, 1.0, Color::BLACK).with_layer(0));
        frame.push_sprite(Sprite::new(3.0, 0.0, 1.0, 1.0, Color::WHITE).with_layer(1));

        let gpu = frame.build_gpu_frame(100, 100);
        let centers = gpu
            .instances()
            .iter()
            .map(|instance| instance.center[0])
            .collect::<Vec<_>>();
        assert_eq!(centers, vec![1.28, 2.56, 3.84]);
    }

    #[test]
    fn thousand_same_key_sprites_are_one_draw_call() {
        let mut frame = FrameData::new();
        for i in 0..1000 {
            frame.push_sprite(Sprite::new(i as f32, 0.0, 1.0, 1.0, Color::WHITE));
        }

        let stats = frame.stats();
        assert_eq!(stats.sprite_count, 1000);
        assert_eq!(stats.batch_count, 1);
        assert_eq!(stats.draw_calls, 1);

        let gpu = frame.build_gpu_frame(100, 100);
        assert_eq!(gpu.stats().sprite_count, 1000);
        assert_eq!(gpu.stats().batch_count, 1);
        assert_eq!(gpu.stats().draw_calls, 1);
    }

    #[test]
    fn texture_changes_split_batches_without_breaking_layer_order() {
        let mut frame = FrameData::new();
        frame.push_sprite(
            Sprite::new(0.0, 0.0, 1.0, 1.0, Color::WHITE)
                .with_layer(1)
                .with_texture(TextureId(1)),
        );
        frame.push_sprite(
            Sprite::new(1.0, 0.0, 1.0, 1.0, Color::WHITE)
                .with_layer(0)
                .with_texture(TextureId(2)),
        );
        frame.push_sprite(
            Sprite::new(2.0, 0.0, 1.0, 1.0, Color::WHITE)
                .with_layer(2)
                .with_texture(TextureId(1)),
        );

        let gpu = frame.build_gpu_frame(100, 100);
        assert_eq!(gpu.stats().sprite_count, 3);
        assert_eq!(gpu.stats().batch_count, 2);
        assert_eq!(gpu.batches()[0].key.texture_id, 2);
        assert_eq!(gpu.batches()[1].key.texture_id, 1);
        assert_eq!(gpu.batches()[1].count, 2);
    }

    #[test]
    fn adjacent_same_texture_across_layers_can_share_batch() {
        let mut frame = FrameData::new();
        frame.push_sprite(
            Sprite::new(0.0, 0.0, 1.0, 1.0, Color::WHITE)
                .with_layer(0)
                .with_texture(TextureId(7)),
        );
        frame.push_sprite(
            Sprite::new(1.0, 0.0, 1.0, 1.0, Color::WHITE)
                .with_layer(1)
                .with_texture(TextureId(7)),
        );

        assert_eq!(frame.stats().draw_calls, 1);
        assert_eq!(frame.build_gpu_frame(100, 100).batches()[0].count, 2);
    }
}
