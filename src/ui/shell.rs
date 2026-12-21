//! App shell built from GPUI Kit components: lesson sidebar, toolbar with
//! settings switches, stat cards, lesson card, results dashboard and status bar.
//! The on-screen keyboard keeps its own look (`virtual_keyboard.rs`).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, FontWeight, Hsla, Image, ImageFormat, InteractiveElement,
    IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, img,
    prelude::FluentBuilder as _, px, relative,
};
use gpui_kit::component::{
    ActiveTheme as _, ColorName, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    kbd::Kbd,
    progress::Progress,
    sidebar::{
        Sidebar, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu, SidebarMenuItem,
        SidebarToggleButton,
    },
    status_bar::StatusBar,
    switch::Switch,
    tag::Tag,
    v_flex,
};

use super::arena::{CONTENT_MAX_WIDTH, SIDEBAR_WIDTH, Screen, Trainer};
use super::hands::{self, HandsProps};
use super::virtual_keyboard::{self, KeyboardProps};
use crate::curriculum::lessons::{LESSONS, STAGES};
use crate::engine::typing_state::Summary;
use crate::keyboard::layout::{Script, fold_case};

/// App logo: a Q keycap with a yurt and oyu ornaments (`assets/logo.svg`).
pub(super) static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../../assets/logo.svg").to_vec(),
    ))
});

/// Colours copied out of the theme so closures don't borrow `cx`.
#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub(super) background: Hsla,
    pub(super) foreground: Hsla,
    pub(super) muted: Hsla,
    pub(super) muted_foreground: Hsla,
    pub(super) border: Hsla,
    pub(super) success: Hsla,
    pub(super) danger: Hsla,
    pub(super) chart: Hsla,
    pub(super) radius: gpui::Pixels,
}

impl Palette {
    fn new(cx: &gpui::App) -> Self {
        let t = cx.theme();
        Self {
            background: t.background,
            foreground: t.foreground,
            muted: t.muted,
            muted_foreground: t.muted_foreground,
            border: t.border,
            success: t.success,
            danger: t.danger,
            chart: t.chart_1,
            radius: t.radius_lg,
        }
    }

    /// Bordered surface used for every card in the content area.
    pub(super) fn card(&self) -> Div {
        v_flex()
            .p(px(20.0))
            .gap(px(12.0))
            .rounded(self.radius)
            .border_1()
            .border_color(self.border)
            .bg(self.background)
    }

    fn stat(&self, label: &'static str, value: String, hint: Option<String>) -> Div {
        self.card()
            .flex_1()
            .gap(px(4.0))
            .child(
                div()
                    .text_xs()
                    .text_color(self.muted_foreground)
                    .child(label),
            )
            .child(
                div()
                    .text_size(px(28.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.foreground)
                    .child(value),
            )
            // Always reserve the hint line so every card in a row lines up.
            .child(
                div()
                    .text_xs()
                    .text_color(self.muted_foreground)
                    .child(hint.unwrap_or_else(|| "\u{a0}".to_string())),
            )
    }
}

/// Input-mode tag. The kit's `info`/`warning` tags put coloured text on a
/// bright fill, which is hard to read; tinted `color` tags stay legible.
fn mode_tag(color: ColorName) -> Tag {
    Tag::color(color).small().flex_none()
}

impl Trainer {
    pub(super) fn render_shell(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = Palette::new(cx);
        let content: AnyElement = match &self.screen {
            Screen::Onboarding(state) => return self.render_onboarding(*state, cx, p),
            Screen::Typing => self.render_practice(window, cx, p),
            Screen::Results { summary, passed } => {
                let (summary, passed) = (summary.clone(), *passed);
                self.render_results(&summary, passed, cx, p)
            }
        };

        h_flex()
            .size_full()
            .bg(p.background)
            .text_color(p.foreground)
            .child(self.render_sidebar(cx))
            .child(
                v_flex()
                    .flex_1()
                    .h_full()
                    .min_w(px(0.0))
                    .child(self.render_toolbar(cx, p))
                    .child(
                        div()
                            .id("content")
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .bg(p.muted.opacity(0.35))
                            .child(
                                v_flex()
                                    .w_full()
                                    .items_center()
                                    .px(px(32.0))
                                    .py(px(24.0))
                                    .child(
                                        v_flex()
                                            .w_full()
                                            .max_w(px(CONTENT_MAX_WIDTH))
                                            .gap(px(16.0))
                                            .child(content),
                                    ),
                            ),
                    )
                    .child(self.render_status_bar(cx, p)),
            )
            .into_any_element()
    }

