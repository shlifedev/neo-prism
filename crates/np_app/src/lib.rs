//! # np_app — 엔진 실행 루프 (플랫폼 + GPU 배선)
//!
//! 이 크레이트의 책임: np_platform과 np_gpu를 연결해 실행 가능한 앱으로 만든다.
//! M0 범위: 윈도우를 열고 매 프레임 클리어컬러를 그린다.
//! M3에서 고정 타임스텝 시뮬레이션 루프와 Extract(Fx→f32) 단계가 이곳에 들어온다.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use np_ecs::{Schedule, Stage, World};
use np_gpu::{GpuContext, GpuError, Rgba, WindowSurface};
use np_input::{Button, InputState, Replay, ReplayPlayback, ReplayRecorder, TickInput};
use np_math::Fx;
use np_platform::{
    EventOutcome, KeyCode, MouseButton, NpWindow, PlatformApp, PlatformError, PlatformEvent,
    WindowConfig,
};
use np_render::{FrameData, RenderStats};

/// 앱 실행 설정.
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// 윈도우 설정.
    pub window: WindowConfig,
    /// 매 프레임 클리어 색.
    pub clear_color: Rgba,
}

/// 고정 틱 실행 설정.
#[derive(Debug, Clone)]
pub struct FixedStepConfig {
    /// 초당 시뮬레이션 틱 수.
    pub tick_hz: u32,
    /// 프레임 하나에서 밀린 틱을 최대 몇 번까지 따라잡을지.
    pub max_steps_per_frame: u32,
    /// 긴 프레임이 들어왔을 때 누적기에 더할 최대 시간.
    pub max_frame_time: Duration,
}

impl Default for FixedStepConfig {
    fn default() -> Self {
        Self {
            tick_hz: 60,
            max_steps_per_frame: 5,
            max_frame_time: Duration::from_millis(250),
        }
    }
}

impl FixedStepConfig {
    fn sanitized_tick_hz(&self) -> u32 {
        self.tick_hz.max(1)
    }

    fn step_duration(&self) -> Duration {
        Duration::from_nanos(1_000_000_000 / u64::from(self.sanitized_tick_hz()))
    }

    fn fixed_dt(&self) -> Fx {
        Fx::from_ratio(1, i64::from(self.sanitized_tick_hz()))
    }
}

/// 고정 틱 시스템이 읽는 시간 리소스.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedTime {
    /// 현재 틱 번호.
    pub tick: u64,
    /// 고정 틱 간격.
    pub dt: Fx,
}

/// 현재 프레임의 포인터/마우스 입력 상태.
///
/// 이 값은 UI/에디터/데모 입력용이다. 결정론 시뮬레이션 입력은 [`TickInput`]을 사용한다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PointerState {
    /// 커서 X 위치 (물리 픽셀).
    pub x: i32,
    /// 커서 Y 위치 (물리 픽셀).
    pub y: i32,
    /// 현재 뷰포트 너비 (물리 픽셀).
    pub viewport_width: u32,
    /// 현재 뷰포트 높이 (물리 픽셀).
    pub viewport_height: u32,
    /// 왼쪽 마우스 버튼이 현재 눌려 있는가.
    pub left_down: bool,
    /// 왼쪽 마우스 버튼이 이번 프레임에 눌렸는가.
    pub left_pressed: bool,
    /// 왼쪽 마우스 버튼이 이번 프레임에 떼어졌는가.
    pub left_released: bool,
}

impl PointerState {
    /// 빈 포인터 상태.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            x: 0,
            y: 0,
            viewport_width: 0,
            viewport_height: 0,
            left_down: false,
            left_pressed: false,
            left_released: false,
        }
    }

    fn set_viewport(&mut self, width: u32, height: u32) {
        self.viewport_width = width;
        self.viewport_height = height;
    }

    fn set_position(&mut self, x: i32, y: i32) {
        self.x = x;
        self.y = y;
    }

    fn set_left_button(&mut self, pressed: bool) {
        if pressed && !self.left_down {
            self.left_pressed = true;
        }
        if !pressed && self.left_down {
            self.left_released = true;
        }
        self.left_down = pressed;
    }

    fn clear_transitions(&mut self) {
        self.left_pressed = false;
        self.left_released = false;
    }
}

/// WGSL 셰이더 핫 리로드 설정.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderHotReloadConfig {
    /// 감시할 스프라이트 WGSL 파일 경로.
    pub sprite_shader_path: PathBuf,
}

impl ShaderHotReloadConfig {
    /// 스프라이트 WGSL 파일을 감시하는 설정을 만든다.
    #[must_use]
    pub fn sprite_shader(path: impl Into<PathBuf>) -> Self {
        Self {
            sprite_shader_path: path.into(),
        }
    }
}

