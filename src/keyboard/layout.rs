//! Kazakh keyboard layouts (Cyrillic + Qazaq Latin), finger assignments and the
//! QWERTY → Kazakh translation layer used by the "Virtual Layout Emulator".
//!
//! Every key is identified by its *physical* position, expressed as the
//! unshifted US-QWERTY character GPUI reports in `Keystroke::key`
//! (GPUI reports the ASCII-equivalent key even when the OS layout is non-Latin).
//! The same table drives the translator, the on-screen keyboard and the
//! "next key" highlight, so they can never disagree.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Script {
    #[default]
    Cyrillic,
    Latin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Finger {
    LeftPinky,
    LeftRing,
    LeftMiddle,
    LeftIndex,
    RightIndex,
    RightMiddle,
    RightRing,
    RightPinky,
    Thumb,
}

impl Finger {
    pub fn label(self) -> &'static str {
        match self {
            Finger::LeftPinky => "сол шынашақ",
            Finger::LeftRing => "сол атсыз",
            Finger::LeftMiddle => "сол ортан",
            Finger::LeftIndex => "сол сұқ",
            Finger::RightIndex => "оң сұқ",
            Finger::RightMiddle => "оң ортан",
            Finger::RightRing => "оң атсыз",
            Finger::RightPinky => "оң шынашақ",
            Finger::Thumb => "бас бармақ",
        }
    }
}

/// One physical key.
#[derive(Clone, Copy, Debug)]
pub struct KeyDef {
    /// Unshifted US-QWERTY name of the physical key (`Keystroke::key`).
    pub code: &'static str,
    pub cyr: (char, char),
    pub lat: (char, char),
    pub finger: Finger,
    /// Width in key units (1.0 = a letter key).
    pub width: f32,
    /// Home-row anchor key (F / J).
    pub anchor: bool,
}

impl KeyDef {
    pub fn chars(&self, script: Script) -> (char, char) {
        match script {
            Script::Cyrillic => self.cyr,
            Script::Latin => self.lat,
        }
    }

    pub fn is_kazakh_special(&self) -> bool {
        matches!(
            self.cyr.0,
            'ә' | 'і' | 'ң' | 'ғ' | 'ү' | 'ұ' | 'қ' | 'ө' | 'һ'
        )
    }
}

/// Where a character lives on the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPos {
    pub row: usize,
    pub col: usize,
    pub shift: bool,
}

use Finger::*;

const fn k(code: &'static str, cyr: (char, char), lat: (char, char), finger: Finger) -> KeyDef {
    KeyDef {
        code,
        cyr,
        lat,
        finger,
        width: 1.0,
        anchor: false,
    }
}

const fn anchor(
    code: &'static str,
    cyr: (char, char),
    lat: (char, char),
    finger: Finger,
) -> KeyDef {
    KeyDef {
        code,
        cyr,
        lat,
        finger,
        width: 1.0,
        anchor: true,
    }
}

/// Number row. The 9 Kazakh letters sit on 2-5 (left hand) and 8,9,0,-,= (right hand),
/// exactly as in the Windows/macOS "Kazakh" input source.
pub const ROW_NUMBER: [KeyDef; 13] = [
    k("`", ('(', ')'), ('`', '~'), LeftPinky),
    k("1", ('"', '!'), ('1', '!'), LeftPinky),
    k("2", ('ә', 'Ә'), ('ä', 'Ä'), LeftRing),
    k("3", ('і', 'І'), ('ı', 'I'), LeftMiddle),
    k("4", ('ң', 'Ң'), ('ŋ', 'Ŋ'), LeftIndex),
    k("5", ('ғ', 'Ғ'), ('ğ', 'Ğ'), LeftIndex),
    k("6", (',', ';'), ('ş', 'Ş'), RightIndex),
    k("7", ('.', ':'), ('7', '&'), RightIndex),
    k("8", ('ү', 'Ү'), ('ü', 'Ü'), RightMiddle),
    k("9", ('ұ', 'Ұ'), ('ū', 'Ū'), RightRing),
    k("0", ('қ', 'Қ'), ('ö', 'Ö'), RightPinky),
    k("-", ('ө', 'Ө'), ('-', '_'), RightPinky),
    k("=", ('һ', 'Һ'), ('=', '+'), RightPinky),
];

pub const ROW_TOP: [KeyDef; 13] = [
    k("q", ('й', 'Й'), ('q', 'Q'), LeftPinky),
    k("w", ('ц', 'Ц'), ('w', 'W'), LeftRing),
    k("e", ('у', 'У'), ('e', 'E'), LeftMiddle),
    k("r", ('к', 'К'), ('r', 'R'), LeftIndex),
    k("t", ('е', 'Е'), ('t', 'T'), LeftIndex),
    k("y", ('н', 'Н'), ('y', 'Y'), RightIndex),
    k("u", ('г', 'Г'), ('u', 'U'), RightIndex),
    k("i", ('ш', 'Ш'), ('i', 'İ'), RightMiddle),
    k("o", ('щ', 'Щ'), ('o', 'O'), RightRing),
    k("p", ('з', 'З'), ('p', 'P'), RightPinky),
    k("[", ('х', 'Х'), ('[', '{'), RightPinky),
    k("]", ('ъ', 'Ъ'), (']', '}'), RightPinky),
    k("\\", ('ё', 'Ё'), ('\\', '|'), RightPinky),
];

