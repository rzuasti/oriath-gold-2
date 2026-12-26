// Ported from Exiled Exchange 2 renderer/specs/Parser/items.ts @ a025aebe (MIT).
//! Item texts copied from the game, with the values the parser must read from them.
//!
//! Generated from the upstream file; rune socket expectations added with the rune tests.

#![allow(dead_code)]

use og_core::item::{ItemCategory, Rarity};

/// Expected rune sockets: counts, and each socket's rune by ref name.
pub struct Sockets {
    pub empty: u32,
    pub current: u32,
    pub available: u32,
    pub normal: u32,
    pub runes: &'static [Option<&'static str>],
}

pub struct Fixture {
    pub name: &'static str,
    pub text: &'static str,
    pub ref_name: Option<&'static str>,
    pub category: Option<ItemCategory>,
    pub rarity: Option<Rarity>,
    pub requires: Option<[u32; 4]>,
    pub corrupted: Option<bool>,
    pub rune_sockets: Option<Sockets>,
    pub armour: Option<u32>,
    pub block: Option<u32>,
    pub drop_chance: Option<u32>,
    pub effectiveness: Option<u32>,
    pub enchants: Option<u32>,
    pub energy_shield: Option<u32>,
    pub evasion: Option<u32>,
    pub gem_level: Option<u32>,
    pub implicits: Option<u32>,
    pub item_level: Option<u32>,
    pub item_rarity: Option<u32>,
    pub magic_monsters: Option<u32>,
    pub monster_rarity: Option<u32>,
    pub pack_size: Option<u32>,
    pub prefixes: Option<u32>,
    pub quality: Option<u32>,
    pub rare_monsters: Option<u32>,
    pub revives: Option<u32>,
    pub rolling_unique_affixes: Option<u32>,
    pub section_count: Option<u32>,
    pub skills: Option<u32>,
    pub spirit: Option<u32>,
    pub suffixes: Option<u32>,
    pub unidentified_tier: Option<u32>,
    pub unique_affixes: Option<u32>,
    pub waystone_tier: Option<u32>,
    pub aps: Option<f64>,
    pub cold: Option<f64>,
    pub crit: Option<f64>,
    pub elemental: Option<f64>,
    pub fire: Option<f64>,
    pub lightning: Option<f64>,
    pub physical: Option<f64>,
    pub reload: Option<f64>,
    pub note: Option<&'static str>,
    pub unidentified: bool,
    pub fractured: bool,
    pub unrevealed: bool,
}

pub const EMPTY: Fixture = Fixture {
    name: "",
    text: "",
    ref_name: None,
    category: None,
    rarity: None,
    requires: None,
    corrupted: None,
    rune_sockets: None,
    armour: None,
    block: None,
    drop_chance: None,
    effectiveness: None,
    enchants: None,
    energy_shield: None,
    evasion: None,
    gem_level: None,
    implicits: None,
    item_level: None,
    item_rarity: None,
    magic_monsters: None,
    monster_rarity: None,
    pack_size: None,
    prefixes: None,
    quality: None,
    rare_monsters: None,
    revives: None,
    rolling_unique_affixes: None,
    section_count: None,
    skills: None,
    spirit: None,
    suffixes: None,
    unidentified_tier: None,
    unique_affixes: None,
    waystone_tier: None,
    aps: None,
    cold: None,
    crit: None,
    elemental: None,
    fire: None,
    lightning: None,
    physical: None,
    reload: None,
    note: None,
    unidentified: false,
    fractured: false,
    unrevealed: false,
};

pub const NORMAL_ITEM: Fixture = Fixture {
    name: "NormalItem",
    text: "Item Class: Helmets\nRarity: Normal\nSuperior Divine Crown\n--------\nQuality: +9% (augmented)\nArmour: 174 (augmented)\nEnergy Shield: 60 (augmented)\n--------\nRequires: Level 75, 67 (augmented) Str, 67 (augmented) Int\n--------\nItem Level: 81\n",
    category: Some(ItemCategory::Helmet),
    rarity: Some(Rarity::Normal),
    quality: Some(9),
    armour: Some(174),
    energy_shield: Some(60),
    item_level: Some(81),
    requires: Some([75, 67, 0, 67]),
    ref_name: Some("Divine Crown"),
    section_count: Some(4),
    ..EMPTY
};

pub const MAGIC_ITEM: Fixture = Fixture {
    name: "MagicItem",
    text: "Item Class: Two Hand Maces\nRarity: Magic\nCrackling Temple Maul of the Brute\n--------\nPhysical Damage: 35-72\nLightning Damage: 1-50 (lightning)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.20\n--------\nRequires: Level 28, 57 (augmented) Str\n--------\nItem Level: 32\n--------\n{ Prefix Modifier \"Crackling\" (Tier: 7) — Damage, Elemental, Lightning, Attack }\nAdds 1(1-4) to 50(46-66) Lightning Damage\n{ Suffix Modifier \"of the Brute\" (Tier: 8) — Attribute }\n+8(5-8) to Strength\n",
    category: Some(ItemCategory::TwoHandMace),
    rarity: Some(Rarity::Magic),
    physical: Some(53.5),
    lightning: Some(25.5),
    elemental: Some(25.5),
    crit: Some(5.0),
    aps: Some(1.2),
    item_level: Some(32),
    requires: Some([28, 57, 0, 0]),
    ref_name: Some("Temple Maul"),
    section_count: Some(5),
    prefixes: Some(1),
    suffixes: Some(1),
    ..EMPTY
};

pub const RARE_ITEM: Fixture = Fixture {
    name: "RareItem",
    text: "Item Class: Bows\nRarity: Rare\nOblivion Strike\nRider Bow\n--------\nPhysical Damage: 36-61\nElemental Damage: 27-36 (fire), 9-13 (cold), 5-82 (lightning)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.20\n--------\nRequires: Level 51, 103 (augmented) Dex\n--------\nItem Level: 80\n--------\n{ Prefix Modifier \"Shocking\" (Tier: 4) — Damage, Elemental, Lightning, Attack }\nAdds 5(1-5) to 82(62-89) Lightning Damage\n{ Prefix Modifier \"Scorching\" (Tier: 5) — Damage, Elemental, Fire, Attack }\nAdds 27(20-30) to 36(31-46) Fire Damage\n{ Prefix Modifier \"Icy\" (Tier: 8) — Damage, Elemental, Cold, Attack }\nAdds 9(6-9) to 13(10-15) Cold Damage\n{ Suffix Modifier \"of Radiance\" (Tier: 1) — Attack }\n+57(41-60) to Accuracy Rating\n15% increased Light Radius\n",
    category: Some(ItemCategory::Bow),
    rarity: Some(Rarity::Rare),
    physical: Some(48.5),
    fire: Some(31.5),
    cold: Some(11.0),
    lightning: Some(43.5),
    elemental: Some(86.0),
    aps: Some(1.2),
    crit: Some(5.0),
    item_level: Some(80),
    requires: Some([51, 0, 103, 0]),
    ref_name: Some("Rider Bow"),
    section_count: Some(5),
    prefixes: Some(3),
    suffixes: Some(1),
    ..EMPTY
};

