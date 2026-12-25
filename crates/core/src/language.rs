//! The language of all texts the program shows. One setting for the whole process, because
//! every part of it writes texts.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "de")]
    German,
    #[serde(rename = "en")]
    English,
}

impl Language {
    /// German if Windows is shown in German, otherwise English.
    pub fn of_windows() -> Self {
        // SAFETY: plain query without parameters.
        Self::of_id(unsafe { GetUserDefaultUILanguage() })
    }

    /// The low ten bits are the language, the rest is the country.
    fn of_id(id: u16) -> Self {
        const LANG_GERMAN: u16 = 0x07;
        if id & 0x3ff == LANG_GERMAN { Self::German } else { Self::English }
    }
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set(language: Language) {
    ENGLISH.store(language == Language::English, Ordering::Relaxed);
}

pub fn current() -> Language {
    if ENGLISH.load(Ordering::Relaxed) { Language::English } else { Language::German }
}

/// Picks the text in the current language.
pub fn tr<T>(german: T, english: T) -> T {
    match current() {
        Language::German => german,
        Language::English => english,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_in_every_country_and_english_for_the_rest() {
        for (id, language) in [(0x0407, Language::German), (0x0c07, Language::German), (0x0409, Language::English), (0x040c, Language::English)] {
            assert_eq!(Language::of_id(id), language, "{id:#x}");
        }
    }
}