/// 리플레이 입력 모드.
#[derive(Debug, Clone, Default)]
pub enum ReplayMode {
    /// 현재 입력 상태를 그대로 사용한다.
    #[default]
    Live,
    /// 현재 입력 상태를 사용하면서 틱 입력을 기록한다.
    Record,
    /// 기록된 입력을 재생한다.
    Playback(Replay),
}

/// ECS 게임 실행 설정.
#[derive(Debug, Clone, Default)]
pub struct GameConfig {
    /// 창/GPU 클리어 설정.
    pub app: AppConfig,
    /// 고정 틱 설정.
    pub fixed: FixedStepConfig,
    /// 리플레이 모드.
    pub replay: ReplayMode,
    /// WGSL 셰이더 핫 리로드 설정. None이면 비활성화된다.
    pub shader_hot_reload: Option<ShaderHotReloadConfig>,
}

/// 게임 루프 종료 후 반환되는 실행 요약.
#[derive(Debug, Clone, Default)]
pub struct GameRunReport {
    /// 렌더링한 프레임 수.
    pub frames_rendered: u64,
    /// 실행한 고정 틱 수.
    pub fixed_ticks: u64,
    /// 마지막 렌더 프레임 통계.
    pub last_render_stats: RenderStats,
    /// `ReplayMode::Record`일 때 기록된 리플레이.
    pub replay: Option<Replay>,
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
    /// 셰이더 파일 감시 초기화 실패.
    #[error("shader hot reload failed: {0}")]
    ShaderHotReload(String),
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
            PlatformEvent::Keyboard { .. } => EventOutcome::Continue,
            PlatformEvent::MouseMoved { .. } | PlatformEvent::MouseButton { .. } => {
                EventOutcome::Continue
            }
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

enum ReplayState {
    Live,
    Record(ReplayRecorder),
    Playback(ReplayPlayback),
}

impl ReplayState {
    fn from_mode(mode: ReplayMode) -> Self {
        match mode {
            ReplayMode::Live => Self::Live,
            ReplayMode::Record => Self::Record(ReplayRecorder::new()),
            ReplayMode::Playback(replay) => Self::Playback(ReplayPlayback::new(replay)),
        }
    }

    fn next_input(&mut self, input_state: &InputState, tick: u64) -> TickInput {
        match self {
            Self::Live => input_state.sample(tick),
            Self::Record(recorder) => {
                let input = input_state.sample(tick);
                recorder.record(input);
                input
            }
            Self::Playback(playback) => playback.next_input(tick),
        }
    }

