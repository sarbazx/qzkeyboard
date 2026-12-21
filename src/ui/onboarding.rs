//! First-run onboarding: pick the alphabet, pick the input method, then press
//! the home-row keys once, which also proves that the chosen input works.
//! Shown full-window by `Trainer` while `Screen::Onboarding` is active.

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, img, prelude::FluentBuilder as _, px,
};
use gpui_kit::component::{
    Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    tag::Tag,
    v_flex,
};

use super::arena::{Screen, Trainer};
use super::hands::{self, HandsProps};
use super::shell::{LOGO, Palette};
use super::virtual_keyboard::{self, KeyboardProps};
use crate::curriculum::lessons::LESSONS;
use crate::keyboard::layout::{Script, find_char, fold_case, translate};

/// Physical home-row keys, in the order the user is asked to press them.
const HOME_KEYS: [&str; 8] = ["a", "s", "d", "f", "j", "k", "l", ";"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Script,
    Input,
    HomeRow,
}

const STEPS: [Step; 3] = [Step::Script, Step::Input, Step::HomeRow];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Onboarding {
    pub step: Step,
    /// Home-row keys pressed correctly so far.
    pub pressed: usize,
    /// The last character is not on the Kazakh layout at all, so the OS input
    /// source is probably not Kazakh.
    pub foreign: bool,
}

impl Onboarding {
    pub fn new() -> Self {
        Self {
            step: Step::Script,
            pressed: 0,
            foreign: false,
        }
    }

    fn index(&self) -> usize {
        STEPS.iter().position(|s| *s == self.step).unwrap_or(0)
    }

    fn go_to(&mut self, step: Step) {
        *self = Self {
            step,
            ..Self::new()
        };
    }

    /// Moves to the next step; `false` when this was the last one.
    pub fn advance(&mut self) -> bool {
        match STEPS.get(self.index() + 1) {
            Some(step) => {
                self.go_to(*step);
                true
            }
            None => false,
        }
    }

    pub fn back(&mut self) {
        self.go_to(STEPS[self.index().saturating_sub(1)]);
    }

    /// Home-row character to press next; `None` once all were pressed.
    pub fn expected(&self, script: Script) -> Option<char> {
        HOME_KEYS
            .get(self.pressed)
            .and_then(|key| translate(key, false, script))
    }

    /// Feeds a typed character on the home-row step. Returns whether it was the
    /// expected one, or `None` if it does not count.
    pub fn type_char(&mut self, ch: char, script: Script) -> Option<bool> {
        if self.step != Step::HomeRow {
            return None;
        }
        let expected = self.expected(script)?;
        self.foreign = find_char(ch, script).is_none();
        let correct = fold_case(ch, script) == expected;
        if correct {
            self.pressed += 1;
        }
        Some(correct)
    }
}

impl Trainer {
    pub(super) fn onboarding_next(&mut self) {
        if let Screen::Onboarding(o) = &mut self.screen
            && !o.advance()
        {
            self.finish_onboarding();
        }
    }

    fn onboarding_back(&mut self) {
        if let Screen::Onboarding(o) = &mut self.screen {
            o.back();
        }
    }

    /// Also used for "skip": either way it is not shown again by itself.
    pub(super) fn finish_onboarding(&mut self) {
        self.profile.onboarded = true;
        self.profile.save();
        self.restart();
    }

    /// Keys on the onboarding screen, except the characters of the last step.
    /// Returns whether the key was used.
    pub(super) fn onboarding_key(&mut self, key: &str, step: Step) -> bool {
        match (key, step) {
            ("enter", _) => self.onboarding_next(),
            ("escape", _) => self.finish_onboarding(),
            ("left", _) => self.onboarding_back(),
            ("1", Step::Script) => self.set_script(Script::Cyrillic),
            ("2", Step::Script) => self.set_script(Script::Latin),
            ("1", Step::Input) => self.set_emulator(true),
            ("2", Step::Input) => self.set_emulator(false),
            _ => return false,
        }
        true
    }