pub const UNIQUE_ITEM: Fixture = Fixture {
    name: "UniqueItem",
    text: "Item Class: Foci\nRarity: Unique\nThe Eternal Spark\nCrystal Focus\n--------\nEnergy Shield: 44 (augmented)\n--------\nRequires: Level 26, 43 (augmented) Int\n--------\nItem Level: 81\n--------\n{ Unique Modifier — Defences }\n56(50-70)% increased Energy Shield\n{ Unique Modifier — Mana }\n40% increased Mana Regeneration Rate while stationary\n{ Unique Modifier — Elemental, Lightning, Resistance }\n+26(20-30)% to Lightning Resistance\n{ Unique Modifier — Elemental, Lightning, Resistance }\n+5% to Maximum Lightning Resistance\n{ Unique Modifier — Mana }\n40% increased Mana Regeneration Rate\n--------\nA flash of blue, a stormcloud's kiss,\nher motionless dance the pulse of bliss\n",
    category: Some(ItemCategory::Focus),
    rarity: Some(Rarity::Unique),
    energy_shield: Some(44),
    item_level: Some(81),
    requires: Some([26, 0, 0, 43]),
    ref_name: Some("The Eternal Spark"),
    section_count: Some(6),
    unique_affixes: Some(5),
    rolling_unique_affixes: Some(2),
    ..EMPTY
};

pub const RARE_WITH_IMPLICIT: Fixture = Fixture {
    name: "RareWithImplicit",
    text: "Item Class: Rings\nRarity: Rare\nRune Loop\nPrismatic Ring\n--------\nRequires: Level 45\n--------\nItem Level: 79\n--------\n{ Implicit Modifier — Elemental, Fire, Cold, Lightning, Resistance }\n+8(7-10)% to all Elemental Resistances\n--------\n{ Prefix Modifier \"Vaporous\" (Tier: 3) — Defences }\n+143(124-151) to Evasion Rating\n{ Suffix Modifier \"of the Wrestler\" (Tier: 7) — Attribute }\n+12(9-12) to Strength\n{ Suffix Modifier \"of Warmth\" (Tier: 3) — Mana }\n8(8-12)% increased Mana Regeneration Rate\n5% increased Light Radius\n{ Suffix Modifier \"of the Penguin\" (Tier: 7) — Elemental, Cold, Resistance }\n+15(11-15)% to Cold Resistance\n",
    category: Some(ItemCategory::Ring),
    rarity: Some(Rarity::Rare),
    item_level: Some(79),
    requires: Some([45, 0, 0, 0]),
    ref_name: Some("Prismatic Ring"),
    section_count: Some(5),
    implicits: Some(1),
    prefixes: Some(1),
    suffixes: Some(3),
    ..EMPTY
};

pub const UNCUT_SKILL_GEM: Fixture = Fixture {
    name: "UncutSkillGem",
    text: "Item Class: Uncut Skill Gems\nRarity: Currency\nUncut Skill Gem (Level 19)\n--------\nCreates a Skill Gem or Level an existing gem to level 19\n--------\nRight Click to engrave a Skill Gem.\n",
    category: Some(ItemCategory::Currency),
    gem_level: Some(19),
    section_count: Some(3),
    ..EMPTY
};

pub const UNCUT_SPIRIT_GEM: Fixture = Fixture {
    name: "UncutSpiritGem",
    text: "Item Class: Uncut Spirit Gems\nRarity: Currency\nUncut Spirit Gem (Level 16)\n--------\nCreates a Persistent Buff Skill Gem or Level an existing gem to Level 16\n--------\nRight Click to engrave a Persistent Buff Skill Gem.\n",
    category: Some(ItemCategory::Currency),
    gem_level: Some(16),
    section_count: Some(3),
    ..EMPTY
};

pub const UNCUT_SUPPORT_GEM: Fixture = Fixture {
    name: "UncutSupportGem",
    text: "Item Class: Uncut Support Gems\nRarity: Currency\nUncut Support Gem (Level 5)\n--------\nCreates a Support Gem\n--------\nRight Click to engrave a Support Gem.\n",
    category: Some(ItemCategory::Currency),
    gem_level: Some(5),
    section_count: Some(3),
    ..EMPTY
};

pub const META_SKILL_GEM: Fixture = Fixture {
    name: "MetaSkillGem",
    text: "Rarity: Gem\nMirage Archer\n--------\nBuff, Persistent, Trigger, Duration, Meta\nLevel: 14\nReservation: 60 Spirit\n--------\nRequires: Level 58, 103 Dex\nRequires: Spear, Bow, Crossbow\n--------\nSockets: G G G G\n--------\nWhile active, dodge rolling will create a Mirage that uses socketed ranged Attacks for a short duration, then vanish.\n--------\nSupport\n--------\nMirages deal 30% less Damage\nSocketed Skills cannot consume Charges\n--------\nMirage\n--------\nCooldown Time: 10.00s\n--------\nMirage duration is 5.7 seconds\n--------\nPlace one or more Skill Gems into this Meta Gem's sockets in the Skills Panel. The socketed Skills will be incorporated into the Meta Gem's effect.\n",
    category: Some(ItemCategory::Gem),
    gem_level: Some(14),
    section_count: Some(11),
    ..EMPTY
};

