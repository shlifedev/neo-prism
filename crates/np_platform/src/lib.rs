//! # np_platform — 플랫폼 윈도잉/이벤트 루프 (winit 래퍼)
//!
//! 이 크레이트의 책임: OS 윈도우 생성과 이벤트 루프 구동.
//!
//! 절대 규칙: winit 타입은 public API로 노출하지 않는다. 다른 크레이트와의
//! 윈도우 통화(currency)는 자체 타입과 `raw-window-handle` 트레이트뿐이다.

use std::sync::Arc;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use winit::application::ApplicationHandler;
use winit::event::{MouseButton as WinitMouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode as WinitKeyCode, PhysicalKey};

/// 윈도우 생성 설정.
#[derive(Debug, Clone)]
pub struct WindowConfig {
    /// 타이틀바 문자열.
    pub title: String,
    /// 논리(logical) 픽셀 너비.
    pub width: u32,
    /// 논리(logical) 픽셀 높이.
    pub height: u32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "neo-prism".to_owned(),
            width: 1280,
            height: 720,
        }
    }
}

/// 플랫폼 윈도우 핸들. 내부가 `Arc`라 저렴하게 복제할 수 있다.
///
/// GPU 서피스 생성을 위해 [`HasWindowHandle`]/[`HasDisplayHandle`]을 구현한다 —
/// winit 타입을 노출하지 않고 윈도우를 넘기는 유일한 통로.
#[derive(Clone)]
pub struct NpWindow(Arc<winit::window::Window>);

impl NpWindow {
    /// 현재 물리(physical) 픽셀 크기 `(width, height)`.
    pub fn inner_size(&self) -> (u32, u32) {
        let size = self.0.inner_size();
        (size.width, size.height)
    }

    /// 다음 프레임을 그려달라고 OS에 요청한다.
    pub fn request_redraw(&self) {
        self.0.request_redraw();
    }
}

impl HasWindowHandle for NpWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.0.window_handle()
    }
}

impl HasDisplayHandle for NpWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.0.display_handle()
    }
}

/// 플랫폼 계층이 애플리케이션에 전달하는 이벤트 (M0 최소 집합).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformEvent {
    /// 윈도우 크기 변경.
    Resized {
        /// 새 너비 (물리 픽셀).
        width: u32,
        /// 새 높이 (물리 픽셀).
        height: u32,
    },
    /// 사용자가 윈도우 닫기를 요청했다.
    CloseRequested,
    /// OS가 다시 그리기를 요청했다.
    RedrawRequested,
    /// 키보드 버튼 상태가 바뀌었다.
    Keyboard {
        /// 플랫폼 독립 키 코드.
        key: KeyCode,
        /// 눌림 여부. false면 떼어짐.
        pressed: bool,
    },
    /// 마우스 커서가 이동했다.
    MouseMoved {
        /// 커서 X 위치 (물리 픽셀).
        x: i32,
        /// 커서 Y 위치 (물리 픽셀).
        y: i32,
    },
    /// 마우스 버튼 상태가 바뀌었다.
    MouseButton {
        /// 플랫폼 독립 마우스 버튼.
        button: MouseButton,
        /// 눌림 여부. false면 떼어짐.
        pressed: bool,
    },
}

/// 플랫폼 독립 마우스 버튼.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MouseButton {
    /// 왼쪽 버튼.
    Left,
    /// 오른쪽 버튼.
    Right,
    /// 가운데 버튼.
    Middle,
    /// 기타 버튼.
    Other,
}

/// 플랫폼 독립 키 코드 (M3 최소 입력 집합).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeyCode {
    /// 왼쪽 화살표.
    ArrowLeft,
    /// 오른쪽 화살표.
    ArrowRight,
    /// 위쪽 화살표.
    ArrowUp,
    /// 아래쪽 화살표.
    ArrowDown,
    /// W.
    KeyW,
    /// A.
    KeyA,
    /// S.
    KeyS,
    /// D.
    KeyD,
    /// Space.
    Space,
    /// Escape.
    Escape,
}

/// 이벤트 처리 후 루프를 계속할지 여부.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventOutcome {
    /// 루프 계속.
    Continue,
    /// 루프 종료.
    Exit,
}

/// 플랫폼 루프 위에서 도는 애플리케이션이 구현하는 트레이트.
pub trait PlatformApp {
    /// 윈도우가 생성된 직후 1회 호출된다.
    fn window_ready(&mut self, window: NpWindow) -> EventOutcome;

    /// 플랫폼 이벤트가 도착할 때마다 호출된다.
    fn event(&mut self, event: PlatformEvent) -> EventOutcome;
}