    // ---- sidebar -------------------------------------------------------

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let groups = STAGES.iter().map(|stage| {
            let items = LESSONS
                .iter()
                .enumerate()
                .filter(|(_, l)| l.stage == stage.number)
                .map(|(ix, lesson)| {
                    let unlocked = self.is_lesson_unlocked(ix);
                    let record = self.profile.lessons.get(lesson.id);
                    let passed = record.is_some_and(|r| r.passed) && !lesson.is_free_practice();
                    let icon = if passed {
                        IconName::CircleCheck
                    } else if !unlocked {
                        IconName::Ban
                    } else if lesson.is_free_practice() {
                        IconName::Play
                    } else {
                        IconName::BookOpen
                    };
                    let best: Option<SharedString> = record
                        .filter(|r| r.attempts > 0)
                        .map(|r| format!("{:.0}", r.best_wpm).into());
                    SidebarMenuItem::new(format!("{}  {}", lesson.id, lesson.title))
                        .id(("lesson", ix))
                        .icon(icon)
                        .active(ix == self.lesson)
                        .disable(!unlocked)
                        .when_some(best, |item, best| {
                            item.suffix(move |_, cx| {
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(best.clone())
                            })
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this.is_lesson_unlocked(ix) {
                                this.start_lesson(ix);
                            }
                            window.focus(&this.focus, cx);
                            cx.notify();
                        }))
                });
            SidebarGroup::new(format!("{}. {}", stage.number, stage.title))
                .child(SidebarMenu::new().children(items))
        });

        let passed = LESSONS
            .iter()
            .filter(|l| !l.is_free_practice() && self.profile.is_passed(l.id))
            .count();
        let total = LESSONS.iter().filter(|l| !l.is_free_practice()).count();
        let theme = cx.theme();

        Sidebar::new("lessons")
            .w(px(SIDEBAR_WIDTH))
            .collapsible(true)
            .collapsed(self.sidebar_collapsed)
            .header(
                SidebarHeader::new()
                    // Collapsed: 48 px rail minus its 8 px padding leaves exactly
                    // the 32 px logo, so drop the header's own padding and centre.
                    .when(self.sidebar_collapsed, |h| h.p_0().justify_center())
                    .child(
                        h_flex()
                            .gap(px(10.0))
                            .child(
                                // The collapsed sidebar is too narrow for the full size.
                                img(LOGO.clone())
                                    .size(px(if self.sidebar_collapsed { 32.0 } else { 56.0 }))
                                    .flex_none(),
                            )
                            .when(!self.sidebar_collapsed, |el| {
                                el.child(
                                    v_flex()
                                        .child(
                                            div()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child("qzkeyboard"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .child("қазақша соқыр теру"),
                                        ),
                                )
                            }),
                    ),
            )
            .children(groups)
            .footer(SidebarFooter::new().when(!self.sidebar_collapsed, |el| {
                el.child(
                    v_flex()
                        .w_full()
                        .gap(px(6.0))
                        .child(
                            h_flex()
                                .justify_between()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("курс барысы")
                                .child(format!("{passed}/{total}")),
                        )
                        .child(
                            Progress::new("course-progress")
                                .xsmall()
                                .value(passed as f32 / total as f32 * 100.0),
                        ),
                )
            }))
    }

    // ---- toolbar -------------------------------------------------------

