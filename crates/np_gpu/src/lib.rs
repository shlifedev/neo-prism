//! # np_gpu — GPU 디바이스/서피스 (wgpu 래퍼)
//!
//! 이 크레이트의 책임: GPU 디바이스 초기화, 윈도우 서피스 관리, 프레임 제출,
//! 오프스크린 렌더 + readback (골든 이미지 테스트의 기반).
//!
//! 절대 규칙: wgpu 타입은 public API로 노출하지 않는다. 윈도우는
//! `raw-window-handle` 트레이트로만 받는다.

use std::collections::BTreeMap;

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

const SPRITE_SHADER: &str = include_str!("shaders/sprite.wgsl");

const SPRITE_INSTANCE_STRIDE: wgpu::BufferAddress = 48;

/// 0.0–1.0 범위의 RGBA 색. 렌더 측 타입이므로 부동소수점 사용 가능.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    /// 빨강 (0.0–1.0).
    pub r: f64,
    /// 초록 (0.0–1.0).
    pub g: f64,
    /// 파랑 (0.0–1.0).
    pub b: f64,
    /// 불투명도 (0.0–1.0).
    pub a: f64,
}

impl Rgba {
    /// 새 색을 만든다.
    pub const fn new(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self { r, g, b, a }
    }
}

/// GPU 스프라이트 인스턴스 하나. 좌표는 이미 클립 공간으로 변환되어 있다.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuSpriteInstance {
    /// 중심 위치(NDC, -1..1).
    pub center: [f32; 2],
    /// 반너비/반높이(NDC).
    pub half_size: [f32; 2],
    /// UV 최솟값.
    pub uv_min: [f32; 2],
    /// UV 최댓값.
    pub uv_max: [f32; 2],
    /// 선형 RGBA 색상.
    pub color: [f32; 4],
}

/// RGBA8 스프라이트 텍스처 데이터. `id = 0`은 기본 흰색 텍스처로 예약되어 있다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuSpriteTexture {
    /// 렌더러 내부 텍스처 슬롯.
    pub id: u32,
    /// 픽셀 너비.
    pub width: u32,
    /// 픽셀 높이.
    pub height: u32,
    /// RGBA8 픽셀 데이터, 행 우선, 타이트 패킹.
    pub rgba: Vec<u8>,
}

/// 스프라이트 블렌딩 모드. M4에서는 배치 키와 파이프라인 선택의 일부다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GpuBlendMode {
    /// 알파 블렌딩.
    #[default]
    Alpha,
    /// 불투명 렌더링.
    Opaque,
}

/// GPU 배처가 같은 드로콜로 묶을 수 있는 조건.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GpuSpriteBatchKey {
    /// 렌더러 내부 텍스처 슬롯. 0은 기본 흰색 텍스처 예약 슬롯이다.
    pub texture_id: u32,
    /// 블렌딩 모드.
    pub blend_mode: GpuBlendMode,
}

/// 연속 인스턴스 구간 하나. 같은 배치 키는 한 번의 instanced draw로 제출된다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuSpriteBatch {
    /// 배치 키.
    pub key: GpuSpriteBatchKey,
    /// 인스턴스 배열 시작 인덱스.
    pub start: u32,
    /// 인스턴스 수.
    pub count: u32,
}

/// 렌더 제출 통계.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuRenderStats {
    /// 스프라이트 인스턴스 수.
    pub sprite_count: u32,
    /// 배치 수.
    pub batch_count: u32,
    /// 드로콜 수.
    pub draw_calls: u32,
}

/// GPU가 한 번에 그릴 수 있는 스프라이트 프레임.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GpuSpriteFrame {
    instances: Vec<GpuSpriteInstance>,
    batches: Vec<GpuSpriteBatch>,
}

impl GpuSpriteFrame {
    /// 인스턴스 목록에서 단일 기본 배치 프레임을 만든다.
    #[must_use]
    pub fn from_instances(instances: Vec<GpuSpriteInstance>) -> Self {
        let count = u32::try_from(instances.len()).expect("sprite instance count overflow");
        let batches = if count == 0 {
            Vec::new()
        } else {
            vec![GpuSpriteBatch {
                key: GpuSpriteBatchKey::default(),
                start: 0,
                count,
            }]
        };
        Self { instances, batches }
    }