    pub(super) fn render_onboarding(
        &self,
        state: Onboarding,
        cx: &mut Context<Self>,
        p: Palette,
    ) -> AnyElement {
        let body = match state.step {
            Step::Script => self.render_script_step(cx, p),
            Step::Input => self.render_input_step(cx, p),
            Step::HomeRow => self.render_home_row_step(state, cx, p),
        };

        let dots = h_flex()
            .justify_center()
            .gap(px(6.0))
            .children((0..STEPS.len()).map(|i| {
                let current = i == state.index();
                div()
                    .h(px(6.0))
                    .w(px(if current { 22.0 } else { 6.0 }))
                    .rounded(px(3.0))
                    .bg(if current { p.foreground } else { p.border })
            }));

        let last = state.step == Step::HomeRow;
        let buttons = h_flex()
            .w_full()
            .justify_between()
            .child(
                Button::new("ob-skip")
                    .ghost()
                    .label("Өткізіп жіберу")
                    .tooltip("Esc")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.finish_onboarding();
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })),
            )
            .child(
                h_flex()
                    .gap(px(8.0))
                    .when(state.index() > 0, |el| {
                        el.child(
                            Button::new("ob-back")
                                .outline()
                                .icon(IconName::ArrowLeft)
                                .label("Артқа")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.onboarding_back();
                                    window.focus(&this.focus, cx);
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        Button::new("ob-next")
                            .primary()
                            .icon(if last {
                                IconName::Play
                            } else {
                                IconName::ArrowRight
                            })
                            .label(if last {
                                "Сабақты бастау"
                            } else {
                                "Әрі қарай"
                            })
                            .tooltip("Enter")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.onboarding_next();
                                window.focus(&this.focus, cx);
                                cx.notify();
                            })),
                    ),
            );

        div()
            .id("onboarding")
            .size_full()
            .overflow_y_scroll()
            .bg(p.background)
            .text_color(p.foreground)
            .child(
                v_flex()
                    .w_full()
                    .min_h_full()
                    .items_center()
                    .justify_center()
                    .p(px(28.0))
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(700.0))
                            .gap(px(24.0))
                            .child(dots)
                            .child(body)
                            .child(buttons),
                    ),
            )
            .into_any_element()
    }

    fn render_script_step(&self, cx: &mut Context<Self>, p: Palette) -> AnyElement {
        let script = self.script();
        v_flex()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .justify_center()
                    .child(img(LOGO.clone()).size(px(96.0))),
            )
            .child(heading(
                "qzkeyboard-қа қош келдіңіз!",
                format!(
                    "Мұнда қазақ пернетақтасында пернелерге қарамай теруді үйренесіз. \
                     Үй қатарынан нағыз мәтінге дейін — {} сабақ.",
                    LESSONS.len()
                ),
                p,
            ))
            .child(question("Қай әліпбимен жаттығасыз?"))
            .child(
                h_flex()
                    .items_stretch()
                    .gap(px(12.0))
                    .child(
                        choice(
                            "ob-cyrillic",
                            "1",
                            "Кирилл",
                            "Ә Ғ Қ Ң Ө Ұ Ү І Һ",
                            script == Script::Cyrillic,
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_script(Script::Cyrillic);
                            window.focus(&this.focus, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        choice(
                            "ob-latin",
                            "2",
                            "Latyn",
                            "Ä Ğ Ŋ Ö Ü Ū I İ Ş",
                            script == Script::Latin,
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_script(Script::Latin);
                            window.focus(&this.focus, cx);
                            cx.notify();
                        })),
                    ),
            )
            .child(note("Кейін Ctrl+L арқылы ауыстыра аласыз.", p))
            .into_any_element()
    }

    fn render_input_step(&self, cx: &mut Context<Self>, p: Palette) -> AnyElement {
        let emulator = self.profile.settings.emulator;
        v_flex()
            .gap(px(20.0))
            .child(heading(
                "Қалай тересіз?",
                "Пернетақтаңызда қазақ әріптері жазылмаған болса да, жаттыға бересіз.".to_string(),
                p,
            ))
            .child(
                h_flex()
                    .items_stretch()
                    .gap(px(12.0))
                    .child(
                        choice(
                            "ob-emulator",
                            "1",
                            "Кіріктірілген эмулятор",
                            "Кәдімгі QWERTY пернетақтасы жеткілікті. Жүйедегі енгізу тілін \
                             ауыстырудың қажеті жоқ.",
                            emulator,
                            true,
                            p,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_emulator(true);
                            window.focus(&this.focus, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        choice(
                            "ob-system",
                            "2",
                            "Жүйелік «Қазақша» енгізу",
                            "Компьютерде «Қазақша» енгізу тілі орнатылып, қосылып тұруы керек.",
                            !emulator,
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_emulator(false);
                            window.focus(&this.focus, cx);
                            cx.notify();
                        })),
                    ),
            )
            .child(note("Кейін Ctrl+E арқылы ауыстыра аласыз.", p))
            .into_any_element()
    }

    fn render_home_row_step(
        &self,
        state: Onboarding,
        cx: &mut Context<Self>,
        p: Palette,
    ) -> AnyElement {
        let script = self.script();
        let next = state.expected(script);
        let flash = self.flash.map(|(f, _)| f);

        let letters = h_flex()
            .justify_center()
            .gap(px(10.0))
            .font_family(self.font_family.clone())
            .text_size(px(28.0))
            .children(HOME_KEYS.iter().enumerate().map(|(i, key)| {
                let color = match i.cmp(&state.pressed) {
                    std::cmp::Ordering::Less => p.success,
                    std::cmp::Ordering::Equal => p.foreground,
                    std::cmp::Ordering::Greater => p.muted_foreground,
                };
                div()
                    .text_color(color)
                    // Gap between the left and the right hand.
                    .when(i == 4, |el| el.ml(px(20.0)))
                    .child(translate(key, false, script).map_or(String::new(), String::from))
            }));

        let status = if next.is_none() {
            h_flex()
                .text_color(p.success)
                .child(Icon::new(IconName::CircleCheck).small())
                .child("Тамаша! Бірінші сабаққа дайынсыз.")
        } else if state.foreign && !self.profile.settings.emulator {
            h_flex()
                .text_color(p.danger)
                .child(Icon::new(IconName::TriangleAlert).small())
                .child("Жүйеде «Қазақша» енгізу тілі қосылмаған сияқты. Эмулятор: Ctrl+E.")
        } else {
            h_flex()
                .text_color(p.muted_foreground)
                .child(Icon::new(IconName::Info).small())
                .child("Белгіленген пернені көрсетілген саусақпен басыңыз.")
        };

        v_flex()
            .relative()
            .gap(px(16.0))
            .child(self.input_sink(cx))
            .child(heading(
                "Саусақтарды орналастырыңыз",
                match script {
                    Script::Cyrillic => {
                        "Сұқ саусақтар А мен О пернелерінде тұрады (QWERTY-де F мен J): \
                         оларда кішкентай бұдыр бар."
                    }
                    Script::Latin => {
                        "Сұқ саусақтар F мен J пернелерінде тұрады: \
                         оларда кішкентай бұдыр бар."
                    }
                }
                .to_string(),
                p,
            ))
            .child(letters)
            .child(status.justify_center().gap(px(8.0)).text_sm())
            .child(
                div()
                    .flex()
                    .justify_center()
                    .child(virtual_keyboard::render(KeyboardProps {
                        script,
                        next,
                        flash,
                        heat: None,
                        compact: true,
                    })),
            )
            .child(
                div()
                    .flex()
                    .justify_center()
                    .child(hands::render(HandsProps {
                        script,
                        next,
                        flash,
                        heat: None,
                    })),
            )
            .into_any_element()
    }

    pub(super) fn open_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.screen = Screen::Onboarding(Onboarding::new());
        self.flash = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }
}

