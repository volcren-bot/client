use crate::{
    client::{
        cursor::{Cursor, Style, CURSOR, SIZES},
        input_block::{Block, BLOCK},
        name, total_xp,
    },
    shared::memory::version,
};

use super::{
    color::ColorPicker,
    controls::{Face, Font, Label},
    external::{self, Status},
    panel::Panel,
};

const SECTION_GAP: i32 = 12;
const GAP: i32 = 4;
const DROPDOWN_DROP: i32 = 1;

const PROBLEM_COLOR: i32 = 0xff_5040;
const SHOWN_PROBLEMS: usize = 3;

const INPUT_WARNING: &str =
    "Scripts can break if you interact with the game at the same time as a script.";

static COLOR: ColorPicker = ColorPicker::new();

pub fn draw(panel: &mut Panel) {
    panel.header("Information");
    panel.value("Client", &std::process::id().to_string());
    panel.value("Agent", &String::from_utf8_lossy(&version()));
    panel.gap(SECTION_GAP);
    panel.header("Privacy");
    privacy_controls(panel);
    panel.gap(SECTION_GAP);
    panel.header("Input");
    let never = BLOCK.get() == Block::Never;
    panel.checkbox("Never disable input", never, |never| {
        let block = if never {
            Block::Never
        } else {
            Block::DuringScripts
        };
        BLOCK.change(|current| *current = block);
    });
    panel.tooltip(INPUT_WARNING);
    panel.gap(SECTION_GAP);
    panel.header("Mouse cursor");
    cursor_controls(panel, CURSOR.get());
    panel.gap(SECTION_GAP);
    panel.header("Plugins");
    plugin_controls(panel, external::status());
}

fn privacy_controls(panel: &mut Panel) {
    panel.label("Display name:");
    panel.gap(DROPDOWN_DROP);
    panel.short_edit("Real name", &name::typed(), name::LONGEST, name::set);
    if let Some(problem) = name::problem() {
        panel.paragraph(Label::new(problem).color(PROBLEM_COLOR));
    }
    panel.gap(GAP);
    if total_xp::available() {
        panel.checkbox("Fake XP", total_xp::faked(), total_xp::fake);
    }
}

fn plugin_controls(panel: &mut Panel, status: Status) {
    let problems = match status {
        Status::Stopped => {
            panel.label("Not running. Load the agent again.");
            return;
        }
        Status::Reloading => {
            panel.label("Reloading...");
            Vec::new()
        }
        Status::Loaded { plugins, problems } => {
            panel.value("Loaded", &plugins.to_string());
            problems
        }
    };
    panel.gap(GAP);
    let name = "Reload plugins";
    panel.button(Face::text(name), name, external::reload);
    for problem in problems.iter().take(SHOWN_PROBLEMS) {
        panel.paragraph(Label::new(problem).color(PROBLEM_COLOR));
    }
    if problems.len() > SHOWN_PROBLEMS {
        let more = problems.len() - SHOWN_PROBLEMS;
        panel.label(Label::new(format!("{more} more in the agent log.")).font(Font::Small));
    }
}

fn cursor_controls(panel: &mut Panel, cursor: Cursor) {
    panel.columns(2, |panel, column| {
        if column == 0 {
            style_control(panel, cursor.style);
        } else if cursor.style != Style::Off {
            size_control(panel, cursor.size);
        }
    });
    if cursor.style == Style::Off {
        return;
    }
    panel.gap(GAP);
    panel.checkbox("Shadow", cursor.shadow, |on| {
        CURSOR.change(|cursor| cursor.shadow = on)
    });
    panel.gap(GAP);
    panel.label(Label::new("Color:").centered());
    panel.gap(GAP);
    panel.color_picker(&COLOR, "Cursor color", cursor.color, |color| {
        CURSOR.change(|cursor| cursor.color = color)
    });
}

fn style_control(panel: &mut Panel, style: Style) {
    let selected = Style::ALL.iter().position(|&choice| choice == style);
    panel.label("Style:");
    panel.gap(DROPDOWN_DROP);
    panel.dropdown(
        "Cursor style",
        &Style::ALL.map(Style::name),
        selected.unwrap_or(0),
        |index| CURSOR.change(|cursor| cursor.style = Style::ALL[index]),
    );
}

fn size_control(panel: &mut Panel, size: u8) {
    let sizes = i32::from(*SIZES.start())..=i32::from(*SIZES.end());
    panel.spinner("Size", sizes, size.into(), |size| {
        CURSOR.change(|cursor| cursor.size = size as u8)
    });
}
