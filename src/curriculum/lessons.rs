//! Progressive curriculum: stages, lessons, text generation and unlock rules.

use rand::seq::{IndexedRandom, SliceRandom};
use rand::{Rng, RngExt};

use super::words::{COMMON_WORDS, EARLY_WORDS, HARMONY_ROOTS, LONG_WORDS, QUOTES};
use crate::keyboard::layout::{Script, transliterate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suffix {
    /// -лар/-лер, -дар/-дер, -тар/-тер
    Plural,
    /// -ның/-нің, -дың/-дің, -тың/-тің
    Genitive,
}

#[derive(Clone, Copy, Debug)]
pub enum Content {
    /// Letter-group drill: random groups built from `letters` (cumulative set
    /// `allowed` filters real words from the banks to mix in).
    Drill {
        focus: &'static str,
        allowed: &'static str,
    },
    /// Alternating front/back vowel-harmony syllables.
    Harmony,
    /// Root + suffix following vowel harmony and consonant assimilation.
    Suffixes(Suffix),
    /// Frequent Kazakh letter pairs.
    Bigrams,
    /// Random words from the first `n` entries of the common bank.
    Words {
        top: usize,
    },
    LongWords,
    /// Free practice: timed test with endless random words.
    Timed {
        seconds: u32,
    },
    /// Free practice: fixed number of random words.
    WordCount {
        count: usize,
    },
    Quote,
}

#[derive(Clone, Copy, Debug)]
pub struct Lesson {
    pub id: &'static str,
    pub stage: u8,
    pub title: &'static str,
    pub hint: &'static str,
    pub content: Content,
    /// Words generated for finite lessons.
    pub length: usize,
    pub goal_wpm: f32,
    pub goal_accuracy: f32,
}

impl Lesson {
    pub fn is_free_practice(&self) -> bool {
        self.stage == 6
    }

    pub fn time_limit(&self) -> Option<u32> {
        match self.content {
            Content::Timed { seconds } => Some(seconds),
            _ => None,
        }
    }

    pub fn passed(&self, wpm: f32, accuracy: f32) -> bool {
        self.is_free_practice() || (wpm >= self.goal_wpm && accuracy >= self.goal_accuracy)
    }
}

pub struct Stage {
    pub number: u8,
    pub title: &'static str,
}

pub const STAGES: [Stage; 6] = [
    Stage {
        number: 1,
        title: "Үй қатары (ФЫВА · ОЛДЖ)",
    },
    Stage {
        number: 2,
        title: "Үстіңгі және астыңғы қатарлар",
    },
    Stage {
        number: 3,
        title: "9 қазақ әрпі",
    },
    Stage {
        number: 4,
        title: "Үндестік заңы және жалғаулар",
    },
    Stage {
        number: 5,
        title: "Жиі сөздер",
    },
    Stage {
        number: 6,
        title: "Еркін жаттығу",
    },
];

const HOME: &str = "фываолдж";
const HOME_PR: &str = "фываолджпрэ";
const S2_1: &str = "фываолджпрэкен";
const S2_2: &str = "фываолджпрэкенгшу";
const S2_3: &str = "фываолджпрэкенгшуйцщзхъ";
const S2_4: &str = "фываолджпрэкенгшуйцщзхъмит";
const RUS: &str = "фываолджпрэкенгшуйцщзхъмитячсьбюё";
const S3_1: &str = "фываолджпрэкенгшуйцщзхъмитячсьбюёәі";
const S3_2: &str = "фываолджпрэкенгшуйцщзхъмитячсьбюёәіңғ";
const S3_3: &str = "фываолджпрэкенгшуйцщзхъмитячсьбюёәіңғүұ";
const ALL: &str = "фываолджпрэкенгшуйцщзхъмитячсьбюёәіңғүұқөһ";

const fn lesson(
    id: &'static str,
    stage: u8,
    title: &'static str,
    hint: &'static str,
    content: Content,
    length: usize,
    goal_wpm: f32,
) -> Lesson {
    Lesson {
        id,
        stage,
        title,
        hint,
        content,
        length,
        goal_wpm,
        goal_accuracy: 92.0,
    }
}

pub const LESSONS: &[Lesson] = &[
    // Stage 1
    lesson(
        "1.1",
        1,
        "ФЫВА — сол қол",
        "Сол қол саусақтары Ф Ы В А пернелерінде. Сұқ саусақ А-дағы бұдырды сезеді.",
        Content::Drill {
            focus: "фыва",
            allowed: "фыва",
        },
        24,
        8.0,
    ),
    lesson(
        "1.2",
        1,
        "ОЛДЖ — оң қол",
        "Оң қол О Л Д Ж пернелерінде. Сұқ саусақ О-дағы бұдырды сезеді.",
        Content::Drill {
            focus: "олдж",
            allowed: "олдж",
        },
        24,
        8.0,
    ),
    lesson(
        "1.3",
        1,
        "Екі қол бірге",
        "Бір ырғақпен, асықпай. Әр басуды тең уақытта жасаңыз.",
        Content::Drill {
            focus: HOME,
            allowed: HOME,
        },
        30,
        10.0,
    ),
    lesson(
        "1.4",
        1,
        "П, Р және Э",
        "Сұқ саусақтар П мен Р-ге ішке қарай созылады; Э — оң шынашақ.",
        Content::Drill {
            focus: "прэ",
            allowed: HOME_PR,
        },
        30,
        10.0,
    ),
    // Stage 2
    lesson(
        "2.1",
        2,
        "К, Е, Н",
        "Сұқ саусақтар жоғары қатарға шығып, қайта үй қатарына оралады.",
        Content::Drill {
            focus: "кен",
            allowed: S2_1,
        },
        30,
        12.0,
    ),
    lesson(
        "2.2",
        2,
        "Г, Ш, У",
        "У — сол ортан саусақ, Г мен Ш — оң қол.",
        Content::Drill {
            focus: "гшу",
            allowed: S2_2,
        },
        30,
        12.0,
    ),
    lesson(
        "2.3",
        2,
        "Й, Ц, Щ, З, Х, Ъ",
        "Шеткі пернелер: шынашақ пен атсыз саусақ.",
        Content::Drill {
            focus: "йцщзхъ",
            allowed: S2_3,
        },
        30,
        12.0,
    ),
    lesson(
        "2.4",
        2,
        "М, И, Т",
        "Астыңғы қатар: сұқ саусақтар төмен түседі.",
        Content::Drill {
            focus: "мит",
            allowed: S2_4,
        },
        30,
        14.0,
    ),
    lesson(
        "2.5",
        2,
        "Я, Ч, С, Ь, Б, Ю",
        "Астыңғы қатардың қалған әріптері.",
        Content::Drill {
            focus: "ячсьбю",
            allowed: RUS,
        },
        30,
        14.0,
    ),
    // Stage 3
    lesson(
        "3.1",
        3,
        "Ә және І",
        "Ә — сол атсыз (2), І — сол ортан (3). Қол үй қатарынан алыстамасын.",
        Content::Drill {
            focus: "әі",
            allowed: S3_1,
        },
        30,
        14.0,
    ),
    lesson(
        "3.2",
        3,
        "Ң және Ғ",
        "Ң (4) мен Ғ (5) — сол сұқ саусақ.",
        Content::Drill {
            focus: "ңғ",
            allowed: S3_2,
        },
        30,
        14.0,
    ),
    lesson(
        "3.3",
        3,
        "Ү және Ұ",
        "Ү (8) — оң ортан, Ұ (9) — оң атсыз.",
        Content::Drill {
            focus: "үұ",
            allowed: S3_3,
        },
        30,
        14.0,
    ),
    lesson(
        "3.4",
        3,
        "Қ, Ө және Һ",
        "Қ (0), Ө (-), Һ (=) — оң шынашақ. Қ — ең жиі әріп, оны жақсы игеріңіз.",
        Content::Drill {
            focus: "қөһ",
            allowed: ALL,
        },
        30,
        14.0,
    ),
    lesson(
        "3.5",
        3,
        "Тоғыз әріп аралас",
        "Ә І Ң Ғ Ү Ұ Қ Ө Һ — бәрі бірге.",
        Content::Drill {
            focus: "әіңғүұқөһ",
            allowed: ALL,
        },
        36,
        16.0,
    ),
    // Stage 4
    lesson(
        "4.1",
        4,
        "Жуан және жіңішке дауыстылар",
        "Жуан: а о ұ ы. Жіңішке: ә ө ү і е.",
        Content::Harmony,
        30,
        16.0,
    ),
    lesson(
        "4.2",
        4,
        "Көптік жалғау",
        "-лар/-лер, -дар/-дер, -тар/-тер: соңғы дыбысқа және үндестікке қарай.",
        Content::Suffixes(Suffix::Plural),
        30,
        18.0,
    ),
    lesson(
        "4.3",
        4,
        "Ілік септік",
        "-ның/-нің, -дың/-дің, -тың/-тің.",
        Content::Suffixes(Suffix::Genitive),
        30,
        18.0,
    ),
    lesson(
        "4.4",
        4,
        "Жиі әріп тіркестері",
        "Қазақ тіліндегі ең жиі биграммалар.",
        Content::Bigrams,
        36,
        18.0,
    ),
    // Stage 5
    lesson(
        "5.1",
        5,
        "Ең жиі 100 сөз",
        "Күнделікті сөздер.",
        Content::Words { top: 100 },
        35,
        22.0,
    ),
    lesson(
        "5.2",
        5,
        "Жиі 250 сөз",
        "Кеңейтілген сөздік.",
        Content::Words { top: usize::MAX },
        40,
        25.0,
    ),
    lesson(
        "5.3",
        5,
        "Ұзын сөздер",
        "тәуелсіздік, қонақжайлылық...",
        Content::LongWords,
        20,
        22.0,
    ),
    // Stage 6 — free practice, always unlocked
    lesson(
        "6.1",
        6,
        "Уақыт: 15 с",
        "Уақыт біткенше жаза бер.",
        Content::Timed { seconds: 15 },
        0,
        0.0,
    ),
    lesson(
        "6.2",
        6,
        "Уақыт: 30 с",
        "Уақыт біткенше жаза бер.",
        Content::Timed { seconds: 30 },
        0,
        0.0,
    ),
    lesson(
        "6.3",
        6,
        "Уақыт: 60 с",
        "Уақыт біткенше жаза бер.",
        Content::Timed { seconds: 60 },
        0,
        0.0,
    ),
    lesson(
        "6.4",
        6,
        "10 сөз",
        "",
        Content::WordCount { count: 10 },
        10,
        0.0,
    ),
    lesson(
        "6.5",
        6,
        "25 сөз",
        "",
        Content::WordCount { count: 25 },
        25,
        0.0,
    ),
    lesson(
        "6.6",
        6,
        "50 сөз",
        "",
        Content::WordCount { count: 50 },
        50,
        0.0,
    ),
    lesson(
        "6.7",
        6,
        "Абай және мақалдар",
        "Абай Құнанбайұлы өлеңдері мен қазақ мақалдары.",
        Content::Quote,
        0,
        0.0,
    ),
];

pub fn lesson_index(id: &str) -> Option<usize> {
    LESSONS.iter().position(|l| l.id == id)
}

/// A lesson is unlocked if it is the first lesson, free practice, or the
/// previous lesson has been passed.
pub fn is_unlocked(index: usize, is_passed: impl Fn(&str) -> bool) -> bool {
    let lesson = &LESSONS[index];
    index == 0 || lesson.is_free_practice() || is_passed(LESSONS[index - 1].id)
}

/// Generated lesson text, already in the requested script.
pub struct LessonText {
    pub words: Vec<String>,
    pub source: Option<&'static str>,
}

pub fn generate(lesson: &Lesson, script: Script, rng: &mut impl Rng) -> LessonText {
    let mut source = None;
    let words: Vec<String> = match lesson.content {
        Content::Drill { focus, allowed } => drill(focus, allowed, lesson.length, rng),
        Content::Harmony => harmony(lesson.length, rng),
        Content::Suffixes(kind) => suffixes(kind, lesson.length, rng),
        Content::Bigrams => bigrams(lesson.length, rng),
        Content::Words { top } => {
            let bank = &COMMON_WORDS[..top.min(COMMON_WORDS.len())];
            pick(bank, lesson.length, rng)
        }
        Content::LongWords => pick(LONG_WORDS, lesson.length, rng),
        Content::Timed { .. } => random_words(80, rng),
        Content::WordCount { count } => random_words(count, rng),
        Content::Quote => {
            let quote = QUOTES.choose(rng).expect("quotes are non-empty");
            source = Some(quote.source);
            quote.text.split_whitespace().map(str::to_string).collect()
        }
    };
    let words = match script {
        Script::Cyrillic => words,
        Script::Latin => words
            .into_iter()
            .map(|w| transliterate(&w))
            .filter(|w| !w.is_empty())
            .collect(),
    };
    LessonText { words, source }
}

/// More words for timed tests, appended as the user approaches the end.
pub fn more_words(count: usize, script: Script, rng: &mut impl Rng) -> Vec<String> {
    let words = random_words(count, rng);
    match script {
        Script::Cyrillic => words,
        Script::Latin => words.into_iter().map(|w| transliterate(&w)).collect(),
    }
}

fn random_words(count: usize, rng: &mut impl Rng) -> Vec<String> {
    pick(&COMMON_WORDS[..200.min(COMMON_WORDS.len())], count, rng)
}

/// Random picks without immediate repetition.
fn pick(bank: &[&str], count: usize, rng: &mut impl Rng) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(count);
    while out.len() < count {
        let word = *bank.choose(rng).expect("bank is non-empty");
        if bank.len() > 1 && out.last().is_some_and(|last| last == word) {
            continue;
        }
        out.push(word.to_string());
    }
    out
}

