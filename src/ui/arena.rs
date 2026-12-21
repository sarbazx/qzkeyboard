//! Root view state and the typing area: smooth caret, line scrolling, and
//! both keyboard input paths (OS text input and the QWERTY→Kazakh emulator).
//! The surrounding app shell (sidebar, toolbar, cards, results, status bar)
//! lives in `shell.rs`.

use std::ops::Range;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Context, ElementInputHandler,
    EntityInputHandler, FocusHandle, Focusable, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, Render, SharedString, Styled, Task, UTF16Selection,
    Window, canvas, div, font, pulsating_between, px,
};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};

use super::onboarding::Onboarding;
use super::theme::{FONT_SIZE, LINE_HEIGHT, VISIBLE_LINES};
use super::virtual_keyboard::Flash;
use crate::curriculum::lessons::{self, LESSONS, is_unlocked};
use crate::engine::typing_state::{CharState, InputOutcome, Summary, TypingState};
use crate::keyboard::layout::{Script, find_char, fold_case, translate};
use crate::storage::{HistoryEntry, Profile};

pub(super) const FLASH_DURATION: Duration = Duration::from_millis(160);
/// Caret / scroll smoothing rate (1/s). Higher = snappier.
const SMOOTHING: f32 = 28.0;
pub(super) const SIDEBAR_WIDTH: f32 = 272.0;
pub(super) const CONTENT_MAX_WIDTH: f32 = 980.0;

pub(super) enum Screen {
    Onboarding(Onboarding),
    Typing,
    Results { summary: Box<Summary>, passed: bool },
}

pub struct Trainer {
    pub(super) focus: FocusHandle,
    pub(super) profile: Profile,
    pub(super) font_family: SharedString,
    pub(super) lesson: usize,
    pub(super) state: TypingState,
    pub(super) source: Option<&'static str>,
    pub(super) screen: Screen,
    pub(super) sidebar_collapsed: bool,
    tab_armed: bool,
    pub(super) flash: Option<(Flash, Instant)>,
    // animation state, in (line, column) units
    caret_line: f32,
    caret_col: f32,
    scroll: f32,
    last_frame: Instant,
    snap_caret: bool,
    _ticker: Task<()>,
}

/// Theme colours used by the typing area, copied out of the global theme.
#[derive(Clone, Copy)]
struct Ink {
    typed: Hsla,
    untyped: Hsla,
    error: Hsla,
    caret: Hsla,
}

impl Trainer {
    pub fn new(font_family: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let profile = Profile::load();
        apply_theme_mode(profile.settings.dark_theme, window, cx);
        let lesson = profile
            .last_lesson
            .as_deref()
            .and_then(lessons::lesson_index)
            .unwrap_or(0);

        // 20 Hz heartbeat: timed-test deadlines, live stats, key flashes.
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                if this.update(cx, |this, cx| this.heartbeat(cx)).is_err() {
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
            sidebar_collapsed: false,
            tab_armed: false,
            flash: None,
            caret_line: 0.0,
            caret_col: 0.0,
            scroll: 0.0,
            last_frame: Instant::now(),
            snap_caret: true,
            _ticker: ticker,
        };
        this.start_lesson(lesson);
        if this.profile.needs_onboarding() {
            this.screen = Screen::Onboarding(Onboarding::new());
        }
        this
    }

    pub(super) fn script(&self) -> Script {
        self.profile.settings.script
    }

    pub(super) fn is_lesson_unlocked(&self, index: usize) -> bool {
        is_unlocked(index, |id| self.profile.is_passed(id))
    }