    fn into_replay(self) -> Option<Replay> {
        match self {
            Self::Record(recorder) => Some(recorder.into_replay()),
            Self::Live | Self::Playback(_) => None,
        }
    }
}

/// ECS 월드와 스케줄을 고정 타임스텝 렌더 루프로 실행한다.
///
/// `Startup`은 창/GPU 초기화 직후 1회 실행된다. 이후 매 프레임 `Input`, 0회 이상의
/// `FixedUpdate`, `Update`, `Extract`, `Render` 순서로 스테이지가 실행된다.
/// `Extract` 시스템은 [`FrameData`] 리소스에 렌더할 스프라이트를 채워야 한다.
pub fn run_game(
    config: GameConfig,
    mut world: World,
    schedule: Schedule,
) -> Result<GameRunReport, AppError> {
    let exit_after_frames = std::env::var("NP_EXIT_AFTER_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok());
    ensure_m3_resources(&mut world, config.fixed.fixed_dt());
    let shader_watcher = config
        .shader_hot_reload
        .map(ShaderWatcher::new)
        .transpose()?;
    let app = GameEngineApp {
        clear_color: config.app.clear_color,
        fixed: config.fixed,
        schedule,
        world,
        gpu: None,
        surface: None,
        window: None,
        input_state: InputState::new(),
        held_keys: BTreeSet::new(),
        pointer_state: PointerState::new(),
        replay: ReplayState::from_mode(config.replay),
        accumulator: Duration::ZERO,
        last_frame: None,
        frames_rendered: 0,
        fixed_ticks: 0,
        exit_after_frames,
        shader_watcher,
        error: None,
    };
    let app = np_platform::run(config.app.window, app)?;
    match app.error {
        Some(err) => Err(err),
        None => Ok(app.into_report()),
    }
}

fn ensure_m3_resources(world: &mut World, fixed_dt: Fx) {
    if world.resource::<FixedTime>().is_none() {
        world.insert_resource(FixedTime {
            tick: 0,
            dt: fixed_dt,
        });
    }
    if world.resource::<TickInput>().is_none() {
        world.insert_resource(TickInput::neutral(0));
    }
    if world.resource::<PointerState>().is_none() {
        world.insert_resource(PointerState::new());
    }
    if world.resource::<FrameData>().is_none() {
        world.insert_resource(FrameData::new());
    }
    if world.resource::<RenderStats>().is_none() {
        world.insert_resource(RenderStats::default());
    }
}

struct GameEngineApp {
    clear_color: Rgba,
    fixed: FixedStepConfig,
    schedule: Schedule,
    world: World,
    gpu: Option<GpuContext>,
    surface: Option<WindowSurface>,
    window: Option<NpWindow>,
    input_state: InputState,
    held_keys: BTreeSet<KeyCode>,
    pointer_state: PointerState,
    replay: ReplayState,
    accumulator: Duration,
    last_frame: Option<Instant>,
    frames_rendered: u64,
    fixed_ticks: u64,
    exit_after_frames: Option<u64>,
    shader_watcher: Option<ShaderWatcher>,
    error: Option<AppError>,
}

impl GameEngineApp {
    fn init_gpu(&mut self, window: NpWindow) -> Result<(), AppError> {
        let gpu = GpuContext::new()?;
        tracing::info!(adapter = %gpu.adapter_summary(), "GPU initialized");
        let (width, height) = window.inner_size();
        let surface = gpu.create_surface(window.clone(), width, height)?;
        self.pointer_state.set_viewport(width, height);
        self.world.insert_resource(self.pointer_state);
        self.schedule.run_stage(Stage::Startup, &mut self.world);
        window.request_redraw();
        self.gpu = Some(gpu);
        self.surface = Some(surface);
        self.window = Some(window);
        Ok(())
    }

    fn redraw(&mut self) -> Result<EventOutcome, AppError> {
        let now = Instant::now();
        let delta = self
            .last_frame
            .map(|last| now.saturating_duration_since(last))
            .unwrap_or(Duration::ZERO)
            .min(self.fixed.max_frame_time);
        self.last_frame = Some(now);

        self.world.insert_resource(self.pointer_state);
        self.schedule.run_stage(Stage::Input, &mut self.world);
        self.accumulator += delta;
        self.run_fixed_steps();
        self.schedule.run_stage(Stage::Update, &mut self.world);
        self.prepare_extract_frame();
        self.schedule.run_stage(Stage::Extract, &mut self.world);
        self.schedule.run_stage(Stage::Render, &mut self.world);
        self.process_shader_hot_reload();
        self.render_frame()?;
        self.pointer_state.clear_transitions();
        self.world.insert_resource(self.pointer_state);

        self.frames_rendered += 1;
        if let Some(limit) = self.exit_after_frames
            && self.frames_rendered >= limit
        {
            tracing::info!(
                frames = self.frames_rendered,
                ticks = self.fixed_ticks,
                "NP_EXIT_AFTER_FRAMES 도달, 종료"
            );
            return Ok(EventOutcome::Exit);
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
        Ok(EventOutcome::Continue)
    }

    fn run_fixed_steps(&mut self) {
        let step = self.fixed.step_duration();
        let fixed_dt = self.fixed.fixed_dt();
        let mut steps = 0;
        while self.accumulator >= step && steps < self.fixed.max_steps_per_frame {
            let input = self.replay.next_input(&self.input_state, self.fixed_ticks);
            self.world.insert_resource(input);
            self.world.insert_resource(FixedTime {
                tick: self.fixed_ticks,
                dt: fixed_dt,
            });
            self.schedule.run_stage(Stage::FixedUpdate, &mut self.world);
            self.world.update_events();
            self.fixed_ticks += 1;
            self.accumulator -= step;
            steps += 1;
        }
        if steps == self.fixed.max_steps_per_frame && self.accumulator >= step {
            self.accumulator = Duration::ZERO;
        }
    }

    fn prepare_extract_frame(&mut self) {
        if let Some(mut frame) = self.world.resource_mut::<FrameData>() {
            frame.clear_sprites();
        }
    }

    fn render_frame(&mut self) -> Result<(), AppError> {
        let (Some(gpu), Some(surface)) = (&self.gpu, &mut self.surface) else {
            return Ok(());
        };
        let (width, height) = surface.size();
        let gpu_frame = {
            let frame = self
                .world
                .resource::<FrameData>()
                .expect("FrameData resource");
            frame.build_gpu_frame(width, height)
        };
        self.world
            .insert_resource(RenderStats::from(gpu_frame.stats()));
        surface.render_sprites(gpu, self.clear_color, &gpu_frame)?;
        Ok(())
    }

    fn process_shader_hot_reload(&mut self) {
        let (Some(watcher), Some(gpu), Some(surface)) = (
            &mut self.shader_watcher,
            self.gpu.as_ref(),
            self.surface.as_mut(),
        ) else {
            return;
        };
        if !watcher.take_changed() {
            return;
        }
        match watcher.read_source() {
            Ok(source) => match surface.reload_sprite_shader(gpu, &source) {
                Ok(()) => tracing::info!(
                    path = %watcher.path().display(),
                    "sprite shader hot-reloaded"
                ),
                Err(err) => tracing::warn!(
                    path = %watcher.path().display(),
                    error = %err,
                    "sprite shader reload failed, keeping previous pipeline"
                ),
            },
            Err(err) => tracing::warn!(
                path = %watcher.path().display(),
                error = %err,
                "sprite shader file read failed, keeping previous pipeline"
            ),
        }
    }

    fn key_event(&mut self, key: KeyCode, pressed: bool) {
        if pressed {
            self.held_keys.insert(key);
        } else {
            self.held_keys.remove(&key);
        }
        self.rebuild_input_state();
    }

    fn rebuild_input_state(&mut self) {
        let mut state = InputState::new();
        for key in &self.held_keys {
            if let Some(button) = map_key_to_button(*key) {
                state.set_button(button, true);
            }
        }
        self.input_state = state;
    }

    fn into_report(self) -> GameRunReport {
        GameRunReport {
            frames_rendered: self.frames_rendered,
            fixed_ticks: self.fixed_ticks,
            last_render_stats: self
                .world
                .resource::<RenderStats>()
                .map(|stats| *stats)
                .unwrap_or_default(),
            replay: self.replay.into_replay(),
        }
    }
}

impl PlatformApp for GameEngineApp {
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
                self.pointer_state.set_viewport(width, height);
                EventOutcome::Continue
            }
            PlatformEvent::RedrawRequested => match self.redraw() {
                Ok(outcome) => outcome,
                Err(err) => {
                    self.error = Some(err);
                    EventOutcome::Exit
                }
            },
            PlatformEvent::Keyboard { key, pressed } => {
                self.key_event(key, pressed);
                EventOutcome::Continue
            }
            PlatformEvent::MouseMoved { x, y } => {
                self.pointer_state.set_position(x, y);
                EventOutcome::Continue
            }
            PlatformEvent::MouseButton { button, pressed } => {
                if button == MouseButton::Left {
                    self.pointer_state.set_left_button(pressed);
                }
                EventOutcome::Continue
            }
        }
    }
}

