//! On-screen Kazakh keyboard with finger colouring, next-key highlight,
//! press flashes and an optional error heatmap (results screen).

use std::collections::HashMap;

use gpui::{AnyElement, Div, FontWeight, IntoElement, ParentElement, Styled, div, px};

use super::theme::{self, ACCENT, BG, ERROR, SUB_PANEL, SUCCESS, TEXT, UNTYPED, c, ca};
use crate::keyboard::layout::{
    Finger, KeyPos, ROWS, Script, find_char, fold_case, key_at, shift_side_for,
};

const UNIT: f32 = 44.0;
const GAP: f32 = 5.0;

#[derive(Clone, Copy)]
pub struct Flash {
    pub row: usize,
    pub col: usize,
    pub correct: bool,
}

pub struct KeyboardProps<'a> {
    pub script: Script,
    /// Character the user must type next.
    pub next: Option<char>,
    pub flash: Option<Flash>,
    /// Error rate per (case-folded) character, 0..=1, for the heatmap mode.
    pub heat: Option<&'a HashMap<char, f32>>,
    pub compact: bool,
}

fn key_width(units: f32, unit: f32) -> f32 {
    units * unit + (units - 1.0).max(0.0) * GAP
}

pub fn render(props: KeyboardProps) -> impl IntoElement {
    let unit = if props.compact { 34.0 } else { UNIT };
    let next_pos: Option<KeyPos> = props.next.and_then(|ch| find_char(ch, props.script));
    // Shift is pressed on the side opposite to the finger that types the key.
    let shift_left = next_pos
        .filter(|p| p.shift)
        .and_then(|p| shift_side_for(key_at(p).finger));

    let modifier = |label: &'static str, units: f32, lit: bool| -> AnyElement {
        div()
            .w(px(key_width(units, unit)))
            .h(px(unit))
            .rounded(px(6.0))
            .flex()
            .items_end()
            .p(px(5.0))
            .text_size(px(10.0))
            .bg(if lit { c(ACCENT) } else { c(SUB_PANEL) })
            .text_color(if lit { c(BG) } else { c(UNTYPED) })
            .child(label)
            .into_any_element()
    };

    let mut rows: Vec<Div> = Vec::new();
    for (r, keys) in ROWS.iter().enumerate() {
        let mut row = div().flex().flex_row().gap(px(GAP));
        match r {
            1 => row = row.child(modifier("tab", 1.5, false)),
            2 => row = row.child(modifier("caps", 1.8, false)),
            3 => row = row.child(modifier("shift", 2.3, shift_left == Some(true))),
            _ => {}
        }
        for (col, key) in keys.iter().enumerate() {
            let (lower, upper) = key.chars(props.script);
            let is_next = next_pos.is_some_and(|p| p.row == r && p.col == col);
            let flash = props.flash.filter(|f| f.row == r && f.col == col);
            let heat = props
                .heat
                .and_then(|h| h.get(&fold_case(lower, props.script)).copied())
                .unwrap_or(0.0);

            let (bg, fg) = if let Some(f) = flash {
                (c(if f.correct { SUCCESS } else { ERROR }), c(TEXT))
            } else if is_next {
                (c(ACCENT), c(BG))
            } else {
                (
                    c(SUB_PANEL),
                    c(if key.is_kazakh_special() {
                        TEXT
                    } else {
                        UNTYPED
                    }),
                )
            };

            let letter = lower.is_alphabetic() && upper.to_lowercase().next() == Some(lower);
            let label = if key.finger == Finger::Thumb {
                String::new()
            } else if letter {
                upper.to_string()
            } else {
                format!("{lower} {upper}")
            };

            let mut cell = div()
                .relative()
                .w(px(key_width(key.width, unit)))
                .h(px(unit))
                .rounded(px(6.0))
                .bg(bg)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(if letter { unit * 0.42 } else { unit * 0.3 }))
                .text_color(fg)
                .child(label);
            if flash.is_none() && !is_next {
                // Finger colour overlay, or heat overlay on the results screen.
                let overlay = if props.heat.is_some() {
                    div().bg(ca(ERROR, (heat * 2.5).min(0.85)))
                } else {
                    div().bg(theme::finger_tint(key.finger))
                };
                cell = cell.child(overlay.absolute().inset_0().rounded(px(6.0)));
            }
            if key.is_kazakh_special() && !is_next && flash.is_none() {
                cell = cell.border_b_2().border_color(ca(ACCENT, 0.45));
            }
            if key.anchor {
                cell = cell.child(
                    div()
                        .absolute()
                        .bottom(px(5.0))
                        .w(px(10.0))
                        .h(px(2.0))
                        .rounded(px(1.0))
                        .bg(if is_next { c(BG) } else { c(UNTYPED) }),
                );
            }
            row = row.child(cell);
        }
        match r {
            0 => row = row.child(modifier("⌫", 2.0, false)),
            2 => row = row.child(modifier("enter", 2.2, false)),
            3 => row = row.child(modifier("shift", 2.7, shift_left == Some(false))),
            4 => row = row.pl(px(4.5 * (unit + GAP))),
            _ => {}
        }
        rows.push(row);
    }

    let mut kb = div()
        .flex()
        .flex_col()
        .gap(px(GAP))
        .p(px(12.0))
        .rounded(px(10.0))
        .bg(c(theme::KEYBOARD_PANEL))
        .font_weight(FontWeight::MEDIUM)
        .children(rows);

    if !props.compact && props.heat.is_none() {
        kb = kb.child(legend(next_pos, props.next));
    }
    kb
}

fn legend(next: Option<KeyPos>, next_char: Option<char>) -> impl IntoElement {
    let hint = match (next, next_char) {
        (Some(pos), Some(ch)) => {
            let finger = key_at(pos).finger.label();
            let glyph = if ch == ' ' {
                "␣".to_string()
            } else {
                ch.to_string()
            };
            if pos.shift {
                format!("келесі: {glyph} — {finger} + shift")
            } else {
                format!("келесі: {glyph} — {finger}")
            }
        }
        _ => String::new(),
    };
    let item = |finger: Finger, label: &'static str| {
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .size(px(10.0))
                    .rounded(px(3.0))
                    .bg(c(SUB_PANEL))
                    .child(
                        div()
                            .size_full()
                            .rounded(px(3.0))
                            .bg(theme::finger_tint(finger)),
                    ),
            )
            .child(label)
    };
    div()
        .flex()
        .justify_center()
        .gap(px(18.0))
        .pt(px(6.0))
        .text_size(px(11.0))
        .text_color(c(UNTYPED))
        .child(item(Finger::LeftPinky, "шынашақ"))
        .child(item(Finger::LeftRing, "атсыз"))
        .child(item(Finger::LeftMiddle, "ортан"))
        .child(item(Finger::LeftIndex, "сұқ"))
        .child(item(Finger::Thumb, "бас бармақ"))
        .child(div().pl(px(12.0)).text_color(c(TEXT)).child(hint))
}