pub const HIGH_DAMAGE_RARE_ITEM: Fixture = Fixture {
    name: "HighDamageRareItem",
    text: "Item Class: Crossbows\nRarity: Rare\nDragon Core\nSiege Crossbow\n--------\nQuality: +29% (augmented)\nPhysical Damage: 414-1,043 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 2.07 (augmented)\nReload Time: 0.60 (augmented)\n--------\nRequires: Level 79, 89 (unmet) Str, 89 Dex\n--------\nSockets: S S\n--------\nItem Level: 82\n--------\n36% increased Physical Damage (rune)\n--------\n{ Implicit Modifier }\nGrenade Skills Fire an additional Projectile\n--------\n{ Prefix Modifier \"Merciless\" (Tier: 1) — Damage, Physical, Attack }\n173(170-179)% increased Physical Damage\n{ Prefix Modifier \"Dictator's\" (Tier: 1) — Damage, Physical, Attack }\n78(75-79)% increased Physical Damage\n+175(175-200) to Accuracy Rating\n{ Prefix Modifier \"Flaring\" (Tier: 1) — Damage, Physical, Attack }\nAdds 54(37-55) to 94(63-94) Physical Damage (desecrated)\n{ Suffix Modifier \"of Infamy\" — Attack, Speed }\n25(23-25)% increased Attack Speed (fractured)\n{ Suffix Modifier \"of the Sniper\" (Tier: 1) }\n+7 to Level of all Projectile Skills\n{ Suffix Modifier \"of Bursting\" (Tier: 1) — Attack }\nLoads 2 additional bolts\n--------\nFractured Item\n",
    category: Some(ItemCategory::Crossbow),
    rarity: Some(Rarity::Rare),
    quality: Some(29),
    physical: Some(728.5),
    aps: Some(2.07),
    crit: Some(5.0),
    reload: Some(0.6),
    item_level: Some(82),
    ref_name: Some("Siege Crossbow"),
    section_count: Some(9),
    prefixes: Some(3),
    suffixes: Some(3),
    implicits: Some(1),
    requires: Some([79, 89, 89, 0]),
    rune_sockets: Some(Sockets {
        empty: 0,
        current: 2,
        available: 2,
        normal: 2,
        runes: &[Some("Greater Iron Rune"), Some("Greater Iron Rune")],
    }),
    ..EMPTY
};

pub const ARMOUR_HIGH_VALUE_RARE_ITEM: Fixture = Fixture {
    name: "ArmourHighValueRareItem",
    text: "Item Class: Body Armours\nRarity: Rare\nHate Pelt\nSoldier Cuirass\n--------\nQuality: +20% (augmented)\nArmour: 3075 (augmented)\n--------\nRequires: Level 65, 121 (unmet) Str\n--------\nSockets: S S S\n--------\nItem Level: 80\n--------\n54% increased Armour, Evasion and Energy Shield (rune)\n--------\n{ Prefix Modifier \"Impenetrable\" (Tier: 1) — Defences }\n103(101-110)% increased Armour\n{ Prefix Modifier \"Hardened\" (Tier: 1) — Defences }\n+70(70-86) to Armour\n41(39-42)% increased Armour\n{ Prefix Modifier \"Unmoving\" (Tier: 2) — Defences }\n+256(226-256) to Armour (desecrated)\n{ Suffix Modifier \"of the Titan\" (Tier: 1) — Attribute }\n+32(31-33) to Strength\n{ Suffix Modifier \"of Allaying\" (Tier: 3) — Physical, Ailment }\n48(50-46)% reduced Duration of Bleeding on You\n{ Suffix Modifier \"of the Essence\" (Tier: 1) }\nHits against you have 44(40-50)% reduced Critical Damage Bonus\n--------\nNote: ~b/o 10 divine\n",
    category: Some(ItemCategory::BodyArmour),
    rarity: Some(Rarity::Rare),
    quality: Some(20),
    armour: Some(3075),
    item_level: Some(80),
    requires: Some([65, 121, 0, 0]),
    ref_name: Some("Soldier Cuirass"),
    section_count: Some(8),
    prefixes: Some(3),
    suffixes: Some(3),
    note: Some("~b/o 10 divine"),
    rune_sockets: Some(Sockets {
        empty: 0,
        current: 3,
        available: 3,
        normal: 2,
        runes: &[
            Some("Greater Iron Rune"),
            Some("Greater Iron Rune"),
            Some("Greater Iron Rune"),
        ],
    }),
    ..EMPTY
};

pub const WAND_RARE_ITEM: Fixture = Fixture {
    name: "WandRareItem",
    text: "Item Class: Wands\nRarity: Rare\nDoom Bite\nWithered Wand\n--------\nRequires: Level 90 (unmet), 125 (augmented) Int\n--------\nItem Level: 82\n--------\nGrants Skill: Level 20 Chaos Bolt\n--------\n{ Prefix Modifier \"Malignant\" (Tier: 4) — Damage, Chaos }\n71(65-74)% increased Chaos Damage\n{ Prefix Modifier \"Frostbound\" (Tier: 1) — Damage, Elemental, Cold }\nGain 28(28-30)% of Damage as Extra Cold Damage\n{ Suffix Modifier \"of the Hearth\" (Tier: 1) — Mana }\n22(18-22)% increased Mana Regeneration Rate\n15% increased Light Radius\n{ Suffix Modifier \"of the Apt\" (Tier: 4) }\n20% reduced Attribute Requirements\n--------\nNote: ~b/o 5 exalted\n",
    category: Some(ItemCategory::Wand),
    rarity: Some(Rarity::Rare),
    item_level: Some(82),
    requires: Some([90, 0, 0, 125]),
    ref_name: Some("Withered Wand"),
    section_count: Some(6),
    prefixes: Some(2),
    suffixes: Some(2),
    implicits: Some(1),
    note: Some("~b/o 5 exalted"),
    ..EMPTY
};

pub const NORMAL_SHIELD: Fixture = Fixture {
    name: "NormalShield",
    text: "Item Class: Targes\nRarity: Normal\nPolished Targe\n--------\nBlock chance: 25%\nArmour: 71\nEvasion Rating: 64\n--------\nRequires: Level 54, 42 Str, 42 Dex\n--------\nItem Level: 54\n--------\nGrants Skill: Raise Shield\n--------\nNote: ~b/o 1 aug\n",
    category: Some(ItemCategory::Targe),
    rarity: Some(Rarity::Normal),
    item_level: Some(82),
    armour: Some(71),
    evasion: Some(64),
    block: Some(25),
    requires: Some([54, 42, 42, 0]),
    ref_name: Some("Polished Targe"),
    section_count: Some(6),
    implicits: Some(1),
    note: Some("~b/o 1 aug"),
    ..EMPTY
};

