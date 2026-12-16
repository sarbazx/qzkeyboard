//! Two stylised hands drawn under the on-screen keyboard: the finger that
//! types the next character lights up, the pinky that holds Shift is hinted,
//! and key presses flash on the finger that made them. On the results screen
//! the fingers are shaded by their error rate instead.

use gpui::{
    App, Bounds, Hsla, IntoElement, ParentElement, Path, PathBuilder, Pixels, Point, Styled,
    Window, canvas, div, point, px,
};

use super::theme::{ACCENT, ERROR, SUCCESS, UNTYPED, c, ca};
use super::virtual_keyboard::Flash;
use crate::keyboard::layout::{Finger, KeyPos, ROWS, Script, find_char, key_at, shift_side_for};

/// Width and height of one hand in its own coordinate space.
const HAND_W: f32 = 150.0;
const HAND_H: f32 = 150.0;
/// Space between the two hands.
const HANDS_GAP: f32 = 150.0;

/// A finger as a capsule: base point (hidden in the palm), length, width and
/// tilt from vertical in radians (positive leans right). Left-hand geometry;
/// the right hand is its mirror image.
struct Digit {
    left: Finger,
    right: Finger,
    base: (f32, f32),
    len: f32,
    width: f32,
    tilt: f32,
}

const DIGITS: [Digit; 5] = [
    Digit {
        left: Finger::LeftPinky,
        right: Finger::RightPinky,
        base: (30.0, 84.0),
        len: 50.0,
        width: 17.0,
        tilt: -0.14,
    },
    Digit {
        left: Finger::LeftRing,
        right: Finger::RightRing,
        base: (54.0, 74.0),
        len: 64.0,
        width: 19.0,
        tilt: -0.05,
    },
    Digit {
        left: Finger::LeftMiddle,
        right: Finger::RightMiddle,
        base: (79.0, 72.0),
        len: 70.0,
        width: 20.0,
        tilt: 0.0,
    },
    Digit {
        left: Finger::LeftIndex,
        right: Finger::RightIndex,
        base: (103.0, 76.0),
        len: 62.0,
        width: 20.0,
        tilt: 0.07,
    },
    Digit {
        left: Finger::Thumb,
        right: Finger::Thumb,
        base: (106.0, 122.0),
        len: 48.0,
        width: 22.0,
        tilt: 1.05,
    },
];

/// Palm rectangle (left hand): x, y, width, height, corner radius.
const PALM: (f32, f32, f32, f32, f32) = (16.0, 70.0, 104.0, 74.0, 24.0);

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    None,
    /// Types the next character.
    Next,
    /// Holds Shift for the next character.
    Shift,
    Pressed(bool),
}

pub struct HandsProps {
    pub script: Script,
    pub next: Option<char>,
    pub flash: Option<Flash>,
    /// Error rate per finger, 0..=1, indexed by [`finger_index`]; switches to
    /// the results heat view.
    pub heat: Option<[f32; 9]>,
}

pub fn finger_index(f: Finger) -> usize {
    match f {
        Finger::LeftPinky => 0,
        Finger::LeftRing => 1,
        Finger::LeftMiddle => 2,
        Finger::LeftIndex => 3,
        Finger::RightIndex => 4,
        Finger::RightMiddle => 5,
        Finger::RightRing => 6,
        Finger::RightPinky => 7,
        Finger::Thumb => 8,
    }
}

/// Per-finger error rate from per-character stats.
pub fn finger_heat(stats: impl IntoIterator<Item = (char, u32, u32)>, script: Script) -> [f32; 9] {
    let mut hits = [0u32; 9];
    let mut misses = [0u32; 9];
    for (ch, h, m) in stats {
        if let Some(pos) = find_char(ch, script) {
            let i = finger_index(key_at(pos).finger);
            hits[i] += h;
            misses[i] += m;
        }
    }
    std::array::from_fn(|i| {
        if hits[i] == 0 {
            0.0
        } else {
            misses[i] as f32 / hits[i] as f32
        }
    })
}

fn hue(f: Finger) -> f32 {
    match f {
        Finger::LeftPinky | Finger::RightPinky => 0.95,
        Finger::LeftRing | Finger::RightRing => 0.58,
        Finger::LeftMiddle | Finger::RightMiddle => 0.33,
        Finger::LeftIndex | Finger::RightIndex => 0.12,
        Finger::Thumb => 0.75,
    }
}

