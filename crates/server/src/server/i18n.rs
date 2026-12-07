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

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ru => "ru",
        }
    }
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
    /// Translate a message in the configured language.
    pub fn t(&self, key: &str) -> String {
        translate(self.config.language, key, &[])
    }

    /// Translate a message with positional arguments.
    pub fn tf(&self, key: &str, args: &[&dyn std::fmt::Display]) -> String {
        translate(self.config.language, key, args)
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
        assert_eq!(translate(Language::Ru, "definitely.missing", &[]), "definitely.missing");
    }

    #[test]
    fn language_parses_common_names() {
        assert_eq!(Language::parse("RU"), Some(Language::Ru));
        assert_eq!(Language::parse("english"), Some(Language::En));
        assert_eq!(Language::parse("de"), None);
    }
}