pub const TWO_IMPLICIT_ITEM: Fixture = Fixture {
    name: "TwoImplicitItem",
    text: "Item Class: Belts\nRarity: Rare\nCorpse Snare\nOrnate Belt\n--------\nRequires: Level 59\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\n14(15-10)% reduced Charm Charges used\n{ Implicit Modifier — Charm }\nHas 2(1-3) Charm Slots\n--------\n{ Prefix Modifier \"Transformative\" (Tier: 4) }\n11(10-15)% increased Charm Effect Duration\n{ Prefix Modifier \"Fecund\" (Tier: 1) — Life }\n+161(150-174) to maximum Life\n{ Suffix Modifier \"of the Volcano\" (Tier: 3) — Elemental, Fire, Resistance }\n+32(31-35)% to Fire Resistance\n{ Suffix Modifier \"of the Titan\" (Tier: 2) — Attribute }\n+33(31-33) to Strength\n{ Suffix Modifier \"of Steel Skin\" (Tier: 6) }\n+94(73-97) to Stun Threshold\n",
    category: Some(ItemCategory::Belt),
    rarity: Some(Rarity::Rare),
    item_level: Some(80),
    requires: Some([59, 0, 0, 0]),
    ref_name: Some("Ornate Belt"),
    section_count: Some(5),
    implicits: Some(2),
    prefixes: Some(2),
    suffixes: Some(3),
    ..EMPTY
};

pub const TWO_LINE_ONE_IMPLICIT_ITEM: Fixture = Fixture {
    name: "TwoLineOneImplicitItem",
    text: "Item Class: Tablet\nRarity: Rare\nPlanar Challenge\nDelirium Precursor Tablet\n--------\nItem Level: 84\n--------\n{ Implicit Modifier }\nAdds a Mirror of Delirium to a Map\n17 uses remaining\n--------\n{ Prefix Modifier \"Breeding\" }\n7(4-10)% increased Pack Size in Map\n{ Prefix Modifier \"Teeming\" }\nMap has 16(25-70)% increased Magic Monsters\n{ Suffix Modifier \"of the Simulacrum\" (Tier: 1) }\n6(10-30)% increased Stack size of Simulacrum Splinters found in Map\n{ Suffix Modifier \"of Phobia\" (Tier: 1) }\nDelirium Encounters in Map are 5(10-30)% more likely to spawn Unique Bosses\n--------\nCan be used in a personal Map Device to add modifiers to a Map.\n--------\nCorrupted\n--------\nNote: ~b/o 1 exalted\n",
    category: Some(ItemCategory::Tablet),
    rarity: Some(Rarity::Rare),
    item_level: Some(84),
    ref_name: Some("Delirium Precursor Tablet"),
    section_count: Some(7),
    implicits: Some(1),
    prefixes: Some(2),
    suffixes: Some(2),
    corrupted: Some(false),
    note: Some("~b/o 1 exalted"),
    ..EMPTY
};

pub const RARE_MAP: Fixture = Fixture {
    name: "RareMap",
    text: "Item Class: Waystones\nRarity: Rare\nTwisted Vector\nWaystone (Tier 14)\n--------\nMonster Level: 78\nRevives Available: 2 (augmented)\nItem Rarity: +52% (augmented)\nPack Size: +9% (augmented)\nMonster Rarity: +23% (augmented)\nWaystone Drop Chance: +95% (augmented)\n--------\nItem Level: 82\n--------\n{ Prefix Modifier \"Tough\" (Tier: 1) }\n20(20-25)% more Monster Life\n{ Prefix Modifier \"Fleeting\" (Tier: 1) }\nMonsters have 10(10-15)% increased Attack, Cast and Movement Speed\n{ Prefix Modifier \"Profane\" (Tier: 1) }\nMonsters deal 17(15-19)% of Damage as Extra Chaos\n{ Suffix Modifier \"of the Prism\" (Tier: 1) }\n+31(30-34)% Monster Elemental Resistances\n{ Suffix Modifier \"of Erosion\" (Tier: 1) }\nPlayers are periodically Cursed with Elemental Weakness — Unscalable Value\n{ Suffix Modifier \"of Hexwarding\" (Tier: 1) }\n40(50-40)% less effect of Curses on Monsters\n--------\nCan be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.\n",
    category: Some(ItemCategory::Map),
    rarity: Some(Rarity::Normal),
    waystone_tier: Some(14),
    revives: Some(2),
    item_rarity: Some(52),
    pack_size: Some(9),
    monster_rarity: Some(23),
    drop_chance: Some(95),
    section_count: Some(5),
    ..EMPTY
};

pub const RARE_MAP_FAKE_ALL_PROPS: Fixture = Fixture {
    name: "RareMapFakeAllProps",
    text: "Item Class: Waystones\nRarity: Rare\nBlasted Control\nWaystone (Tier 16)\n--------\nMonster Level: 80\nRevives Available: 0 (augmented)\nPack Size: +20% (augmented)\nMagic Monsters: +30% (augmented)\nRare Monsters: +71% (augmented)\nWaystone Drop Chance: +90% (augmented)\nItem Rarity: +17% (augmented)\nMonster Rarity: +32% (augmented)\nItem Rarity: +17% (augmented)\nMonster Effectiveness: +45% (augmented)\n--------\nItem Level: 79\n--------\n{ Prefix Modifier \"Painful\" (Tier: 1) }\n30(26-30)% increased Monster Damage\n{ Prefix Modifier \"Enduring\" (Tier: 1) }\nMonsters are Armoured\n{ Prefix Modifier \"Slowing\" (Tier: 1) }\nPlayers are periodically Cursed with Temporal Chains — Unscalable Value\n{ Suffix Modifier \"of the Unwavering\" (Tier: 1) }\nMonsters have 71(70-79)% increased Ailment Threshold\nMonsters have 72(70-79)% increased Stun Threshold\n{ Suffix Modifier \"of Drought\" (Tier: 1) }\nPlayers gain 33(35-30)% reduced Flask Charges\n{ Suffix Modifier \"of Shattering\" (Tier: 1) }\nMonsters Break Armour equal to 36(30-45)% of Physical Damage dealt\n--------\nCan be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.\n--------\nCorrupted\n",
    category: Some(ItemCategory::Map),
    rarity: Some(Rarity::Normal),
    waystone_tier: Some(16),
    revives: Some(0),
    pack_size: Some(20),
    magic_monsters: Some(30),
    rare_monsters: Some(71),
    drop_chance: Some(90),
    item_rarity: Some(17),
    monster_rarity: Some(32),
    effectiveness: Some(45),
    section_count: Some(6),
    ..EMPTY
};

