const BLACK: u32 = 0xff00_0001;
const LIGHT: [u32; 2] = [0xad956d, 0x736349];
const LIGHT_INNER: [u32; 2] = [0x806e52, 0x594d3a];
const FILL: [u32; 2] = [0x736349, 0x544937];
const DARK_INNER: [u32; 2] = [0x5c513c, 0x443c2d];
const DARK: [u32; 2] = [0x544937, 0x2a241b];
const SIGN: [u32; 2] = [0x0a0806, 0x1b1711];
const SIGN_LENGTH: i32 = 8;
const SIGN_WIDTH: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Minus,
    Plus,
}

impl Sign {
    pub fn from_text(text: &str) -> Option<Self> {
        match text {
            "-" => Some(Self::Minus),
            "+" => Some(Self::Plus),
            _ => None,
        }
    }

    fn covers(self, [x, y]: [i32; 2], [width, height]: [i32; 2]) -> bool {
        let bar = |along: i32, across: i32, length: i32, breadth: i32| {
            let start = (length - SIGN_LENGTH) / 2;
            let side = (breadth - SIGN_WIDTH) / 2;
            (start..start + SIGN_LENGTH).contains(&along)
                && (side..side + SIGN_WIDTH).contains(&across)
        };
        bar(x, y, width, height) || self == Self::Plus && bar(y, x, height, width)
    }
}

fn mixed([from, to]: [u32; 2], share: f32) -> u32 {
    let channel = |shift: u32| {
        let [from, to] = [from, to].map(|color| (color >> shift & 0xff) as f32);
        ((from + (to - from) * share).round() as u32) << shift
    };
    0xff00_0000 | channel(16) | channel(8) | channel(0)
}

pub fn pixels(size: [i32; 2], sign: Option<Sign>) -> Vec<u32> {
    let [width, height] = size;
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let start = x.min(y);
            let end = (width - 1 - x).min(height - 1 - y);
            let tones = match (start, end) {
                (0, _) | (_, 0) => {
                    pixels.push(BLACK);
                    continue;
                }
                (_, 1) => DARK,
                (1, _) => LIGHT,
                (_, 2) => DARK_INNER,
                (2, _) => LIGHT_INNER,
                _ if sign.is_some_and(|sign| sign.covers([x, y], size)) => SIGN,
                _ => FILL,
            };
            pixels.push(mixed(tones, (x + y) as f32 / (width + height - 2) as f32));
        }
    }
    pixels
}

pub fn bordered([width, height]: [i32; 2], pixels: &[u32]) -> Vec<u32> {
    let at = |x: i32, y: i32| {
        let inside = (0..width).contains(&x) && (0..height).contains(&y);
        if inside {
            pixels[(y * width + x) as usize]
        } else {
            0
        }
    };
    let mut bordered = Vec::with_capacity(((width + 2) * (height + 2)) as usize);
    for y in -1..=height {
        for x in -1..=width {
            let near = [(1, 0), (-1, 0), (0, 1), (0, -1)];
            let border = near.iter().any(|(i, j)| at(x + i, y + j) != 0);
            bordered.push(match at(x, y) {
                0 if border => BLACK,
                pixel => pixel,
            });
        }
    }
    bordered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_border_goes_around_the_drawn_pixels() {
        let red = 0xffff_0000;
        #[rustfmt::skip]
        let expected = [
            0, BLACK, 0, 0,
            BLACK, red, BLACK, 0,
            0, BLACK, 0, 0,
        ];
        assert_eq!(bordered([2, 1], &[red, 0]), expected);
    }

    #[test]
    fn a_raised_square_is_framed_and_carries_its_sign() {
        let size = [22, 22];
        let dark = |sign| {
            let plain = pixels(size, None);
            let signed = pixels(size, sign);
            assert_eq!(signed.len(), 22 * 22);
            assert!(signed[..22].iter().all(|&pixel| pixel == BLACK));
            signed.iter().zip(plain).filter(|(a, b)| **a != *b).count()
        };
        assert_eq!(dark(None), 0);
        assert_eq!(dark(Sign::from_text("-")), 16);
        assert_eq!(dark(Sign::from_text("+")), 28);
    }
}