    /// 인스턴스 목록과 배치 목록에서 프레임을 만든다.
    #[must_use]
    pub fn from_parts(instances: Vec<GpuSpriteInstance>, batches: Vec<GpuSpriteBatch>) -> Self {
        debug_assert!(
            batches.iter().all(|batch| {
                let end = batch.start.saturating_add(batch.count);
                end as usize <= instances.len()
            }),
            "sprite batch range outside instance buffer",
        );
        Self { instances, batches }
    }

    /// 스프라이트 인스턴스 목록.
    #[must_use]
    pub fn instances(&self) -> &[GpuSpriteInstance] {
        &self.instances
    }

    /// 스프라이트 배치 목록.
    #[must_use]
    pub fn batches(&self) -> &[GpuSpriteBatch] {
        &self.batches
    }

    /// 스프라이트가 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// 렌더 통계.
    #[must_use]
    pub fn stats(&self) -> GpuRenderStats {
        GpuRenderStats {
            sprite_count: u32::try_from(self.instances.len()).expect("sprite count overflow"),
            batch_count: u32::try_from(self.batches.len()).expect("batch count overflow"),
            draw_calls: u32::try_from(self.batches.iter().filter(|b| b.count > 0).count())
                .expect("draw call count overflow"),
        }
    }

    /// 제출할 드로콜 수.
    #[must_use]
    pub fn draw_calls(&self) -> u32 {
        self.stats().draw_calls
    }
}

fn to_wgpu_color(color: Rgba) -> wgpu::Color {
    wgpu::Color {
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a,
    }
}

/// GPU 계층 에러.
#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    /// 호환되는 GPU 어댑터를 찾지 못했다.
    #[error("no compatible GPU adapter found: {0}")]
    AdapterNotFound(String),
    /// 디바이스 요청 실패.
    #[error("device request failed: {0}")]
    DeviceRequest(String),
    /// 서피스 생성/구성 실패.
    #[error("surface creation failed: {0}")]
    SurfaceCreation(String),
    /// 프레임 획득 실패.
    #[error("surface frame acquire failed: {0}")]
    SurfaceAcquire(String),
    /// GPU → CPU readback 실패.
    #[error("GPU readback failed: {0}")]
    Readback(String),
    /// 텍스처 업로드 실패.
    #[error("texture upload failed: {0}")]
    Texture(String),
    /// 셰이더 검증/재로드 실패.
    #[error("shader reload failed: {0}")]
    ShaderReload(String),
}

/// GPU 디바이스 컨텍스트. 헤드리스(테스트)와 윈도우 렌더링 모두에 쓰인다.
pub struct GpuContext {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl GpuContext {
    /// 사용 가능한 어댑터로 컨텍스트를 만든다 (윈도우 불필요 — 헤드리스 가능).
    pub fn new() -> Result<Self, GpuError> {
        pollster::block_on(Self::new_async())
    }