pub const MAP8_MOD: Fixture = Fixture {
    name: "Map8Mod",
    text: "Item Class: Waystones\nRarity: Rare\nTranquil Progression\nWaystone (Tier 15)\n--------\nMonster Level: 79\nRevives Available: 0 (augmented)\nItem Rarity: +12% (augmented)\nPack Size: +29% (augmented)\nMonster Rarity: +19% (augmented)\nMonster Effectiveness: +26% (augmented)\nWaystone Drop Chance: +100% (augmented)\n--------\nItem Level: 81\n--------\n{ Prefix Modifier \"Puncturing\" (Tier: 1) }\nMonsters have 18(15-20)% chance to inflict Bleeding on Hit\n{ Prefix Modifier \"Venomous\" (Tier: 1) }\nMonsters have 30(27-33)% chance to Poison on Hit\n{ Prefix Modifier \"Destructive\" (Tier: 1) }\nMonsters have 232(200-240)% increased Critical Hit Chance\nMonsters have +24(21-25)% Critical Damage Bonus\n{ Prefix Modifier \"Shattering\" (Tier: 1) }\nMonsters Break Armour equal to 29(25-30)% of Physical Damage dealt\n{ Suffix Modifier \"of Shocking\" (Tier: 1) }\nArea has patches of Shocked Ground — Unscalable Value\n{ Suffix Modifier \"of Fatigue\" (Tier: 1) }\nPlayers have 27(30-25)% less Cooldown Recovery Rate\n{ Suffix Modifier \"of Evasion\" (Tier: 1) }\nMonsters are Evasive\n{ Suffix Modifier \"of the Unwavering\" (Tier: 1) }\nMonsters have 76(70-79)% increased Ailment Threshold\nMonsters have 69(60-69)% increased Stun Threshold\n--------\nCan be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.\n--------\nCorrupted\n",
    category: Some(ItemCategory::Map),
    rarity: Some(Rarity::Rare),
    waystone_tier: Some(15),
    corrupted: Some(false),
    revives: Some(0),
    item_rarity: Some(12),
    pack_size: Some(29),
    monster_rarity: Some(19),
    drop_chance: Some(100),
    effectiveness: Some(26),
    section_count: Some(6),
    ..EMPTY
};

pub const FRACTURED_ITEM: Fixture = Fixture {
    name: "FracturedItem",
    text: "Item Class: Bows\nRarity: Rare\nMiracle Siege\nObliterator Bow\n--------\nQuality: +25% (augmented)\nPhysical Damage: 381-705 (augmented)\nCritical Hit Chance: 9.40% (augmented)\nAttacks per Second: 1.15\n--------\nRequires: Level 78, 163 (unmet) Dex\n--------\nSockets: S S\n--------\nItem Level: 81\n--------\n36% increased Physical Damage (rune)\n--------\n{ Implicit Modifier }\n50% reduced Projectile Range\n--------\n{ Prefix Modifier \"Flaring\" (Tier: 1) — Damage, Physical, Attack }\nAdds 32(26-39) to 59(44-66) Physical Damage (fractured)\n\n{ Prefix Modifier \"Bloodthirsty\" (Tier: 4) — Damage, Physical, Attack }\n134(110-134)% increased Physical Damage\n\n{ Prefix Modifier \"Champion's\" (Tier: 4) — Damage, Physical, Attack }\n54(45-54)% increased Physical Damage\n+113(98-123) to Accuracy Rating\n\n{ Suffix Modifier \"of the Essence\" — Speed }\n20(20-25)% chance to gain Onslaught on Killing Hits with this Weapon\n\n{ Suffix Modifier \"of the Essence\" — Attack }\n+3 to Level of all Attack Skills\n\n{ Suffix Modifier \"of Ruin\" (Tier: 2) — Attack, Critical }\n+4.4(3.81-4.4)% to Critical Hit Chance\n\n--------\nFractured Item\n",
    category: Some(ItemCategory::Bow),
    rarity: Some(Rarity::Rare),
    quality: Some(25),
    physical: Some(624.0),
    aps: Some(1.15),
    crit: Some(9.4),
    item_level: Some(81),
    requires: Some([78, 163, 0, 0]),
    ref_name: Some("Obliterator Bow"),
    fractured: true,
    prefixes: Some(3),
    suffixes: Some(3),
    implicits: Some(1),
    section_count: Some(9),
    rune_sockets: Some(Sockets {
        empty: 0,
        current: 2,
        available: 2,
        normal: 2,
        runes: &[Some("Greater Iron Rune"), Some("Greater Iron Rune")],
    }),
    ..EMPTY
};

pub const FRACTURED_ITEM_NO_MOD_MARKED: Fixture = Fixture {
    name: "FracturedItemNoModMarked",
    text: "Item Class: Bows\nRarity: Rare\nMiracle Siege\nObliterator Bow\n--------\nQuality: +25% (augmented)\nPhysical Damage: 381-705 (augmented)\nCritical Hit Chance: 9.40% (augmented)\nAttacks per Second: 1.15\n--------\nRequires: Level 78, 163 (unmet) Dex\n--------\nSockets: S S\n--------\nItem Level: 81\n--------\n36% increased Physical Damage (rune)\n--------\n{ Implicit Modifier }\n50% reduced Projectile Range\n--------\n{ Prefix Modifier \"Flaring\" (Tier: 1) — Damage, Physical, Attack }\nAdds 32(26-39) to 59(44-66) Physical Damage\n\n{ Prefix Modifier \"Bloodthirsty\" (Tier: 4) — Damage, Physical, Attack }\n134(110-134)% increased Physical Damage\n\n{ Prefix Modifier \"Champion's\" (Tier: 4) — Damage, Physical, Attack }\n54(45-54)% increased Physical Damage\n+113(98-123) to Accuracy Rating\n\n{ Suffix Modifier \"of the Essence\" — Speed }\n20(20-25)% chance to gain Onslaught on Killing Hits with this Weapon\n\n{ Suffix Modifier \"of the Essence\" — Attack }\n+3 to Level of all Attack Skills\n\n{ Suffix Modifier \"of Ruin\" (Tier: 2) — Attack, Critical }\n+4.4(3.81-4.4)% to Critical Hit Chance\n\n--------\nFractured Item\n",
    category: Some(ItemCategory::Bow),
    rarity: Some(Rarity::Rare),
    quality: Some(25),
    physical: Some(543.0),
    aps: Some(1.15),
    crit: Some(9.4),
    item_level: Some(81),
    requires: Some([78, 163, 0, 0]),
    ref_name: Some("Obliterator Bow"),
    fractured: true,
    prefixes: Some(3),
    suffixes: Some(3),
    implicits: Some(1),
    section_count: Some(9),
    rune_sockets: Some(Sockets {
        empty: 0,
        current: 2,
        available: 2,
        normal: 2,
        runes: &[Some("Greater Iron Rune"), Some("Greater Iron Rune")],
    }),
    ..EMPTY
};

