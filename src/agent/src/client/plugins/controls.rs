use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use super::{
    strip::{icon_size, icon_sprite},
    typing::Edit,
    Icon,
};

pub const TEXT_COLOR: i32 = 0xff981f;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    Small,
    Normal,
    Bold,
    Quill,
    QuillLarge,
    Verdana,
    VerdanaBold,
    VerdanaLarge,
}

impl Font {
    pub const fn id(self) -> i32 {
        match self {
            Self::Small => 494,
            Self::Normal => 495,
            Self::Bold => 496,
            Self::Quill => 497,
            Self::QuillLarge => 645,
            Self::Verdana => 1445,
            Self::VerdanaBold => 1446,
            Self::VerdanaLarge => 1447,
        }
    }

    pub const fn line(self) -> i32 {
        match self {
            Self::Small => 12,
            Self::QuillLarge => 30,
            Self::VerdanaLarge => 20,
            _ => 16,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Label {
    pub text: String,
    pub font: Font,
    pub color: i32,
    pub shadow: bool,
    pub centered: bool,
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            font: Font::Normal,
            color: TEXT_COLOR,
            shadow: true,
            centered: false,
        }
    }

    pub fn font(self, font: Font) -> Self {
        Self { font, ..self }
    }

    pub fn color(self, color: i32) -> Self {
        Self { color, ..self }
    }

    pub fn centered(self) -> Self {
        Self {
            centered: true,
            ..self
        }
    }

    pub fn shadow(self, shadow: bool) -> Self {
        Self { shadow, ..self }
    }
}

impl<T: Into<String>> From<T> for Label {
    fn from(text: T) -> Self {
        Self::new(text)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Image {
    pub sprite: i32,
    pub size: [i32; 2],
}

impl Image {
    pub fn game(sprite: i32, size: [i32; 2]) -> Self {
        Self { sprite, size }
    }

    pub fn own(icon: Icon) -> Self {
        Self::game(icon_sprite(icon), icon_size(icon))
    }
}

#[derive(Clone, Debug)]
pub struct Face {
    pub image: Option<Image>,
    pub label: Option<Label>,
}

impl Face {
    pub fn text(label: impl Into<Label>) -> Self {
        Self {
            image: None,
            label: Some(label.into()),
        }
    }

    pub fn icon(image: Image) -> Self {
        Self {
            image: Some(image),
            label: None,
        }
    }

    pub fn both(image: Image, label: impl Into<Label>) -> Self {
        Self {
            image: Some(image),
            label: Some(label.into()),
        }
    }
}

pub struct Tabs(AtomicUsize);

impl Tabs {
    pub const fn new() -> Self {
        Self(AtomicUsize::new(0))
    }

    pub fn selected(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }

    pub fn select(&self, index: usize) {
        self.0.store(index, Ordering::Relaxed);
    }
}

pub type Click = Arc<dyn Fn() + Send + Sync>;
pub type Move = Arc<dyn Fn([f32; 2]) + Send + Sync>;

#[derive(Clone)]
pub enum Control {
    Click(Click),
    Hold(Click),
    Drag(Drag),
    Edit(Edit),
}

#[derive(Clone)]
pub struct Drag {
    pub child: i32,
    pub knob: [f32; 2],
    pub moved: Move,
}

impl Drag {
    pub fn shares(&self, mouse: [i32; 2], at: [i32; 2], size: [i32; 2]) -> [f32; 2] {
        std::array::from_fn(|axis| {
            let size = size[axis] as f32;
            let knob = size * self.knob[axis];
            let along = (mouse[axis] - at[axis]) as f32 - knob / 2.0;
            (along / (size - knob).max(1.0)).clamp(0.0, 1.0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_knob_follows_the_mouse_and_stops_at_the_ends() {
        let drag = Drag {
            child: 0,
            knob: [0.1, 0.0],
            moved: Arc::new(|_| {}),
        };
        let at = |x, y| drag.shares([x, y], [100, 50], [200, 100]);
        assert_eq!(at(0, 0), [0.0, 0.0]);
        assert_eq!(at(110, 50), [0.0, 0.0]);
        assert_eq!(at(200, 100), [0.5, 0.5]);
        assert_eq!(at(290, 150), [1.0, 1.0]);
        assert_eq!(at(900, 900), [1.0, 1.0]);
    }
}
