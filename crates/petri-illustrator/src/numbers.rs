//! Token counts as short text (`1.5k`, `100M`) and back.

/// Suffixes for powers of 1000, as in SI: k, M, G, T, P, E (`u64` ends at about 18E).
const SUFFIXES: [(char, u64); 6] = [
    ('k', 1_000),
    ('M', 1_000_000),
    ('G', 1_000_000_000),
    ('T', 1_000_000_000_000),
    ('P', 1_000_000_000_000_000),
    ('E', 1_000_000_000_000_000_000),
];

/// At most four characters: the number itself below 1000, else `1.5k`, `12k`, `100M`, …
/// Rounded down, so the text never shows more than there is.
pub(crate) fn compact(n: u64) -> String {
    if n < 1000 {
        return n.to_string();
    }
    let (suffix, unit) = SUFFIXES
        .iter()
        .rev()
        .copied()
        .find(|&(_, unit)| n >= unit)
        .unwrap_or(SUFFIXES[0]);
    let whole = n / unit;
    if whole < 10 {
        let tenth = n % unit / (unit / 10);
        if tenth == 0 {
            format!("{whole}{suffix}")
        } else {
            format!("{whole}.{tenth}{suffix}")
        }
    } else {
        format!("{whole}{suffix}")
    }
}

/// Reads a count typed by the user: `250000`, `250 000`, `250,000`, `250k`, `1.5M`.
pub(crate) fn parse_count(text: &str) -> Option<f64> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ',' && *c != '_')
        .collect();
    let (number, factor) = match text.chars().last() {
        Some(last) if last.is_ascii_alphabetic() => {
            let (_, unit) = SUFFIXES
                .iter()
                .find(|(s, _)| s.eq_ignore_ascii_case(&last))?;
            #[allow(clippy::cast_precision_loss)]
            let unit = *unit as f64;
            (&text[..text.len() - 1], unit)
        }
        _ => (text.as_str(), 1.0),
    };
    let value = number.parse::<f64>().ok()? * factor;
    (value.is_finite() && value >= 0.0).then(|| value.round())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_text() {
        assert_eq!(compact(7), "7");
        assert_eq!(compact(999), "999");
        assert_eq!(compact(1000), "1k");
        assert_eq!(compact(1550), "1.5k");
        assert_eq!(compact(99_999), "99k");
        assert_eq!(compact(100_000), "100k");
        assert_eq!(compact(999_999), "999k");
        assert_eq!(compact(1_000_000), "1M");
        assert_eq!(compact(100_000_000), "100M");
        assert_eq!(compact(2_500_000_000), "2.5G");
        assert_eq!(compact(u64::MAX), "18E");
    }

    #[test]
    fn parsing_counts() {
        assert_eq!(parse_count("250000"), Some(250_000.0));
        assert_eq!(parse_count("250 000"), Some(250_000.0));
        assert_eq!(parse_count("250,000"), Some(250_000.0));
        assert_eq!(parse_count("250k"), Some(250_000.0));
        assert_eq!(parse_count("1.5M"), Some(1_500_000.0));
        assert_eq!(parse_count("1.5m"), Some(1_500_000.0));
        assert_eq!(parse_count("-3"), None);
        assert_eq!(parse_count("abc"), None);
    }
}
