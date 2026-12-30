//! Token counts as short text (`1.5K`, `1.5e3`) and back.

use crate::i18n::tr;
use std::cell::Cell;

/// Suffixes for powers of 1000 by the short scale: thousand, million, billion, trillion,
/// quadrillion, quintillion. A count is a `u64` and ends at about 18Qi, so there are no more.
const SUFFIXES: [(&str, u64); 6] = [
    ("K", 1_000),
    ("M", 1_000_000),
    ("B", 1_000_000_000),
    ("T", 1_000_000_000_000),
    ("Qa", 1_000_000_000_000_000),
    ("Qi", 1_000_000_000_000_000_000),
];

/// Those of SI that differ, read too.
const SI: [(&str, u64); 3] = [
    ("G", 1_000_000_000),
    ("P", 1_000_000_000_000_000),
    ("E", 1_000_000_000_000_000_000),
];

/// How counts from 1000 on are written on the canvas and in pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Notation {
    /// `12K`: a suffix for each power of 1000.
    #[default]
    Suffixes,
    /// `1.2e4`: one digit before the point, and any power of ten.
    Scientific,
    /// `12e3`: one to three digits before the point, and a power of ten divisible by three.
    Engineering,
}

impl Notation {
    pub(crate) const ALL: [Self; 3] = [Self::Suffixes, Self::Scientific, Self::Engineering];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Suffixes => tr("Suffixes"),
            Self::Scientific => tr("Scientific"),
            Self::Engineering => tr("Engineering"),
        }
    }

    pub(crate) fn hint(self) -> &'static str {
        match self {
            Self::Suffixes => tr(
                "K thousand, M million, B billion, T trillion, Qa quadrillion (1e15), \
                 Qi quintillion (1e18)",
            ),
            Self::Scientific => {
                tr("One digit before the point, then any power of ten: 250 000 is 2.5e5")
            }
            Self::Engineering => tr(
                "One to three digits before the point, then a power of ten divisible by three: \
                 250 000 is 250e3",
            ),
        }
    }

    /// For the settings.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Suffixes => "suffixes",
            Self::Scientific => "scientific",
            Self::Engineering => "engineering",
        }
    }

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|n| n.id() == id)
    }

    /// The number itself below 1000, else short, with a tenth only after a single digit.
    /// Rounded down, so the text never shows more than there is.
    pub(crate) fn write(self, n: u64) -> String {
        if n < 1000 {
            return n.to_string();
        }
        let power = match self {
            Self::Scientific => n.ilog10(),
            Self::Suffixes | Self::Engineering => n.ilog10() / 3 * 3,
        };
        let unit = 10_u64.pow(power);
        let whole = n / unit;
        let tenth = n % unit / (unit / 10);
        let digits = if whole < 10 && tenth > 0 {
            format!("{whole}.{tenth}")
        } else {
            whole.to_string()
        };
        match self {
            Self::Suffixes => format!("{digits}{}", SUFFIXES[power as usize / 3 - 1].0),
            Self::Scientific | Self::Engineering => format!("{digits}e{power}"),
        }
    }
}

thread_local! {
    // As the language: the window runs on one thread.
    static NOTATION: Cell<Notation> = const { Cell::new(Notation::Suffixes) };
}

pub(crate) fn notation() -> Notation {
    NOTATION.get()
}

pub(crate) fn set_notation(notation: Notation) {
    NOTATION.set(notation);
}

/// `n` in the notation chosen.
pub(crate) fn compact(n: u64) -> String {
    notation().write(n)
}

/// Reads a count typed by the user: `250000`, `250 000`, `250,000`, `250k`, `1.5M`, `2Qa`, `2.5e5`.
/// Nothing at all is none.
pub(crate) fn parse_count(text: &str) -> Option<f64> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ',' && *c != '_')
        .collect();
    if text.is_empty() {
        return Some(0.0);
    }
    let number = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let suffix = &text[number.len()..];
    let factor = if suffix.is_empty() {
        1.0
    } else {
        let mut known = SUFFIXES.iter().chain(&SI);
        let (_, unit) = known.find(|(s, _)| s.eq_ignore_ascii_case(suffix))?;
        #[allow(clippy::cast_precision_loss)]
        let unit = *unit as f64;
        unit
    };
    let value = number.parse::<f64>().ok()? * factor;
    (value.is_finite() && value >= 0.0).then(|| value.round())
}