pub const REQUIRES_ONE_ATTRIBUTE: Fixture = Fixture {
    name: "RequiresOneAttribute",
    text: "Item Class: Boots\nRarity: Rare\nDunerunner Sandals\n--------\nEnergy Shield: 58\n--------\nRequires: 78 (unmet) Intelligence\n--------\nItem Level: 68\n--------\nUnidentified\n",
    category: Some(ItemCategory::Boots),
    rarity: Some(Rarity::Rare),
    item_level: Some(68),
    energy_shield: Some(58),
    requires: Some([0, 0, 0, 78]),
    ref_name: Some("Dunerunner Sandals"),
    section_count: Some(5),
    unidentified: true,
    ..EMPTY
};

pub const NEW_EXPLICIT_TYPE_DEFINITIONS: Fixture = Fixture {
    name: "NewExplicitTypeDefinitions",
    text: "Item Class: Amulets\nRarity: Rare\nBrood Locket\nGold Amulet\n--------\nRequires: Level 60\n--------\nItem Level: 81\n--------\nAllocates Cooked (enchant)\n--------\n{ Implicit Modifier }\n18(12-20)% increased Rarity of Items found\n--------\n{ Prefix Modifier \"Lady's\" (Tier: 5) }\n+30(30-33) to Spirit\n{ Prefix Modifier \"Gentian\" (Tier: 6) — Mana }\n+90(90-104) to maximum Mana\n{ Prefix Modifier \"Incanter's\" (Tier: 1) — Damage, Caster }\n29(27-30)% increased Spell Damage\n{ Fractured Suffix Modifier \"of the Ice\" (Tier: 2) — Elemental, Cold, Resistance }\n+37(36-40)% to Cold Resistance\n{ Suffix Modifier \"of the Sorcerer\" (Tier: 1) — Caster, Gem }\n+3 to Level of all Spell Skills\n{ Desecrated Suffix Modifier \"of Amanamu\" (Tier: 1) — Elemental, Fire, Chaos, Resistance }\n+17(13-17)% to Fire and Chaos Resistances\n--------\nFractured Item\n",
    category: Some(ItemCategory::Amulet),
    rarity: Some(Rarity::Rare),
    item_level: Some(81),
    requires: Some([60, 0, 0, 0]),
    ref_name: Some("Gold Amulet"),
    section_count: Some(7),
    fractured: true,
    prefixes: Some(3),
    suffixes: Some(3),
    implicits: Some(1),
    enchants: Some(1),
    ..EMPTY
};

pub const ITEM_ALL_THE_MODIFIER_TYPES: Fixture = Fixture {
    name: "ItemAllTheModifierTypes",
    text: "Item Class: Crossbows\nRarity: Rare\nStorm Core\nGemini Crossbow\n--------\nQuality: +20% (augmented)\nPhysical Damage: 74-231 (augmented)\nLightning Damage: 10-273 (lightning)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.89 (augmented)\nReload Time: 0.93 (augmented)\n--------\nRequires: Level 78, 89 Str, 89 Dex\n--------\nSockets: S S\n--------\nItem Level: 80\n--------\n45% increased Elemental Damage with Attacks (enchant)\n--------\n18% increased Physical Damage (rune)\nGain 30 Mana per enemy killed (rune)\n--------\n{ Implicit Modifier — Attack }\nLoads an additional bolt\n--------\nGrants Skill: Level 18 Cackling Companions\n--------\n{ Fractured Prefix Modifier \"Electrocuting\" (Tier: 2) — Damage, Elemental, Lightning, Attack }\nAdds 10(1-16) to 273(239-300) Lightning Damage\n{ Prefix Modifier \"Razor-sharp\" (Tier: 3) — Damage, Physical, Attack }\nAdds 24(23-35) to 51(39-59) Physical Damage\n{ Prefix Modifier \"Overpowering\" (Tier: 2) — Damage, Elemental, Attack }\n109(100-119)% increased Elemental Damage with Attacks\n{ Suffix Modifier \"of the Drought\" (Tier: 1) — Mana, Physical, Attack }\nLeeches 7.59(7-7.9)% of Physical Damage as Mana\n{ Desecrated Suffix Modifier \"of Siphoning\" (Tier: 3) — Mana }\nGain 21(21-27) Mana per enemy killed\n{ Suffix Modifier \"of Acclaim\" (Tier: 1) — Attack, Speed }\n18(17-19)% increased Attack Speed\n--------\nCorrupted\n--------\nFractured Item\n",
    category: Some(ItemCategory::Crossbow),
    rarity: Some(Rarity::Rare),
    quality: Some(20),
    physical: Some(152.5),
    lightning: Some(141.5),
    elemental: Some(141.5),
    crit: Some(5.0),
    aps: Some(1.89),
    reload: Some(0.93),
    item_level: Some(80),
    requires: Some([78, 89, 89, 0]),
    ref_name: Some("Gemini Crossbow"),
    section_count: Some(11),
    implicits: Some(1),
    enchants: Some(1),
    skills: Some(1),
    prefixes: Some(3),
    suffixes: Some(3),
    corrupted: Some(false),
    fractured: true,
    rune_sockets: Some(Sockets {
        empty: 0,
        current: 2,
        available: 2,
        normal: 2,
        runes: &[Some("Greater Iron Rune"), Some("Greater Inspiration Rune")],
    }),
    ..EMPTY
};

pub const SPECTRE_INC_SPIRIT: Fixture = Fixture {
    name: "SpectreIncSpirit",
    text: "Item Class: Sceptres\nRarity: Rare\nSkull Song\nShrine Sceptre\n--------\nSpirit: 152 (augmented)\n--------\nRequires: Level 72, 39 Str, 98 Int\n--------\nSockets: S\n--------\nItem Level: 79\n--------\nGrants Skill: Level 17 Purity of Lightning\n--------\n{ Prefix Modifier \"Duke's\" (Tier: 3) }\n52(51-55)% increased Spirit\n{ Prefix Modifier \"Arcing\" (Tier: 4) — Damage, Elemental, Lightning, Attack }\nAllies in your Presence deal 2(1-2) to 34(33-40) added Attack Lightning Damage\n{ Prefix Modifier \"Opalescent\" (Tier: 5) — Mana }\n+83(80-89) to maximum Mana\n{ Suffix Modifier \"of Excitement\" (Tier: 6) — Mana }\n18(10-19)% increased Mana Regeneration Rate\n{ Suffix Modifier \"of the Tutor\" (Tier: 5) — Life, Minion }\nMinions have 28(26-30)% increased maximum Life\n{ Suffix Modifier \"of the Sage\" (Tier: 3) — Attribute }\n+27(25-27) to Intelligence\n",
    category: Some(ItemCategory::Sceptre),
    rarity: Some(Rarity::Rare),
    item_level: Some(79),
    spirit: Some(152),
    requires: Some([72, 39, 0, 98]),
    ref_name: Some("Shrine Sceptre"),
    section_count: Some(7),
    prefixes: Some(3),
    suffixes: Some(3),
    skills: Some(1),
    rune_sockets: Some(Sockets {
        empty: 0,
        current: 1,
        available: 1,
        normal: 1,
        runes: &[None],
    }),
    ..EMPTY
};

