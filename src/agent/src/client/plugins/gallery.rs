use std::sync::{
    atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering::Relaxed},
    Mutex, PoisonError,
};

use decode::plugins::ButtonStyle;

use super::{
    controls::{Face, Font, Image, Label, Tabs},
    panel::Panel,
    Icon, Picture, Plugin,
};

const FONTS: [Font; 8] = [
    Font::Small,
    Font::Normal,
    Font::Bold,
    Font::Quill,
    Font::QuillLarge,
    Font::Verdana,
    Font::VerdanaBold,
    Font::VerdanaLarge,
];
const FRUIT: [&str; 5] = ["Apple", "Banana", "Cherry", "Lemon", "Papaya"];
const GEAR: i32 = 2410;
const SPEAKER: i32 = 911;

static PAGE: Tabs = Tabs::new();
static ICONS: Tabs = Tabs::new();
static PRESSES: AtomicI32 = AtomicI32::new(0);
static LEVEL: AtomicI32 = AtomicI32::new(40);
static FRUIT_PICKED: AtomicUsize = AtomicUsize::new(1);
static TYPED: Mutex<String> = Mutex::new(String::new());
static TICKED: AtomicBool = AtomicBool::new(true);

pub struct Gallery;

fn icon() -> Icon<'static> {
    include_bytes!("../../../assets/volcren.bin")
}

fn press() {
    PRESSES.fetch_add(1, Relaxed);
}

impl Plugin for Gallery {
    fn name(&self) -> &str {
        "Controls"
    }

    fn icon(&self) -> Picture<'_> {
        Picture::Own(icon())
    }

    fn draw(&self, panel: &mut Panel) {
        let gear = Image::game(GEAR, [16, 16]);
        let speaker = Image::game(SPEAKER, [16, 15]);
        let pages = [
            ("Controls", Face::both(gear, "Controls")),
            ("Labels", Face::text("Labels")),
        ];
        let page = panel.tabs(&PAGE, &pages, |page| agent_log!("Gallery page {page}."));
        if page == 1 {
            panel.header("Fonts");
            for font in FONTS {
                panel.label(Label::new(format!("{font:?}")).font(font));
            }
            panel.header("Colours");
            panel.label(Label::new("Green").color(0x00ff00));
            panel.label(Label::new("No shadow").shadow(false));
            return;
        }
        panel.header("Slider");
        let level = LEVEL.load(Relaxed);
        panel.value("Level", &level.to_string());
        panel.slider("Level", 0..=100, level, |value| LEVEL.store(value, Relaxed));
        panel.header("Dropdown");
        let picked = FRUIT_PICKED.load(Relaxed);
        panel.dropdown("Fruit", &FRUIT, picked, |option| {
            FRUIT_PICKED.store(option, Relaxed)
        });
        panel.checkbox("Checkbox", TICKED.load(Relaxed), |on| {
            TICKED.store(on, Relaxed)
        });
        panel.header("Typing");
        let typed = TYPED.lock().unwrap_or_else(PoisonError::into_inner).clone();
        panel.edit("Text", &typed, |text| {
            text.clone_into(&mut TYPED.lock().unwrap_or_else(PoisonError::into_inner))
        });
        panel.number("Number", 0..=100, level, |value| {
            LEVEL.store(value, Relaxed)
        });
        panel.spinner("Spinner", 0..=100, level, |value| {
            LEVEL.store(value, Relaxed)
        });
        panel.header("Buttons");
        panel.value("Pressed", &PRESSES.load(Relaxed).to_string());
        panel.columns(3, |panel, column| {
            let face = match column {
                0 => Face::text("Text"),
                1 => Face::icon(speaker),
                _ => Face::both(gear, "Both"),
            };
            panel.button(face, "Button", press);
        });
        panel.columns(3, |panel, column| {
            let (style, text) = [
                (ButtonStyle::Flat, "Flat"),
                (ButtonStyle::Raised, "Raised"),
                (ButtonStyle::Raised, "+"),
            ][column as usize];
            panel.styled_button(style, Face::text(text), text, press);
        });
        panel.boxed("Box", Some(140), |panel| {
            for row in 1..=12 {
                panel.checkbox(format!("Row {row}"), TICKED.load(Relaxed), |on| {
                    TICKED.store(on, Relaxed)
                });
            }
        });
        panel.header("Icon tabs");
        let tabs = [("Gear", Face::icon(gear)), ("Sound", Face::icon(speaker))];
        let tab = panel.tabs(&ICONS, &tabs, |tab| agent_log!("Gallery icon tab {tab}."));
        panel.label(["Gear page", "Sound page"][tab]);
    }
}
