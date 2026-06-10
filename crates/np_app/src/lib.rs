//! # np_app — 엔진 실행 루프 (플랫폼 + GPU 배선)
//!
//! 이 크레이트의 책임: np_platform과 np_gpu를 연결해 실행 가능한 앱으로 만든다.
//! M0 범위: 윈도우를 열고 매 프레임 클리어컬러를 그린다.
//! M3에서 고정 타임스텝 시뮬레이션 루프와 Extract(Fx→f32) 단계가 이곳에 들어온다.

use np_gpu::{GpuContext, GpuError, Rgba, WindowSurface};
use np_platform::{
    EventOutcome, NpWindow, PlatformApp, PlatformError, PlatformEvent, WindowConfig,
};

/// 앱 실행 설정.
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// 윈도우 설정.
    pub window: WindowConfig,
    /// 매 프레임 클리어 색.
    pub clear_color: Rgba,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            window: WindowConfig::default(),
            clear_color: Rgba::new(0.10, 0.16, 0.28, 1.0),
        }
    }
}

/// 앱 계층 에러.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// 플랫폼(윈도잉) 에러.
    #[error(transparent)]
    Platform(#[from] PlatformError),
    /// GPU 에러.
    #[error(transparent)]
    Gpu(#[from] GpuError),
}

/// 플랫폼 루프 위에서 GPU 클리어를 수행하는 엔진 앱.
struct EngineApp {
    clear_color: Rgba,
    gpu: Option<GpuContext>,
    surface: Option<WindowSurface>,
    window: Option<NpWindow>,
    frames_rendered: u64,
    exit_after_frames: Option<u64>,
    error: Option<AppError>,
}

impl EngineApp {
    fn init_gpu(&mut self, window: NpWindow) -> Result<(), AppError> {
        let gpu = GpuContext::new()?;
        tracing::info!(adapter = %gpu.adapter_summary(), "GPU initialized");
        let (width, height) = window.inner_size();
        let surface = gpu.create_surface(window.clone(), width, height)?;
        window.request_redraw();
        self.gpu = Some(gpu);
        self.surface = Some(surface);
        self.window = Some(window);
        Ok(())
    }

    fn redraw(&mut self) -> Result<EventOutcome, AppError> {
        let (Some(gpu), Some(surface), Some(window)) = (&self.gpu, &mut self.surface, &self.window)
        else {
            return Ok(EventOutcome::Continue);
        };
        surface.clear_frame(gpu, self.clear_color)?;
        self.frames_rendered += 1;
        if let Some(limit) = self.exit_after_frames
            && self.frames_rendered >= limit
        {
            tracing::info!(
                frames = self.frames_rendered,
                "NP_EXIT_AFTER_FRAMES 도달, 종료"
            );
            return Ok(EventOutcome::Exit);
        }
        // 연속 렌더링: 다음 프레임을 즉시 요청 (M3에서 고정 타임스텝 루프로 대체).
        window.request_redraw();
        Ok(EventOutcome::Continue)
    }
}

impl PlatformApp for EngineApp {
    fn window_ready(&mut self, window: NpWindow) -> EventOutcome {
        match self.init_gpu(window) {
            Ok(()) => EventOutcome::Continue,
            Err(err) => {
                self.error = Some(err);
                EventOutcome::Exit
            }
        }
    }

    fn event(&mut self, event: PlatformEvent) -> EventOutcome {
        match event {
            PlatformEvent::CloseRequested => EventOutcome::Exit,
            PlatformEvent::Resized { width, height } => {
                if let (Some(gpu), Some(surface)) = (&self.gpu, &mut self.surface) {
                    surface.resize(gpu, width, height);
                }
                EventOutcome::Continue
            }
            PlatformEvent::RedrawRequested => match self.redraw() {
                Ok(outcome) => outcome,
                Err(err) => {
                    self.error = Some(err);
                    EventOutcome::Exit
                }
            },
        }
    }
}

/// 윈도우를 열고 매 프레임 클리어컬러를 그리는 엔진 루프를 실행한다.
/// 윈도우가 닫힐 때까지 블록된다.
///
/// 환경변수 `NP_EXIT_AFTER_FRAMES=N`이 설정되면 N프레임 후 자동 종료한다
/// (CI/스모크 테스트용 — 시뮬레이션 코드가 아니므로 환경변수 접근 허용).
pub fn run(config: AppConfig) -> Result<(), AppError> {
    let exit_after_frames = std::env::var("NP_EXIT_AFTER_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok());
    let app = EngineApp {
        clear_color: config.clear_color,
        gpu: None,
        surface: None,
        window: None,
        frames_rendered: 0,
        exit_after_frames,
        error: None,
    };
    let app = np_platform::run(config.window, app)?;
    match app.error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}
