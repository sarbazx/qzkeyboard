//! qzkeyboard — Kazakh touch-typing trainer (GPUI).

// No console window behind the app on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod curriculum;
mod engine;
mod keyboard;
mod storage;
mod ui;

use gpui::{
    App, Bounds, KeyBinding, SharedString, TitlebarOptions, WindowBounds, WindowOptions, actions,
    prelude::*, px, size,
};
use gpui_kit::{application, assets::Assets, open_window};

use ui::arena::Trainer;
use ui::theme::FONT_CANDIDATES;

actions!(qzkeyboard, [Quit]);

/// First installed monospace family from the candidate list.
fn pick_font(cx: &App) -> SharedString {
    let installed = cx.text_system().all_font_names();
    FONT_CANDIDATES
        .iter()
        .find(|name| installed.iter().any(|f| f == *name))
        .map(|name| SharedString::from(*name))
        .unwrap_or_else(|| SharedString::from("monospace"))
}

/// Show the logo in the Dock. A `.app` bundle gets it from `AppIcon.icns`
/// (see `scripts/bundle-macos.sh`); this also covers a bare `cargo run` binary.
#[cfg(target_os = "macos")]
fn set_dock_icon() {
    use objc2::{AllocAnyThread as _, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(include_bytes!("../assets/icon.png"));
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: called on the main thread with a valid image.
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

#[cfg(not(target_os = "macos"))]
fn set_dock_icon() {}

fn main() {
    application().with_assets(Assets).run(|cx: &mut App| {
        // GPUI Kit components, themes and the Root view (dialogs, notifications).
        gpui_kit::init(cx);
        set_dock_icon();
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("ctrl-q", Quit, None),
        ]);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let font_family = pick_font(cx);
        let bounds = Bounds::centered(None, size(px(1180.0), px(820.0)), cx);
        open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("qzkeyboard — қазақша теру".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(760.0), px(600.0))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Trainer::new(font_family, window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
