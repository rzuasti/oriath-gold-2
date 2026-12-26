// Ported from Exiled Exchange 2 renderer/src/parser/meta.ts and modifiers.ts @ a025aebe (MIT).
//! Parsed item model shared by the parser, filters and UI.

use serde::{Deserialize, Serialize};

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
