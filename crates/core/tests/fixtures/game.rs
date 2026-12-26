//! Items copied from the game (Ctrl+C) for the M1 exit check, with the values the parser must read from them.

use crate::fixture_items::{EMPTY, Fixture, Sockets};
use og_core::item::{ItemCategory, Rarity};

pub const RARE_HELMET: Fixture = Fixture {
    name: "game/rare",
    text: include_str!("game/rare.txt"),
    ref_name: Some("Kamasan Tiara"),
    category: Some(ItemCategory::Helmet),
    rarity: Some(Rarity::Rare),
    item_level: Some(78),
    requires: Some([75, 0, 0, 107]),
    energy_shield: Some(195),
    prefixes: Some(3),
    suffixes: Some(3),
    rune_sockets: Some(Sockets {
        empty: 1,
        current: 0,
        available: 1,
        normal: 1,
        runes: &[None],
    }),
    ..EMPTY
};

pub const MAGIC_CROSSBOW: Fixture = Fixture {
    name: "game/magic",
    text: include_str!("game/magic.txt"),
    ref_name: Some("Blackfire Crossbow"),
    category: Some(ItemCategory::Crossbow),
    rarity: Some(Rarity::Magic),
    item_level: Some(78),
    requires: Some([59, 45, 45, 0]),
    physical: Some(38.5),
    elemental: Some(21.0),
    crit: Some(5.0),
    aps: Some(1.5),
    reload: Some(0.85),
    implicits: Some(1),
    prefixes: Some(1),
    suffixes: Some(1),
    rune_sockets: Some(Sockets {
        empty: 2,
        current: 2,
        available: 2,
        normal: 2,
        runes: &[None, None],
    }),
    ..EMPTY
};

pub const UNIQUE_BELT: Fixture = Fixture {
    name: "game/unique",
    text: include_str!("game/unique.txt"),
    ref_name: Some("Solerai's Radiance"),
    category: Some(ItemCategory::Belt),
    rarity: Some(Rarity::Unique),
    item_level: Some(80),
    requires: Some([45, 0, 0, 0]),
    implicits: Some(2),
    skills: Some(1),
    unique_affixes: Some(4),
    ..EMPTY
};

pub const CURRENCY: Fixture = Fixture {
    name: "game/currency",
    text: include_str!("game/currency.txt"),
    ref_name: Some("Artificer's Orb"),
    category: Some(ItemCategory::Currency),
    ..EMPTY
};

pub const SKILL_GEM: Fixture = Fixture {
    name: "game/gem",
    text: include_str!("game/gem.txt"),
    ref_name: Some("Elemental Weakness"),
    category: Some(ItemCategory::Gem),
    gem_level: Some(14),
    ..EMPTY
};

pub const WAYSTONE: Fixture = Fixture {
    name: "game/waystone",
    text: include_str!("game/waystone.txt"),
    ref_name: Some("Waystone (Tier 11)"),
    category: Some(ItemCategory::Map),
    rarity: Some(Rarity::Rare),
    item_level: Some(78),
    waystone_tier: Some(11),
    revives: Some(2),
    item_rarity: Some(23),
    pack_size: Some(6),
    monster_rarity: Some(25),
    drop_chance: Some(65),
    prefixes: Some(1),
    suffixes: Some(3),
    ..EMPTY
};

pub const TABLET: Fixture = Fixture {
    name: "game/tablet",
    text: include_str!("game/tablet.txt"),
    ref_name: Some("Ritual Tablet"),
    category: Some(ItemCategory::Tablet),
    rarity: Some(Rarity::Magic),
    item_level: Some(71),
    implicits: Some(1),
    prefixes: Some(1),
    ..EMPTY
};

pub const DJINN_BARYA: Fixture = Fixture {
    name: "game/trial",
    text: include_str!("game/trial.txt"),
    ref_name: Some("Djinn Barya"),
    category: Some(ItemCategory::Currency),
    item_level: Some(74),
    ..EMPTY
};

pub const ALL: &[&Fixture] = &[
    &RARE_HELMET,
    &MAGIC_CROSSBOW,
    &UNIQUE_BELT,
    &CURRENCY,
    &SKILL_GEM,
    &WAYSTONE,
    &TABLET,
    &DJINN_BARYA,
];
