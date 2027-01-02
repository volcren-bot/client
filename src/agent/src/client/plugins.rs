mod account;
mod color;
#[cfg_attr(not(feature = "control-gallery"), allow(dead_code))]
mod controls;
mod developer;
mod external;
mod flame;
mod format;
#[cfg(feature = "control-gallery")]
mod gallery;
mod game;
mod hand;
mod hiscores;
mod loot;
mod overview;
#[cfg_attr(not(feature = "control-gallery"), allow(dead_code))]
mod panel;
mod raised;
mod renderer;
mod run_loot;
mod run_xp;
mod runs;
mod script;
mod settings_link;
mod skills;
mod strip;
mod typing;
mod volcren;
mod wordmark;
mod worlds;
mod xp;

pub use external::{close as close_external, create as create_external};
pub use game::{take_int, take_text};
pub use hand::{is_press, packed};
pub use loot::CHOICES as LOOT_CHOICES;
pub use renderer::{category, hidden_labels, hidden_names};
pub use strip::{
    after_scripts, hook, keeps_user_drag, on_script, on_script_mouse, on_user_mouse, unhook,
};
pub use typing::{on_char, on_key};

use std::sync::{Arc, LazyLock};

use game::Game;
use panel::Panel;

type Icon<'a> = &'a [u8];

enum Picture<'a> {
    Own(Icon<'a>),
    Game(i32),
}

trait Plugin: Send + Sync {
    fn name(&self) -> &str;
    fn icon(&self) -> Picture<'_>;
    fn update(&self, _game: &Game) {}
    fn work(&self, _game: &Game) {}
    fn title(&self, panel: &mut Panel) {
        panel.title(self.name());
    }
    fn draw(&self, panel: &mut Panel);
}

static BUILT_IN: LazyLock<Vec<Arc<dyn Plugin>>> = LazyLock::new(|| {
    vec![
        Arc::new(volcren::Volcren),
        Arc::new(account::AccountSettings),
        Arc::new(xp::XpTracker),
        Arc::new(loot::LootTools),
        Arc::new(hiscores::Hiscores),
        #[cfg(feature = "control-gallery")]
        Arc::new(gallery::Gallery),
    ]
});
