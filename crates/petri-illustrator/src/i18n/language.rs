//! The languages of the interface, and their texts: a JSON file each in `assets/languages`.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::icons::{self, Icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Language {
    #[default]
    English,
    Ukrainian,
    German,
    Spanish,
    French,
    Italian,
    Polish,
    Czech,
    Russian,
    Japanese,
    Chinese,
}

/// What a language is called, and where its texts are.
struct About {
    /// Its ISO 639 code, for the settings.
    code: &'static str,
    /// Its name in itself, and in English.
    name: &'static str,
    english: &'static str,
    /// The file of its texts; empty for English, whose texts are in the code.
    file: &'static str,
    flag: Icon,
}

/// The texts of a language, by the English ones as they stand in the code. What is in braces is
/// filled in and may come in another order.
#[derive(Deserialize)]
pub(super) struct Texts {
    pub(super) texts: HashMap<String, String>,
    /// Names of arc kinds, by id.
    pub(super) kinds: HashMap<String, String>,
    /// Errors and warnings made in English elsewhere: `{}` stands for a value, and the values
    /// come in the same order. The first that fits is taken.
    pub(super) problems: Vec<(String, String)>,
}

macro_rules! about {
    ($code:literal, $name:literal, $english:literal, $flag:ident) => {
        About {
            code: $code,
            name: $name,
            english: $english,
            file: include_str!(concat!("../../assets/languages/", $code, ".json")),
            flag: icons::flags::$flag,
        }
    };
}

impl Language {
    pub(crate) const ALL: [Self; 11] = [
        Self::English,
        Self::Ukrainian,
        Self::German,
        Self::Spanish,
        Self::French,
        Self::Italian,
        Self::Polish,
        Self::Czech,
        Self::Russian,
        Self::Japanese,
        Self::Chinese,
    ];

    fn about(self) -> About {
        match self {
            Self::English => About {
                code: "en",
                name: "English",
                english: "English",
                file: "",
                flag: icons::flags::ENGLISH,
            },
            Self::Ukrainian => about!("uk", "Українська", "Ukrainian", UKRAINIAN),
            Self::German => about!("de", "Deutsch", "German", GERMAN),
            Self::Spanish => about!("es", "Español", "Spanish", SPANISH),
            Self::French => about!("fr", "Français", "French", FRENCH),
            Self::Italian => about!("it", "Italiano", "Italian", ITALIAN),
            Self::Polish => about!("pl", "Polski", "Polish", POLISH),
            Self::Czech => about!("cs", "Čeština", "Czech", CZECH),
            Self::Russian => about!("ru", "Русский", "Russian", RUSSIAN),
            Self::Japanese => about!("ja", "日本語", "Japanese", JAPANESE),
            Self::Chinese => about!("zh", "简体中文", "Chinese (Simplified)", CHINESE),
        }
    }

    /// Its name in itself.
    pub(crate) fn name(self) -> &'static str {
        self.about().name
    }

    pub(crate) fn english_name(self) -> &'static str {
        self.about().english
    }

    /// Its ISO 639 code, for the settings.
    pub(crate) fn code(self) -> &'static str {
        self.about().code
    }

    pub(crate) fn flag(self) -> Icon {
        self.about().flag
    }

    pub(crate) fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.code() == code)
    }

    /// Its texts, read when they are first needed; `None` for English.
    pub(super) fn texts(self) -> Option<&'static Texts> {
        static TEXTS: [OnceLock<Texts>; Language::ALL.len()] =
            [const { OnceLock::new() }; Language::ALL.len()];
        if self == Self::English {
            return None;
        }
        Some(TEXTS[self as usize].get_or_init(|| {
            serde_json::from_str(self.about().file)
                .expect("a test reads the files of all languages")
        }))
    }
}