fn drill(focus: &str, allowed: &str, count: usize, rng: &mut impl Rng) -> Vec<String> {
    let focus: Vec<char> = focus.chars().collect();
    let allowed_chars: Vec<char> = allowed.chars().collect();
    let real: Vec<&str> = COMMON_WORDS
        .iter()
        .chain(EARLY_WORDS)
        .copied()
        .filter(|w| w.chars().all(|c| allowed_chars.contains(&c)))
        .filter(|w| w.chars().any(|c| focus.contains(&c)))
        .collect();

    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        // Early in the lesson: pure focus-letter groups; then mix in real words.
        let use_word = !real.is_empty() && i >= count / 3 && rng.random_bool(0.6);
        if use_word {
            out.push(real.choose(rng).unwrap().to_string());
            continue;
        }
        let len = rng.random_range(2..=4);
        let group: String = (0..len)
            .map(|j| {
                // Bias towards the focus letters, but keep anchors from the allowed set.
                if j % 2 == 0 || allowed_chars.len() == focus.len() {
                    *focus.choose(rng).unwrap()
                } else {
                    *allowed_chars.choose(rng).unwrap()
                }
            })
            .collect();
        out.push(group);
    }
    out
}

const BACK_VOWELS: [char; 5] = ['а', 'о', 'ұ', 'ы', 'я'];
const FRONT_VOWELS: [char; 6] = ['ә', 'ө', 'ү', 'і', 'е', 'э'];

