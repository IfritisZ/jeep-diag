//! The two languages of the app. Every text is written in both, side by side, so a missing translation is a
//! compile error and not an odd line on the screen.

use std::fmt;
use std::ops::Deref;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Spanish,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Spanish];

    /// Its own name, which is how anyone recognises their language in a list.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Spanish => "Español",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Spanish => "es",
        }
    }

    /// From a code such as `es`, `es_CL.UTF-8` or `en-US`. Anything that is not Spanish reads in English.
    pub fn from_code(code: &str) -> Self {
        if code.trim().to_ascii_lowercase().starts_with("es") { Self::Spanish } else { Self::English }
    }

    /// The computer's language.
    pub fn of_the_system() -> Self {
        sys_locale::get_locale().map_or(Self::English, |code| Self::from_code(&code))
    }
}

/// The language the person chose or, the first time, the computer's. Whoever already used the app before it had
/// languages keeps it in Spanish, which was the only one.
pub fn load(records: &Path) -> Language {
    let file = records.join(SETTINGS);
    let saved = std::fs::read_to_string(&file).unwrap_or_default();
    let chosen = saved.lines().find_map(|l| l.strip_prefix("idioma=")).map(Language::from_code);
    let language = chosen.unwrap_or_else(|| if records.is_dir() { Language::Spanish } else { Language::of_the_system() });
    if chosen.is_none() {
        save(records, language);
    }
    language
}

pub fn save(records: &Path, language: Language) {
    save_setting(records, &["idioma="], &format!("idioma={}", language.code()));
}

/// The app's settings, one per line. The names are in Spanish because older versions already wrote them so.
pub const SETTINGS: &str = "ajustes.txt";

/// Replaces the lines that start like that with this one. They are only preferences: if they cannot be saved, it
/// is not worth a complaint.
pub fn save_setting(records: &Path, old: &[&str], line: &str) {
    let file = records.join(SETTINGS);
    let saved = std::fs::read_to_string(&file).unwrap_or_default();
    let kept = saved.lines().filter(|l| !old.iter().any(|o| l.starts_with(o)));
    let text: String = kept.chain([line]).map(|l| format!("{l}\n")).collect();
    let _ = std::fs::create_dir_all(records);
    let _ = std::fs::write(file, text);
}

/// The unit tests check the Spanish texts; `tests/english.rs` checks the English ones.
static CURRENT: AtomicU8 = AtomicU8::new(if cfg!(test) { Language::Spanish as u8 } else { Language::English as u8 });

pub fn current() -> Language {
    if CURRENT.load(Ordering::Relaxed) == Language::Spanish as u8 { Language::Spanish } else { Language::English }
}

pub fn set(language: Language) {
    CURRENT.store(language as u8, Ordering::Relaxed);
}

/// A text in both languages. It reads as whichever one is in use at that moment.
/// The Spanish one goes first only so that lists of texts keep the order they have always had in the reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Text {
    pub es: &'static str,
    pub en: &'static str,
}

impl Text {
    pub const fn new(en: &'static str, es: &'static str) -> Self {
        Self { en, es }
    }

    /// For what is written the same in both, such as brands and units.
    pub const fn same(text: &'static str) -> Self {
        Self { en: text, es: text }
    }

    pub fn get(self) -> &'static str {
        match current() {
            Language::English => self.en,
            Language::Spanish => self.es,
        }
    }
}

impl Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        self.get()
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.get())
    }
}

impl PartialEq<&str> for Text {
    fn eq(&self, other: &&str) -> bool {
        self.get() == *other
    }
}

/// A fixed text in both languages: `t!("Codes", "Códigos")`.
#[macro_export]
macro_rules! t {
    ($en:literal, $es:literal $(,)?) => {
        $crate::lang::Text::new($en, $es).get()
    };
}

/// Like `format!`, in both languages: `tf!("{n} codes", "{n} códigos")`.
#[macro_export]
macro_rules! tf {
    ($en:literal, $es:literal $(, $($arg:tt)*)?) => {
        match $crate::lang::current() {
            $crate::lang::Language::English => format!($en $(, $($arg)*)?),
            $crate::lang::Language::Spanish => format!($es $(, $($arg)*)?),
        }
    };
}

/// "22 Oct 2014", or "22-10-2014" in Spanish.
pub fn date(date: chrono::NaiveDate) -> String {
    date.format(if current() == Language::English { "%-d %b %Y" } else { "%d-%m-%Y" }).to_string()
}

/// A number already written with a point, with the decimal mark of the language in use.
pub fn decimal(number: &str) -> String {
    match current() {
        Language::English => number.to_owned(),
        Language::Spanish => number.replace('.', ","),
    }
}

/// A whole number with its thousands separated: 148,213 or 148.213.
pub fn thousands(number: u32) -> String {
    let digits = number.to_string();
    let mark = if current() == Language::English { ',' } else { '.' };
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(mark);
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_comes_from_the_code() {
        for (code, language) in [
            ("es", Language::Spanish),
            ("es_CL.UTF-8", Language::Spanish),
            ("es-419", Language::Spanish),
            ("en-CL", Language::English),
            ("pt_BR", Language::English),
            ("", Language::English),
        ] {
            assert_eq!(Language::from_code(code), language, "{code}");
        }
        for language in Language::ALL {
            assert_eq!(Language::from_code(language.code()), language);
        }
    }

    #[test]
    fn the_language_is_remembered_and_old_users_keep_theirs() {
        let root = std::env::temp_dir().join(format!("openobd-idioma-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // New: the computer's, and it stays written.
        assert_eq!(load(&root), Language::of_the_system());
        assert!(std::fs::read_to_string(root.join(SETTINGS)).unwrap().starts_with("idioma="));
        // From before there were languages.
        std::fs::write(root.join(SETTINGS), "puertas=2\n").unwrap();
        assert_eq!(load(&root), Language::Spanish);
        save(&root, Language::English);
        assert_eq!(load(&root), Language::English);
        assert_eq!(std::fs::read_to_string(root.join(SETTINGS)).unwrap(), "puertas=2\nidioma=en\n");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_text_reads_in_the_language_in_use() {
        let text = Text::new("Gearbox", "Caja");
        assert_eq!(format!("{text:>6}"), "  Caja");
        assert_eq!(&*text, "Caja");
        assert_eq!(tf!("{} codes", "{} códigos", 3), "3 códigos");
        assert_eq!(thousands(148_213), "148.213");
        assert_eq!(thousands(950), "950");
        assert_eq!(decimal("12.4"), "12,4");
    }
}