/// What a number field reads: nothing at all is `base`, so that Delete puts it back
/// (and leaves the value alone if there is none: NaN).
pub(crate) fn parse_or(base: f64, text: &str) -> Option<f64> {
    let text: String = (text.chars().filter(|c| !c.is_whitespace()))
        // The sign of numbers shown.
        .map(|c| if c == '−' { '-' } else { c })
        .collect();
    if text.is_empty() {
        return (!base.is_nan()).then_some(base);
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_notation_writes_counts_short() {
        for (n, suffixes, scientific, engineering) in [
            (7, "7", "7", "7"),
            (999, "999", "999", "999"),
            (1000, "1K", "1e3", "1e3"),
            (1550, "1.5K", "1.5e3", "1.5e3"),
            (12_500, "12K", "1.2e4", "12e3"),
            (99_999, "99K", "9.9e4", "99e3"),
            (250_000, "250K", "2.5e5", "250e3"),
            (1_000_000, "1M", "1e6", "1e6"),
            (2_500_000_000, "2.5B", "2.5e9", "2.5e9"),
            (30_000_000_000_000, "30T", "3e13", "30e12"),
            (4_000_000_000_000_000, "4Qa", "4e15", "4e15"),
            (u64::MAX, "18Qi", "1.8e19", "18e18"),
        ] {
            assert_eq!(Notation::Suffixes.write(n), suffixes);
            assert_eq!(Notation::Scientific.write(n), scientific);
            assert_eq!(Notation::Engineering.write(n), engineering);
        }
    }

    #[test]
    fn notations_are_found_by_their_ids() {
        for notation in Notation::ALL {
            assert_eq!(Notation::from_id(notation.id()), Some(notation));
        }
        assert_eq!(Notation::from_id("roman"), None);
    }

    #[test]
    fn a_field_cleared_with_delete_goes_back_to_its_base() {
        use eframe::egui;
        for key in [egui::Key::Delete, egui::Key::Backspace] {
            let ctx = egui::Context::default();
            let mut tokens = 25_u64;
            let mut at = egui::Pos2::ZERO;
            let mut frame = |events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    let field = egui::DragValue::new(&mut tokens);
                    at = crate::tools_ui::number(ui, 7.0, field).rect.center();
                });
                out.textures_delta.clear();
                (tokens, at)
            };
            let (_, at) = frame(Vec::new());
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(at)]);
            frame(vec![button(at, true)]);
            frame(vec![button(at, false)]);
            assert_eq!(frame(Vec::new()).0, 25);
            let press = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            assert_eq!(frame(vec![press]).0, 7);
            // A click elsewhere leaves the field, and it stays so.
            let away = egui::Pos2::new(500.0, 500.0);
            frame(vec![egui::Event::PointerMoved(away)]);
            frame(vec![button(away, true)]);
            frame(vec![button(away, false)]);
            assert_eq!(frame(Vec::new()).0, 7);
        }
    }

    #[test]
    fn a_field_reads_numbers_as_they_are_shown() {
        assert_eq!(parse_or(3.0, " "), Some(3.0));
        assert_eq!(parse_or(f64::NAN, ""), None);
        assert_eq!(parse_or(3.0, "−1 250.5"), Some(-1250.5));
        assert_eq!(parse_or(3.0, "abc"), None);
    }

    #[test]
    fn parsing_counts() {
        for text in ["250000", "250 000", "250,000", "250k", "2.5e5", "250e3"] {
            assert_eq!(parse_count(text), Some(250_000.0), "{text}");
        }
        for text in ["1.5M", "1.5m", "1.5e6"] {
            assert_eq!(parse_count(text), Some(1_500_000.0), "{text}");
        }
        for text in ["2B", "2G"] {
            assert_eq!(parse_count(text), Some(2e9), "{text}");
        }
        assert_eq!(parse_count("3Qa"), Some(3e15));
        assert_eq!(parse_count(""), Some(0.0));
        assert_eq!(parse_count("k"), None);
        assert_eq!(parse_count("-3"), None);
        assert_eq!(parse_count("abc"), None);
        assert_eq!(parse_count("3Zz"), None);
    }
}
