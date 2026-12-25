use super::saved::{Saved, Stored};

const NEVER: &str = "never";
const DURING_SCRIPTS: &str = "during scripts";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Never,
    DuringScripts,
}

pub static BLOCK: Saved<Block> = Saved::new();

impl Stored for Block {
    const FILE: &'static str = "input_block.txt";
    const DEFAULT: Self = Self::DuringScripts;

    fn to_text(self) -> String {
        let text = match self {
            Self::Never => NEVER,
            Self::DuringScripts => DURING_SCRIPTS,
        };
        format!("{text}\n")
    }

    fn from_text(text: &str) -> Option<Self> {
        match text.trim() {
            NEVER => Some(Self::Never),
            DURING_SCRIPTS => Some(Self::DuringScripts),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_survives_a_save() {
        for block in [Block::Never, Block::DuringScripts] {
            assert_eq!(Block::from_text(&block.to_text()), Some(block));
        }
        assert_eq!(Block::from_text(""), None);
    }
}
