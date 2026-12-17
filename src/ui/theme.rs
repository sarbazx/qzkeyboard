//! Palette of the on-screen keyboard (kept from the original design) and
//! typing-area typography. The rest of the UI takes its colours from the
//! GPUI Kit theme (`cx.theme()`).

use gpui::{Hsla, Rgba, rgb, rgba};

use crate::keyboard::layout::Finger;

pub const BG: u32 = 0x323437;
pub const SUB_PANEL: u32 = 0x2c2e31;
pub const UNTYPED: u32 = 0x646669;
pub const TEXT: u32 = 0xd1d0c5;
pub const ERROR: u32 = 0xca4754;
pub const ACCENT: u32 = 0xe2b714;
pub const SUCCESS: u32 = 0x5c9e5c;
/// Fixed dark panel behind the keyboard, so it looks the same in light and dark themes.
pub const KEYBOARD_PANEL: u32 = 0x141414;

pub fn c(hex: u32) -> Rgba {
    rgb(hex)
}

/// `hex` with alpha 0..=1.
pub fn ca(hex: u32, alpha: f32) -> Rgba {
    rgba((hex << 8) | ((alpha.clamp(0.0, 1.0) * 255.0) as u32))
}

/// Subtle per-finger tint for the on-screen keyboard.
pub fn finger_tint(finger: Finger) -> Hsla {
    let hue = match finger {
        Finger::LeftPinky | Finger::RightPinky => 0.95,
        Finger::LeftRing | Finger::RightRing => 0.58,
        Finger::LeftMiddle | Finger::RightMiddle => 0.33,
        Finger::LeftIndex | Finger::RightIndex => 0.12,
        Finger::Thumb => 0.75,
    };
    gpui::hsla(hue, 0.35, 0.55, 0.16)
}

/// Monospace families tried in order; the first one installed wins.
/// All of these cover the Kazakh Cyrillic extension (Ә Ғ Қ Ң Ө Ұ Ү Һ І).
pub const FONT_CANDIDATES: &[&str] = &[
    "JetBrains Mono",
    "Fira Code",
    "Fira Mono",
    "SF Mono",
    "Menlo",
    "Cascadia Mono",
    "Consolas",
    "DejaVu Sans Mono",
    "Noto Sans Mono",
    "Liberation Mono",
    "Ubuntu Mono",
];

pub const FONT_SIZE: f32 = 28.0;
pub const LINE_HEIGHT: f32 = 46.0;
/// Visible lines in the typing arena.
pub const VISIBLE_LINES: usize = 3;