pub const UNIDENTIFIED_BASE: Fixture = Fixture {
    name: "UnidentifiedBase",
    text: "Item Class: Wands\nRarity: Rare\nVolatile Wand\n--------\nRequires: 113 Intelligence\n--------\nItem Level: 69\n--------\nGrants Skill: Level 15 Volatile Dead\n--------\nUnidentified\n",
    category: Some(ItemCategory::Wand),
    rarity: Some(Rarity::Rare),
    item_level: Some(69),
    requires: Some([0, 0, 0, 113]),
    ref_name: Some("Volatile Wand"),
    section_count: Some(5),
    skills: Some(1),
    unidentified: true,
    ..EMPTY
};

pub const UNIDENTIFIED_TIER: Fixture = Fixture {
    name: "UnidentifiedTier",
    text: "Item Class: Rings\nRarity: Magic\nSapphire Ring\n--------\nItem Level: 54\n--------\n{ Implicit Modifier — Elemental, Cold, Resistance }\n+23(20-30)% to Cold Resistance\n--------\nUnidentified (Tier 4)\n",
    category: Some(ItemCategory::Ring),
    rarity: Some(Rarity::Magic),
    item_level: Some(54),
    ref_name: Some("Volatile Wand"),
    section_count: Some(4),
    implicits: Some(1),
    unidentified: true,
    unidentified_tier: Some(4),
    ..EMPTY
};

pub const CHARM_QUALITY: Fixture = Fixture {
    name: "CharmQuality",
    text: "Item Class: Charms\nRarity: Magic\nSprouting Silver Charm of the Bountiful\n--------\nQuality: +14% (augmented)\nLasts 3.40 (augmented) Seconds\nConsumes 20 of 60 (augmented) Charges on use\nCurrently has 0 Charges\nYour speed is unaffected by Slows\n--------\nRequires: Level 37\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\nUsed when you are affected by a Slow — Unscalable Value\n--------\n{ Prefix Modifier \"Sprouting\" (Tier: 5) — Charm, Life }\nRecover 106(96-130) Life when Used\n{ Suffix Modifier \"of the Bountiful\" (Tier: 3) }\n51(47-54)% increased Charges\n--------\nUsed automatically when condition is met. Can only hold charges while in belt. Refill at Wells or by killing monsters.\n",
    category: Some(ItemCategory::Charm),
    rarity: Some(Rarity::Magic),
    item_level: Some(80),
    quality: Some(14),
    ref_name: Some("Silver Charm"),
    section_count: Some(7),
    implicits: Some(1),
    prefixes: Some(1),
    suffixes: Some(1),
    ..EMPTY
};

pub const BOW_THREE_AUGMENTS: Fixture = Fixture {
    name: "BowThreeAugments",
    text: "Item Class: Bows\nRarity: Rare\nOblivion Branch\nObliterator Bow\n--------\nQuality: +20% (augmented)\nPhysical Damage: 288-534 (augmented)\nFire Damage: 47-92 (fire)\nCritical Hit Chance: 8.45% (augmented)\nAttacks per Second: 1.27 (augmented)\n--------\nRequires: Level 78, 163 Dex\n--------\nSockets: S S S\n--------\nItem Level: 80\n--------\n38% increased Physical Damage (rune)\nBow Attacks fire an additional Arrow (rune)\n--------\n{ Implicit Modifier }\n50% reduced Projectile Range\n--------\n{ Prefix Modifier \"Cruel\" (Tier: 3) — Damage, Physical, Attack }\n151(135-154)% increased Physical Damage\n{ Desecrated Prefix Modifier \"Razor-sharp\" (Tier: 3) — Damage, Physical, Attack }\nAdds 21(16-24) to 39(28-42) Physical Damage\n{ Prefix Modifier \"Blasting\" (Tier: 3) — Damage, Elemental, Fire, Attack }\nAdds 47(47-59) to 92(74-97) Fire Damage\n{ Suffix Modifier \"of Renown\" (Tier: 2) — Attack, Speed }\n15(14-16)% increased Attack Speed\n{ Suffix Modifier \"of the Vampire\" (Tier: 1) — Life, Physical, Attack }\nLeeches 9.6(9-9.9)% of Physical Damage as Life\n{ Crafted Suffix Modifier \"of Calamity\" (Tier: 3) — Attack, Critical }\n+3.45(3.11-3.8)% to Critical Hit Chance\n--------\nCorrupted\n",
    category: Some(ItemCategory::Bow),
    rarity: Some(Rarity::Rare),
    item_level: Some(80),
    quality: Some(20),
    physical: Some(411.0),
    fire: Some(69.5),
    elemental: Some(69.5),
    crit: Some(8.45),
    aps: Some(1.27),
    requires: Some([78, 0, 163, 0]),
    ref_name: Some("Obliterator Bow"),
    section_count: Some(9),
    prefixes: Some(3),
    suffixes: Some(3),
    implicits: Some(1),
    rune_sockets: Some(Sockets {
        empty: 0,
        current: 3,
        available: 3,
        normal: 2,
        runes: &[
            Some("Perfect Iron Rune"),
            Some("Greater Iron Rune"),
            Some("Countess Seske's Rune of Archery"),
        ],
    }),
    ..EMPTY
};