/// 플랫폼 계층 에러.
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    /// 이벤트 루프 생성 또는 구동 실패.
    #[error("event loop error: {0}")]
    EventLoop(String),
    /// 윈도우 생성 실패.
    #[error("window creation failed: {0}")]
    WindowCreation(String),
}

/// winit `ApplicationHandler`와 [`PlatformApp`] 사이의 어댑터.
struct WinitAdapter<A> {
    config: WindowConfig,
    window: Option<NpWindow>,
    app: A,
    error: Option<PlatformError>,
}

impl<A: PlatformApp> ApplicationHandler for WinitAdapter<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // 데스크톱에서 resumed는 시작 시 1회지만, 방어적으로 중복 생성을 막는다.
        if self.window.is_some() {
            return;
        }
        let attrs = winit::window::Window::default_attributes()
            .with_title(self.config.title.clone())
            .with_inner_size(winit::dpi::LogicalSize::new(
                self.config.width,
                self.config.height,
            ));
        match event_loop.create_window(attrs) {
            Ok(window) => {
                let window = NpWindow(Arc::new(window));
                self.window = Some(window.clone());
                if self.app.window_ready(window) == EventOutcome::Exit {
                    event_loop.exit();
                }
            }
            Err(err) => {
                self.error = Some(PlatformError::WindowCreation(err.to_string()));
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let outcome = match event {
            WindowEvent::CloseRequested => self.app.event(PlatformEvent::CloseRequested),
            WindowEvent::Resized(size) => self.app.event(PlatformEvent::Resized {
                width: size.width,
                height: size.height,
            }),
            WindowEvent::RedrawRequested => self.app.event(PlatformEvent::RedrawRequested),
            WindowEvent::KeyboardInput { event, .. } => {
                let Some(key) = map_key(event.physical_key) else {
                    return;
                };
                self.app.event(PlatformEvent::Keyboard {
                    key,
                    pressed: event.state.is_pressed(),
                })
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.app.event(PlatformEvent::MouseMoved {
                    x: position.x.round() as i32,
                    y: position.y.round() as i32,
                })
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.app.event(PlatformEvent::MouseButton {
                    button: map_mouse_button(button),
                    pressed: state.is_pressed(),
                })
            }
            _ => EventOutcome::Continue,
        };
        if outcome == EventOutcome::Exit {
            event_loop.exit();
        }
    }
}

fn map_mouse_button(button: WinitMouseButton) -> MouseButton {
    match button {
        WinitMouseButton::Left => MouseButton::Left,
        WinitMouseButton::Right => MouseButton::Right,
        WinitMouseButton::Middle => MouseButton::Middle,
        WinitMouseButton::Back | WinitMouseButton::Forward | WinitMouseButton::Other(_) => {
            MouseButton::Other
        }
    }
}

fn map_key(key: PhysicalKey) -> Option<KeyCode> {
    match key {
        PhysicalKey::Code(WinitKeyCode::ArrowLeft) => Some(KeyCode::ArrowLeft),
        PhysicalKey::Code(WinitKeyCode::ArrowRight) => Some(KeyCode::ArrowRight),
        PhysicalKey::Code(WinitKeyCode::ArrowUp) => Some(KeyCode::ArrowUp),
        PhysicalKey::Code(WinitKeyCode::ArrowDown) => Some(KeyCode::ArrowDown),
        PhysicalKey::Code(WinitKeyCode::KeyW) => Some(KeyCode::KeyW),
        PhysicalKey::Code(WinitKeyCode::KeyA) => Some(KeyCode::KeyA),
        PhysicalKey::Code(WinitKeyCode::KeyS) => Some(KeyCode::KeyS),
        PhysicalKey::Code(WinitKeyCode::KeyD) => Some(KeyCode::KeyD),
        PhysicalKey::Code(WinitKeyCode::Space) => Some(KeyCode::Space),
        PhysicalKey::Code(WinitKeyCode::Escape) => Some(KeyCode::Escape),
        PhysicalKey::Code(_) | PhysicalKey::Unidentified(_) => None,
    }
}

/// 윈도우를 만들고 OS 이벤트 루프를 구동한다. 루프가 끝날 때까지 블록되며,
/// 종료 후 `app`을 돌려주므로 호출자가 내부 상태(에러 등)를 회수할 수 있다.
pub fn run<A: PlatformApp>(config: WindowConfig, app: A) -> Result<A, PlatformError> {
    let event_loop = EventLoop::new().map_err(|e| PlatformError::EventLoop(e.to_string()))?;
    let mut adapter = WinitAdapter {
        config,
        window: None,
        app,
        error: None,
    };
    event_loop
        .run_app(&mut adapter)
        .map_err(|e| PlatformError::EventLoop(e.to_string()))?;
    match adapter.error {
        Some(err) => Err(err),
        None => Ok(adapter.app),
    }
}
