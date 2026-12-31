macro_rules! files {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_str!(concat!("../data/transports/", $name, ".tsv")))),*]
    };
}

const TRANSPORTS: &[(&str, &str)] = files![
    "teleportation_spells",
    "teleportation_items",
    "teleportation_spells_home",
    "teleportation_minigames",
    "charter_ships",
    "magic_mushtrees",
    "quetzals",
    "quetzal_whistle",
    "spirit_trees",
    "gnome_gliders",
    "hot_air_balloons",
    "fairy_rings",
    "boats",
    "ships",
    "minecarts",
    "magic_carpets",
    "canoes",
    "teleportation_portals",
    "wilderness_obelisks",
    "teleportation_portals_poh",
    "teleportation_boxes",
    "teleportation_levers",
    "transports",
    "agility_shortcuts",
];
const ITEMS: (&str, &str) = (
    "item-variations",
    include_str!("../data/item-variations.tsv"),
);

fn files() -> impl Iterator<Item = (&'static str, &'static str)> {
    TRANSPORTS.iter().copied().chain([ITEMS])
}

pub fn save() -> Result<(), String> {
    let root = loader::backend::travel_folder().ok_or("no data folder on this system")?;
    files().try_for_each(|(name, text)| injector::travel::save_bundled(&root, name, text))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn every_file_runs_read_is_bundled() {
        let bundled: BTreeSet<&str> = files().map(|(name, _)| name).collect();
        assert_eq!(bundled, injector::travel::file_names().collect());
    }
}
