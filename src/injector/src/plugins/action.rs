const HOP: &str = include_str!("hop.luau");
pub const SOLVE_PUZZLE: &str = include_str!("solve_puzzle.luau");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Hop(u32),
    SolvePuzzle,
}

impl Action {
    pub fn source(self) -> String {
        match self {
            Self::Hop(world) => format!("local WORLD = {world}\n{HOP}"),
            Self::SolvePuzzle => SOLVE_PUZZLE.to_owned(),
        }
    }
}
