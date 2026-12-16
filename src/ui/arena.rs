//! Root view: typing arena with smooth caret, live HUD, lesson selector,
//! results screen, and both keyboard input paths (OS text input and the
//! QWERTY→Kazakh emulator).

use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, ClickEvent, Context, ElementInputHandler,
    EntityInputHandler, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Pixels, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Task, UTF16Selection, Window, canvas, div, font, pulsating_between, px, relative,
};

use gpui::prelude::FluentBuilder;

use super::theme::{
    ACCENT, ARENA_MAX_WIDTH, BG, ERROR, ERROR_EXTRA, FONT_SIZE, LINE_HEIGHT, SUB_PANEL, SUCCESS,
    TEXT, UNTYPED, VISIBLE_LINES, c, ca,
};
use super::virtual_keyboard::{self, Flash, KeyboardProps};
use crate::curriculum::lessons::{self, LESSONS, STAGES, is_unlocked};
use crate::engine::typing_state::{CharState, InputOutcome, Summary, TypingState};
use crate::keyboard::layout::{Script, find_char, fold_case, translate};
use crate::storage::{HistoryEntry, Profile};

const FLASH_DURATION: Duration = Duration::from_millis(160);
const HUD_FADE_AFTER_INPUT: Duration = Duration::from_millis(1800);
/// Caret / scroll smoothing rate (1/s). Higher = snappier.
const SMOOTHING: f32 = 28.0;

enum Screen {
    Typing,
    Results { summary: Box<Summary>, passed: bool },
    Menu { selected: usize },
}

pub struct Trainer {
    focus: FocusHandle,
    profile: Profile,
    font_family: SharedString,
    lesson: usize,
    state: TypingState,
    source: Option<&'static str>,
    screen: Screen,
    tab_armed: bool,
    flash: Option<(Flash, Instant)>,
    // animation state, in (line, column) units
    caret_line: f32,
    caret_col: f32,
    scroll: f32,
    last_frame: Instant,
    snap_caret: bool,
    menu_scroll: ScrollHandle,
    _ticker: Task<()>,
}