    pub(super) fn start_lesson(&mut self, index: usize) {
        let index = index.min(LESSONS.len() - 1);
        let lesson = &LESSONS[index];
        let text = lessons::generate(lesson, self.script(), &mut rand::rng());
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

    pub(super) fn restart(&mut self) {
        self.start_lesson(self.lesson);
    }

    pub(super) fn next_lesson(&mut self) {
        let next = (self.lesson + 1).min(LESSONS.len() - 1);
        let target = if self.is_lesson_unlocked(next) {
            next
        } else {
            self.lesson
        };
        self.start_lesson(target);
    }

    fn previous_lesson(&mut self) {
        self.start_lesson(self.lesson.saturating_sub(1));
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
        let now = Instant::now();
        let script = self.script();
        if let Screen::Onboarding(state) = &mut self.screen {
            if let Some(correct) = state.type_char(ch, script) {
                self.flash_key(ch, correct, now);
                cx.notify();
            }
            return;
        }
        if !matches!(self.screen, Screen::Typing) {
            return;
        }
        let outcome = self.state.type_char(ch, now);
        if outcome == InputOutcome::Ignored {
            return;
        }
        self.flash_key(ch, outcome == InputOutcome::Correct, now);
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

    fn flash_key(&mut self, ch: char, correct: bool, now: Instant) {
        if let Some(pos) = find_char(ch, self.script()) {
            self.flash = Some((
                Flash {
                    row: pos.row,
                    col: pos.col,
                    correct,
                },
                now,
            ));
        }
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

    pub(super) fn set_script(&mut self, script: Script) {
        if self.script() == script {
            return;
        }
        self.profile.settings.script = script;
        self.profile.save();
        if matches!(self.screen, Screen::Typing) {
            self.restart();
        }
    }

    pub(super) fn set_emulator(&mut self, on: bool) {
        self.profile.settings.emulator = on;
        self.profile.save();
    }

    pub(super) fn set_keyboard(&mut self, on: bool) {
        self.profile.settings.show_keyboard = on;
        self.profile.save();
    }

    pub(super) fn set_hands(&mut self, on: bool) {
        self.profile.settings.show_hands = on;
        self.profile.save();
    }

    pub(super) fn set_dark_theme(&mut self, dark: bool, window: &mut Window, cx: &mut App) {
        self.profile.settings.dark_theme = dark;
        self.profile.save();
        apply_theme_mode(dark, window, cx);
    }

    // ---- keyboard ------------------------------------------------------

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let m = ks.modifiers;

        if m.platform {
            return; // leave cmd-shortcuts (cmd-q, …) to the keymap
        }
        if m.control {
            // Onboarding has no lesson or sidebar: only the settings it
            // mentions and the theme can be switched there.
            if matches!(self.screen, Screen::Onboarding(_)) && !matches!(key, "l" | "e" | "t") {
                return;
            }
            let handled = match key {
                "l" => {
                    let next = match self.script() {
                        Script::Cyrillic => Script::Latin,
                        Script::Latin => Script::Cyrillic,
                    };
                    self.set_script(next);
                    true
                }
                "e" => {
                    self.set_emulator(!self.profile.settings.emulator);
                    true
                }
                "k" => {
                    self.set_keyboard(!self.profile.settings.show_keyboard);
                    true
                }
                "h" => {
                    self.set_hands(!self.profile.settings.show_hands);
                    true
                }
                "t" => {
                    let dark = !self.profile.settings.dark_theme;
                    self.set_dark_theme(dark, window, cx);
                    true
                }
                "b" => {
                    self.sidebar_collapsed = !self.sidebar_collapsed;
                    true
                }
                "n" => {
                    self.next_lesson();
                    true
                }
                "p" => {
                    self.previous_lesson();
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

        match &self.screen {
            Screen::Onboarding(state) => {
                let step = state.step;
                if self.onboarding_key(key, step) {
                    cx.stop_propagation();
                } else {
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
            Screen::Results { .. } => {
                match key {
                    "tab" => self.tab_armed = true,
                    "enter" if self.tab_armed => self.restart(),
                    "enter" => self.next_lesson(),
                    "escape" => self.restart(),
                    _ => self.tab_armed = false,
                }
                cx.stop_propagation();
            }
            Screen::Typing => {
                match key {
                    "escape" => self.restart(),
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

    // ---- typing area ---------------------------------------------------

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

    fn render_word(&self, index: usize, cell: f32, is_current: bool, ink: Ink) -> AnyElement {
        let erroneous = self.state.word_has_error(index);
        let mut word = div().flex().flex_row();
        for (ch, st) in self.state.word_states(index) {
            let color = match st {
                CharState::Untyped => ink.untyped,
                CharState::Correct | CharState::Corrected => ink.typed,
                CharState::Incorrect => ink.error,
                CharState::Extra => ink.error.opacity(0.55),
            };
            let mut glyph = div()
                .w(px(cell))
                .flex()
                .justify_center()
                .text_color(color)
                .child(ch.to_string());
            if st == CharState::Corrected {
                // subtle marker for characters that needed a correction
                glyph = glyph.border_b_1().border_color(ink.caret.opacity(0.4));
            }
            word = word.child(glyph);
        }
        if erroneous && !is_current {
            word = word.border_b_2().border_color(ink.error.opacity(0.7));
        }
        div()
            .flex()
            .flex_row()
            .child(word)
            .child(div().w(px(cell)))
            .into_any_element()
    }

    /// Invisible element that registers the platform text-input handler, so
    /// OS-level Kazakh input (and IME) is delivered to `replace_text_in_range`.
    pub(super) fn input_sink(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let entity = cx.entity();
        let focus = self.focus.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
            },
        )
        .absolute()
        .size_full()
    }

    pub(super) fn render_typing_area(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let ink = Ink {
            typed: theme.foreground,
            untyped: theme.muted_foreground.opacity(0.75),
            error: theme.danger,
            caret: theme.primary,
        };

        let text_system = window.text_system();
        let font_id = text_system.resolve_font(&font(self.font_family.clone()));
        let cell = text_system
            .advance(font_id, px(FONT_SIZE), 'м')
            .map(|s| f32::from(s.width))
            .unwrap_or(FONT_SIZE * 0.6)
            .max(FONT_SIZE * 0.5);
        let sidebar = if self.sidebar_collapsed {
            56.0
        } else {
            SIDEBAR_WIDTH
        };
        let viewport = f32::from(window.viewport_size().width);
        // card padding + page padding
        let width =
            (viewport - sidebar - 2.0 * 32.0 - 2.0 * 28.0).clamp(300.0, CONTENT_MAX_WIDTH - 56.0);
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
                row = row.child(self.render_word(w, cell, w == cur_word, ink));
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
            .bg(ink.caret);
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

        div()
            .relative()
            .w(px(cols as f32 * cell))
            .h(px(LINE_HEIGHT * VISIBLE_LINES as f32))
            .overflow_hidden()
            .font_family(self.font_family.clone())
            .text_size(px(FONT_SIZE))
            .child(self.input_sink(cx))
            .child(text)
            .child(caret)
    }
}

pub(super) fn apply_theme_mode(dark: bool, window: &mut Window, cx: &mut App) {
    let mode = if dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, Some(window), cx);
}

impl Focusable for Trainer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Trainer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((_, at)) = self.flash
            && Instant::now() - at > FLASH_DURATION
        {
            self.flash = None;
        }
        let shell = self.render_shell(window, cx);
        div()
            .key_context("Trainer")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .child(shell)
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
