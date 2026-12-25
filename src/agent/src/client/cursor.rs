use std::ops::RangeInclusive;

use super::saved::{Saved, Stored};

pub const SIZES: RangeInclusive<u8> = 4..=64;
const SHADOW: &str = "shadow";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Off,
    Cross,
    Dot,
    X,
    Circle,
}

impl Style {
    pub const ALL: [Self; 5] = [Self::Off, Self::Cross, Self::X, Self::Dot, Self::Circle];

    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Cross => "Cross",
            Self::Dot => "Dot",
            Self::X => "X",
            Self::Circle => "Circle",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub style: Style,
    pub color: i32,
    pub size: u8,
    pub shadow: bool,
}

pub static CURSOR: Saved<Cursor> = Saved::new();

impl Stored for Cursor {
    const FILE: &'static str = "cursor.txt";
    const DEFAULT: Self = Self {
        style: Style::Cross,
        color: 0x00_92ff,
        size: 24,
        shadow: true,
    };

    fn to_text(self) -> String {
        let shadow = if self.shadow { SHADOW } else { "" };
        let line = format!(
            "{} {:06X} {} {shadow}",
            self.style.name(),
            self.color,
            self.size
        );
        format!("{}\n", line.trim_end())
    }

    fn from_text(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let (style, color, size) = (words.next()?, words.next()?, words.next()?);
        let shadow = words.next();
        if shadow.is_some_and(|word| word != SHADOW) || words.next().is_some() || color.len() != 6 {
            return None;
        }
        Some(Self {
            style: Style::ALL.into_iter().find(|s| s.name() == style)?,
            color: u32::from_str_radix(color, 16).ok()? as i32,
            size: size.parse().ok().filter(|size| SIZES.contains(size))?,
            shadow: shadow.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_survives_a_save() {
        for style in Style::ALL {
            for shadow in [false, true] {
                let cursor = Cursor {
                    style,
                    color: 0x00_12ef,
                    size: 64,
                    shadow,
                };
                assert_eq!(Cursor::from_text(&cursor.to_text()), Some(cursor));
            }
        }
    }

    #[test]
    fn a_damaged_cursor_is_refused() {
        for text in [
            "",
            "Cross",
            "Cross FF0000",
            "Ring FF0000 20",
            "Cross FF00 20",
            "Cross GG0000 20",
            "Cross FF0000 3",
            "Cross FF0000 65",
            "Cross FF0000 20 1",
            "Cross FF0000 20 shadow 1",
        ] {
            assert_eq!(Cursor::from_text(text), None, "{text}");
        }
    }
}
