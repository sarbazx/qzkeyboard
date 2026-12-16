//! UI-agnostic typing state machine: cursor, per-character state, backspace
//! rules, WPM / raw WPM / accuracy / consistency, and the per-key error heatmap.
//!
//! Time is always passed in explicitly (`now: Instant`) so the engine is
//! deterministic under test.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Overtyping beyond this many extra characters per word is ignored.
const MAX_EXTRA: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharState {
    Untyped,
    Correct,
    Incorrect,
    /// Typed past the end of the word before pressing Space.
    Extra,
    /// Correct now, but was wrong at some point (fixed via backspace).
    Corrected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputOutcome {
    Ignored,
    Correct,
    Incorrect,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct KeyStat {
    pub hits: u32,
    pub misses: u32,
}

impl KeyStat {
    pub fn error_rate(&self) -> f32 {
        if self.hits == 0 {
            0.0
        } else {
            self.misses as f32 / self.hits as f32
        }
    }
}

#[derive(Clone, Debug)]
pub struct Summary {
    pub wpm: f32,
    pub raw_wpm: f32,
    pub accuracy: f32,
    pub consistency: f32,
    pub seconds: f32,
    pub correct_chars: u32,
    pub incorrect_chars: u32,
    pub extra_chars: u32,
    pub missed_chars: u32,
    /// Raw WPM for every full second, for the results graph.
    pub wpm_history: Vec<f32>,
    /// Expected character → stats, for the heatmap.
    pub key_stats: HashMap<char, KeyStat>,
}

impl Summary {
    /// Keys sorted by misses, most problematic first.
    pub fn problem_keys(&self, limit: usize) -> Vec<(char, KeyStat)> {
        let mut keys: Vec<(char, KeyStat)> = self
            .key_stats
            .iter()
            .filter(|(c, s)| s.misses > 0 && !c.is_whitespace())
            .map(|(c, s)| (*c, *s))
            .collect();
        keys.sort_by(|a, b| b.1.misses.cmp(&a.1.misses).then(a.0.cmp(&b.0)));
        keys.truncate(limit);
        keys
    }
}

pub struct TypingState {
    words: Vec<Vec<char>>,
    typed: Vec<Vec<char>>,
    ever_wrong: Vec<Vec<bool>>,
    current: usize,
    start: Option<Instant>,
    end: Option<Instant>,
    time_limit: Option<Duration>,
    keystrokes: u32,
    correct_keystrokes: u32,
    key_stats: HashMap<char, KeyStat>,
    /// Keystrokes per elapsed second.
    per_second: Vec<u32>,
    last_input: Option<Instant>,
}

impl TypingState {
    pub fn new(words: Vec<String>, time_limit: Option<Duration>) -> Self {
        let words: Vec<Vec<char>> = words
            .into_iter()
            .filter(|w| !w.is_empty())
            .map(|w| w.chars().collect())
            .collect();
        let ever_wrong = words.iter().map(|w| vec![false; w.len()]).collect();
        Self {
            words,
            typed: vec![Vec::new()],
            ever_wrong,
            current: 0,
            start: None,
            end: None,
            time_limit,
            keystrokes: 0,
            correct_keystrokes: 0,
            key_stats: HashMap::new(),
            per_second: Vec::new(),
            last_input: None,
        }
    }

    // ---- queries -------------------------------------------------------

    pub fn word_count(&self) -> usize {
        self.words.len()
    }

    pub fn word(&self, index: usize) -> &[char] {
        &self.words[index]
    }

    pub fn current_word(&self) -> usize {
        self.current
    }

    /// Caret position: (word index, char offset in that word including extras).
    pub fn caret(&self) -> (usize, usize) {
        (self.current, self.typed[self.current].len())
    }

    pub fn typed_len(&self, index: usize) -> usize {
        self.typed.get(index).map_or(0, Vec::len)
    }

    /// The next character the user should type (`' '` between words).
    pub fn expected_char(&self) -> Option<char> {
        if self.is_finished() {
            return None;
        }
        let word = &self.words[self.current];
        let typed = self.typed[self.current].len();
        if typed < word.len() {
            Some(word[typed])
        } else {
            Some(' ')
        }
    }

    pub fn is_started(&self) -> bool {
        self.start.is_some()
    }

    pub fn is_finished(&self) -> bool {
        self.end.is_some()
    }

    pub fn time_limit(&self) -> Option<Duration> {
        self.time_limit
    }

    pub fn last_input(&self) -> Option<Instant> {
        self.last_input
    }

    pub fn elapsed(&self, now: Instant) -> Duration {
        match (self.start, self.end) {
            (Some(start), Some(end)) => end - start,
            (Some(start), None) => now - start,
            _ => Duration::ZERO,
        }
    }

    /// Seconds left in a timed test.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.time_limit
            .map(|limit| limit.saturating_sub(self.elapsed(now)))
    }

    /// Completed fraction 0..=1 (time for timed tests, words otherwise).
    pub fn progress(&self, now: Instant) -> f32 {
        if let Some(limit) = self.time_limit {
            return (self.elapsed(now).as_secs_f32() / limit.as_secs_f32()).min(1.0);
        }
        if self.is_finished() {
            return 1.0;
        }
        self.current as f32 / self.words.len().max(1) as f32
    }

    /// Whether a word that is no longer being typed was typed wrong.
    pub fn word_has_error(&self, index: usize) -> bool {
        index < self.current && self.typed[index] != self.words[index]
    }

    /// Per-char states of word `index`, with the glyph to display. Incorrect
    /// characters show the *expected* glyph (Monkeytype style); extras show
    /// what was typed.
    pub fn word_states(&self, index: usize) -> Vec<(char, CharState)> {
        let target = &self.words[index];
        let typed: &[char] = self.typed.get(index).map_or(&[], |t| t.as_slice());
        let len = target.len().max(typed.len());
        (0..len)
            .map(|i| match (target.get(i), typed.get(i)) {
                (Some(&t), Some(&c)) if t == c => {
                    if self.ever_wrong[index][i] {
                        (t, CharState::Corrected)
                    } else {
                        (t, CharState::Correct)
                    }
                }
                (Some(&t), Some(_)) => (t, CharState::Incorrect),
                (Some(&t), None) => (t, CharState::Untyped),
                (None, Some(&c)) => (c, CharState::Extra),
                (None, None) => unreachable!(),
            })
            .collect()
    }

    // ---- input ---------------------------------------------------------

    pub fn type_char(&mut self, ch: char, now: Instant) -> InputOutcome {
        if self.is_finished() || self.words.is_empty() || ch.is_control() {
            return InputOutcome::Ignored;
        }
        if ch == ' ' {
            return self.space(now);
        }
        let idx = self.typed[self.current].len();
        let target_len = self.words[self.current].len();
        if idx >= target_len + MAX_EXTRA {
            return InputOutcome::Ignored;
        }
        self.begin(now);
        let expected = self.words[self.current].get(idx).copied();
        let correct = expected == Some(ch);
        self.typed[self.current].push(ch);
        self.record(expected.unwrap_or(' '), correct, now);
        if !correct && let Some(flag) = self.ever_wrong[self.current].get_mut(idx) {
            *flag = true;
        }

        // The test ends as soon as the last word is typed correctly; a wrong
        // last word stays open for fixing (Space submits it as-is).
        let last = self.current + 1 == self.words.len();
        if last && self.typed[self.current] == self.words[self.current] {
            self.end = Some(now);
        }
        if correct {
            InputOutcome::Correct
        } else {
            InputOutcome::Incorrect
        }
    }

    fn space(&mut self, now: Instant) -> InputOutcome {
        if self.typed[self.current].is_empty() {
            return InputOutcome::Ignored;
        }
        self.begin(now);
        let correct = self.typed[self.current] == self.words[self.current];
        self.record(' ', correct, now);
        if self.current + 1 == self.words.len() {
            self.end = Some(now);
        } else {
            self.current += 1;
            if self.typed.len() <= self.current {
                self.typed.push(Vec::new());
            }
        }
        if correct {
            InputOutcome::Correct
        } else {
            InputOutcome::Incorrect
        }
    }

    /// Delete one character. At the start of a word, step back into the
    /// previous word only if it contains a mistake (Monkeytype rule).
    pub fn backspace(&mut self) -> bool {
        if self.is_finished() {
            return false;
        }
        if self.typed[self.current].pop().is_some() {
            return true;
        }
        if self.current > 0 && self.typed[self.current - 1] != self.words[self.current - 1] {
            self.typed.truncate(self.current);
            self.current -= 1;
            return true;
        }
        false
    }

    /// Ctrl/Alt+Backspace: clear the current word (or step back into a wrong one).
    pub fn delete_word(&mut self) -> bool {
        if self.is_finished() {
            return false;
        }
        if !self.typed[self.current].is_empty() {
            self.typed[self.current].clear();
            return true;
        }
        if self.backspace() {
            self.typed[self.current].clear();
            return true;
        }
        false
    }

    /// Advance time; ends timed tests.
    pub fn tick(&mut self, now: Instant) {
        if let (Some(start), Some(limit), None) = (self.start, self.time_limit, self.end)
            && now - start >= limit
        {
            self.end = Some(start + limit);
        }
    }

    /// Extend a timed test with more words.
    pub fn append_words(&mut self, words: Vec<String>) {
        for w in words.into_iter().filter(|w| !w.is_empty()) {
            let chars: Vec<char> = w.chars().collect();
            self.ever_wrong.push(vec![false; chars.len()]);
            self.words.push(chars);
        }
    }

    fn begin(&mut self, now: Instant) {
        if self.start.is_none() {
            self.start = Some(now);
        }
        self.last_input = Some(now);
    }

    fn record(&mut self, expected: char, correct: bool, now: Instant) {
        self.keystrokes += 1;
        if correct {
            self.correct_keystrokes += 1;
        }
        let stat = self.key_stats.entry(expected).or_default();
        stat.hits += 1;
        if !correct {
            stat.misses += 1;
        }
        let second = self.elapsed(now).as_secs() as usize;
        if self.per_second.len() <= second {
            self.per_second.resize(second + 1, 0);
        }
        self.per_second[second] += 1;
    }

    // ---- statistics ----------------------------------------------------

    fn minutes(&self, now: Instant) -> f32 {
        (self.elapsed(now).as_secs_f32() / 60.0).max(1.0 / 600.0)
    }

    /// Characters belonging to correctly typed words, including the spaces
    /// after them, plus the correct prefix of the word in progress.
    fn correct_word_chars(&self) -> usize {
        let mut chars = 0;
        for i in 0..self.current {
            if self.typed[i] == self.words[i] {
                chars += self.words[i].len() + 1;
            }
        }
        let typed = &self.typed[self.current];
        let target = &self.words[self.current];
        if typed.len() <= target.len() && target.starts_with(typed) {
            chars += typed.len();
        }
        chars
    }

    pub fn wpm(&self, now: Instant) -> f32 {
        if !self.is_started() {
            return 0.0;
        }
        self.correct_word_chars() as f32 / 5.0 / self.minutes(now)
    }

    pub fn raw_wpm(&self, now: Instant) -> f32 {
        if !self.is_started() {
            return 0.0;
        }
        self.keystrokes as f32 / 5.0 / self.minutes(now)
    }

    pub fn accuracy(&self) -> f32 {
        if self.keystrokes == 0 {
            100.0
        } else {
            self.correct_keystrokes as f32 / self.keystrokes as f32 * 100.0
        }
    }

    fn wpm_history(&self) -> Vec<f32> {
        let full_seconds = self.elapsed(Instant::now()).as_secs() as usize;
        let n = if self.is_finished() {
            // Drop the trailing partial second unless it is the only one.
            let total = self.elapsed(self.end.unwrap()).as_secs_f32();
            if total.fract() > 0.0 && self.per_second.len() > 1 {
                self.per_second.len() - 1
            } else {
                self.per_second.len()
            }
        } else {
            full_seconds.min(self.per_second.len())
        };
        self.per_second[..n]
            .iter()
            .map(|&k| k as f32 * 60.0 / 5.0)
            .collect()
    }

    /// Monkeytype-style consistency: 100·(1 − tanh-ish(cv)) over per-second raw WPM.
    pub fn consistency(&self) -> f32 {
        consistency(&self.wpm_history())
    }

    pub fn summary(&self, now: Instant) -> Summary {
        let mut correct = 0;
        let mut incorrect = 0;
        let mut extra = 0;
        let mut missed = 0;
        for i in 0..=self.current.min(self.words.len().saturating_sub(1)) {
            for (_, state) in self.word_states(i) {
                match state {
                    CharState::Correct | CharState::Corrected => correct += 1,
                    CharState::Incorrect => incorrect += 1,
                    CharState::Extra => extra += 1,
                    CharState::Untyped if i < self.current => missed += 1,
                    CharState::Untyped => {}
                }
            }
        }
        Summary {
            wpm: self.wpm(now),
            raw_wpm: self.raw_wpm(now),
            accuracy: self.accuracy(),
            consistency: self.consistency(),
            seconds: self.elapsed(now).as_secs_f32(),
            correct_chars: correct,
            incorrect_chars: incorrect,
            extra_chars: extra,
            missed_chars: missed,
            wpm_history: self.wpm_history(),
            key_stats: self.key_stats.clone(),
        }
    }
}

/// Kogasa consistency formula used by Monkeytype.
pub fn consistency(samples: &[f32]) -> f32 {
    if samples.len() < 2 {
        return 100.0;
    }
    let mean = samples.iter().sum::<f32>() / samples.len() as f32;
    if mean <= 0.0 {
        return 0.0;
    }
    let variance = samples.iter().map(|s| (s - mean).powi(2)).sum::<f32>() / samples.len() as f32;
    let cv = variance.sqrt() / mean;
    let k = cv + cv.powi(3) / 3.0 + cv.powi(5) / 5.0;
    (100.0 * (1.0 - k.tanh())).clamp(0.0, 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(text: &str) -> TypingState {
        TypingState::new(text.split(' ').map(String::from).collect(), None)
    }

    fn type_str(s: &mut TypingState, text: &str, t0: Instant, step_ms: u64) -> Instant {
        let mut t = t0;
        for c in text.chars() {
            s.type_char(c, t);
            t += Duration::from_millis(step_ms);
        }
        t
    }

    #[test]
    fn correct_typing_finishes() {
        let mut s = state("сәлем қазақ");
        let t0 = Instant::now();
        type_str(&mut s, "сәлем қазақ", t0, 100);
        assert!(s.is_finished());
        assert_eq!(s.accuracy(), 100.0);
        assert!(
            s.word_states(1)
                .iter()
                .all(|(_, st)| *st == CharState::Correct)
        );
    }

    #[test]
    fn incorrect_then_corrected() {
        let mut s = state("ақ");
        let t0 = Instant::now();
        s.type_char('а', t0);
        assert_eq!(s.type_char('к', t0), InputOutcome::Incorrect);
        assert_eq!(s.word_states(0)[1], ('қ', CharState::Incorrect));
        assert!(s.backspace());
        s.type_char('қ', t0);
        assert_eq!(s.word_states(0)[1], ('қ', CharState::Corrected));
        assert!(s.is_finished());
        assert!((s.accuracy() - 200.0 / 3.0).abs() < 0.01);
        assert_eq!(s.key_stats[&'қ'].misses, 1);
    }

    #[test]
    fn wrong_last_word_waits_for_space() {
        let mut s = state("ел");
        let t0 = Instant::now();
        type_str(&mut s, "ек", t0, 10);
        assert!(!s.is_finished());
        s.type_char(' ', t0);
        assert!(s.is_finished());
        assert!(s.summary(t0).incorrect_chars == 1);
    }

    #[test]
    fn extra_characters() {
        let mut s = state("ол бар");
        let t0 = Instant::now();
        type_str(&mut s, "олл", t0, 10);
        let states = s.word_states(0);
        assert_eq!(states.len(), 3);
        assert_eq!(states[2], ('л', CharState::Extra));
    }

    #[test]
    fn space_skips_and_backspace_returns_only_to_wrong_word() {
        let mut s = state("бір екі үш");
        let t0 = Instant::now();
        type_str(&mut s, "бі ", t0, 10);
        assert_eq!(s.current_word(), 1);
        assert!(s.word_has_error(0));
        assert!(s.backspace());
        assert_eq!(s.caret(), (0, 2));
        type_str(&mut s, "р екі ", t0, 10);
        assert_eq!(s.current_word(), 2);
        assert!(!s.backspace(), "cannot go back into a correct word");
    }

    #[test]
    fn leading_space_ignored() {
        let mut s = state("ел");
        assert_eq!(s.type_char(' ', Instant::now()), InputOutcome::Ignored);
        assert!(!s.is_started());
    }

    #[test]
    fn wpm_calculation() {
        // 10 correct chars ("сәлем" + space + "қала" end) over 6 seconds = 2 words / 0.1 min = 20 WPM.
        let mut s = state("сәлем қала");
        let t0 = Instant::now();
        let chars: Vec<char> = "сәлем қала".chars().collect();
        for (i, c) in chars.iter().enumerate() {
            let t = t0 + Duration::from_secs_f32(6.0 * i as f32 / (chars.len() - 1) as f32);
            s.type_char(*c, t);
        }
        let end = t0 + Duration::from_secs(6);
        assert!((s.wpm(end) - 20.0).abs() < 0.1, "{}", s.wpm(end));
        assert!((s.raw_wpm(end) - 20.0).abs() < 0.1);
    }

    #[test]
    fn timed_test_ends_on_tick() {
        let mut s = TypingState::new(vec!["а".repeat(3); 50], Some(Duration::from_secs(15)));
        let t0 = Instant::now();
        s.type_char('а', t0);
        s.tick(t0 + Duration::from_secs(14));
        assert!(!s.is_finished());
        s.tick(t0 + Duration::from_secs(16));
        assert!(s.is_finished());
        assert_eq!(
            s.elapsed(t0 + Duration::from_secs(99)),
            Duration::from_secs(15)
        );
    }

    #[test]
    fn consistency_bounds() {
        assert_eq!(consistency(&[60.0, 60.0, 60.0]), 100.0);
        assert!(consistency(&[10.0, 120.0, 5.0, 90.0]) < 50.0);
    }

    #[test]
    fn delete_word_clears() {
        let mut s = state("тамыр");
        type_str(&mut s, "там", Instant::now(), 10);
        assert!(s.delete_word());
        assert_eq!(s.caret(), (0, 0));
    }
}
