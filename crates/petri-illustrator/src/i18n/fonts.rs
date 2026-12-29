//! Japanese and Chinese characters. The fonts of egui have none, and one that has them all is
//! many megabytes, so they come from a font of the system: every Windows and macOS has one for
//! each, Linux when it is installed. It is looked for only when the languages are listed or one of
//! these is on, as the system has hundreds of fonts.

use std::sync::{Arc, Once, OnceLock};

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use resvg::usvg::fontdb;

use super::{Language, language};

/// Families with the characters of each language, the best first.
const FAMILIES: [(Language, &[&str]); 2] = [
    (
        Language::Japanese,
        &[
            "Yu Gothic UI",
            "Yu Gothic",
            "Meiryo",
            "MS Gothic",
            "Hiragino Sans",
            "Hiragino Kaku Gothic ProN",
            "Noto Sans CJK JP",
            "Noto Sans JP",
            "IPAexGothic",
            "IPAGothic",
            "TakaoGothic",
            "VL Gothic",
        ],
    ),
    (
        Language::Chinese,
        &[
            "Microsoft YaHei UI",
            "Microsoft YaHei",
            "SimHei",
            "SimSun",
            "PingFang SC",
            "Hiragino Sans GB",
            "Noto Sans CJK SC",
            "Noto Sans SC",
            "Source Han Sans SC",
            "WenQuanYi Micro Hei",
            "WenQuanYi Zen Hei",
        ],
    ),
];

type Found = Vec<(Language, Arc<FontData>)>;

static FOUND: OnceLock<Found> = OnceLock::new();

/// Whether the characters of `language` can be shown; `None` while that is being found out.
pub(crate) fn readable(language: Language) -> Option<bool> {
    if FAMILIES.iter().all(|(l, _)| *l != language) {
        return Some(true);
    }
    FOUND.get().map(|f| f.iter().any(|(l, _)| *l == language))
}

/// Looks for the fonts beside the window's thread, once, and gives them to `ctx`.
pub(crate) fn look_for(ctx: &egui::Context) {
    static ONCE: Once = Once::new();
    let first = language();
    ONCE.call_once(|| {
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            install(&ctx, FOUND.get_or_init(find), first);
            ctx.request_repaint();
        });
    });
}

/// Whether pictures with the characters of `language` can be drawn in this frame: a font found
/// only now is there from the next one on.
pub(crate) fn ready(ctx: &egui::Context, language: Language) -> Result<(), String> {
    let known = readable(language);
    if known.is_none() {
        install(ctx, FOUND.get_or_init(find), language);
    }
    match (known, readable(language)) {
        (Some(true), _) => Ok(()),
        (None, Some(true)) => Err(format!(
            "the font for {} was only now loaded: call again",
            language.english_name()
        )),
        _ => Err(format!(
            "this computer has no font for {}",
            language.english_name()
        )),
    }
}

/// Gives `ctx`, a context of its own beside the window's, the fonts found, looking for them only
/// if `language` needs one.
pub(crate) fn share(ctx: &egui::Context, language: Option<Language>) {
    let own = language.filter(|language| FAMILIES.iter().any(|(l, _)| l == language));
    let found = match own {
        Some(_) => Some(FOUND.get_or_init(find)),
        None => FOUND.get(),
    };
    install(ctx, found.unwrap_or(&Vec::new()), own.unwrap_or_default());
}

/// Makes the interface speak `language`, with a font that has its characters. English if there is
/// none.
pub(crate) fn speak(ctx: &egui::Context, language: Language) {
    let own = FAMILIES.iter().any(|(l, _)| *l == language);
    let found = if own {
        Some(FOUND.get_or_init(find))
    } else {
        FOUND.get()
    };
    install(ctx, found.unwrap_or(&Vec::new()), language);
    let language = if readable(language) == Some(false) {
        Language::English
    } else {
        language
    };
    super::set_language(language);
}

