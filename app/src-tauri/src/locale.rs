//! Windows UI language is independent of the query, model and index.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    #[default]
    System,
    #[serde(rename = "zh-CN")]
    Chinese,
    #[serde(rename = "zh-HK")]
    HongKong,
    #[serde(rename = "zh-TW")]
    Taiwan,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "ja")]
    Japanese,
}

pub fn legacy() -> Language { Language::Chinese }

fn system_language_tag(tag: &str) -> Language {
    let tag = tag.to_ascii_lowercase().replace('_', "-");
    let parts: Vec<_> = tag.split('-').collect();
    match parts[0] {
        "zh" => {
            if parts.contains(&"hk") || parts.contains(&"mo") { Language::HongKong }
            else if parts.contains(&"tw") || parts.contains(&"hant") { Language::Taiwan }
            else { Language::Chinese }
        }
        "ja" => Language::Japanese,
        _ => Language::English,
    }
}

fn system_language(id: u16) -> Language {
    let mut name = [0u16; 85];
    // SAFETY: the API receives a writable buffer whose size is supplied by the binding.
    let length = unsafe { windows::Win32::Globalization::LCIDToLocaleName(id as u32, Some(&mut name), windows::Win32::Globalization::LOCALE_ALLOW_NEUTRAL_NAMES) };
    if length > 0 { system_language_tag(&String::from_utf16_lossy(&name[..length as usize - 1])) }
    else { Language::English }
}

impl Language {
    fn resolve(self) -> Self {
        if self != Self::System { return self; }
        #[cfg(windows)]
        {
            // SAFETY: this Windows API takes no pointers and does not mutate process state.
            system_language(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() })
        }
        #[cfg(not(windows))]
        { Self::English }
    }

    pub fn tag(self) -> &'static str {
        match self.resolve() {
            Self::Chinese => "zh-CN",
            Self::HongKong => "zh-HK",
            Self::Taiwan => "zh-TW",
            Self::Japanese => "ja",
            _ => "en",
        }
    }
}

static ACTIVE: AtomicU8 = AtomicU8::new(Language::Chinese as u8);

pub fn activate(preference: Language) {
    ACTIVE.store(preference.resolve() as u8, Ordering::Release);
}

pub fn current() -> Language {
    match ACTIVE.load(Ordering::Acquire) {
        id if id == Language::Chinese as u8 => Language::Chinese,
        id if id == Language::HongKong as u8 => Language::HongKong,
        id if id == Language::Taiwan as u8 => Language::Taiwan,
        id if id == Language::Japanese as u8 => Language::Japanese,
        _ => Language::English,
    }
}

pub fn text(zh: &'static str, en: &'static str, ja: &'static str, hk: &'static str, tw: &'static str) -> &'static str {
    match current() {
        Language::Chinese => zh,
        Language::HongKong => hk,
        Language::Taiwan => tw,
        Language::Japanese => ja,
        _ => en,
    }
}

// Rust checks each translation's format arguments at compile time.
macro_rules! message {
    ($zh:literal, $en:literal, $ja:literal, $hk:literal, $tw:literal $(, $arg:expr)* $(,)?) => {
        match $crate::locale::current() {
            $crate::locale::Language::Chinese => format!($zh $(, $arg)*),
            $crate::locale::Language::HongKong => format!($hk $(, $arg)*),
            $crate::locale::Language::Taiwan => format!($tw $(, $arg)*),
            $crate::locale::Language::Japanese => format!($ja $(, $arg)*),
            _ => format!($en $(, $arg)*),
        }
    };
}
pub(crate) use message;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_ui_language_and_fallback() {
        for (id, tag) in [(0x0004, "zh-CN"), (0x7804, "zh-CN"), (0x0804, "zh-CN"), (0x1004, "zh-CN"), (0x0411, "ja"), (0x0809, "en"), (0x040c, "en"), (0x0404, "zh-TW"), (0x7c04, "zh-TW"), (0x0c04, "zh-HK"), (0x1404, "zh-HK")] {
            assert_eq!(system_language(id).tag(), tag);
        }
    }
    #[test]
    fn region_and_script_tags() {
        for (tags, expected) in [
            (vec!["zh-HK", "zh-MO", "zh-Hant-HK", "zh-Hant-MO", "ZH_hant_HK"], "zh-HK"),
            (vec!["zh-TW", "zh-Hant-TW", "zh-Hant"], "zh-TW"),
            (vec!["zh", "zh-CN", "zh-SG", "zh-Hans", "zh-Hans-CN"], "zh-CN"),
            (vec!["ja", "ja-JP"], "ja"), (vec!["en-GB", "de-DE", "", "unknown"], "en"),
        ] {
            for tag in tags { assert_eq!(system_language_tag(tag).tag(), expected, "{tag}"); }
        }
    }
}