    async fn new_async() -> Result<Self, GpuError> {
        // 환경변수(WGPU_BACKEND 등)로 백엔드를 덮어쓸 수 있게 한다 — CI 디버깅용.
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                compatible_surface: None,
                force_fallback_adapter: false,
            })
            .await
            .map_err(|e| GpuError::AdapterNotFound(e.to_string()))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("np_gpu device"),
                ..Default::default()
            })
            .await
            .map_err(|e| GpuError::DeviceRequest(e.to_string()))?;
        let info = adapter.get_info();
        tracing::info!(name = %info.name, backend = ?info.backend, "GPU adapter ready");
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }

    /// 어댑터 이름/백엔드 요약 (로그용).
    pub fn adapter_summary(&self) -> String {
        let info = self.adapter.get_info();
        format!("{} ({:?})", info.name, info.backend)
    }

    /// 스프라이트 WGSL 셰이더 소스를 현재 디바이스에서 검증한다.
    ///
    /// 실패해도 기존 파이프라인 상태는 바꾸지 않는다. 런타임 핫 리로드의 검증
    /// 프리미티브로 사용된다.
    pub fn validate_sprite_shader(&self, wgsl: &str) -> Result<(), GpuError> {
        create_sprite_pipeline_checked(
            &self.device,
            &self.queue,
            wgpu::TextureFormat::Rgba8Unorm,
            wgsl,
        )
        .map(|_| ())
    }

    /// 윈도우 서피스를 만들고 구성한다.
    ///
    /// `window`는 winit 등 어떤 윈도잉 라이브러리든 `raw-window-handle`
    /// 트레이트만 구현하면 된다 (np_platform의 `NpWindow`가 이를 만족).
    pub fn create_surface<W>(
        &self,
        window: W,
        width: u32,
        height: u32,
    ) -> Result<WindowSurface, GpuError>
    where
        W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
    {
        let surface = self
            .instance
            .create_surface(window)
            .map_err(|e| GpuError::SurfaceCreation(e.to_string()))?;
        let caps = surface.get_capabilities(&self.adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| {
                GpuError::SurfaceCreation("surface reports no supported formats".to_owned())
            })?;
        let alpha_mode = caps
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width.max(1),
            height: height.max(1),
            // Fifo(수직동기)는 모든 플랫폼에서 항상 지원된다.
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&self.device, &config);
        Ok(WindowSurface {
            surface,
            config,
            sprite_pipeline: None,
        })
    }

    /// 오프스크린 텍스처를 `color`로 클리어한 뒤 RGBA8 픽셀(타이트 패킹, 행 우선)을
    /// 읽어온다. 헤드리스 렌더 테스트(골든 이미지 비교)의 기반 프리미티브.
    pub fn clear_offscreen(
        &self,
        width: u32,
        height: u32,
        color: Rgba,
    ) -> Result<Vec<u8>, GpuError> {
        const BYTES_PER_PIXEL: u32 = 4;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("np_gpu offscreen target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // 비-sRGB 포맷: 클리어 색이 그대로 저장되어 픽셀 검증이 단순해진다.
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        // wgpu 요구사항: 텍스처→버퍼 복사의 bytes_per_row는 256 배수.
        let unpadded_bytes_per_row = width * BYTES_PER_PIXEL;
        let padded_bytes_per_row = unpadded_bytes_per_row
            .div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("np_gpu readback buffer"),
            size: u64::from(padded_bytes_per_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("np_gpu clear_offscreen"),
            });
        record_clear_pass(&mut encoder, &view, color);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| GpuError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|_| GpuError::Readback("map_async callback dropped".to_owned()))?
            .map_err(|e| GpuError::Readback(e.to_string()))?;

        let mapped = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity(unpadded_bytes_per_row as usize * height as usize);
        for row in mapped.chunks(padded_bytes_per_row as usize) {
            pixels.extend_from_slice(&row[..unpadded_bytes_per_row as usize]);
        }
        drop(mapped);
        readback.unmap();
        Ok(pixels)
    }

    /// 오프스크린 타겟을 클리어한 뒤 스프라이트 프레임을 그리고 RGBA8 픽셀을 읽어온다.
    pub fn render_sprites_offscreen(
        &self,
        width: u32,
        height: u32,
        clear_color: Rgba,
        frame: &GpuSpriteFrame,
    ) -> Result<Vec<u8>, GpuError> {
        self.render_sprites_offscreen_with_textures(width, height, clear_color, frame, &[])
    }

    /// 오프스크린 타겟을 클리어한 뒤 명시 텍스처를 바인딩해 스프라이트 프레임을 그린다.
    pub fn render_sprites_offscreen_with_textures(
        &self,
        width: u32,
        height: u32,
        clear_color: Rgba,
        frame: &GpuSpriteFrame,
        textures: &[GpuSpriteTexture],
    ) -> Result<Vec<u8>, GpuError> {
        const BYTES_PER_PIXEL: u32 = 4;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("np_gpu offscreen sprite target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut pipeline =
            create_sprite_pipeline(&self.device, &self.queue, wgpu::TextureFormat::Rgba8Unorm);
        for texture in textures {
            pipeline.set_texture(&self.device, &self.queue, texture)?;
        }
        let instance_buffer = create_sprite_instance_buffer(&self.device, frame);

        let unpadded_bytes_per_row = width * BYTES_PER_PIXEL;
        let padded_bytes_per_row = unpadded_bytes_per_row
            .div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("np_gpu sprite readback buffer"),
            size: u64::from(padded_bytes_per_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("np_gpu render_sprites_offscreen"),
            });
        record_sprite_pass(
            &mut encoder,
            &view,
            clear_color,
            frame,
            &pipeline,
            &instance_buffer,
        );
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);

        read_pixels(
            &self.device,
            &readback,
            padded_bytes_per_row,
            unpadded_bytes_per_row,
            height,
        )
    }
}