/// Adds the fonts after egui's own. Many characters of the two languages are drawn a little
/// differently, so that of `first` comes before the other.
fn install(ctx: &egui::Context, found: &Found, first: Language) {
    let mut fonts = FontDefinitions::default();
    // The main font has no arrows, and those of the next ones are of another hand: ours are drawn
    // as the icons are, as thick as the letters. Made by a script for this program.
    let arrows = include_bytes!("../../assets/fonts/arrows.ttf");
    let arrows = Arc::new(FontData::from_static(arrows));
    fonts.font_data.insert("arrows".to_owned(), arrows);
    let text = fonts.families.entry(FontFamily::Proportional).or_default();
    text.insert(text.len().min(1), "arrows".to_owned());
    let (ours, others): (Vec<_>, Vec<_>) = found.iter().partition(|(l, _)| *l == first);
    for (language, data) in ours.into_iter().chain(others) {
        let name = language.code().to_owned();
        fonts.font_data.insert(name.clone(), data.clone());
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.clone());
        }
    }
    ctx.set_fonts(fonts);
}

/// The best font of `system` for the characters of `language`, if it is one that needs its own.
pub(crate) fn face(system: &fontdb::Database, language: Language) -> Option<fontdb::ID> {
    let (_, families) = FAMILIES.iter().find(|(l, _)| *l == language)?;
    families.iter().find_map(|family| {
        system.query(&fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            ..fontdb::Query::default()
        })
    })
}

fn find() -> Found {
    let mut system = fontdb::Database::new();
    system.load_system_fonts();
    let data = |language| {
        system.with_face_data(face(&system, language)?, |data, index| {
            let mut font = FontData::from_owned(data.to_vec());
            font.index = index;
            Arc::new(font)
        })
    };
    FAMILIES
        .iter()
        .filter_map(|(language, _)| Some((*language, data(*language)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_are_as_wide_as_one_another_and_lie_among_the_letters() {
        let ctx = egui::Context::default();
        share(&ctx, None);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let of = |c: char| {
                let font = egui::FontId::proportional(100.0);
                let galley = ui
                    .painter()
                    .layout_no_wrap(c.to_string(), font, egui::Color32::BLACK);
                (galley.size().x, galley.mesh_bounds)
            };
            let (right, bounds) = of('→');
            // Those of the other font are of another width.
            for arrow in ['←', '↑', '↓'] {
                assert!((of(arrow).0 - right).abs() < 0.01, "{arrow}");
            }
            let letter = of('x').1;
            assert!(
                (bounds.center().y - letter.center().y).abs() < 3.0,
                "{bounds} {letter}"
            );
        });
        out.textures_delta.clear();
    }
    use crate::i18n::in_language;

    /// The characters of the texts of `language` that `ctx` has no picture of, but for the signs
    /// that the English ones use as well.
    fn missing(ctx: &egui::Context, language: Language) -> String {
        let texts = language.texts().unwrap();
        let ours = (texts.texts.values())
            .chain(texts.kinds.values())
            .chain(texts.problems.iter().map(|(_, ours)| ours));
        let mut all: Vec<char> = ours.flat_map(|t| t.chars()).collect();
        all.extend(language.name().chars());
        let english: String = texts.texts.keys().map(String::as_str).collect();
        all.retain(|c| c.is_alphanumeric() || !english.contains(*c));
        all.sort_unstable();
        all.dedup();
        let font = egui::FontId::proportional(14.0);
        ctx.fonts_mut(|f| {
            all.into_iter()
                .filter(|c| !c.is_control() && !f.has_glyph(&font, *c))
                .collect()
        })
    }

    fn frame(ctx: &egui::Context) {
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
    }

    #[test]
    fn every_character_of_the_texts_is_in_a_font() {
        let ctx = egui::Context::default();
        frame(&ctx);
        for language in Language::ALL {
            let own = FAMILIES.iter().any(|(l, _)| *l == language);
            if language != Language::English && !own {
                assert_eq!(missing(&ctx, language), "", "{language:?}");
            }
        }
        // Those of the system, if it has them (a server that runs tests may not).
        for (language, _) in FAMILIES {
            in_language(Language::English, || speak(&ctx, language));
            frame(&ctx);
            if readable(language) == Some(true) {
                assert_eq!(missing(&ctx, language), "", "{language:?}");
            }
        }
    }
}
