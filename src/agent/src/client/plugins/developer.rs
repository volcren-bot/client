use ipc::dev_options::{OVERLAYS, SCRIPT_DEBUGGING};

use crate::shared::memory::memory_manager;

use super::panel::Panel;

const COLUMNS: usize = 2;
const SCRIPTS_MARGIN: i32 = 12;

fn toggle(option: u32) {
    memory_manager().toggle_dev_option(option);
}

pub fn draw(panel: &mut Panel) {
    let options = memory_manager().dev_options();
    panel.header("Overlays");
    let per_column = OVERLAYS.len().div_ceil(COLUMNS);
    panel.columns(COLUMNS as i32, |panel, column| {
        let shown = OVERLAYS.iter().enumerate();
        for (index, &(_, label)) in shown.skip(column as usize * per_column).take(per_column) {
            let option = 1 << index;
            panel.checkbox(label, options & option != 0, move |_| toggle(option));
        }
    });
    panel.gap(SCRIPTS_MARGIN);
    panel.checkbox("Script debugging", options & SCRIPT_DEBUGGING != 0, |_| {
        toggle(SCRIPT_DEBUGGING)
    });
}