fn harmony(count: usize, rng: &mut impl Rng) -> Vec<String> {
    let back = [
        "ба", "ла", "да", "ты", "ныз", "қо", "ұл", "ар", "сал", "ғы", "тал", "жол",
    ];
    let front = [
        "бе", "ле", "де", "ті", "ніз", "кө", "үй", "ер", "сел", "гі", "тәл", "жүр",
    ];
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let bank: &[&str] = if i % 2 == 0 { &back } else { &front };
        let syllables = rng.random_range(2..=3);
        let word: String = (0..syllables).map(|_| *bank.choose(rng).unwrap()).collect();
        out.push(word);
    }
    out
}

/// True if the last vowel of `root` is a front vowel.
pub fn is_front(root: &str) -> bool {
    root.chars()
        .rev()
        .find(|c| BACK_VOWELS.contains(c) || FRONT_VOWELS.contains(c))
        .is_some_and(|c| FRONT_VOWELS.contains(&c))
}

fn is_vowel(c: char) -> bool {
    BACK_VOWELS.contains(&c) || FRONT_VOWELS.contains(&c) || matches!(c, 'и' | 'у' | 'ю')
}

/// Attach a suffix following Kazakh vowel harmony and consonant assimilation.
pub fn attach(root: &str, kind: Suffix) -> String {
    let last = root.chars().last().unwrap_or('а');
    let front = is_front(root);
    let suffix = match kind {
        Suffix::Plural => {
            let initial = if is_vowel(last) || matches!(last, 'р' | 'й') {
                "л"
            } else if matches!(last, 'л' | 'м' | 'н' | 'ң' | 'ж' | 'з') {
                "д"
            } else {
                "т"
            };
            format!("{initial}{}р", if front { "е" } else { "а" })
        }
        Suffix::Genitive => {
            let initial = if matches!(last, 'и' | 'у' | 'ю' | 'р' | 'й' | 'л' | 'ж' | 'з') {
                "д"
            } else if is_vowel(last) || matches!(last, 'м' | 'н' | 'ң') {
                "н"
            } else {
                "т"
            };
            format!("{initial}{}ң", if front { "і" } else { "ы" })
        }
    };
    format!("{root}{suffix}")
}

