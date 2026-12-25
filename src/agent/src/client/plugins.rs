mod color;
#[cfg_attr(not(feature = "control-gallery"), allow(dead_code))]
mod controls;
mod developer;
mod external;
#[cfg(feature = "control-gallery")]
mod gallery;
mod overview;
#[cfg_attr(not(feature = "control-gallery"), allow(dead_code))]
mod panel;
mod renderer;
mod script;
mod strip;
mod volcren;

pub use external::{close as close_external, create as create_external};
pub use renderer::hidden_names;
pub use strip::{after_scripts, hook, on_mouse, on_script, unhook};

use std::sync::Arc;

use panel::Panel;

type Icon<'a> = &'a [u8];

trait Plugin {
    fn name(&self) -> &str;
    fn icon(&self) -> Icon<'_>;
    fn draw(&self, panel: &mut Panel);
}

fn built_in() -> Vec<Arc<dyn Plugin>> {
    vec![
        Arc::new(volcren::Volcren),
        #[cfg(feature = "control-gallery")]
        Arc::new(gallery::Gallery),
    ]
}
