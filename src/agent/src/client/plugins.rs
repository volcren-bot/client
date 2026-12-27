mod color;
#[cfg_attr(not(feature = "control-gallery"), allow(dead_code))]
mod controls;
mod developer;
mod external;
mod flame;
#[cfg(feature = "control-gallery")]
mod gallery;
mod game_scroll;
mod hand;
mod mount;
mod overview;
#[cfg_attr(not(feature = "control-gallery"), allow(dead_code))]
mod panel;
mod raised;
mod renderer;
mod script;
mod server_switch;
mod settings_link;
mod strip;
mod typing;
mod volcren;
mod wordmark;

pub use external::{close as close_external, create as create_external};
pub use hand::{is_press, packed};
pub use renderer::hidden_names;
pub use strip::{
    after_scripts, between_packets, hook, keeps_user_drag, on_script, on_script_mouse,
    on_user_mouse, switching, unhook,
};
pub use typing::{on_char, on_key};

use std::sync::Arc;

use panel::Panel;

type Icon<'a> = &'a [u8];

trait Plugin {
    fn name(&self) -> &str;
    fn icon(&self) -> Icon<'_>;
    fn title(&self, panel: &mut Panel) {
        panel.title(self.name());
    }
    fn draw(&self, panel: &mut Panel);
}

fn built_in() -> Vec<Arc<dyn Plugin>> {
    vec![
        Arc::new(volcren::Volcren),
        #[cfg(feature = "control-gallery")]
        Arc::new(gallery::Gallery),
    ]
}