/// 윈도우에 연결된 프레젠테이션 서피스.
pub struct WindowSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    sprite_pipeline: Option<SpritePipeline>,
}

impl WindowSurface {
    /// 현재 서피스 크기(물리 픽셀).
    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// 윈도우 리사이즈에 맞춰 서피스를 재구성한다 (0 크기는 무시 — 최소화 등).
    pub fn resize(&mut self, gpu: &GpuContext, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&gpu.device, &self.config);
    }

    /// 스프라이트 셰이더를 새 WGSL 소스로 교체한다.
    ///
    /// 새 소스가 검증에 실패하면 기존 파이프라인은 유지된다.
    pub fn reload_sprite_shader(&mut self, gpu: &GpuContext, wgsl: &str) -> Result<(), GpuError> {
        let pipeline =
            create_sprite_pipeline_checked(&gpu.device, &gpu.queue, self.config.format, wgsl)?;
        self.sprite_pipeline = Some(pipeline);
        Ok(())
    }

    /// 스프라이트 텍스처 슬롯을 업로드하거나 교체한다.
    pub fn set_sprite_texture(
        &mut self,
        gpu: &GpuContext,
        texture: &GpuSpriteTexture,
    ) -> Result<(), GpuError> {
        let pipeline = self.sprite_pipeline.get_or_insert_with(|| {
            SpritePipeline::new(&gpu.device, &gpu.queue, self.config.format)
        });
        pipeline.set_texture(&gpu.device, &gpu.queue, texture)
    }

    /// 현재 프레임을 `color`로 클리어하고 화면에 표시한다.
    ///
    /// 일시적으로 프레임을 얻을 수 없는 상태(타임아웃, 윈도우 가려짐)는 에러가 아니라
    /// 해당 프레임을 건너뛰는 것으로 처리한다.
    pub fn clear_frame(&mut self, gpu: &GpuContext, color: Rgba) -> Result<(), GpuError> {
        use wgpu::CurrentSurfaceTexture as Cst;
        let frame = match self.surface.get_current_texture() {
            Cst::Success(frame) | Cst::Suboptimal(frame) => frame,
            // 일시적 상태 — 이번 프레임은 건너뛴다.
            Cst::Timeout | Cst::Occluded => return Ok(()),
            // 리사이즈 직후 흔히 발생 — 재구성 후 1회 재시도.
            Cst::Outdated | Cst::Lost => {
                self.surface.configure(&gpu.device, &self.config);
                match self.surface.get_current_texture() {
                    Cst::Success(frame) | Cst::Suboptimal(frame) => frame,
                    _ => {
                        return Err(GpuError::SurfaceAcquire(
                            "surface unavailable after reconfigure".to_owned(),
                        ));
                    }
                }
            }
            Cst::Validation => {
                return Err(GpuError::SurfaceAcquire(
                    "validation error during frame acquire".to_owned(),
                ));
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("np_gpu clear_frame"),
            });
        record_clear_pass(&mut encoder, &view, color);
        gpu.queue.submit([encoder.finish()]);
        frame.present();
        Ok(())
    }

    /// 현재 프레임을 클리어한 뒤 스프라이트 프레임을 화면에 표시한다.
    pub fn render_sprites(
        &mut self,
        gpu: &GpuContext,
        clear_color: Rgba,
        sprite_frame: &GpuSpriteFrame,
    ) -> Result<(), GpuError> {
        use wgpu::CurrentSurfaceTexture as Cst;
        let frame = match self.surface.get_current_texture() {
            Cst::Success(frame) | Cst::Suboptimal(frame) => frame,
            Cst::Timeout | Cst::Occluded => return Ok(()),
            Cst::Outdated | Cst::Lost => {
                self.surface.configure(&gpu.device, &self.config);
                match self.surface.get_current_texture() {
                    Cst::Success(frame) | Cst::Suboptimal(frame) => frame,
                    _ => {
                        return Err(GpuError::SurfaceAcquire(
                            "surface unavailable after reconfigure".to_owned(),
                        ));
                    }
                }
            }
            Cst::Validation => {
                return Err(GpuError::SurfaceAcquire(
                    "validation error during frame acquire".to_owned(),
                ));
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let pipeline = self.sprite_pipeline.get_or_insert_with(|| {
            SpritePipeline::new(&gpu.device, &gpu.queue, self.config.format)
        });
        let instance_buffer = create_sprite_instance_buffer(&gpu.device, sprite_frame);

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("np_gpu render_sprites"),
            });
        record_sprite_pass(
            &mut encoder,
            &view,
            clear_color,
            sprite_frame,
            pipeline,
            &instance_buffer,
        );
        gpu.queue.submit([encoder.finish()]);
        frame.present();
        Ok(())
    }
}