fn heading(title: &'static str, text: String, p: Palette) -> impl IntoElement {
    v_flex()
        .gap(px(8.0))
        .text_center()
        .child(
            div()
                .text_size(px(26.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(div().text_color(p.muted_foreground).child(text))
}

fn question(text: &'static str) -> impl IntoElement {
    div()
        .text_center()
        .font_weight(FontWeight::MEDIUM)
        .child(text)
}

fn note(text: &'static str, p: Palette) -> impl IntoElement {
    div()
        .text_center()
        .text_sm()
        .text_color(p.muted_foreground)
        .child(text)
}

/// Selectable card; `key` is the digit that picks it from the keyboard.
fn choice(
    id: &'static str,
    key: &'static str,
    title: &'static str,
    text: &'static str,
    selected: bool,
    recommended: bool,
    p: Palette,
) -> gpui::Stateful<gpui::Div> {
    p.card()
        .id(id)
        .flex_1()
        .min_w(px(0.0))
        .gap(px(8.0))
        .cursor_pointer()
        .hover(|el| el.bg(p.muted))
        .when(selected, |el| el.border_color(p.foreground).bg(p.muted))
        .child(
            h_flex()
                .justify_between()
                .child(div().text_xs().text_color(p.muted_foreground).child(key))
                // Always reserve the icon line so the cards do not jump.
                .child(div().h(px(16.0)).when(selected, |el| {
                    el.child(Icon::new(IconName::CircleCheck).small())
                })),
        )
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().text_sm().text_color(p.muted_foreground).child(text))
        .when(recommended, |el| {
            el.child(h_flex().child(Tag::primary().small().child("ұсынылады")))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_home_row() -> Onboarding {
        let mut o = Onboarding::new();
        assert!(o.advance());
        assert!(o.advance());
        assert_eq!(o.step, Step::HomeRow);
        o
    }

    #[test]
    fn steps_go_forward_and_back() {
        let mut o = at_home_row();
        assert!(!o.advance());
        o.back();
        assert_eq!(o.step, Step::Input);
        o.back();
        o.back();
        assert_eq!(o.step, Step::Script);
    }

    #[test]
    fn home_row_is_complete_in_both_scripts() {
        for script in [Script::Cyrillic, Script::Latin] {
            let mut o = at_home_row();
            for key in HOME_KEYS {
                let ch = translate(key, false, script).unwrap();
                assert_eq!(o.type_char(ch, script), Some(true), "{key} {script:?}");
            }
            assert_eq!(o.expected(script), None);
            assert_eq!(o.type_char('а', script), None);
        }
    }

    #[test]
    fn wrong_and_foreign_characters_do_not_advance() {
        let mut o = at_home_row();
        assert_eq!(o.type_char('ы', Script::Cyrillic), Some(false));
        assert!(!o.foreign);
        assert_eq!(o.type_char('a', Script::Cyrillic), Some(false));
        assert!(o.foreign);
        assert_eq!(o.pressed, 0);
        // Caps Lock still counts.
        assert_eq!(o.type_char('Ф', Script::Cyrillic), Some(true));
        assert!(!o.foreign);
    }

    #[test]
    fn typing_is_ignored_before_the_home_row_step() {
        assert_eq!(Onboarding::new().type_char('ф', Script::Cyrillic), None);
    }
}
