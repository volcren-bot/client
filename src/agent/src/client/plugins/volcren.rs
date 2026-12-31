use super::{
    controls::{Face, Font, Image, Label, Tabs},
    developer, overview,
    panel::{Panel, TAB_MARGIN},
    renderer, Icon, Picture, Plugin,
};

type Page = (&'static str, Icon<'static>, fn(&mut Panel));

const PAGES: [Page; 3] = [
    (
        "Overview",
        include_bytes!("../../../assets/overview.bin"),
        overview::draw,
    ),
    (
        "Renderer",
        include_bytes!("../../../assets/renderer.bin"),
        renderer::draw,
    ),
    (
        "Development",
        include_bytes!("../../../assets/developer.bin"),
        developer::draw,
    ),
];

static OPEN: Tabs = Tabs::new();

pub struct Volcren;

impl Plugin for Volcren {
    fn name(&self) -> &str {
        "VOLCREN"
    }

    fn icon(&self) -> Picture<'_> {
        Picture::Own(include_bytes!("../../../assets/volcren.bin"))
    }

    fn title(&self, panel: &mut Panel) {
        panel.logo();
    }

    fn draw(&self, panel: &mut Panel) {
        let tabs = PAGES.map(|(name, icon, _)| {
            (
                name,
                Face::both(Image::own(icon), Label::new(name).font(Font::Small)),
            )
        });
        let (_, _, draw) = PAGES[panel.tabs(&OPEN, &tabs, |_| {})];
        panel.gap(TAB_MARGIN);
        draw(panel);
    }
}
