use std::io::Cursor;

use decode::plugins::ICON_SIZE;
use png::{ColorType, Decoder, Limits, Transformations};

const MAX_SIDE: u32 = 1024;
const MAX_MEMORY: usize = 16 << 20;
const VISIBLE: u8 = 128;
const OPAQUE: u32 = 0xff00_0000;
const BLACK: u32 = 1;

struct Image {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
}

fn pixel(color: [u8; 3], alpha: u8) -> u32 {
    if alpha < VISIBLE {
        return 0;
    }
    let [red, green, blue] = color.map(u32::from);
    OPAQUE | (red << 16 | green << 8 | blue).max(BLACK)
}

fn read(png: &[u8]) -> Result<Image, String> {
    let failed = |error: png::DecodingError| error.to_string();
    let limits = Limits { bytes: MAX_MEMORY };
    let mut decoder = Decoder::new_with_limits(Cursor::new(png), limits);
    decoder.set_transformations(Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(failed)?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(format!(
            "it is {width}x{height}; at most {MAX_SIDE}x{MAX_SIDE} is read"
        ));
    }
    let size = reader.output_buffer_size().ok_or("it is too large")?;
    let mut bytes = vec![0; size];
    let frame = reader.next_frame(&mut bytes).map_err(failed)?;
    let bytes = &bytes[..frame.buffer_size()];
    let pixels = match frame.color_type {
        ColorType::Grayscale => bytes.iter().map(|&l| pixel([l; 3], 255)).collect(),
        ColorType::GrayscaleAlpha => {
            let pairs = bytes.as_chunks::<2>().0.iter();
            pairs.map(|&[l, a]| pixel([l; 3], a)).collect()
        }
        ColorType::Rgb => {
            let colors = bytes.as_chunks::<3>().0.iter();
            colors.map(|&color| pixel(color, 255)).collect()
        }
        ColorType::Rgba => {
            let colors = bytes.as_chunks::<4>().0.iter();
            colors.map(|&[r, g, b, a]| pixel([r, g, b], a)).collect()
        }
        ColorType::Indexed => return Err("its palette couldn't be read".into()),
    };
    Ok(Image {
        width: width as usize,
        height: height as usize,
        pixels,
    })
}

pub fn from_png(png: &[u8]) -> Result<Vec<u8>, String> {
    let image = read(png)?;
    let source = |at: usize, side: usize| {
        let from = (at + side / 2).checked_sub(ICON_SIZE / 2)?;
        (from < side).then_some(from)
    };
    let mut icon = Vec::with_capacity(ICON_SIZE * ICON_SIZE * 4);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let color = source(y, image.height)
                .zip(source(x, image.width))
                .and_then(|(y, x)| image.pixels.get(y * image.width + x))
                .copied()
                .unwrap_or(0);
            icon.extend(color.to_le_bytes());
        }
    }
    Ok(icon)
}

#[cfg(test)]
pub fn png(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(ColorType::Rgba);
    let pixels: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| color(x, y))
        .collect();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(icon: &[u8], x: usize, y: usize) -> u32 {
        icon.as_chunks::<4>().0[y * ICON_SIZE + x]
            .iter()
            .rev()
            .fold(0, |value, &byte| value << 8 | u32::from(byte))
    }

    #[test]
    fn a_larger_image_keeps_its_middle() {
        let icon = from_png(&png(50, 40, |x, y| [x as u8, y as u8, 9, 255])).unwrap();
        assert_eq!(icon.len(), ICON_SIZE * ICON_SIZE * 4);
        assert_eq!(at(&icon, 0, 0), 0xff0a_0509);
        assert_eq!(at(&icon, 29, 29), 0xff27_2209);
    }

    #[test]
    fn a_smaller_image_is_centered_on_nothing() {
        let icon = from_png(&png(10, 10, |_, _| [255, 0, 0, 255])).unwrap();
        assert_eq!(at(&icon, 9, 15), 0);
        assert_eq!(at(&icon, 10, 10), 0xffff_0000);
        assert_eq!(at(&icon, 19, 19), 0xffff_0000);
        assert_eq!(at(&icon, 20, 15), 0);
    }

    #[test]
    fn black_stays_visible_and_faint_pixels_vanish() {
        let icon = from_png(&png(30, 30, |x, _| {
            [0, 0, 0, if x == 0 { 100 } else { 255 }]
        }));
        let icon = icon.unwrap();
        assert_eq!((at(&icon, 0, 0), at(&icon, 1, 0)), (0, 0xff00_0001));
    }

    #[test]
    fn huge_and_broken_images_are_refused() {
        assert!(from_png(b"not a png").is_err());
        assert!(from_png(&png(MAX_SIDE + 1, 1, |_, _| [0; 4])).is_err());
    }
}