pub const ROW_HOME: [KeyDef; 11] = [
    k("a", ('ф', 'Ф'), ('a', 'A'), LeftPinky),
    k("s", ('ы', 'Ы'), ('s', 'S'), LeftRing),
    k("d", ('в', 'В'), ('d', 'D'), LeftMiddle),
    anchor("f", ('а', 'А'), ('f', 'F'), LeftIndex),
    k("g", ('п', 'П'), ('g', 'G'), LeftIndex),
    k("h", ('р', 'Р'), ('h', 'H'), RightIndex),
    anchor("j", ('о', 'О'), ('j', 'J'), RightIndex),
    k("k", ('л', 'Л'), ('k', 'K'), RightMiddle),
    k("l", ('д', 'Д'), ('l', 'L'), RightRing),
    k(";", ('ж', 'Ж'), (';', ':'), RightPinky),
    k("'", ('э', 'Э'), ('\'', '"'), RightPinky),
];

pub const ROW_BOTTOM: [KeyDef; 10] = [
    k("z", ('я', 'Я'), ('z', 'Z'), LeftPinky),
    k("x", ('ч', 'Ч'), ('x', 'X'), LeftRing),
    k("c", ('с', 'С'), ('c', 'C'), LeftMiddle),
    k("v", ('м', 'М'), ('v', 'V'), LeftIndex),
    k("b", ('и', 'И'), ('b', 'B'), LeftIndex),
    k("n", ('т', 'Т'), ('n', 'N'), RightIndex),
    k("m", ('ь', 'Ь'), ('m', 'M'), RightIndex),
    k(",", ('б', 'Б'), (',', '<'), RightMiddle),
    k(".", ('ю', 'Ю'), ('.', '>'), RightRing),
    k("/", ('№', '?'), ('/', '?'), RightPinky),
];

pub const SPACE: KeyDef = KeyDef {
    code: "space",
    cyr: (' ', ' '),
    lat: (' ', ' '),
    finger: Thumb,
    width: 6.0,
    anchor: false,
};

pub const ROWS: [&[KeyDef]; 5] = [&ROW_NUMBER, &ROW_TOP, &ROW_HOME, &ROW_BOTTOM, &[SPACE]];

/// Shifted US-QWERTY symbols mapped back to their unshifted physical key,
/// for platforms that report the shifted symbol in `Keystroke::key`.
fn unshift_us(key: &str) -> Option<&'static str> {
    Some(match key {
        "~" => "`",
        "!" => "1",
        "@" => "2",
        "#" => "3",
        "$" => "4",
        "%" => "5",
        "^" => "6",
        "&" => "7",
        "*" => "8",
        "(" => "9",
        ")" => "0",
        "_" => "-",
        "+" => "=",
        "{" => "[",
        "}" => "]",
        "|" => "\\",
        ":" => ";",
        "\"" => "'",
        "<" => ",",
        ">" => ".",
        "?" => "/",
        _ => return None,
    })
}

/// Find a key by the physical key name GPUI reports.
pub fn key_by_code(code: &str) -> Option<(usize, usize, &'static KeyDef)> {
    let lower = code.to_lowercase();
    let code = unshift_us(&lower).unwrap_or(lower.as_str());
    ROWS.iter().enumerate().find_map(|(r, row)| {
        row.iter()
            .enumerate()
            .find(|(_, key)| key.code == code)
            .map(|(c, key)| (r, c, key))
    })
}

/// Virtual Layout Emulator: translate a physical key press into the character
/// the selected Kazakh layout would produce. `shift` XOR `caps_lock` selects case.
pub fn translate(code: &str, shift: bool, script: Script) -> Option<char> {
    let shifted_symbol = unshift_us(code).is_some();
    let (_, _, key) = key_by_code(code)?;
    let (lower, upper) = key.chars(script);
    let use_shift = shift || shifted_symbol || code.chars().any(|c| c.is_ascii_uppercase());
    Some(if use_shift { upper } else { lower })
}

/// Locate the key (and whether Shift is needed) that produces `ch`.
pub fn find_char(ch: char, script: Script) -> Option<KeyPos> {
    for (row, keys) in ROWS.iter().enumerate() {
        for (col, key) in keys.iter().enumerate() {
            let (lower, upper) = key.chars(script);
            if lower == ch {
                return Some(KeyPos {
                    row,
                    col,
                    shift: false,
                });
            }
            if upper == ch {
                return Some(KeyPos {
                    row,
                    col,
                    shift: true,
                });
            }
        }
    }
    None
}