pub const HEART_OF_THE_WELL: Fixture = Fixture {
    name: "HeartOfTheWell",
    text: "Item Class: Jewels\nRarity: Unique\nHeart of the Well\nDiamond\n--------\nLimited to: 1\n--------\nItem Level: 73\n--------\n{ Prefix Modifier \"Veiled\" }\nDesecrated Prefix\n{ Prefix Modifier \"Veiled\" }\nDesecrated Prefix\n{ Suffix Modifier \"Veiled\" }\nDesecrated Suffix\n{ Suffix Modifier \"Veiled\" }\nDesecrated Suffix\n{ Suffix Modifier \"Veiled\" }\nDesecrated Suffix\n--------\nCountless souls scream in agonising harmony,\nforever sinking under the weight of the newly dead.\n--------\nPlace into an allocated Jewel Socket on the Passive Skill Tree. Right click to remove from the Socket.\n",
    category: Some(ItemCategory::Jewel),
    rarity: Some(Rarity::Unique),
    item_level: Some(73),
    ref_name: Some("Heart of the Well"),
    section_count: Some(6),
    prefixes: Some(2),
    suffixes: Some(3),
    unrevealed: true,
    ..EMPTY
};

pub const HIGH_CRIT_WEAPON: Fixture = Fixture {
    name: "HighCritWeapon",
    text: "Item Class: Talismans\nRarity: Magic\nDevastating Spiny Talisman of Unmaking\n--------\nPhysical Damage: 60-99\nCritical Hit Chance: 15.95% (augmented)\nAttacks per Second: 1.25\n--------\nRequires: Level 67, 258 (augmented) Str, 195 (augmented) Int\n--------\nItem Level: 81\n--------\n{ Prefix Modifier \"Devastating\" (Tier: 1) — Damage, Elemental, Fire, Cold, Lightning }\n121(120-139)% increased Elemental Damage with Attacks\n{ Suffix Modifier \"of Unmaking\" (Tier: 1) — Attack, Critical }\n+4.95(4.41-5)% to Critical Hit Chance\n",
    category: Some(ItemCategory::Talisman),
    rarity: Some(Rarity::Magic),
    item_level: Some(81),
    physical: Some(79.5),
    crit: Some(15.95),
    aps: Some(1.25),
    requires: Some([67, 258, 0, 195]),
    ref_name: Some("Spiny Talisman"),
    section_count: Some(5),
    prefixes: Some(1),
    suffixes: Some(1),
    ..EMPTY
};

pub const BLOOD_MAGIC_HELMET: Fixture = Fixture {
    name: "BloodMagicHelmet",
    text: "Item Class: Helmets\nRarity: Unique\nMask of the Sanguimancer\nFace Mask\n--------\nEvasion Rating: 63 (augmented)\nEnergy Shield: 32 (augmented)\n--------\nRequires: Level 30, 10 Dex, 10 Int\n--------\nSockets: S\n--------\nItem Level: 82\n--------\n18% increased Armour, Evasion and Energy Shield (rune)\n--------\n{ Unique Modifier — Attribute }\n+13(10-20) to Strength\n{ Unique Modifier — Attribute }\n+17(10-20) to Intelligence\n{ Unique Modifier — Caster, Critical }\n21(20-40)% increased Critical Hit Chance for Spells\n{ Unique Modifier — Life, Mana }\nBlood Magic — Unscalable Value\n{ Unique Modifier — Evasion, Energy Shield }\n+21(20-25) to Evasion Rating\n+11(10-15) to maximum Energy Shield\n--------\nA terror of ancient times, his identity\nremains lost... but his power does not.\n",
    category: Some(ItemCategory::Helmet),
    rarity: Some(Rarity::Unique),
    energy_shield: Some(44),
    item_level: Some(82),
    requires: Some([30, 0, 10, 10]),
    ref_name: Some("Mask of the Sanguimancer"),
    section_count: Some(8),
    unique_affixes: Some(5),
    rolling_unique_affixes: Some(5),
    rune_sockets: Some(Sockets {
        empty: 0,
        current: 1,
        available: 1,
        normal: 1,
        runes: &[Some("Greater Iron Rune")],
    }),
    ..EMPTY
};

pub const MAGEBLOOD: Fixture = Fixture {
    name: "Mageblood",
    text: "Item Class: Belts\nRarity: Unique\nMageblood\nUtility Belt\n--------\nRequires: Level 55\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\n20% of Flask Recovery applied Instantly\n{ Implicit Modifier — Charm }\nHas 2(1-2) Charm Slots\n--------\n{ Unique Modifier }\nLegacy of Gold(...) — Unscalable Value\n{ Unique Modifier }\nLegacy of Silver(...) — Unscalable Value\n{ Unique Modifier }\nLegacy of Quicksilver(...) — Unscalable Value\n{ Unique Modifier }\nLegacy of Jade(...) — Unscalable Value\n{ Unique Modifier }\nAll Mage's Legacies have 39(25-50)% increased effect per duplicate Mage's Legacy you have\n--------\nRivers of power coursed through their veins.\nNow, that power is yours, for good or ill.\n",
    category: Some(ItemCategory::Belt),
    rarity: Some(Rarity::Unique),
    item_level: Some(81),
    requires: Some([55, 0, 0, 0]),
    ref_name: Some("Mageblood"),
    section_count: Some(6),
    unique_affixes: Some(5),
    rolling_unique_affixes: Some(5),
    ..EMPTY
};

pub const ALL: &[&Fixture] = &[
    &NORMAL_ITEM,
    &MAGIC_ITEM,
    &RARE_ITEM,
    &UNIQUE_ITEM,
    &RARE_WITH_IMPLICIT,
    &UNCUT_SKILL_GEM,
    &UNCUT_SPIRIT_GEM,
    &UNCUT_SUPPORT_GEM,
    &META_SKILL_GEM,
    &HIGH_DAMAGE_RARE_ITEM,
    &ARMOUR_HIGH_VALUE_RARE_ITEM,
    &WAND_RARE_ITEM,
    &NORMAL_SHIELD,
    &TWO_IMPLICIT_ITEM,
    &TWO_LINE_ONE_IMPLICIT_ITEM,
    &RARE_MAP,
    &RARE_MAP_FAKE_ALL_PROPS,
    &MAP8_MOD,
    &FRACTURED_ITEM,
    &FRACTURED_ITEM_NO_MOD_MARKED,
    &REQUIRES_ONE_ATTRIBUTE,
    &NEW_EXPLICIT_TYPE_DEFINITIONS,
    &ITEM_ALL_THE_MODIFIER_TYPES,
    &SPECTRE_INC_SPIRIT,
    &UNIDENTIFIED_BASE,
    &UNIDENTIFIED_TIER,
    &CHARM_QUALITY,
    &BOW_THREE_AUGMENTS,
    &HEART_OF_THE_WELL,
    &HIGH_CRIT_WEAPON,
    &BLOOD_MAGIC_HELMET,
    &MAGEBLOOD,
];
