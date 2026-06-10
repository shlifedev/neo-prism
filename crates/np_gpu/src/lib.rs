//! # np_gpu — GPU 디바이스/서피스 (wgpu 래퍼)
//!
//! 이 크레이트의 책임: GPU 디바이스 초기화, 윈도우 서피스 관리, 프레임 제출,
//! 오프스크린 렌더 + readback (골든 이미지 테스트의 기반).
//!
//! 절대 규칙: wgpu 타입은 public API로 노출하지 않는다. 윈도우는
//! `raw-window-handle` 트레이트로만 받는다.

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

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
        Ok(WindowSurface { surface, config })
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
}

/// 윈도우에 연결된 프레젠테이션 서피스.
pub struct WindowSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl WindowSurface {
    /// 윈도우 리사이즈에 맞춰 서피스를 재구성한다 (0 크기는 무시 — 최소화 등).
    pub fn resize(&mut self, gpu: &GpuContext, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&gpu.device, &self.config);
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
