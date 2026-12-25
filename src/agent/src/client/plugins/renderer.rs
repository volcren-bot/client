use super::{
    super::hider::{self, hide},
    controls::Label,
    panel::Panel,
};

const WARNING_GAP: i32 = 10;
const WARNING: &str = "Disabling rendering lowers CPU usage, but disabling things scripts need to interact with can break them as they won't be able to click them.";

const GROUPS: [(&str, &[(u64, &str)]); 3] = [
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
];

pub fn hidden_names(mask: u64) -> String {
    GROUPS
        .iter()
        .flat_map(|(_, categories)| *categories)
        .filter(|(bit, _)| mask & bit != 0)
        .map(|&(_, name)| name)
        .collect::<Vec<_>>()
        .join(", ")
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
    let [players, npcs, (title, world)] = GROUPS;
    panel.columns(2, |panel, column| {
        let (title, categories) = if column == 0 { players } else { npcs };
        panel.header(title);
        for category in categories {
            checkbox(panel, category);
        }
    });
    panel.header(title);
    let supported = hider::supported();
    let world: Vec<_> = world
        .iter()
        .filter(|(bit, _)| supported & bit != 0)
        .collect();
    let per_column = world.len().div_ceil(2);
    panel.columns(2, |panel, column| {
        for category in world
            .iter()
            .skip(column as usize * per_column)
            .take(per_column)
        {
            checkbox(panel, category);
        }
    });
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
        }
        assert_eq!(seen, hide::ALL);
    }
}