pub fn key_at(pos: KeyPos) -> &'static KeyDef {
    &ROWS[pos.row][pos.col]
}

/// Shift is pressed with the pinky of the hand opposite to the key.
pub fn shift_side_for(finger: Finger) -> Option<bool> {
    match finger {
        LeftPinky | LeftRing | LeftMiddle | LeftIndex => Some(false), // right shift
        RightIndex | RightMiddle | RightRing | RightPinky => Some(true), // left shift
        Thumb => None,
    }
}

/// Cyrillic → Qazaq Latin (2021 alphabet: Ä Ğ Ŋ Ö Ü Ū İ I Ş).
pub fn transliterate_char(ch: char) -> String {
    let upper = ch.is_uppercase();
    let lower = ch.to_lowercase().next().unwrap_or(ch);
    let out: &str = match lower {
        'а' => "a",
        'ә' => "ä",
        'б' => "b",
        'в' => "v",
        'г' => "g",
        'ғ' => "ğ",
        'д' => "d",
        'е' => "e",
        'ё' => "io",
        'ж' => "j",
        'з' => "z",
        'и' | 'й' => "i",
        'і' => "ı",
        'к' => "k",
        'қ' => "q",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'ң' => "ŋ",
        'о' => "o",
        'ө' => "ö",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ұ' => "ū",
        'ү' => "ü",
        'ф' => "f",
        'х' | 'һ' => "h",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "ş",
        'щ' => "şş",
        'ъ' | 'ь' => "",
        'ы' => "y",
        'э' => "e",
        'ю' => "iu",
        'я' => "ia",
        _ => return ch.to_string(),
    };
    if upper {
        let mut chars = out.chars();
        match chars.next() {
            // Dotted capital for и/й, dotless capital for і.
            Some('i') => format!("İ{}", chars.as_str()),
            Some('ı') => format!("I{}", chars.as_str()),
            Some(first) => first.to_uppercase().chain(chars).collect(),
            None => String::new(),
        }
    } else {
        out.to_string()
    }
}

pub fn transliterate(text: &str) -> String {
    text.chars().map(transliterate_char).collect()
}

/// Lowercase that respects the Latin dotted/dotless I pair.
pub fn fold_case(ch: char, script: Script) -> char {
    match (script, ch) {
        (Script::Latin, 'I') => 'ı',
        (Script::Latin, 'İ') => 'i',
        _ => ch.to_lowercase().next().unwrap_or(ch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kazakh_letters_on_number_row() {
        let expect = [
            ("2", 'ә'),
            ("3", 'і'),
            ("4", 'ң'),
            ("5", 'ғ'),
            ("8", 'ү'),
            ("9", 'ұ'),
            ("0", 'қ'),
            ("-", 'ө'),
            ("=", 'һ'),
        ];
        for (code, ch) in expect {
            assert_eq!(translate(code, false, Script::Cyrillic), Some(ch), "{code}");
        }
        assert_eq!(translate("2", true, Script::Cyrillic), Some('Ә'));
        assert_eq!(translate("@", false, Script::Cyrillic), Some('Ә'));
    }

    #[test]
    fn qwerty_letters_map_to_cyrillic() {
        assert_eq!(translate("q", false, Script::Cyrillic), Some('й'));
        assert_eq!(translate("f", false, Script::Cyrillic), Some('а'));
        assert_eq!(translate("j", false, Script::Cyrillic), Some('о'));
        assert_eq!(translate("F", false, Script::Cyrillic), Some('А'));
        assert_eq!(translate("space", false, Script::Cyrillic), Some(' '));
    }

    #[test]
    fn all_42_letters_reachable() {
        let alphabet = "аәбвгғдеёжзийкқлмнңоөпрстуұүфхһцчшщъыіьэюя";
        assert_eq!(alphabet.chars().count(), 42);
        for ch in alphabet.chars() {
            assert!(find_char(ch, Script::Cyrillic).is_some(), "missing {ch}");
            let up = ch.to_uppercase().next().unwrap();
            assert_eq!(
                find_char(up, Script::Cyrillic).map(|p| p.shift),
                Some(true),
                "missing {up}"
            );
        }
    }

    #[test]
    fn latin_letters_reachable() {
        for ch in "abdefgğhıijklmnŋoöpqrsştuūüvyzäÄĞŊÖÜŪİIŞ".chars() {
            assert!(find_char(ch, Script::Latin).is_some(), "missing {ch}");
        }
    }

    #[test]
    fn transliteration() {
        assert_eq!(transliterate("Қазақстан"), "Qazaqstan");
        assert_eq!(transliterate("ұлт іні Ине"), "ūlt ını İne");
        assert_eq!(transliterate("шаңғы"), "şaŋğy");
        assert_eq!(transliterate("Іле"), "Ile");
    }
}
