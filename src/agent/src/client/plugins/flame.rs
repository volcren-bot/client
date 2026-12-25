const YELLOW: [f64; 3] = [224.0, 175.0, 104.0];
const ORANGE: [f64; 3] = [255.0, 158.0, 100.0];
const RED: [f64; 3] = [247.0, 118.0, 142.0];
const BRIGHT: [f64; 3] = [192.0, 202.0, 245.0];

const INNER: u8 = b'@';

const ART: [&str; 34] = [
    "                      .=-",
    "                    .+%@",
    "                   =%#@@",
    "                 .*###@@",
    "                 *####@@",
    "                =#####@@",
    "                ######@@@",
    "               .%#####@@@@",
    "               .######@@@@@",
    "           .    *######@@@@@.",
    "          .*#+-.:%#######@@@@@",
    "           =###%+*########@@@@@",
    "           -###############@@@@@",
    "           *################@@@@@   ..",
    "          +#################@@@@@   :#+:",
    "        .*##################@@@@@@  .##%+.",
    "       -###################@@@@@@@   #####.",
    "     .+###################@@@@@@@   .%#####.",
    "    :###################@@@@@@@@    =######+",
    "   =%################@@@@@@@@@@    :%######%",
    "  +################@@@@@@@@@@    .+%#######%",
    " +##############@@@@@@@@@@@   .-*%#########+",
    "-##############@@@@@@@@@@  :=*%############.",
    "##############@@@@@@@@@  -*##############%-",
    "%#############@@@@@@@@  .-+@############%-",
    "%#############@@@@@@@      @@@##########:",
    "*#############@@@@@@@@.    @@@#######%=",
    ":##############@@@@@@@@@@@@@@@######*:",
    " -%#############@@@@@@@@@@@@######*:",
    "  :#################@@@@#######%+:",
    "    =#########################+.",
    "     .-*%#####################=.",
    "        .-+*%##################=",
    "            .:=+*##%####%%#*+-.",
];

const LETTER: [usize; 2] = [3, 5];

pub const SIZE: [i32; 2] = [
    (columns() * LETTER[0]) as i32,
    (ART.len() * LETTER[1]) as i32,
];

const fn columns() -> usize {
    let mut widest = 0;
    let mut row = 0;
    while row < ART.len() {
        if ART[row].len() > widest {
            widest = ART[row].len();
        }
        row += 1;
    }
    widest
}

fn dots(letter: u8) -> [u8; LETTER[1]] {
    match letter {
        INNER => [0b111, 0b101, 0b111, 0b110, 0b011],
        b'#' => [0b101, 0b111, 0b101, 0b111, 0b101],
        b'%' => [0b101, 0b001, 0b010, 0b100, 0b101],
        b'*' => [0b000, 0b101, 0b010, 0b101, 0b000],
        b'+' => [0b000, 0b010, 0b111, 0b010, 0b000],
        b'=' => [0b000, 0b111, 0b000, 0b111, 0b000],
        b'-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        b':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        b'.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        _ => [0; LETTER[1]],
    }
}

fn letter(row: usize, column: usize) -> u8 {
    let line = ART.get(row).map_or(&[][..], |line| line.as_bytes());
    line.get(column).copied().unwrap_or(b' ')
}

fn jitter(row: usize, column: usize) -> f64 {
    let x = (row as f64 * 12.9898 + column as f64 * 78.233).sin() * 43758.5453;
    (x - x.floor()) * 2.0 - 1.0
}

fn color(row: usize, column: usize) -> u32 {
    let bias = jitter(row, column);
    let down = (row as f64 + 0.5) / ART.len() as f64;
    let [red, green, blue] = if letter(row, column) == INNER {
        let before = &ART[row].as_bytes()[..column];
        let inside = before.iter().rev().take_while(|&&at| at == INNER).count();
        let edge = if letter(row + 1, column) == INNER {
            (1.0 - inside as f64 / 4.0).max(0.0)
        } else {
            1.0
        };
        let warmth = (down - 0.25) * 1.6 * edge + bias * 0.3;
        let share = (warmth.clamp(0.0, 0.9) * 5.0).round() / 5.0;
        std::array::from_fn(|at| BRIGHT[at] + (YELLOW[at] - BRIGHT[at]) * share)
    } else {
        let skew = (0.5 - column as f64 / columns() as f64) * 0.25;
        match (down + skew + bias * 0.07) * 3.0 {
            band if band < 1.0 => YELLOW,
            band if band < 2.0 => ORANGE,
            _ => RED,
        }
    }
    .map(|channel| channel.round() as u32);
    0xff00_0000 | red << 16 | green << 8 | blue
}

pub fn pixels() -> Vec<u32> {
    let [width, height] = LETTER;
    let mut pixels = Vec::with_capacity((SIZE[0] * SIZE[1]) as usize);
    for row in 0..ART.len() {
        for y in 0..height {
            for column in 0..columns() {
                let line = dots(letter(row, column))[y];
                pixels.extend((0..width).rev().map(|x| {
                    let lit = line >> x & 1 == 1;
                    if lit {
                        color(row, column)
                    } else {
                        0
                    }
                }));
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flame_fills_its_size_and_every_letter_has_dots() {
        assert_eq!(pixels().len() as i32, SIZE[0] * SIZE[1]);
        for letter in ART.iter().flat_map(|row| row.bytes()) {
            assert!(letter == b' ' || dots(letter) != [0; 5], "{letter}");
        }
    }
}