fn map_key_to_button(key: KeyCode) -> Option<Button> {
    match key {
        KeyCode::ArrowLeft | KeyCode::KeyA => Some(Button::Left),
        KeyCode::ArrowRight | KeyCode::KeyD => Some(Button::Right),
        KeyCode::ArrowUp | KeyCode::KeyW => Some(Button::Up),
        KeyCode::ArrowDown | KeyCode::KeyS => Some(Button::Down),
        KeyCode::Space => Some(Button::Action),
        KeyCode::Escape => Some(Button::Cancel),
    }
}

struct ShaderWatcher {
    path: PathBuf,
    _watcher: RecommendedWatcher,
    rx: Receiver<notify::Result<notify::Event>>,
}

impl ShaderWatcher {
    fn new(config: ShaderHotReloadConfig) -> Result<Self, AppError> {
        let path = config.sprite_shader_path;
        let watch_root = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |event| {
            let _ = tx.send(event);
        })
        .map_err(|err| AppError::ShaderHotReload(err.to_string()))?;
        watcher
            .watch(&watch_root, RecursiveMode::NonRecursive)
            .map_err(|err| AppError::ShaderHotReload(err.to_string()))?;
        Ok(Self {
            path,
            _watcher: watcher,
            rx,
        })
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn take_changed(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Ok(event) => {
                    changed |= event.paths.iter().any(|path| self.matches(path));
                }
                Err(err) => tracing::warn!(
                    path = %self.path.display(),
                    error = %err,
                    "shader file watch event failed"
                ),
            }
        }
        changed
    }

    fn matches(&self, event_path: &Path) -> bool {
        if event_path == self.path {
            return true;
        }
        event_path.file_name().is_some()
            && event_path.file_name() == self.path.file_name()
            && event_path.parent().is_none_or(|parent| {
                self.path
                    .parent()
                    .is_none_or(|shader_parent| parent.ends_with(shader_parent))
            })
    }

    fn read_source(&self) -> Result<String, AppError> {
        fs::read_to_string(&self.path).map_err(|err| AppError::ShaderHotReload(err.to_string()))
    }
}
