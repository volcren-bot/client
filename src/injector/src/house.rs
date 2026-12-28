use serde::{Deserialize, Serialize};

use crate::Loc;

pub const EXIT_PORTAL: i32 = 4525;

pub const BOX: &str = "box";

pub const PIECES: &[(&str, &str, &[&str])] = &[
    (BOX, "Jewellery box", &["Jewellery Box"]),
    ("glory", "Mounted glory", &["Amulet of Glory"]),
    ("cape", "Mounted mythical cape", &["Mythical cape"]),
    (
        "talisman",
        "Mounted Xeric's talisman",
        &["Xeric's Talisman"],
    ),
    ("digsite", "Mounted digsite pendant", &["Digsite Pendant"]),
    (
        "fairy_ring",
        "Fairy ring",
        &["Fairy ring", "Spiritual Fairy Tree"],
    ),
    (
        "spirit_tree",
        "Spirit tree",
        &["Spirit tree", "Spiritual Fairy Tree"],
    ),
    ("pool", "Restoration pool", &["Pool of"]),
    ("ancient_altar", "Ancient altar", &["Ancient Altar"]),
    ("lunar_altar", "Lunar altar", &["Lunar Altar"]),
    ("dark_altar", "Dark altar", &["Dark Altar"]),
    ("occult_altar", "Occult altar", &["Altar of the Occult"]),
    (
        "armour_stand",
        "Armour repair stand",
        &["Armour repair stand"],
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxTier {
    Basic,
    Fancy,
    Ornate,
}

impl BoxTier {
    pub const ALL: [Self; 3] = [Self::Basic, Self::Fancy, Self::Ornate];

    pub fn label(self) -> &'static str {
        match self {
            Self::Basic => "Basic",
            Self::Fancy => "Fancy",
            Self::Ornate => "Ornate",
        }
    }

    fn marker(self) -> Option<&'static str> {
        match self {
            Self::Basic => None,
            Self::Fancy => Some("fancy_box"),
            Self::Ornate => Some("ornate_box"),
        }
    }

    fn of_name(name: &str) -> Option<Self> {
        let name = name.to_lowercase();
        Self::ALL
            .into_iter()
            .find(|tier| name == format!("{} jewellery box", tier.label().to_lowercase()))
    }

    pub fn saved(pieces: &[String]) -> Option<Self> {
        let has = |kind: &str| pieces.iter().any(|piece| piece == kind);
        if !has(BOX) {
            return None;
        }
        Self::ALL
            .into_iter()
            .rev()
            .find(|tier| tier.marker().is_none_or(has))
    }

    pub fn save(pieces: &mut Vec<String>, tier: Option<Self>) {
        pieces.retain(|piece| {
            piece != BOX && !Self::ALL.iter().any(|tier| tier.marker() == Some(piece))
        });
        if let Some(tier) = tier {
            pieces.push(BOX.to_owned());
            pieces.extend(tier.marker().map(str::to_owned));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Altar {
    Ancient,
    Lunar,
    Dark,
    Occult,
}

impl Altar {
    pub const ALL: [Self; 4] = [Self::Ancient, Self::Lunar, Self::Dark, Self::Occult];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ancient => "Ancient",
            Self::Lunar => "Lunar",
            Self::Dark => "Dark",
            Self::Occult => "Occult",
        }
    }

    fn piece(self) -> &'static str {
        match self {
            Self::Ancient => "ancient_altar",
            Self::Lunar => "lunar_altar",
            Self::Dark => "dark_altar",
            Self::Occult => "occult_altar",
        }
    }

    pub fn of_piece(piece: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|altar| altar.piece() == piece)
    }

    pub fn saved(pieces: &[String]) -> Option<Self> {
        pieces.iter().find_map(|piece| Self::of_piece(piece))
    }

    pub fn save(pieces: &mut Vec<String>, altar: Option<Self>) {
        pieces.retain(|piece| Self::of_piece(piece).is_none());
        pieces.extend(altar.map(|altar| altar.piece().to_owned()));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Survey {
    pub inside: bool,
    pub pieces: Vec<String>,
}

fn named(name: &str, parts: &[&str]) -> bool {
    let name = name.to_lowercase();
    parts.iter().any(|part| name.contains(&part.to_lowercase()))
}

pub fn survey(in_instance: bool, locs: &[Loc]) -> Survey {
    let inside = in_instance && locs.iter().any(|loc| loc.id == EXIT_PORTAL);
    let names = || {
        locs.iter()
            .filter(|loc| loc.clickable)
            .filter_map(|loc| loc.name.as_deref())
    };
    let mut pieces = Vec::new();
    if inside {
        pieces.extend(
            PIECES
                .iter()
                .filter(|(_, _, parts)| names().any(|name| named(name, parts)))
                .map(|(kind, _, _)| (*kind).to_owned()),
        );
        if let Some(tier) = names().find_map(BoxTier::of_name) {
            BoxTier::save(&mut pieces, Some(tier));
        }
    }
    Survey { inside, pieces }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc(id: i32, name: &str) -> Loc {
        Loc {
            id,
            name: Some(name.to_owned()),
            kind: 10,
            x: 0,
            y: 0,
            map_x: 0,
            map_y: 0,
            plane: 0,
            scene_x: 0,
            scene_y: 0,
            view: None,
            size_x: 1,
            size_y: 1,
            shape: None,
            rotation: None,
            clickable: true,
            animation: crate::NO_ANIMATION,
        }
    }

    #[test]
    fn only_a_house_with_its_exit_portal_is_read() {
        let locs = [
            loc(EXIT_PORTAL, "Portal"),
            loc(1, "Ornate Jewellery Box"),
            loc(2, "Spiritual Fairy Tree"),
            loc(3, "Ornate pool of Rejuvenation"),
            loc(4, "Armour repair stand"),
            loc(5, "Dark Altar"),
        ];
        let read = survey(true, &locs);
        assert!(read.inside);
        assert_eq!(
            read.pieces,
            [
                "fairy_ring",
                "spirit_tree",
                "pool",
                "dark_altar",
                "armour_stand",
                "box",
                "ornate_box"
            ]
        );
        assert_eq!(BoxTier::saved(&read.pieces), Some(BoxTier::Ornate));
        assert_eq!(Altar::saved(&read.pieces), Some(Altar::Dark));
        assert_eq!(
            survey(false, &locs),
            Survey {
                inside: false,
                pieces: Vec::new()
            }
        );
        assert!(!survey(true, &locs[1..]).inside);
    }

    #[test]
    fn a_house_has_one_altar() {
        for altar in Altar::ALL {
            assert!(PIECES.iter().any(|(kind, _, _)| *kind == altar.piece()));
        }
        let mut pieces = vec!["pool".to_owned(), "occult_altar".to_owned()];
        assert_eq!(Altar::saved(&pieces), Some(Altar::Occult));
        Altar::save(&mut pieces, Some(Altar::Lunar));
        assert_eq!(pieces, ["pool", "lunar_altar"]);
        Altar::save(&mut pieces, None);
        assert_eq!(pieces, ["pool"]);
        assert_eq!(Altar::saved(&pieces), None);
    }

    #[test]
    fn a_box_tier_is_kept_beside_the_box_and_replaces_the_last_one() {
        let mut pieces = vec!["box".to_owned(), "pool".to_owned()];
        assert_eq!(
            BoxTier::saved(&pieces),
            Some(BoxTier::Basic),
            "no marker is a basic box"
        );
        BoxTier::save(&mut pieces, Some(BoxTier::Fancy));
        assert_eq!(pieces, ["pool", "box", "fancy_box"]);
        BoxTier::save(&mut pieces, Some(BoxTier::Ornate));
        assert_eq!(pieces, ["pool", "box", "ornate_box"]);
        assert_eq!(BoxTier::saved(&pieces), Some(BoxTier::Ornate));
        BoxTier::save(&mut pieces, Some(BoxTier::Basic));
        assert_eq!(pieces, ["pool", "box"]);
        BoxTier::save(&mut pieces, None);
        assert_eq!(pieces, ["pool"]);
        assert_eq!(BoxTier::saved(&pieces), None);
    }
}
