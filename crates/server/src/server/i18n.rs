//! Server-side internationalization.
//!
//! English is the source language: every message key exists in `en`.
//! `language` selects a catalog at runtime and missing keys fall back to
//! English. Templates use `{0}`, `{1}`, ... placeholders; `{{`/`}}` are literal
//! braces.

use crate::server::Server;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    En,
    Ru,
}

impl Language {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "en" | "eng" | "english" => Some(Self::En),
            "ru" | "rus" | "russian" => Some(Self::Ru),
            _ => None,
        }
    }

    /// Map an OS locale name (`ru-RU`, `ru_RU.UTF-8`, ...) to a catalog.
    /// Unsupported languages fall back to English.
    pub fn from_locale_name(name: &str) -> Self {
        let primary = name
            .split(['.', '@', '_', '-'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match primary.as_str() {
            "ru" => Self::Ru,
            _ => Self::En,
        }
    }

    /// Detect the language from the operating system locale.
    pub fn from_locale() -> Self {
        Self::from_locale_name(&os_locale().unwrap_or_default())
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ru => "ru",
        }
    }
}

/// Locale detected once per process (`language=auto`).
pub fn detected_language() -> Language {
    static DETECTED: std::sync::OnceLock<Language> = std::sync::OnceLock::new();
    *DETECTED.get_or_init(Language::from_locale)
}

/// Command description in `language`, or the English fallback.
pub fn command_description(language: Language, name: &str, fallback: &'static str) -> &'static str {
    match language {
        Language::Ru => ru::COMMAND_DESCRIPTIONS
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, d)| *d)
            .unwrap_or(fallback),
        Language::En => fallback,
    }
}

#[cfg(windows)]
fn os_locale() -> Option<String> {
    // SAFETY: `GetUserDefaultLocaleName` writes at most `cchLocaleName` UTF-16
    // units into the buffer and returns the number written (including the NUL),
    // or 0 on failure. The buffer is valid for the duration of the call.
    extern "system" {
        fn GetUserDefaultLocaleName(lpLocaleName: *mut u16, cchLocaleName: i32) -> i32;
    }
    const LOCALE_NAME_MAX_LENGTH: usize = 85;
    let mut buf = [0u16; LOCALE_NAME_MAX_LENGTH];
    let written = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if written <= 1 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..written as usize - 1]))
}

#[cfg(not(windows))]
fn os_locale() -> Option<String> {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            if !value.is_empty() && value != "C" && value != "POSIX" {
                return Some(value);
            }
        }
    }
    None
}

mod en;
mod ru;

fn catalog(language: Language) -> &'static [(&'static str, &'static str)] {
    match language {
        Language::En => en::MESSAGES,
        Language::Ru => ru::MESSAGES,
    }
}

/// Translate `key`, substituting `{0}`, `{1}`, ... with `args`.
pub fn translate(language: Language, key: &str, args: &[&dyn std::fmt::Display]) -> String {
    let template = catalog(language)
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
        .or_else(|| {
            en::MESSAGES
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| *v)
        })
        .unwrap_or(key);
    render(template, args)
}

fn render(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    use std::fmt::Write;

    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                if chars.peek() == Some(&'{') {
                    chars.next();
                    out.push('{');
                    continue;
                }
                let mut token = String::new();
                for inner in chars.by_ref() {
                    if inner == '}' {
                        break;
                    }
                    token.push(inner);
                }
                match token.parse::<usize>() {
                    Ok(index) => {
                        if let Some(arg) = args.get(index) {
                            let _ = write!(out, "{arg}");
                        }
                    }
                    Err(_) => {
                        out.push('{');
                        out.push_str(&token);
                        out.push('}');
                    }
                }
            }
            '}' => {
                if chars.peek() == Some(&'}') {
                    chars.next();
                }
                out.push('}');
            }
            _ => out.push(c),
        }
    }
    out
}

impl Server {
    /// UI language: explicit config wins, otherwise the OS locale.
    pub fn language(&self) -> Language {
        self.config.language.unwrap_or_else(detected_language)
    }

    /// Translate a message in the configured language.
    pub fn t(&self, key: &str) -> String {
        translate(self.language(), key, &[])
    }

    /// Translate a message with positional arguments.
    pub fn tf(&self, key: &str, args: &[&dyn std::fmt::Display]) -> String {
        translate(self.language(), key, args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_share_the_same_keys() {
        let en_keys: Vec<_> = en::MESSAGES.iter().map(|(k, _)| *k).collect();
        for (key, _) in ru::MESSAGES {
            assert!(en_keys.contains(key), "ru key {key} missing from en");
        }
        let ru_keys: Vec<_> = ru::MESSAGES.iter().map(|(k, _)| *k).collect();
        for (key, _) in en::MESSAGES {
            assert!(ru_keys.contains(key), "en key {key} missing from ru");
        }
    }

    #[test]
    fn catalogs_have_no_control_characters_or_mojibake() {
        for (key, template) in en::MESSAGES {
            for c in template.chars() {
                assert!(!c.is_control(), "control char in {key}");
                assert!(
                    c.is_ascii() || matches!(c, '§' | '×'),
                    "unexpected char {c:?} in {key}"
                );
            }
        }
        for (key, template) in ru::MESSAGES {
            assert!(
                !template.chars().any(char::is_control),
                "control char in {key}"
            );
        }
    }

    #[test]
    fn placeholders_are_substituted() {
        let rendered = render("hello {0}, you have {1} items", &[&"Steve", &12]);
        assert_eq!(rendered, "hello Steve, you have 12 items");
        assert_eq!(render("no args", &[]), "no args");
        assert_eq!(render("literal {{braces}}", &[]), "literal {braces}");
    }

    #[test]
    fn missing_key_falls_back_to_the_key() {
        assert_eq!(
            translate(Language::Ru, "definitely.missing", &[]),
            "definitely.missing"
        );
    }

    #[test]
    fn language_parses_common_names() {
        assert_eq!(Language::parse("RU"), Some(Language::Ru));
        assert_eq!(Language::parse("english"), Some(Language::En));
        assert_eq!(Language::parse("de"), None);
    }

    #[test]
    fn locale_names_map_to_supported_languages() {
        assert_eq!(Language::from_locale_name("ru-RU"), Language::Ru);
        assert_eq!(Language::from_locale_name("ru_RU.UTF-8"), Language::Ru);
        assert_eq!(Language::from_locale_name("en-US"), Language::En);
        assert_eq!(Language::from_locale_name("de-DE"), Language::En);
        assert_eq!(Language::from_locale_name(""), Language::En);
    }

    #[test]
    fn every_command_has_a_russian_description() {
        for spec in crate::server::command::registry() {
            assert!(
                ru::COMMAND_DESCRIPTIONS
                    .iter()
                    .any(|(name, _)| *name == spec.name),
                "missing ru description for /{}",
                spec.name
            );
        }
    }
}
