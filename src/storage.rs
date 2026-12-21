//! JSON persistence of settings and progress in the OS data directory
//! (`~/Library/Application Support/qzkeyboard`, `%APPDATA%\qzkeyboard`,
//! `~/.local/share/qzkeyboard`).

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::keyboard::layout::Script;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub script: Script,
    /// Translate physical QWERTY keys to the Kazakh layout in-app.
    pub emulator: bool,
    pub show_keyboard: bool,
    pub show_hands: bool,
    pub dark_theme: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            script: Script::Cyrillic,
            emulator: true,
            show_keyboard: true,
            show_hands: true,
            dark_theme: true,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LessonRecord {
    pub best_wpm: f32,
    pub best_accuracy: f32,
    pub attempts: u32,
    pub passed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub lesson: String,
    pub wpm: f32,
    pub raw_wpm: f32,
    pub accuracy: f32,
    pub consistency: f32,
    pub seconds: f32,
    /// Unix timestamp (seconds).
    pub at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub settings: Settings,
    pub lessons: HashMap<String, LessonRecord>,
    pub history: Vec<HistoryEntry>,
    /// Lifetime misses per expected character.
    pub key_misses: HashMap<char, u32>,
    pub last_lesson: Option<String>,
    /// First-run onboarding was finished or skipped.
    pub onboarded: bool,
}

const HISTORY_LIMIT: usize = 500;

impl Profile {
    pub fn path() -> Option<PathBuf> {
        dirs::data_dir().map(|d| d.join("qzkeyboard").join("profile.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                // Write-then-rename so a crash never leaves a truncated profile.
                let tmp = path.with_extension("json.tmp");
                if fs::write(&tmp, json).is_ok() {
                    let _ = fs::rename(&tmp, &path);
                }
            }
            Err(err) => eprintln!("qzkeyboard: failed to serialize profile: {err}"),
        }
    }

    /// Profiles from before onboarding existed have no flag; anyone with a
    /// finished lesson already knows the app.
    pub fn needs_onboarding(&self) -> bool {
        !self.onboarded && self.history.is_empty()
    }

    pub fn is_passed(&self, lesson_id: &str) -> bool {
        self.lessons.get(lesson_id).is_some_and(|r| r.passed)
    }

    pub fn record(
        &mut self,
        entry: HistoryEntry,
        passed: bool,
        misses: impl IntoIterator<Item = (char, u32)>,
    ) {
        let rec = self.lessons.entry(entry.lesson.clone()).or_default();
        rec.attempts += 1;
        rec.best_wpm = rec.best_wpm.max(entry.wpm);
        rec.best_accuracy = rec.best_accuracy.max(entry.accuracy);
        rec.passed |= passed;
        for (ch, n) in misses {
            *self.key_misses.entry(ch).or_default() += n;
        }
        self.history.push(entry);
        if self.history.len() > HISTORY_LIMIT {
            let excess = self.history.len() - HISTORY_LIMIT;
            self.history.drain(..excess);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboarding_is_only_for_new_profiles() {
        assert!(Profile::default().needs_onboarding());

        let done: Profile = serde_json::from_str(r#"{"onboarded": true}"#).unwrap();
        assert!(!done.needs_onboarding());

        // Saved by 1.0.x: no flag, but with history.
        let old: Profile = serde_json::from_str(
            r#"{"history": [{"lesson": "1.1", "wpm": 20.0, "raw_wpm": 21.0,
                "accuracy": 95.0, "consistency": 80.0, "seconds": 30.0, "at": 0}]}"#,
        )
        .unwrap();
        assert!(!old.needs_onboarding());
    }
}
