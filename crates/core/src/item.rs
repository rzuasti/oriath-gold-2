// Ported from Exiled Exchange 2 renderer/src/parser/ParsedItem.ts, meta.ts and modifiers.ts @ a025aebe (MIT).
//! Parsed item model shared by the parser, filters and UI.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::data::BaseType;

/// What the parser reads from an item's text.
#[derive(Debug, Clone, Serialize)]
pub struct Item<'d> {
    /// The data record: the base type, or the unique or gem itself. Owned when it comes from the trade site's lists.
    pub base: Cow<'d, BaseType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity: Option<Rarity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<ItemCategory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires: Option<Requirements>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gem_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_size: Option<StackSize>,
    pub unidentified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unidentified_tier: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrupted: Option<Corruption>,
    pub unmodifiable: bool,
    pub mirrored: bool,
    pub sanctified: bool,
    pub foil: bool,
    /// The price note the owner set, as the game shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl<'d> Item<'d> {
    /// An item with nothing read yet.
    pub fn new(base: &'d BaseType) -> Self {
        Self {
            base: Cow::Borrowed(base),
            rarity: None,
            category: None,
            item_level: None,
            requires: None,
            quality: None,
            gem_level: None,
            stack_size: None,
            unidentified: false,
            unidentified_tier: None,
            corrupted: None,
            unmodifiable: false,
            mirrored: false,
            sanctified: false,
            foil: false,
            note: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Requirements {
    pub level: u32,
    pub str: u32,
    pub dex: u32,
    pub int: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StackSize {
    pub value: u32,
    pub max: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Corruption {
    pub twice: bool,
}

/// Item category, named by the strings in the game data (the trade query keys on them).
///
/// PoE 1 categories are left out. Anything else in the data reads as `Unknown`; a data test fails on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemCategory {
    #[serde(rename = "Active Skill Gem")]
    ActiveSkillGem,
    Amulet,
    AssassinCoin,
    Belt,
    #[serde(rename = "Body Armour")]
    BodyArmour,
    Boots,
    Bow,
    Breachstone,
    #[serde(rename = "BrequelFruit")]
    Wombgift,
    Buckler,
    Charm,
    CrestShield,
    Crossbow,
    Currency,
    Dagger,
    ExpeditionLogbook,
    Flail,
    Flask,
    Focus,
    Gloves,
    Helmet,
    Incubator,
    Jewel,
    Map,
    MapFragment,
    MetaSkillGem,
    MiscMapItem,
    Omen,
    #[serde(rename = "One Hand Axe")]
    OneHandAxe,
    #[serde(rename = "One Hand Mace")]
    OneHandMace,
    #[serde(rename = "One Hand Sword")]
    OneHandSword,
    PinnacleKey,
    QuestItem,
    Quiver,
    Relic,
    Ring,
    Sceptre,
    /// Tower shields; the data calls them "Shield".
    #[serde(rename = "Shield")]
    TowerShield,
    SoulCore,
    Spear,
    Staff,
    #[serde(rename = "Support Skill Gem")]
    SupportSkillGem,
    Talisman,
    Targe,
    #[serde(rename = "TowerAugment")]
    Tablet,
    #[serde(rename = "TrapTool")]
    Trap,
    #[serde(rename = "Two Hand Axe")]
    TwoHandAxe,
    #[serde(rename = "Two Hand Mace")]
    TwoHandMace,
    #[serde(rename = "Two Hand Sword")]
    TwoHandSword,
    #[serde(rename = "UncutSkillGem")]
    UncutGem,
    VaultKey,
    Wand,
    Warstaff,
    /// Skill gems; set from the rarity line, not from the data.
    Gem,
    #[serde(other)]
    Unknown,
}

/// Where a modifier comes from; also the groups of a stat's trade ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModifierType {
    Pseudo,
    Explicit,
    Implicit,
    Crafted,
    Enchant,
    Veiled,
    Fractured,
    Rune,
    Sanctum,
    Desecrated,
    Skill,
}
