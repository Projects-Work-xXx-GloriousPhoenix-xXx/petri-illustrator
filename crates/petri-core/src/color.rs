use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A colour of the drawing, written `#rrggbb`. The firing rules do not use it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb(pub [u8; 3]);

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

impl FromStr for Rgb {
    type Err = String;

    /// Reads `#rrggbb` or `#rgb`, with or without the `#`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let wrong = || format!("`{text}` is not a colour: #rrggbb is expected");
        let digits: Vec<u8> = (text.trim().trim_start_matches('#').chars())
            .map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok()))
            .collect::<Option<_>>()
            .ok_or_else(wrong)?;
        match digits[..] {
            [r, g, b] => Ok(Self([r * 17, g * 17, b * 17])),
            [r1, r2, g1, g2, b1, b2] => Ok(Self([r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2])),
            _ => Err(wrong()),
        }
    }
}

impl TryFrom<String> for Rgb {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Rgb> for String {
    fn from(color: Rgb) -> Self {
        color.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_read_and_written_as_hex() {
        let color = Rgb([0x1a, 0x2b, 0xff]);
        assert_eq!(color.to_string(), "#1a2bff");
        for text in ["#1a2bff", "1A2BFF", " #1a2bff "] {
            assert_eq!(text.parse(), Ok(color));
        }
        assert_eq!("#f0a".parse(), Ok(Rgb([0xff, 0, 0xaa])));
        for text in ["", "#12", "#12345", "red", "#ff00zz", "#١٢٣"] {
            assert!(text.parse::<Rgb>().is_err(), "{text}");
        }
        assert_eq!(serde_json::to_string(&color).unwrap(), "\"#1a2bff\"");
        assert!(serde_json::from_str::<Rgb>("\"blue\"").is_err());
    }
}
