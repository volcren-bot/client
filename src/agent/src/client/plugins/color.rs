use std::sync::{Mutex, PoisonError};

pub const SHADE_SIZE: [i32; 2] = [128, 96];
pub const HUES_SIZE: [i32; 2] = [14, 96];
const HUE_STEPS: i32 = 60;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
}

impl Hsv {
    fn from_rgb(color: i32) -> Self {
        let [red, green, blue] = [16, 8, 0].map(|shift| ((color >> shift) & 0xff) as f32 / 255.0);
        let value = red.max(green).max(blue);
        let spread = value - red.min(green).min(blue);
        let sixths = if spread == 0.0 {
            0.0
        } else if value == red {
            ((green - blue) / spread).rem_euclid(6.0)
        } else if value == green {
            (blue - red) / spread + 2.0
        } else {
            (red - green) / spread + 4.0
        };
        Self {
            hue: sixths / 6.0,
            saturation: if value == 0.0 { 0.0 } else { spread / value },
            value,
        }
    }

    pub fn rgb(self) -> i32 {
        [5.0, 3.0, 1.0].into_iter().fold(0, |color, offset| {
            let at = (offset + self.hue * 6.0).rem_euclid(6.0);
            let dip = at.min(4.0 - at).clamp(0.0, 1.0);
            let channel = self.value * (1.0 - self.saturation * dip);
            color << 8 | (channel * 255.0).round() as i32
        })
    }

    pub fn hue_step(self) -> i32 {
        (self.hue * HUE_STEPS as f32).round() as i32 % HUE_STEPS
    }
}

pub struct ColorPicker(Mutex<Hsv>);

impl ColorPicker {
    pub const fn new() -> Self {
        Self(Mutex::new(Hsv {
            hue: 0.0,
            saturation: 0.0,
            value: 0.0,
        }))
    }

    pub fn showing(&self, color: i32) -> Hsv {
        let mut picked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if picked.rgb() != color {
            *picked = Hsv::from_rgb(color);
        }
        *picked
    }

    pub fn pick(&self, change: impl FnOnce(&mut Hsv)) -> i32 {
        let mut picked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut picked);
        picked.rgb()
    }
}

fn pixels([width, height]: [i32; 2], color: impl Fn(f32, f32) -> Hsv) -> Vec<u32> {
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let color = color(
                x as f32 / (width - 1) as f32,
                y as f32 / (height - 1) as f32,
            );
            0xff00_0000 | color.rgb() as u32
        })
        .collect()
}

pub fn shades(hue_step: i32) -> Vec<u32> {
    let hue = hue_step as f32 / HUE_STEPS as f32;
    pixels(SHADE_SIZE, |across, down| Hsv {
        hue,
        saturation: across,
        value: 1.0 - down,
    })
}

pub fn hues() -> Vec<u32> {
    pixels(HUES_SIZE, |_, down| Hsv {
        hue: down,
        saturation: 1.0,
        value: 1.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_color_survives_the_trip_through_hsv() {
        for color in (0..=0xff_ffff)
            .step_by(4099)
            .chain([0xff0000, 0x00ff00, 0x0000ff])
        {
            assert_eq!(Hsv::from_rgb(color).rgb(), color, "{color:06x}");
        }
    }

    #[test]
    fn a_picked_hue_stays_while_the_color_is_black_or_grey() {
        let picker = ColorPicker::new();
        picker.showing(0x0000ff);
        let black = picker.pick(|color| color.value = 0.0);
        assert_eq!(black, 0);
        assert_eq!(picker.showing(black).hue_step(), 40);
        assert_eq!(picker.pick(|color| color.value = 1.0), 0x0000ff);
        assert_eq!(picker.showing(0x00ff00).hue_step(), 20);
    }

    #[test]
    fn the_shades_run_from_white_to_the_hue_and_down_to_black() {
        let shades = shades(0);
        let [width, height] = SHADE_SIZE.map(|side| side as usize);
        assert_eq!(shades.len(), width * height);
        assert_eq!([shades[0], shades[width - 1]], [0xffff_ffff, 0xffff_0000]);
        assert_eq!(shades[width * height - 1], 0xff00_0000);
    }
}