/// 클리어 전용 렌더 패스를 인코더에 기록한다.
fn record_clear_pass(encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, color: Rgba) {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("np_gpu clear pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(to_wgpu_color(color)),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
}

struct SpritePipeline {
    pipeline: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    textures: BTreeMap<u32, SpriteTexture>,
    default_texture: SpriteTexture,
}

impl SpritePipeline {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        create_sprite_pipeline(device, queue, format)
    }

    fn texture(&self, id: u32) -> &SpriteTexture {
        self.textures.get(&id).unwrap_or(&self.default_texture)
    }

    fn set_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture: &GpuSpriteTexture,
    ) -> Result<(), GpuError> {
        if texture.id == 0 {
            return Err(GpuError::Texture(
                "texture id 0 is reserved for the default white texture".to_owned(),
            ));
        }
        let texture = SpriteTexture::new(device, queue, &self.texture_layout, texture)?;
        self.textures.insert(texture.id, texture);
        Ok(())
    }
}

struct SpriteTexture {
    id: u32,
    _texture: wgpu::Texture,
    _view: wgpu::TextureView,
    _sampler: wgpu::Sampler,
    bind_group: wgpu::BindGroup,
}

impl SpriteTexture {
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        data: &GpuSpriteTexture,
    ) -> Result<Self, GpuError> {
        validate_texture_data(data)?;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("np_gpu sprite texture"),
            size: wgpu::Extent3d {
                width: data.width,
                height: data.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &data.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(data.width * 4),
                rows_per_image: Some(data.height),
            },
            wgpu::Extent3d {
                width: data.width,
                height: data.height,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("np_gpu sprite sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("np_gpu sprite texture bind group"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Ok(Self {
            id: data.id,
            _texture: texture,
            _view: view,
            _sampler: sampler,
            bind_group,
        })
    }
}

fn validate_texture_data(data: &GpuSpriteTexture) -> Result<(), GpuError> {
    if data.width == 0 || data.height == 0 {
        return Err(GpuError::Texture(
            "texture dimensions must be non-zero".to_owned(),
        ));
    }
    let expected = data.width as usize * data.height as usize * 4;
    if data.rgba.len() != expected {
        return Err(GpuError::Texture(format!(
            "texture {} byte length {}, expected {}",
            data.id,
            data.rgba.len(),
            expected,
        )));
    }
    Ok(())
}

fn create_sprite_pipeline(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
) -> SpritePipeline {
    create_sprite_pipeline_unchecked(device, queue, format, SPRITE_SHADER)
}

fn create_sprite_pipeline_checked(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    wgsl: &str,
) -> Result<SpritePipeline, GpuError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let pipeline = create_sprite_pipeline_unchecked(device, queue, format, wgsl);
    match pollster::block_on(error_scope.pop()) {
        Some(err) => Err(GpuError::ShaderReload(err.to_string())),
        None => Ok(pipeline),
    }
}