impl Trainer {
    pub fn new(font_family: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let profile = Profile::load();
        let lesson = profile
            .last_lesson
            .as_deref()
            .and_then(lessons::lesson_index)
            .unwrap_or(0);

        // 20 Hz heartbeat: timed-test deadlines, live HUD numbers, key flashes.
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let alive = this.update(cx, |this, cx| this.heartbeat(cx));
                if alive.is_err() {
                    break;
                }
            }
        });

        let mut this = Self {
            focus,
            profile,
            font_family,
            lesson,
            state: TypingState::new(Vec::new(), None),
            source: None,
            screen: Screen::Typing,
            tab_armed: false,
            flash: None,
            caret_line: 0.0,
            caret_col: 0.0,
            scroll: 0.0,
            last_frame: Instant::now(),
            snap_caret: true,
            menu_scroll: ScrollHandle::new(),
            _ticker: ticker,
        };
        this.start_lesson(lesson);
        this
    }

    fn script(&self) -> Script {
        self.profile.settings.script
    }

    fn start_lesson(&mut self, index: usize) {
        let index = index.min(LESSONS.len() - 1);
        let lesson = &LESSONS[index];
        let mut rng = rand::rng();
        let text = lessons::generate(lesson, self.script(), &mut rng);
        self.lesson = index;
        self.source = text.source;
        self.state = TypingState::new(
            text.words,
            lesson.time_limit().map(|s| Duration::from_secs(s as u64)),
        );
        self.screen = Screen::Typing;
        self.tab_armed = false;
        self.flash = None;
        self.snap_caret = true;
        if self.profile.last_lesson.as_deref() != Some(lesson.id) {
            self.profile.last_lesson = Some(lesson.id.to_string());
            self.profile.save();
        }
    }

    fn restart(&mut self) {
        self.start_lesson(self.lesson);
    }

    fn next_lesson(&mut self) {
        let next = (self.lesson + 1).min(LESSONS.len() - 1);
        let target = if is_unlocked(next, |id| self.profile.is_passed(id)) {
            next
        } else {
            self.lesson
        };
        self.start_lesson(target);
    }

    fn heartbeat(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let typing = matches!(self.screen, Screen::Typing);
        if typing && self.state.is_started() && !self.state.is_finished() {
            self.state.tick(now);
            if self.state.is_finished() {
                self.finish();
            }
            cx.notify();
        } else if let Some((_, at)) = self.flash
            && now - at > FLASH_DURATION
        {
            self.flash = None;
            cx.notify();
        }
    }

    /// Single entry point for typed characters, from either input path.
    fn feed(&mut self, ch: char, cx: &mut Context<Self>) {
        if !matches!(self.screen, Screen::Typing) {
            return;
        }
        let now = Instant::now();
        let outcome = self.state.type_char(ch, now);
        if outcome == InputOutcome::Ignored {
            return;
        }
        if let Some(pos) = find_char(ch, self.script()) {
            self.flash = Some((
                Flash {
                    row: pos.row,
                    col: pos.col,
                    correct: outcome == InputOutcome::Correct,
                },
                now,
            ));
        }
        // Timed tests never run out of words.
        if self.state.time_limit().is_some()
            && self.state.word_count() - self.state.current_word() < 40
        {
            let more = lessons::more_words(60, self.script(), &mut rand::rng());
            self.state.append_words(more);
        }
        if self.state.is_finished() {
            self.finish();
        }
        cx.notify();
    }

    fn finish(&mut self) {
        let lesson = &LESSONS[self.lesson];
        let summary = self.state.summary(Instant::now());
        let passed = lesson.passed(summary.wpm, summary.accuracy);
        let entry = HistoryEntry {
            lesson: lesson.id.to_string(),
            wpm: summary.wpm,
            raw_wpm: summary.raw_wpm,
            accuracy: summary.accuracy,
            consistency: summary.consistency,
            seconds: summary.seconds,
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
        };
        let script = self.script();
        let misses: Vec<(char, u32)> = summary
            .key_stats
            .iter()
            .filter(|(_, s)| s.misses > 0)
            .map(|(ch, s)| (fold_case(*ch, script), s.misses))
            .collect();
        self.profile.record(entry, passed, misses);
        self.profile.save();
        self.screen = Screen::Results {
            summary: Box::new(summary),
            passed,
        };
        self.tab_armed = false;
    }

    fn open_menu(&mut self) {
        self.screen = Screen::Menu {
            selected: self.lesson,
        };
        self.menu_scroll
            .scroll_to_item(self.menu_row_for(self.lesson));
    }

    /// Row index in the menu list (stage headers are rows too).
    fn menu_row_for(&self, lesson: usize) -> usize {
        lesson + LESSONS[lesson].stage as usize
    }

    fn toggle_script(&mut self) {
        self.profile.settings.script = match self.script() {
            Script::Cyrillic => Script::Latin,
            Script::Latin => Script::Cyrillic,
        };
        self.profile.save();
        if matches!(self.screen, Screen::Typing) {
            self.restart();
        }
    }

    fn toggle_emulator(&mut self) {
        self.profile.settings.emulator = !self.profile.settings.emulator;
        self.profile.save();
    }

    fn toggle_keyboard(&mut self) {
        self.profile.settings.show_keyboard = !self.profile.settings.show_keyboard;
        self.profile.save();
    }

    // ---- keyboard ------------------------------------------------------

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let m = ks.modifiers;

        if m.platform {
            return; // leave cmd-shortcuts (cmd-q, …) to the keymap
        }
        if m.control {
            let handled = match key {
                "l" => {
                    self.toggle_script();
                    true
                }
                "e" => {
                    self.toggle_emulator();
                    true
                }
                "k" => {
                    self.toggle_keyboard();
                    true
                }
                "backspace" | "w" => self.state.delete_word(),
                _ => false,
            };
            if handled {
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }

        match &mut self.screen {
            Screen::Menu { selected } => {
                match key {
                    "up" => *selected = selected.saturating_sub(1),
                    "down" => *selected = (*selected + 1).min(LESSONS.len() - 1),
                    "enter" => {
                        let ix = *selected;
                        if is_unlocked(ix, |id| self.profile.is_passed(id)) {
                            self.start_lesson(ix);
                        }
                    }
                    "escape" => self.screen = Screen::Typing,
                    _ => {}
                }
                if let Screen::Menu { selected } = self.screen {
                    self.menu_scroll.scroll_to_item(self.menu_row_for(selected));
                }
                cx.stop_propagation();
            }
            Screen::Results { .. } => {
                match key {
                    "tab" => self.tab_armed = true,
                    "enter" if self.tab_armed => self.restart(),
                    "enter" => self.next_lesson(),
                    "escape" => self.open_menu(),
                    _ => self.tab_armed = false,
                }
                cx.stop_propagation();
            }
            Screen::Typing => {
                match key {
                    "escape" => self.open_menu(),
                    "tab" => self.tab_armed = true,
                    "enter" => {
                        if self.tab_armed {
                            self.restart();
                        }
                    }
                    "backspace" => {
                        if m.alt {
                            self.state.delete_word();
                        } else {
                            self.state.backspace();
                        }
                    }
                    _ => {
                        self.tab_armed = false;
                        // Virtual Layout Emulator: physical key → Kazakh char.
                        // Stopping propagation tells the platform the key was
                        // handled, so the OS does not also insert text for it.
                        if self.profile.settings.emulator
                            && !m.alt
                            && let Some(ch) = translate(key, m.shift, self.script())
                        {
                            self.feed(ch, cx);
                            cx.stop_propagation();
                        }
                        return;
                    }
                }
                cx.stop_propagation();
            }
        }
        cx.notify();
    }

    // ---- layout --------------------------------------------------------

    /// Greedy word wrap into lines of at most `cols` monospace cells.
    /// Returns, for each line, the word indices it contains.
    fn wrap(&self, cols: usize) -> Vec<Vec<usize>> {
        let mut lines: Vec<Vec<usize>> = vec![Vec::new()];
        let mut used = 0;
        for i in 0..self.state.word_count() {
            let width = self.state.word(i).len().max(self.state.typed_len(i)) + 1;
            if used + width > cols && used > 0 {
                lines.push(Vec::new());
                used = 0;
            }
            lines.last_mut().unwrap().push(i);
            used += width;
        }
        lines
    }

    fn render_word(&self, index: usize, cell: f32, is_current: bool) -> AnyElement {
        let erroneous = self.state.word_has_error(index);
        let mut word = div().flex().flex_row();
        for (ch, st) in self.state.word_states(index) {
            let color = match st {
                CharState::Untyped => c(UNTYPED),
                CharState::Correct => c(TEXT),
                CharState::Corrected => c(TEXT),
                CharState::Incorrect => c(ERROR),
                CharState::Extra => c(ERROR_EXTRA),
            };
            let mut glyph = div()
                .w(px(cell))
                .flex()
                .justify_center()
                .text_color(color)
                .child(ch.to_string());
            if st == CharState::Corrected {
                // subtle marker for characters that needed a correction
                glyph = glyph.border_b_1().border_color(ca(ACCENT, 0.35));
            }
            word = word.child(glyph);
        }
        if erroneous && !is_current {
            word = word.border_b_2().border_color(ca(ERROR, 0.7));
        }
        div()
            .flex()
            .flex_row()
            .child(word)
            .child(div().w(px(cell)))
            .into_any_element()
    }

    fn render_arena(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text_system = window.text_system();
        let font_id = text_system.resolve_font(&font(self.font_family.clone()));
        let cell = text_system
            .advance(font_id, px(FONT_SIZE), 'м')
            .map(|s| f32::from(s.width))
            .unwrap_or(FONT_SIZE * 0.6)
            .max(FONT_SIZE * 0.5);
        let viewport = f32::from(window.viewport_size().width);
        let width = (viewport - 80.0).clamp(300.0, ARENA_MAX_WIDTH);
        let cols = ((width / cell).floor() as usize).max(10);

        let lines = self.wrap(cols);
        let (cur_word, cur_offset) = self.state.caret();
        let mut caret_line = 0;
        let mut caret_col = 0;
        for (li, line) in lines.iter().enumerate() {
            if let Some(pos) = line.iter().position(|&w| w == cur_word) {
                caret_line = li;
                caret_col = line[..pos]
                    .iter()
                    .map(|&w| self.state.word(w).len().max(self.state.typed_len(w)) + 1)
                    .sum::<usize>()
                    + cur_offset;
                break;
            }
        }
        // Keep the caret on the middle line once the first line is done.
        let target_scroll = caret_line.saturating_sub(1) as f32;

        // Frame-rate independent exponential smoothing.
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        if self.snap_caret {
            self.caret_line = caret_line as f32;
            self.caret_col = caret_col as f32;
            self.scroll = target_scroll;
            self.snap_caret = false;
        } else {
            let k = 1.0 - (-SMOOTHING * dt).exp();
            self.caret_line += (caret_line as f32 - self.caret_line) * k;
            self.caret_col += (caret_col as f32 - self.caret_col) * k;
            self.scroll += (target_scroll - self.scroll) * k;
        }
        let settled = (self.caret_line - caret_line as f32).abs() < 0.01
            && (self.caret_col - caret_col as f32).abs() < 0.01
            && (self.scroll - target_scroll).abs() < 0.005;
        if settled {
            self.caret_line = caret_line as f32;
            self.caret_col = caret_col as f32;
            self.scroll = target_scroll;
        } else {
            window.request_animation_frame();
        }

        let first = self.scroll.floor().max(0.0) as usize;
        let frac = self.scroll - first as f32;
        let mut text = div()
            .absolute()
            .left_0()
            .top(px(-frac * LINE_HEIGHT))
            .flex()
            .flex_col();
        for line in lines.iter().skip(first).take(VISIBLE_LINES + 1) {
            let mut row = div().h(px(LINE_HEIGHT)).flex().flex_row().items_center();
            for &w in line {
                row = row.child(self.render_word(w, cell, w == cur_word));
            }
            text = text.child(row);
        }

        let idle = self
            .state
            .last_input()
            .is_none_or(|t| now - t > Duration::from_millis(900));
        let caret = div()
            .absolute()
            .left(px(self.caret_col * cell - 1.0))
            .top(px((self.caret_line - self.scroll) * LINE_HEIGHT
                + (LINE_HEIGHT - FONT_SIZE * 1.25) / 2.0))
            .w(px(3.0))
            .h(px(FONT_SIZE * 1.25))
            .rounded(px(2.0))
            .bg(c(ACCENT));
        let caret: AnyElement = if idle && !self.state.is_finished() {
            caret
                .with_animation(
                    "caret-blink",
                    Animation::new(Duration::from_millis(1100))
                        .repeat()
                        .with_easing(pulsating_between(0.15, 1.0)),
                    |el, delta| el.opacity(delta),
                )
                .into_any_element()
        } else {
            caret.into_any_element()
        };

        // Invisible element that registers the platform text-input handler, so
        // OS-level Kazakh input (and IME) is delivered to `replace_text_in_range`.
        let entity = cx.entity();
        let focus = self.focus.clone();
        let input_sink = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
            },
        )
        .absolute()
        .size_full();

        div()
            .relative()
            .w(px(cols as f32 * cell))
            .h(px(LINE_HEIGHT * VISIBLE_LINES as f32))
            .overflow_hidden()
            .font_family(self.font_family.clone())
            .text_size(px(FONT_SIZE))
            .child(input_sink)
            .child(text)
            .child(caret)
    }

    // ---- sections ------------------------------------------------------

    fn render_topbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let s = &self.profile.settings;
        let toggle = |id: &'static str, label: String, on: bool| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .text_color(if on { c(ACCENT) } else { c(UNTYPED) })
                .hover(|st| st.text_color(c(TEXT)).bg(c(SUB_PANEL)))
                .child(label)
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(6.0))
                    .child(div().text_size(px(26.0)).text_color(c(TEXT)).child("qz"))
                    .child(
                        div()
                            .text_size(px(26.0))
                            .text_color(c(ACCENT))
                            .child("keyboard"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(c(UNTYPED))
                            .child("қазақша теру"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .text_size(px(13.0))
                    .child(
                        toggle(
                            "t-lessons",
                            "☰ сабақтар".into(),
                            matches!(self.screen, Screen::Menu { .. }),
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                if matches!(this.screen, Screen::Menu { .. }) {
                                    this.screen = Screen::Typing;
                                } else {
                                    this.open_menu();
                                }
                                window.focus(&this.focus, cx);
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        toggle(
                            "t-script",
                            match s.script {
                                Script::Cyrillic => "кирилл".into(),
                                Script::Latin => "latyn".into(),
                            },
                            true,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.toggle_script();
                                window.focus(&this.focus, cx);
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        toggle(
                            "t-emu",
                            format!(
                                "эмулятор {}",
                                if s.emulator {
                                    "қосулы"
                                } else {
                                    "өшірулі"
                                }
                            ),
                            s.emulator,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.toggle_emulator();
                                window.focus(&this.focus, cx);
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        toggle("t-kb", "⌨ пернетақта".into(), s.show_keyboard).on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.toggle_keyboard();
                                window.focus(&this.focus, cx);
                                cx.notify();
                            }),
                        ),
                    ),
            )
    }

    fn render_hud(&self) -> impl IntoElement + use<> {
        let now = Instant::now();
        let lesson = &LESSONS[self.lesson];
        let typing_actively = self
            .state
            .last_input()
            .is_some_and(|t| now - t < HUD_FADE_AFTER_INPUT)
            && !self.state.is_finished();

        let primary = if let Some(rem) = self.state.remaining(now) {
            format!("{}", rem.as_secs_f32().ceil() as u32)
        } else {
            format!(
                "{}/{}",
                self.state.current_word().min(self.state.word_count()),
                self.state.word_count()
            )
        };
        let stat = |label: &'static str, value: String| {
            div()
                .flex()
                .items_baseline()
                .gap(px(5.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(c(UNTYPED))
                        .child(label),
                )
                .child(div().text_size(px(20.0)).text_color(c(ACCENT)).child(value))
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .opacity(if typing_actively { 0.35 } else { 1.0 })
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_color(c(UNTYPED))
                                    .text_size(px(13.0))
                                    .child(lesson.id),
                            )
                            .child(
                                div()
                                    .text_color(c(TEXT))
                                    .text_size(px(16.0))
                                    .child(lesson.title),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(22.0))
                            .child(stat("", primary))
                            .child(stat("wpm", format!("{:.0}", self.state.wpm(now))))
                            .child(stat("дәлдік", format!("{:.0}%", self.state.accuracy()))),
                    ),
            )
            .child(
                div()
                    .h(px(3.0))
                    .w_full()
                    .rounded(px(2.0))
                    .bg(c(SUB_PANEL))
                    .child(
                        div()
                            .h_full()
                            .w(relative(self.state.progress(now)))
                            .rounded(px(2.0))
                            .bg(c(ACCENT)),
                    ),
            )
            .when_some(Some(lesson.hint).filter(|h| !h.is_empty()), |el, hint| {
                el.child(div().text_size(px(13.0)).text_color(c(UNTYPED)).child(hint))
            })
    }

    fn render_results(
        &self,
        summary: &Summary,
        passed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lesson = &LESSONS[self.lesson];
        let big = |label: &'static str, value: String| {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(20.0))
                        .text_color(c(UNTYPED))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(56.0))
                        .line_height(px(60.0))
                        .text_color(c(ACCENT))
                        .child(value),
                )
        };
        let small = |label: &'static str, value: String| {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(c(UNTYPED))
                        .child(label),
                )
                .child(div().text_size(px(22.0)).text_color(c(ACCENT)).child(value))
        };

        // per-second raw WPM bars
        let max = summary.wpm_history.iter().cloned().fold(1.0_f32, f32::max);
        let graph = div()
            .flex()
            .items_end()
            .gap(px(2.0))
            .h(px(80.0))
            .flex_1()
            .children(summary.wpm_history.iter().map(|w| {
                div()
                    .flex_1()
                    .max_w(px(18.0))
                    .h(relative((w / max).max(0.02)))
                    .rounded_t(px(2.0))
                    .bg(ca(ACCENT, 0.55))
            }));

        let script = self.script();
        let mut heat: HashMap<char, f32> = HashMap::new();
        for (ch, st) in &summary.key_stats {
            *heat.entry(fold_case(*ch, script)).or_default() += st.error_rate();
        }
        let problems = summary.problem_keys(8);

        let verdict = if lesson.is_free_practice() {
            div()
        } else if passed {
            div().text_color(c(SUCCESS)).child(format!(
                "✓ сабақ өтті — келесі сабақ ашылды (мақсат: {:.0} wpm, {:.0}%)",
                lesson.goal_wpm, lesson.goal_accuracy
            ))
        } else {
            div().text_color(c(ERROR)).child(format!(
                "мақсатқа жетпеді: {:.0} wpm және {:.0}% дәлдік қажет",
                lesson.goal_wpm, lesson.goal_accuracy
            ))
        };

        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px(px(14.0))
                .py(px(8.0))
                .rounded(px(6.0))
                .bg(c(SUB_PANEL))
                .text_color(c(TEXT))
                .cursor_pointer()
                .hover(|s| s.bg(c(ACCENT)).text_color(c(BG)))
                .child(label)
        };

        div()
            .w_full()
            .max_w(px(ARENA_MAX_WIDTH))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .flex()
                    .gap(px(40.0))
                    .items_end()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(big("wpm", format!("{:.0}", summary.wpm)))
                            .child(big("дәлдік", format!("{:.0}%", summary.accuracy))),
                    )
                    .child(graph),
            )
            .child(
                div()
                    .flex()
                    .gap(px(40.0))
                    .child(small("сабақ", format!("{} {}", lesson.id, lesson.title)))
                    .child(small("raw", format!("{:.0}", summary.raw_wpm)))
                    .child(small("тұрақтылық", format!("{:.0}%", summary.consistency)))
                    .child(small("уақыт", format!("{:.1}с", summary.seconds)))
                    .child(small(
                        "таңбалар",
                        format!(
                            "{}/{}/{}/{}",
                            summary.correct_chars,
                            summary.incorrect_chars,
                            summary.extra_chars,
                            summary.missed_chars
                        ),
                    )),
            )
            .when_some(self.source, |el, src| {
                el.child(
                    div()
                        .text_color(c(UNTYPED))
                        .text_size(px(13.0))
                        .child(format!("— {src}")),
                )
            })
            .child(div().text_size(px(15.0)).child(verdict))
            .child(
                div()
                    .flex()
                    .gap(px(28.0))
                    .items_start()
                    .child(virtual_keyboard::render(KeyboardProps {
                        script,
                        next: None,
                        flash: None,
                        heat: Some(&heat),
                        compact: true,
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(c(UNTYPED))
                                    .child("қиын пернелер"),
                            )
                            .children(problems.iter().map(|(ch, st)| {
                                div()
                                    .flex()
                                    .gap(px(10.0))
                                    .font_family(self.font_family.clone())
                                    .child(
                                        div()
                                            .w(px(28.0))
                                            .text_color(c(ERROR))
                                            .text_size(px(20.0))
                                            .child(if *ch == ' ' {
                                                "␣".to_string()
                                            } else {
                                                ch.to_string()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_color(c(UNTYPED))
                                            .text_size(px(13.0))
                                            .child(format!("{} қате / {}", st.misses, st.hits)),
                                    )
                            }))
                            .when(problems.is_empty(), |el| {
                                el.child(div().text_color(c(SUCCESS)).child("қате жоқ ✓"))
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .text_size(px(14.0))
                    .child(button("r-next", "келесі сабақ  ⏎").on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.next_lesson();
                            window.focus(&this.focus, cx);
                            cx.notify();
                        },
                    )))
                    .child(button("r-again", "қайталау  ⇥ + ⏎").on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.restart();
                            window.focus(&this.focus, cx);
                            cx.notify();
                        },
                    )))
                    .child(button("r-menu", "сабақтар  esc").on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.open_menu();
                            window.focus(&this.focus, cx);
                            cx.notify();
                        },
                    ))),
            )
            .into_any_element()
    }

    fn render_menu(&self, selected: usize, cx: &mut Context<Self>) -> AnyElement {
        let mut rows: Vec<AnyElement> = Vec::new();
        for stage in &STAGES {
            rows.push(
                div()
                    .pt(px(14.0))
                    .pb(px(4.0))
                    .text_size(px(12.0))
                    .text_color(c(ACCENT))
                    .child(format!("{}-кезең · {}", stage.number, stage.title))
                    .into_any_element(),
            );
            for (ix, lesson) in LESSONS
                .iter()
                .enumerate()
                .filter(|(_, l)| l.stage == stage.number)
            {
                let unlocked = is_unlocked(ix, |id| self.profile.is_passed(id));
                let record = self.profile.lessons.get(lesson.id);
                let status = match record {
                    Some(r) if r.passed && !lesson.is_free_practice() => {
                        format!("✓ {:.0} wpm · {:.0}%", r.best_wpm, r.best_accuracy)
                    }
                    Some(r) => format!("{:.0} wpm · {:.0}%", r.best_wpm, r.best_accuracy),
                    None if unlocked => String::new(),
                    None => "🔒".to_string(),
                };
                let is_sel = ix == selected;
                rows.push(
                    div()
                        .id(("lesson", ix))
                        .flex()
                        .justify_between()
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .when(is_sel, |el| el.bg(c(SUB_PANEL)))
                        .when(unlocked, |el| {
                            el.cursor_pointer().hover(|s| s.bg(c(SUB_PANEL)))
                        })
                        .text_color(if !unlocked {
                            c(UNTYPED)
                        } else if ix == self.lesson {
                            c(ACCENT)
                        } else {
                            c(TEXT)
                        })
                        .child(
                            div()
                                .flex()
                                .gap(px(12.0))
                                .child(div().w(px(32.0)).text_color(c(UNTYPED)).child(lesson.id))
                                .child(lesson.title),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c(UNTYPED))
                                .child(status),
                        )
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            if is_unlocked(ix, |id| this.profile.is_passed(id)) {
                                this.start_lesson(ix);
                            }
                            window.focus(&this.focus, cx);
                            cx.notify();
                        }))
                        .into_any_element(),
                );
            }
        }

        div()
            .id("lesson-menu")
            .w_full()
            .max_w(px(720.0))
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.menu_scroll)
            .flex()
            .flex_col()
            .text_size(px(15.0))
            .children(rows)
            .into_any_element()
    }

    fn render_footer(&self) -> impl IntoElement + use<> {
        let s = &self.profile.settings;
        let note = if s.emulator {
            "эмулятор: жүйе пернетақтасы QWERTY болса да, қазақ пернетақтасымен теріңіз"
        } else {
            "эмулятор өшірулі: жүйеде «Қазақша» енгізу көзін таңдаңыз"
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .text_size(px(11.0))
            .text_color(c(UNTYPED))
            .child(note)
            .child("tab + enter — қайта бастау · esc — сабақтар · ctrl+l — әліпби · ctrl+e — эмулятор · ctrl+k — пернетақта")
    }
}

