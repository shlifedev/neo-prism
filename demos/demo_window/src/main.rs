//! demo_window — M0: 윈도우를 열고 클리어컬러를 그린다.
//!
//! 스모크 테스트: `NP_EXIT_AFTER_FRAMES=60 cargo run -p demo_window`

use np::prelude::*;

fn main() -> Result<(), AppError> {
    tracing_subscriber::fmt().init();
    run(AppConfig {
        window: WindowConfig {
            title: "neo-prism — demo_window (M0)".to_owned(),
            width: 1280,
            height: 720,
        },
        clear_color: Rgba::new(0.10, 0.16, 0.28, 1.0),
    })
}