fn suffixes(kind: Suffix, count: usize, rng: &mut impl Rng) -> Vec<String> {
    let mut roots: Vec<&str> = HARMONY_ROOTS.to_vec();
    roots.shuffle(rng);
    roots
        .into_iter()
        .cycle()
        .take(count)
        .map(|r| attach(r, kind))
        .collect()
}

fn bigrams(count: usize, rng: &mut impl Rng) -> Vec<String> {
    const PAIRS: [&str; 24] = [
        "ар", "ан", "ен", "ер", "ал", "ел", "қа", "ға", "да", "ды", "ді", "ны", "ні", "ың", "ің",
        "ла", "ле", "ақ", "ық", "ге", "ке", "ұл", "үй", "ау",
    ];
    (0..count)
        .map(|_| {
            let n = rng.random_range(2..=3);
            (0..n).map(|_| *PAIRS.choose(rng).unwrap()).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plural_suffixes() {
        assert_eq!(attach("бала", Suffix::Plural), "балалар");
        assert_eq!(attach("үй", Suffix::Plural), "үйлер");
        assert_eq!(attach("қыз", Suffix::Plural), "қыздар");
        assert_eq!(attach("көз", Suffix::Plural), "көздер");
        assert_eq!(attach("адам", Suffix::Plural), "адамдар");
        assert_eq!(attach("мектеп", Suffix::Plural), "мектептер");
        assert_eq!(attach("құс", Suffix::Plural), "құстар");
        assert_eq!(attach("тау", Suffix::Plural), "таулар");
        assert_eq!(attach("қар", Suffix::Plural), "қарлар");
    }

    #[test]
    fn genitive_suffixes() {
        assert_eq!(attach("бала", Suffix::Genitive), "баланың");
        assert_eq!(attach("әке", Suffix::Genitive), "әкенің");
        assert_eq!(attach("адам", Suffix::Genitive), "адамның");
        assert_eq!(attach("қыз", Suffix::Genitive), "қыздың");
        assert_eq!(attach("үй", Suffix::Genitive), "үйдің");
        assert_eq!(attach("тау", Suffix::Genitive), "таудың");
        assert_eq!(attach("кітап", Suffix::Genitive), "кітаптың");
        assert_eq!(attach("құс", Suffix::Genitive), "құстың");
    }

    #[test]
    fn word_banks_are_lowercase_cyrillic() {
        for w in COMMON_WORDS
            .iter()
            .chain(EARLY_WORDS)
            .chain(LONG_WORDS)
            .chain(HARMONY_ROOTS)
        {
            assert!(
                w.chars().all(|c| ALL.contains(c) || "аеоыиу".contains(c)),
                "unexpected character in {w:?}"
            );
        }
    }

    #[test]
    fn drills_only_use_allowed_letters() {
        let mut rng = rand::rng();
        for lesson in LESSONS {
            if let Content::Drill { allowed, .. } = lesson.content {
                let text = generate(lesson, Script::Cyrillic, &mut rng);
                assert_eq!(text.words.len(), lesson.length);
                for w in &text.words {
                    assert!(
                        w.chars().all(|c| allowed.contains(c)),
                        "{} produced {w:?}",
                        lesson.id
                    );
                }
            }
        }
    }

    #[test]
    fn every_lesson_generates_text() {
        let mut rng = rand::rng();
        for lesson in LESSONS {
            for script in [Script::Cyrillic, Script::Latin] {
                let text = generate(lesson, script, &mut rng);
                assert!(!text.words.is_empty(), "{} {script:?}", lesson.id);
            }
        }
    }

    #[test]
    fn unlock_chain() {
        assert!(is_unlocked(0, |_| false));
        assert!(!is_unlocked(1, |_| false));
        assert!(is_unlocked(1, |id| id == "1.1"));
        let free = lesson_index("6.1").unwrap();
        assert!(is_unlocked(free, |_| false));
    }
}
