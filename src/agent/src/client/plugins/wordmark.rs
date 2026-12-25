const BLUE: u32 = 0xff7a_a2f7;
const CYAN: u32 = 0xff7d_cfff;
const PURPLE: u32 = 0xffbb_9af7;

const ART: [(u32, &str); 6] = [
    (
        BLUE,
        "██╗   ██╗ ██████╗ ██╗      ██████╗██████╗ ███████╗███╗   ██╗",
    ),
    (
        BLUE,
        "██║   ██║██╔═══██╗██║     ██╔════╝██╔══██╗██╔════╝████╗  ██║",
    ),
    (
        CYAN,
        "██║   ██║██║   ██║██║     ██║     ██████╔╝█████╗  ██╔██╗ ██║",
    ),
    (
        CYAN,
        "╚██╗ ██╔╝██║   ██║██║     ██║     ██╔══██╗██╔══╝  ██║╚██╗██║",
    ),
    (
        PURPLE,
        " ╚████╔╝ ╚██████╔╝███████╗╚██████╗██║  ██║███████╗██║ ╚████║",
    ),
    (
        PURPLE,
        "  ╚═══╝   ╚═════╝ ╚══════╝ ╚═════╝╚═╝  ╚═╝╚══════╝╚═╝  ╚═══╝",
    ),
];

const COLUMNS: usize = 60;
const CELL: [usize; 2] = [4, 8];
const LEFT_RIGHT: [usize; 2] = [1, 3];
const ABOVE_BELOW: [usize; 2] = [2, 4];

pub const SIZE: [i32; 2] = [(COLUMNS * CELL[0]) as i32, (ART.len() * CELL[1]) as i32];

fn covers(letter: char, x: usize, y: usize) -> bool {
    let [left, right] = LEFT_RIGHT;
    let [above, below] = ABOVE_BELOW;
    let corner = |outer: [usize; 2], inner: [usize; 2], east: bool, south: bool| {
        [outer, inner].iter().any(|&[line, row]| {
            let along = if east { x >= line } else { x <= line };
            let down = if south { y >= row } else { y <= row };
            x == line && down || y == row && along
        })
    };
    match letter {
        '█' => true,
        '║' => LEFT_RIGHT.contains(&x),
        '═' => ABOVE_BELOW.contains(&y),
        '╔' => corner([left, above], [right, below], true, true),
        '╗' => corner([right, above], [left, below], false, true),
        '╚' => corner([left, below], [right, above], true, false),
        '╝' => corner([right, below], [left, above], false, false),
        _ => false,
    }
}

pub fn pixels() -> Vec<u32> {
    let [width, height] = CELL;
    let mut pixels = Vec::with_capacity((SIZE[0] * SIZE[1]) as usize);
    for (color, row) in ART {
        for y in 0..height {
            let letters = row.chars().chain(std::iter::repeat(' '));
            for letter in letters.take(COLUMNS) {
                pixels.extend((0..width).map(|x| if covers(letter, x, y) { color } else { 0 }));
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wordmark_is_as_wide_as_its_longest_row() {
        let longest = ART.iter().map(|(_, row)| row.chars().count()).max();
        assert_eq!(longest, Some(COLUMNS));
        assert_eq!(pixels().len() as i32, SIZE[0] * SIZE[1]);
    }
}