pub fn render(props: HandsProps) -> impl IntoElement {
    let next_pos: Option<KeyPos> = props.next.and_then(|ch| find_char(ch, props.script));
    let next_finger = next_pos.map(|p| key_at(p).finger);
    let shift_finger = next_pos.filter(|p| p.shift).and_then(|p| {
        shift_side_for(key_at(p).finger).map(|left| {
            if left {
                Finger::LeftPinky
            } else {
                Finger::RightPinky
            }
        })
    });
    let pressed = props
        .flash
        .and_then(|f| ROWS.get(f.row)?.get(f.col).map(|k| (k.finger, f.correct)));
    let heat = props.heat;

    let mark = move |f: Finger| -> Mark {
        if heat.is_some() {
            Mark::None
        } else if let Some((_, ok)) = pressed.filter(|(pf, _)| *pf == f) {
            Mark::Pressed(ok)
        } else if next_finger == Some(f) {
            Mark::Next
        } else if shift_finger == Some(f) {
            Mark::Shift
        } else {
            Mark::None
        }
    };

    let fill = move |f: Finger| -> Hsla {
        if let Some(h) = heat {
            let rate = h[finger_index(f)];
            return if rate > 0.0 {
                ca(ERROR, 0.25 + (rate * 3.0).min(0.75)).into()
            } else {
                gpui::hsla(0.0, 0.0, 0.30, 1.0)
            };
        }
        match mark(f) {
            Mark::Next => c(ACCENT).into(),
            Mark::Shift => ca(ACCENT, 0.55).into(),
            Mark::Pressed(true) => c(SUCCESS).into(),
            Mark::Pressed(false) => c(ERROR).into(),
            Mark::None => gpui::hsla(hue(f), 0.28, 0.36, 1.0),
        }
    };

    let total_w = HAND_W * 2.0 + HANDS_GAP;
    let drawing = canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
            let ox = bounds.origin.x.as_f32();
            let oy = bounds.origin.y.as_f32();
            let palm = gpui::hsla(0.0, 0.0, 0.24, 1.0);
            for right in [false, true] {
                let hx = if right { ox + HAND_W + HANDS_GAP } else { ox };
                // Mirror the left-hand geometry for the right hand.
                let tx = move |x: f32| if right { hx + HAND_W - x } else { hx + x };
                let ty = move |y: f32| oy + y;

                // Fingers first: the opaque palm then hides their bases.
                for d in &DIGITS {
                    let f = if right { d.right } else { d.left };
                    let tilt = if right { -d.tilt } else { d.tilt };
                    let base = (tx(d.base.0), ty(d.base.1));
                    if let Some(path) = capsule(base, d.len, d.width, tilt) {
                        window.paint_path(path, fill(f));
                    }
                }
                let (px0, py0, pw, ph, pr) = PALM;
                let x0 = if right { tx(px0 + pw) } else { tx(px0) };
                if let Some(path) = rounded_rect(x0, ty(py0), pw, ph, pr) {
                    window.paint_path(path, palm);
                }
                // Fingertip highlight dots stay visible on top of the palm.
                for d in &DIGITS {
                    let f = if right { d.right } else { d.left };
                    if matches!(mark(f), Mark::Next) {
                        let tilt = if right { -d.tilt } else { d.tilt };
                        let tip = (
                            tx(d.base.0) + tilt.sin() * (d.len - d.width * 0.5),
                            ty(d.base.1) - tilt.cos() * (d.len - d.width * 0.5),
                        );
                        if let Some(path) = circle(tip, d.width * 0.2) {
                            window.paint_path(path, gpui::hsla(0.0, 0.0, 1.0, 0.85));
                        }
                    }
                }
            }
        },
    )
    .w(px(total_w))
    .h(px(HAND_H));

    let caption = |text: &'static str| {
        div()
            .w(px(HAND_W))
            .flex()
            .justify_center()
            .text_size(px(11.0))
            .text_color(c(UNTYPED))
            .child(text)
    };

    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .child(drawing)
        .child(
            div()
                .flex()
                .gap(px(HANDS_GAP))
                .child(caption("сол қол"))
                .child(caption("оң қол")),
        )
}

fn build(points: &[Point<Pixels>]) -> Option<Path> {
    let mut b = PathBuilder::fill();
    b.add_polygon(points, true);
    b.build().ok()
}

/// Stadium from `base` along the tilted direction, `len` long to the tip.
fn capsule(base: (f32, f32), len: f32, width: f32, tilt: f32) -> Option<Path> {
    let r = width / 2.0;
    let (dx, dy) = (tilt.sin(), -tilt.cos()); // unit vector towards the tip
    let (nx, ny) = (-dy, dx); // normal
    let tip = (base.0 + dx * (len - r), base.1 + dy * (len - r));
    let mut pts = Vec::with_capacity(34);
    const STEPS: usize = 16;
    // Tip semicircle (from +normal over the tip to −normal), then the base one.
    for (center, start) in [(tip, 0.0f32), (base, std::f32::consts::PI)] {
        for i in 0..=STEPS {
            let a = start + std::f32::consts::PI * i as f32 / STEPS as f32;
            let (s, co) = a.sin_cos();
            let x = center.0 + r * (co * nx + s * dx);
            let y = center.1 + r * (co * ny + s * dy);
            pts.push(point(px(x), px(y)));
        }
    }
    build(&pts)
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let corners = [
        (x + w - r, y + r, -FRAC_PI_2),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, FRAC_PI_2),
        (x + r, y + r, PI),
    ];
    let mut pts = Vec::with_capacity(4 * 9);
    for (cx, cy, start) in corners {
        for i in 0..=8 {
            let a = start + FRAC_PI_2 * i as f32 / 8.0;
            pts.push(point(px(cx + r * a.cos()), px(cy + r * a.sin())));
        }
    }
    build(&pts)
}

fn circle(center: (f32, f32), r: f32) -> Option<Path> {
    let pts: Vec<_> = (0..20)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 20.0;
            point(px(center.0 + r * a.cos()), px(center.1 + r * a.sin()))
        })
        .collect();
    build(&pts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heat_aggregates_by_finger() {
        let script = Script::Cyrillic;
        let f = key_at(find_char('а', script).unwrap()).finger;
        let heat = finger_heat([('а', 10, 2), ('а', 10, 0)], script);
        assert!((heat[finger_index(f)] - 0.1).abs() < 1e-6);
        assert_eq!(heat.iter().filter(|r| **r > 0.0).count(), 1);
    }

    #[test]
    fn shapes_build() {
        assert!(capsule((50.0, 80.0), 60.0, 20.0, 0.3).is_some());
        assert!(rounded_rect(0.0, 0.0, 100.0, 70.0, 20.0).is_some());
        assert!(circle((10.0, 10.0), 4.0).is_some());
    }
}
