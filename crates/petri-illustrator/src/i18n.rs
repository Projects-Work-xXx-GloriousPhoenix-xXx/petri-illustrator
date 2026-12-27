//! The language of the interface. The code holds the English texts; [`tr`] and [`trf!`] look them
//! up in the file of the language chosen (`assets/languages`), and a text missing there stays
//! English (a test finds those). What AI assistants read, and names given to new nodes, are always English.

use std::cell::Cell;
use std::fmt::Display;

pub(crate) mod fonts;
mod language;

pub(crate) use language::Language;

thread_local! {
    // The window runs on one thread; other threads (the MCP server's, tests) speak English.
    static LANGUAGE: Cell<Language> = const { Cell::new(Language::English) };
}

pub(crate) fn language() -> Language {
    LANGUAGE.get()
}

pub(crate) fn set_language(language: Language) {
    LANGUAGE.set(language);
}

/// Runs `what` with English texts.
pub(crate) fn in_english<T>(what: impl FnOnce() -> T) -> T {
    in_language(Language::English, what)
}

/// Runs `what` with the texts of `language`.
pub(crate) fn in_language<T>(language: Language, what: impl FnOnce() -> T) -> T {
    let before = LANGUAGE.replace(language);
    let result = what();
    LANGUAGE.set(before);
    result
}