    fn render_toolbar(&self, cx: &mut Context<Self>, p: Palette) -> impl IntoElement + use<> {
        let lesson = &LESSONS[self.lesson];
        let stage = STAGES
            .iter()
            .find(|s| s.number == lesson.stage)
            .map_or("", |s| s.title);
        let s = &self.profile.settings;
        let dark = s.dark_theme;

        h_flex()
            .h(px(52.0))
            .px(px(12.0))
            .gap(px(12.0))
            .justify_between()
            .border_b_1()
            .border_color(p.border)
            .child(
                h_flex()
                    .gap(px(10.0))
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .child(
                        SidebarToggleButton::new()
                            .collapsed(self.sidebar_collapsed)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.sidebar_collapsed = !this.sidebar_collapsed;
                                window.focus(&this.focus, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Tag::secondary()
                            .small()
                            .flex_none()
                            .child(format!("{}-кезең · {stage}", lesson.stage)),
                    )
                    .child(
                        // Truncate rather than run under the switches in narrow windows.
                        div()
                            .min_w(px(0.0))
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} {}", lesson.id, lesson.title)),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(18.0))
                    .child(
                        Switch::new("sw-latin")
                            .small()
                            .label("Latyn")
                            .tooltip("Ctrl+L — кирилл / латын")
                            .checked(s.script == Script::Latin)
                            .on_click(cx.listener(|this, checked: &bool, window, cx| {
                                this.set_script(if *checked {
                                    Script::Latin
                                } else {
                                    Script::Cyrillic
                                });
                                window.focus(&this.focus, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Switch::new("sw-emulator")
                            .small()
                            .label("Эмулятор")
                            .tooltip("Ctrl+E — QWERTY пернетақтасынан қазақша теру")
                            .checked(s.emulator)
                            .on_click(cx.listener(|this, checked: &bool, window, cx| {
                                this.set_emulator(*checked);
                                window.focus(&this.focus, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Switch::new("sw-keyboard")
                            .small()
                            .label("Пернетақта")
                            .tooltip("Ctrl+K")
                            .checked(s.show_keyboard)
                            .on_click(cx.listener(|this, checked: &bool, window, cx| {
                                this.set_keyboard(*checked);
                                window.focus(&this.focus, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Switch::new("sw-hands")
                            .small()
                            .label("Қолдар")
                            .tooltip("Ctrl+H — саусақ көрсеткіші")
                            .checked(s.show_hands)
                            .on_click(cx.listener(|this, checked: &bool, window, cx| {
                                this.set_hands(*checked);
                                window.focus(&this.focus, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("theme-toggle")
                            .ghost()
                            .small()
                            .icon(if dark { IconName::Sun } else { IconName::Moon })
                            .tooltip("Ctrl+T — тақырып")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.set_dark_theme(!dark, window, cx);
                                window.focus(&this.focus, cx);
                                cx.notify();
                            })),
                    ),
            )
    }

    // ---- practice ------------------------------------------------------

    fn render_practice(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        p: Palette,
    ) -> AnyElement {
        let now = Instant::now();
        let lesson = &LESSONS[self.lesson];

        let (time_label, time_value) = match self.state.remaining(now) {
            Some(rem) => (
                "Қалған уақыт",
                format!("{}с", rem.as_secs_f32().ceil() as u32),
            ),
            None => (
                "Уақыт",
                format!("{:.0}с", self.state.elapsed(now).as_secs_f32()),
            ),
        };
        let goal_hint =
            (!lesson.is_free_practice()).then(|| format!("мақсат {:.0}", lesson.goal_wpm));
        let acc_hint =
            (!lesson.is_free_practice()).then(|| format!("мақсат {:.0}%", lesson.goal_accuracy));

        let stats = h_flex()
            .items_stretch()
            .gap(px(12.0))
            .child(p.stat(
                "Жылдамдық, WPM",
                format!("{:.0}", self.state.wpm(now)),
                goal_hint,
            ))
            .child(p.stat("Дәлдік", format!("{:.0}%", self.state.accuracy()), acc_hint))
            .child(p.stat(time_label, time_value, None))
            .child(p.stat(
                "Сөздер",
                format!(
                    "{}/{}",
                    self.state.current_word().min(self.state.word_count()),
                    if self.state.time_limit().is_some() {
                        "∞".to_string()
                    } else {
                        self.state.word_count().to_string()
                    }
                ),
                None,
            ));

        let typing = self.render_typing_area(window, cx);
        let emulator = self.profile.settings.emulator;

        let lesson_card = p
            .card()
            .p(px(28.0))
            .gap(px(18.0))
            .child(
                h_flex()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        // Long hints wrap instead of pushing the tag out of the card.
                        h_flex()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap(px(8.0))
                            .text_sm()
                            .text_color(p.muted_foreground)
                            .child(Icon::new(IconName::Info).small().flex_none())
                            .child(div().flex_1().min_w(px(0.0)).child(
                                if lesson.hint.is_empty() {
                                    "Бос орын — келесі сөз. Backspace — түзету."
                                } else {
                                    lesson.hint
                                },
                            )),
                    )
                    .child(if emulator {
                        mode_tag(ColorName::Blue).child("эмулятор: QWERTY → қазақша")
                    } else {
                        mode_tag(ColorName::Purple).child("жүйелік «Қазақша» енгізу")
                    }),
            )
            .child(
                Progress::new("lesson-progress")
                    .small()
                    .value(self.state.progress(now) * 100.0),
            )
            .child(div().flex().justify_center().child(typing));

        let keyboard = self.profile.settings.show_keyboard.then(|| {
            div()
                .flex()
                .justify_center()
                .child(virtual_keyboard::render(KeyboardProps {
                    script: self.script(),
                    next: self.state.expected_char(),
                    flash: self.flash.map(|(f, _)| f),
                    heat: None,
                    compact: false,
                }))
        });
        let hands = self.profile.settings.show_hands.then(|| {
            div()
                .flex()
                .justify_center()
                .child(hands::render(HandsProps {
                    script: self.script(),
                    next: self.state.expected_char(),
                    flash: self.flash.map(|(f, _)| f),
                    heat: None,
                }))
        });

        v_flex()
            .gap(px(16.0))
            .child(stats)
            .child(lesson_card)
            .children(keyboard)
            .children(hands)
            .into_any_element()
    }

    // ---- results -------------------------------------------------------

    fn render_results(
        &self,
        summary: &Summary,
        passed: bool,
        cx: &mut Context<Self>,
        p: Palette,
    ) -> AnyElement {
        let lesson = &LESSONS[self.lesson];

        let verdict = if lesson.is_free_practice() {
            Tag::secondary().child("еркін жаттығу")
        } else if passed {
            Tag::success().child(format!(
                "сабақ өтті · мақсат {:.0} wpm, {:.0}%",
                lesson.goal_wpm, lesson.goal_accuracy
            ))
        } else {
            Tag::danger().child(format!(
                "мақсатқа жетпеді · {:.0} wpm және {:.0}% қажет",
                lesson.goal_wpm, lesson.goal_accuracy
            ))
        };

        let header = h_flex()
            .justify_between()
            .child(
                v_flex()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Нәтиже"),
                    )
                    .child(h_flex().gap(px(8.0)).child(verdict).when_some(
                        self.source,
                        |el, src| {
                            el.child(
                                div()
                                    .text_sm()
                                    .text_color(p.muted_foreground)
                                    .child(format!("— {src}")),
                            )
                        },
                    )),
            )
            .child(
                h_flex()
                    .gap(px(8.0))
                    .child(
                        Button::new("r-again")
                            .outline()
                            .icon(IconName::RotateCw)
                            .label("Қайталау")
                            .tooltip("Tab, содан соң Enter")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.restart();
                                window.focus(&this.focus, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("r-next")
                            .primary()
                            .icon(IconName::ArrowRight)
                            .label("Келесі сабақ")
                            .tooltip("Enter")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.next_lesson();
                                window.focus(&this.focus, cx);
                                cx.notify();
                            })),
                    ),
            );

        let stats = h_flex()
            .items_stretch()
            .gap(px(12.0))
            .child(p.stat("WPM", format!("{:.0}", summary.wpm), None))
            .child(p.stat("Дәлдік", format!("{:.0}%", summary.accuracy), None))
            .child(p.stat("Raw WPM", format!("{:.0}", summary.raw_wpm), None))
            .child(p.stat("Тұрақтылық", format!("{:.0}%", summary.consistency), None))
            .child(p.stat(
                "Уақыт",
                format!("{:.1}с", summary.seconds),
                Some(format!(
                    "дұрыс {} · қате {} · артық {} · өткізілген {}",
                    summary.correct_chars,
                    summary.incorrect_chars,
                    summary.extra_chars,
                    summary.missed_chars
                )),
            ));

        // per-second raw WPM bars
        let max = summary.wpm_history.iter().cloned().fold(1.0_f32, f32::max);
        let chart = p
            .card()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Секунд сайынғы жылдамдық"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.muted_foreground)
                            .child(format!("ең жоғары {max:.0} wpm")),
                    ),
            )
            .child(h_flex().items_end().gap(px(3.0)).h(px(110.0)).children(
                summary.wpm_history.iter().map(|w| {
                    div()
                        .flex_1()
                        .max_w(px(22.0))
                        .h(relative((w / max).max(0.03)))
                        .rounded_t(px(3.0))
                        .bg(p.chart)
                }),
            ));

        let script = self.script();
        let mut heat: HashMap<char, f32> = HashMap::new();
        // Space counts as a miss when it submits a wrong word; that error is
        // already on the letter, so keep the space bar and thumbs out of the heat.
        let letters = || {
            summary
                .key_stats
                .iter()
                .filter(|(ch, _)| !ch.is_whitespace())
        };
        for (ch, st) in letters() {
            *heat.entry(fold_case(*ch, script)).or_default() += st.error_rate();
        }
        let problems = summary.problem_keys(8);
        let finger_heat =
            hands::finger_heat(letters().map(|(ch, st)| (*ch, st.hits, st.misses)), script);

        let heatmap = p
            .card()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Қате жылу картасы"),
            )
            .child(virtual_keyboard::render(KeyboardProps {
                script,
                next: None,
                flash: None,
                heat: Some(&heat),
                compact: true,
            }))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Саусақ қателері"),
            )
            .child(
                div()
                    .flex()
                    .justify_center()
                    .child(hands::render(HandsProps {
                        script,
                        next: None,
                        flash: None,
                        heat: Some(finger_heat),
                    })),
            );

        let problem_list = p
            .card()
            .flex_1()
            .min_w(px(240.0))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Қиын пернелер"),
            )
            .children(problems.iter().map(|(ch, st)| {
                let share = st.error_rate().min(1.0);
                v_flex()
                    .gap(px(4.0))
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                div()
                                    .font_family(self.font_family.clone())
                                    .text_size(px(18.0))
                                    .text_color(p.danger)
                                    .child(if *ch == ' ' {
                                        "␣".to_string()
                                    } else {
                                        ch.to_string()
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.muted_foreground)
                                    .child(format!("{} қате / {}", st.misses, st.hits)),
                            ),
                    )
                    .child(
                        div()
                            .h(px(4.0))
                            .w_full()
                            .rounded(px(2.0))
                            .bg(p.muted)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(share))
                                    .rounded(px(2.0))
                                    .bg(p.danger),
                            ),
                    )
            }))
            .when(problems.is_empty(), |el| {
                el.child(
                    h_flex()
                        .gap(px(6.0))
                        .text_color(p.success)
                        .child(Icon::new(IconName::CircleCheck).small())
                        .child("қате жоқ"),
                )
            });

        v_flex()
            .gap(px(16.0))
            .child(header)
            .child(stats)
            .child(chart)
            .child(
                // Narrow windows: the hard-keys card wraps under the heatmap.
                h_flex()
                    .flex_wrap()
                    .gap(px(12.0))
                    .items_start()
                    .child(heatmap)
                    .child(problem_list),
            )
            .into_any_element()
    }

    // ---- status bar ----------------------------------------------------

    fn render_status_bar(&self, cx: &mut Context<Self>, p: Palette) -> impl IntoElement + use<> {
        let hint = |keys: &'static [&'static str], label: &'static str| {
            h_flex()
                .gap(px(4.0))
                .children(keys.iter().map(|k| Kbd::label(*k)))
                .child(div().pl(px(2.0)).child(label))
        };
        StatusBar::new()
            .left(
                h_flex()
                    .gap(px(14.0))
                    .text_xs()
                    .text_color(p.muted_foreground)
                    .child(hint(&["Tab", "Enter"], "қайта бастау"))
                    .child(hint(&["Esc"], "қайта"))
                    .child(hint(&["Ctrl", "N"], "келесі"))
                    .child(hint(&["Ctrl", "B"], "сабақтар")),
            )
            .right(
                h_flex()
                    .gap(px(10.0))
                    .text_xs()
                    .text_color(p.muted_foreground)
                    .child(match self.script() {
                        Script::Cyrillic => "кирилл",
                        Script::Latin => "latyn",
                    })
                    .child("·")
                    .child(self.font_family.clone())
                    .child(
                        Button::new("open-onboarding")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Info)
                            .tooltip("Бағдарламамен танысу")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_onboarding(window, cx);
                            })),
                    ),
            )
    }
}
