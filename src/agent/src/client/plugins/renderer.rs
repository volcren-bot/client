use super::{
    super::hider::{self, hide},
    controls::Label,
    panel::Panel,
};

const WARNING_GAP: i32 = 10;
const WARNING: &str = "Disabling rendering lowers CPU usage, but disabling things scripts need to interact with can break them as they won't be able to click them.";

const GROUPS: [(&str, &[(u64, &str)]); 4] = [
    (
        "Hide players",
        &[
            (hide::OTHERS, "Others"),
            (hide::OTHERS_2D, "Others' 2D"),
            (hide::FRIENDS, "Friends"),
            (hide::FRIENDS_CHAT, "Friends chat"),
            (hide::CLAN, "Clan"),
            (hide::IGNORED, "Ignored"),
            (hide::LOCAL, "Yourself"),
            (hide::LOCAL_2D, "Your 2D"),
            (hide::ATTACKERS, "Attackers"),
        ],
    ),
    (
        "Hide NPCs",
        &[
            (hide::NPCS, "NPCs"),
            (hide::NPCS_2D, "NPCs' 2D"),
            (hide::PETS, "Others' pets"),
            (hide::THRALLS, "Thralls"),
            (hide::DEAD_NPCS, "Dead NPCs"),
            (hide::RANDOM_EVENTS, "Others' events"),
        ],
    ),
    (
        "Hide world",
        &[
            (hide::PROJECTILES, "Projectiles"),
            (hide::SPOT_ANIMS, "Spot animations"),
            (hide::WALLS, "Walls"),
            (hide::WALL_DECORATIONS, "Wall decorations"),
            (hide::GROUND_DECORATIONS, "Floor decorations"),
            (hide::GROUND_DETAIL, "Ground detail"),
            (hide::OBJECTS, "Objects"),
            (hide::GROUND_ITEMS, "Ground items"),
            (hide::GROUND, "Ground"),
            (hide::LOWER_PLANES, "Lower floors"),
        ],
    ),
    (
        "Hide minimap",
        &[
            (hide::MINIMAP, "Whole minimap"),
            (hide::MINIMAP_ICONS, "Icons"),
            (hide::MINIMAP_OBJECTS, "Object sprites"),
            (hide::MINIMAP_NPCS, "NPC dots"),
            (hide::MINIMAP_PLAYERS, "Player dots"),
            (hide::MINIMAP_ITEMS, "Item dots"),
            (hide::MINIMAP_OVERLAYS, "Overlays"),
            (hide::MINIMAP_UNDERLAYS, "Underlays"),
        ],
    ),
];

fn categories() -> impl Iterator<Item = (u64, &'static str)> {
    GROUPS
        .iter()
        .flat_map(|(_, categories)| categories.iter().copied())
}

pub fn hidden_labels(mask: u64) -> impl Iterator<Item = &'static str> {
    categories()
        .filter(move |(bit, _)| mask & bit != 0)
        .map(|(_, label)| label)
}

pub fn hidden_names(mask: u64) -> String {
    hidden_labels(mask).collect::<Vec<_>>().join(", ")
}

pub fn category(label: &str) -> Option<u64> {
    categories()
        .find(|&(_, name)| name == label)
        .map(|(bit, _)| bit)
}

pub fn draw(panel: &mut Panel) {
    if hider::available() {
        panel.gap(WARNING_GAP);
        panel.paragraph(Label::new(WARNING));
        panel.gap(WARNING_GAP);
        boxes(panel, hider::mask());
    } else {
        panel.label("Not supported on this game version.");
    }
}

fn boxes(panel: &mut Panel, mask: u64) {
    let checkbox = |panel: &mut Panel, &(bit, label): &(u64, &str)| {
        panel.checkbox(label, mask & bit != 0, move |_| hider::toggle(bit));
    };
    let [players, npcs, world, minimap] = GROUPS;
    panel.columns(2, |panel, column| {
        let (title, categories) = if column == 0 { players } else { npcs };
        panel.header(title);
        for category in categories {
            checkbox(panel, category);
        }
    });
    let supported = hider::supported();
    for (title, categories) in [world, minimap] {
        let categories: Vec<_> = categories
            .iter()
            .filter(|(bit, _)| supported & bit != 0)
            .collect();
        if categories.is_empty() {
            continue;
        }
        panel.header(title);
        let per_column = categories.len().div_ceil(2);
        panel.columns(2, |panel, column| {
            for category in categories
                .iter()
                .skip(column as usize * per_column)
                .take(per_column)
            {
                checkbox(panel, category);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_has_one_box() {
        let mut seen = 0;
        for &(bit, label) in GROUPS.iter().flat_map(|(_, categories)| *categories) {
            assert_eq!(seen & bit, 0, "{label} twice");
            seen |= bit;
            assert_eq!(category(label), Some(bit), "{label} twice");
        }
        assert_eq!(seen, hide::ALL);
    }
}