/// `text` in the language of the interface.
pub(crate) fn tr(text: &'static str) -> &'static str {
    (language().texts())
        .and_then(|t| t.texts.get(text))
        .map_or(text, String::as_str)
}

/// Like `format!`, in the language of the interface. Every `{name}` of the text is given after
/// it, as `name` or `name = value`.
macro_rules! trf {
    ($text:literal, $($name:ident $(= $value:expr)?),+ $(,)?) => {
        $crate::i18n::fill(
            $crate::i18n::tr($text),
            &[$((stringify!($name), &trf!(@ $name $(= $value)?) as &dyn std::fmt::Display)),+],
        )
    };
    (@ $name:ident) => { $name };
    (@ $name:ident = $value:expr) => { $value };
}
pub(crate) use trf;

/// `text` with every `{name}` replaced by its value.
pub(crate) fn fill(text: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let Some((name, after)) = after.split_once('}') else {
            break;
        };
        if let Some((_, value)) = values.iter().find(|(n, _)| *n == name) {
            out.push_str(&value.to_string());
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The name of an arc kind, given by its id.
pub(crate) fn kind(id: &str) -> &str {
    (language().texts())
        .and_then(|t| t.kinds.get(id))
        .map_or(id, String::as_str)
}

/// An error or warning made in English elsewhere (see `problems` in the files of the languages), or several joined by
/// `; `, in the language of the interface; as it is if unknown.
pub(crate) fn problem(text: &impl Display) -> String {
    let text = text.to_string();
    if language() == Language::English {
        return text;
    }
    let parts: Option<Vec<String>> = text.split("; ").map(known_problem).collect();
    match parts {
        Some(parts) => parts.join("; "),
        None => known_problem(&text).unwrap_or(text),
    }
}

fn known_problem(text: &str) -> Option<String> {
    language()
        .texts()?
        .problems
        .iter()
        .find_map(|(english, ours)| {
            let mut values = values(english, text)?.into_iter();
            let mut out = String::new();
            for (i, part) in ours.split("{}").enumerate() {
                if i > 0 {
                    out.push_str(&problem(&values.next()?));
                }
                out.push_str(part);
            }
            Some(out)
        })
}

/// What stands for each `{}` of `pattern` in `text`; `None` if the text is not of that pattern.
fn values<'a>(pattern: &str, text: &'a str) -> Option<Vec<&'a str>> {
    let mut parts = pattern.split("{}");
    let mut rest = text.strip_prefix(parts.next()?)?;
    let mut parts = parts.peekable();
    let mut values = Vec::new();
    if parts.peek().is_none() && !rest.is_empty() {
        return None;
    }
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            values.push(rest.strip_suffix(part)?);
        } else {
            let at = rest.find(part)?;
            values.push(&rest[..at]);
            rest = &rest[at + part.len()..];
        }
    }
    Some(values)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use super::*;

    /// The names in braces.
    fn names(text: &str) -> BTreeSet<&str> {
        text.split('{')
            .skip(1)
            .filter_map(|p| p.split_once('}').map(|(name, _)| name))
            .collect()
    }

    /// The texts given to `tr` and `trf!` as literals in `source`.
    fn used(source: &str) -> Vec<String> {
        let mut found = Vec::new();
        for call in ["tr(", "trf!("] {
            for (at, _) in source.match_indices(call) {
                if source[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let Some(rest) = source[at + call.len()..].trim_start().strip_prefix('"') else {
                    continue;
                };
                let mut text = String::new();
                let mut chars = rest.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('n') => text.push('\n'),
                            // A line carried over, without its indent.
                            Some('\n' | '\r') => {
                                let left = chars.as_str().trim_start();
                                chars = left.chars();
                            }
                            Some(c) => text.push(c),
                            None => break,
                        },
                        c => text.push(c),
                    }
                }
                found.push(text);
            }
        }
        found
    }

    #[test]
    fn every_text_has_a_translation_with_the_same_values() {
        let mut wanted: HashSet<String> = HashSet::new();
        let mut folders = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        ))];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                // This module holds the texts themselves.
                if path.is_dir() && !path.ends_with("i18n") {
                    folders.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("i18n.rs")
                {
                    wanted.extend(used(&std::fs::read_to_string(path).unwrap()));
                }
            }
        }
        assert!(wanted.len() > 300, "{}", wanted.len());
        // Some of the help, such as the names of keys, is the same in every language.
        let help: HashSet<&str> = crate::help_ui::texts().collect();

        let patterns = |l: Language| -> Vec<&str> {
            let problems = &l.texts().unwrap().problems;
            problems
                .iter()
                .map(|(english, _)| english.as_str())
                .collect()
        };
        for language in Language::ALL {
            let Some(table) = language.texts() else {
                continue;
            };
            for text in &wanted {
                let ours = table.texts.get(text);
                let ours = ours.unwrap_or_else(|| panic!("{language:?}: not translated: {text}"));
                assert_eq!(names(text), names(ours), "{language:?}: {text}");
            }
            for (text, ours) in &table.texts {
                assert_eq!(names(text), names(ours), "{language:?}: {text}");
                assert!(
                    wanted.contains(text) || help.contains(text.as_str()),
                    "{language:?}: no longer used: {text}"
                );
            }
            for kind in Language::Ukrainian.texts().unwrap().kinds.keys() {
                assert!(table.kinds.contains_key(kind), "{language:?}: {kind}");
            }
            assert_eq!(
                patterns(language),
                patterns(Language::Ukrainian),
                "{language:?}"
            );
            for (english, ours) in &table.problems {
                let count = |t: &str| t.matches("{}").count();
                assert_eq!(count(english), count(ours), "{language:?}: {english}");
            }
        }
    }

    #[test]
    fn values_are_filled_in_by_name() {
        let (name, n) = ("P1", 3);
        assert_eq!(
            fill("{n} of {name}, {n}", &[("name", &name), ("n", &n)]),
            "3 of P1, 3"
        );
        assert_eq!(
            trf!("Exported {n} pictures to {a}.", n, a = "x{y}"),
            "Exported 3 pictures to x{y}."
        );
        set_language(Language::Ukrainian);
        assert_eq!(tr("Save"), "Зберегти");
        assert_eq!(
            trf!("Exported {n} pictures to {a}.", n, a = "x"),
            "Експортовано зображень: 3, у x."
        );
        assert_eq!(kind("hold"), "утримувальна");
    }

    #[test]
    fn problems_from_elsewhere_are_recognised() {
        let text = "T1 takes no tokens (an input arc that consumes them, not an information or a \
                    special one); P1, P2 are connected to nothing";
        assert_eq!(problem(&text), text);
        set_language(Language::Ukrainian);
        assert_eq!(
            problem(&text),
            "T1 не забирає маркерів (потрібна вхідна дуга, що їх забирає, а не інформаційна чи \
             особлива); P1, P2 ні з чим не з’єднано"
        );
        // One inside another, and one with a semicolon of its own.
        assert_eq!(
            problem(&"invalid PNML: no <net>"),
            "некоректний PNML: немає <net>"
        );
        assert!(
            problem(
                &"T1, T2 keep firing with zero delay at time 0, so time cannot move on; give one \
                  of them a delay"
            )
            .starts_with("T1, T2 спрацьовують")
        );
        assert_eq!(problem(&"something else"), "something else");
    }
}