fn create_sprite_pipeline_unchecked(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    wgsl: &str,
) -> SpritePipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("np_gpu sprite shader"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("np_gpu sprite texture bind group layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("np_gpu sprite pipeline layout"),
        bind_group_layouts: &[Some(&texture_layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("np_gpu sprite pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: SPRITE_INSTANCE_STRIDE,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &[
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x2,
                        offset: 0,
                        shader_location: 0,
                    },
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x2,
                        offset: 8,
                        shader_location: 1,
                    },
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 32,
                        shader_location: 2,
                    },
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x2,
                        offset: 16,
                        shader_location: 3,
                    },
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x2,
                        offset: 24,
                        shader_location: 4,
                    },
                ],
            }],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    let default_texture = SpriteTexture::new(
        device,
        queue,
        &texture_layout,
        &GpuSpriteTexture {
            id: 0,
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
        },
    )
    .expect("default sprite texture must be valid");
    SpritePipeline {
        pipeline,
        texture_layout,
        textures: BTreeMap::new(),
        default_texture,
    }
}

fn create_sprite_instance_buffer(device: &wgpu::Device, frame: &GpuSpriteFrame) -> wgpu::Buffer {
    let bytes = encode_sprite_instances(frame.instances());
    device
        .create_buffer(&wgpu::BufferDescriptor {
            label: Some("np_gpu sprite instances"),
            size: bytes.len().max(SPRITE_INSTANCE_STRIDE as usize) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: true,
        })
        .tap_mapped_write(&bytes)
}

trait TapMappedWrite {
    fn tap_mapped_write(self, bytes: &[u8]) -> Self;
}

impl TapMappedWrite for wgpu::Buffer {
    fn tap_mapped_write(self, bytes: &[u8]) -> Self {
        if !bytes.is_empty() {
            let mut view = self.slice(..).get_mapped_range_mut();
            view.slice(0..bytes.len()).copy_from_slice(bytes);
            drop(view);
        }
        self.unmap();
        self
    }
}

fn encode_sprite_instances(instances: &[GpuSpriteInstance]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(instances.len() * SPRITE_INSTANCE_STRIDE as usize);
    for instance in instances {
        push_f32(&mut bytes, instance.center[0]);
        push_f32(&mut bytes, instance.center[1]);
        push_f32(&mut bytes, instance.half_size[0]);
        push_f32(&mut bytes, instance.half_size[1]);
        push_f32(&mut bytes, instance.uv_min[0]);
        push_f32(&mut bytes, instance.uv_min[1]);
        push_f32(&mut bytes, instance.uv_max[0]);
        push_f32(&mut bytes, instance.uv_max[1]);
        for channel in instance.color {
            push_f32(&mut bytes, channel);
        }
    }
    bytes
}

fn push_f32(bytes: &mut Vec<u8>, value: f32) {
    bytes.extend_from_slice(&value.to_ne_bytes());
}

fn record_sprite_pass(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    clear_color: Rgba,
    frame: &GpuSpriteFrame,
    pipeline: &SpritePipeline,
    instance_buffer: &wgpu::Buffer,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("np_gpu sprite pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(to_wgpu_color(clear_color)),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    if !frame.is_empty() {
        pass.set_pipeline(&pipeline.pipeline);
        for batch in frame.batches() {
            if batch.count == 0 {
                continue;
            }
            pass.set_bind_group(0, &pipeline.texture(batch.key.texture_id).bind_group, &[]);
            let start = u64::from(batch.start) * SPRITE_INSTANCE_STRIDE;
            let end = start + u64::from(batch.count) * SPRITE_INSTANCE_STRIDE;
            pass.set_vertex_buffer(0, instance_buffer.slice(start..end));
            pass.draw(0..6, 0..batch.count);
        }
    }
}

fn read_pixels(
    device: &wgpu::Device,
    readback: &wgpu::Buffer,
    padded_bytes_per_row: u32,
    unpadded_bytes_per_row: u32,
    height: u32,
) -> Result<Vec<u8>, GpuError> {
    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| GpuError::Readback(e.to_string()))?;
    rx.recv()
        .map_err(|_| GpuError::Readback("map_async callback dropped".to_owned()))?
        .map_err(|e| GpuError::Readback(e.to_string()))?;

    let mapped = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity(unpadded_bytes_per_row as usize * height as usize);
    for row in mapped.chunks(padded_bytes_per_row as usize) {
        pixels.extend_from_slice(&row[..unpadded_bytes_per_row as usize]);
    }
    drop(mapped);
    readback.unmap();
    Ok(pixels)
}
