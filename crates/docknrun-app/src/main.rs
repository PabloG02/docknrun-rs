#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod state;
mod theme;
mod views;

use docknrun_core::storage::AppStorage;
use gpui_kit::component::TitleBar;
use gpui_kit::{
    AppContext as _, KeyBinding, TaskExt as _, WindowBounds, WindowOptions, actions, px, size,
};

use crate::theme::apply_bdip_theme;
use crate::views::app::DocknrunApp;

actions!(docknrun, [Quit]);

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    // Pre-warm the shared Tokio runtime before entering the GPUI event loop.
    let _ = docknrun_core::runtime();

    let storage = AppStorage::open_default().expect("failed to initialize app storage");
    let initial_settings = storage.load_settings();
    let _ = storage.ensure_workspace_dirs(&initial_settings.workspace_dir);

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            apply_bdip_theme(initial_settings.theme, None, cx);

            cx.on_action(|_: &Quit, cx| cx.quit());
            #[cfg(target_os = "macos")]
            cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
            #[cfg(not(target_os = "macos"))]
            cx.bind_keys([KeyBinding::new("ctrl-q", Quit, None)]);

            let window_options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(
                    None,
                    size(px(1400.), px(900.)),
                    cx,
                )),
                window_min_size: Some(size(px(1024.), px(660.))),
                ..TitleBar::window_options()
            };

            let storage = storage.clone();
            let initial_settings = initial_settings.clone();

            gpui_kit::open_window(window_options, cx, move |window, cx| {
                window.set_window_title("docknrun — Bioinformatics Docker Runner");
                cx.new(|cx| DocknrunApp::new(storage, initial_settings, window, cx))
            })
            .detach_and_log_err(cx);
        });
}