impl Focusable for Trainer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Trainer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if let Some((_, at)) = self.flash
            && now - at > FLASH_DURATION
        {
            self.flash = None;
        }

        let body: AnyElement = match &self.screen {
            Screen::Typing => {
                let arena = self.render_arena(window, cx);
                let keyboard = self.profile.settings.show_keyboard.then(|| {
                    virtual_keyboard::render(KeyboardProps {
                        script: self.script(),
                        next: self.state.expected_char(),
                        flash: self.flash.map(|(f, _)| f),
                        heat: None,
                        compact: false,
                    })
                });
                div()
                    .w_full()
                    .max_w(px(ARENA_MAX_WIDTH))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(28.0))
                    .child(self.render_hud())
                    .child(arena)
                    .children(keyboard)
                    .into_any_element()
            }
            Screen::Results { summary, passed } => self.render_results(summary, *passed, cx),
            Screen::Menu { selected } => self.render_menu(*selected, cx),
        };

        div()
            .key_context("Trainer")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .bg(c(BG))
            .text_color(c(TEXT))
            .font_family(self.font_family.clone())
            .flex()
            .flex_col()
            .items_center()
            .px(px(40.0))
            .py(px(24.0))
            .gap(px(20.0))
            .child(
                div()
                    .w_full()
                    .max_w(px(ARENA_MAX_WIDTH))
                    .child(self.render_topbar(cx)),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(body),
            )
            .child(self.render_footer())
    }
}

/// OS text-input path. Used when the emulator is off and the user has the
/// Kazakh input source active (or any IME). Composition is not shown.
impl EntityInputHandler for Trainer {
    fn text_for_range(
        &mut self,
        _range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        adjusted_range.replace(0..0);
        Some(String::new())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // With the emulator on, characters come from `on_key_down`; ignore the
        // OS text so nothing is counted twice.
        if self.profile.settings.emulator {
            return;
        }
        for ch in text.chars() {
            self.feed(ch, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        _new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
