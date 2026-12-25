use crate::{
    client::cursor::{self, Cursor, Style, SIZES},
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
const SLIDER_DROP: i32 = 2;

const PROBLEM_COLOR: i32 = 0xff_5040;
const PROBLEM_LETTERS: usize = 44;
const SHOWN_PROBLEMS: usize = 3;

static COLOR: ColorPicker = ColorPicker::new();

pub fn draw(panel: &mut Panel) {
    panel.value("Client", &std::process::id().to_string());
    panel.value("Agent", &String::from_utf8_lossy(&version()));
    panel.gap(SECTION_GAP);
    panel.header("Mouse cursor");
    cursor_controls(panel, cursor::get());
    panel.gap(SECTION_GAP);
    panel.header("Plugins");
    plugin_controls(panel, external::status());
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
        for line in lines(problem) {
            panel.label(Label::new(line).font(Font::Small).color(PROBLEM_COLOR));
        }
    }
    if problems.len() > SHOWN_PROBLEMS {
        let more = problems.len() - SHOWN_PROBLEMS;
        panel.label(Label::new(format!("{more} more in the agent log.")).font(Font::Small));
    }
}

fn lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= PROBLEM_LETTERS => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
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
    panel.label(Label::new("Color").centered());
    panel.gap(GAP);
    panel.color_picker(&COLOR, "Cursor color", cursor.color, |color| {
        cursor::change(|cursor| cursor.color = color)
    });
}

fn style_control(panel: &mut Panel, style: Style) {
    let selected = Style::ALL.iter().position(|&choice| choice == style);
    panel.label("Style");
    panel.dropdown(
        "Cursor style",
        &Style::ALL.map(Style::name),
        selected.unwrap_or(0),
        |index| cursor::change(|cursor| cursor.style = Style::ALL[index]),
    );
}

fn size_control(panel: &mut Panel, size: u8) {
    let sizes = i32::from(*SIZES.start())..=i32::from(*SIZES.end());
    panel.value("Size", &size.to_string());
    panel.gap(SLIDER_DROP);
    panel.slider("Cursor size", sizes, size.into(), |size| {
        cursor::change(|cursor| cursor.size = size as u8)
    });
}
