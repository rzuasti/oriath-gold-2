// Ported from Exiled Exchange 2 renderer/public/data/en/client_strings.js @ a025aebe (MIT).
//! The game's English labels in item text, and the patterns built from them.

use std::sync::LazyLock;

use regex::Regex;

pub const ITEM_CLASS: &str = "Item Class: ";
pub const RARITY: &str = "Rarity: ";
pub const RARITY_NORMAL: &str = "Normal";
pub const RARITY_MAGIC: &str = "Magic";
pub const RARITY_RARE: &str = "Rare";
pub const RARITY_UNIQUE: &str = "Unique";
pub const RARITY_GEM: &str = "Gem";
pub const RARITY_CURRENCY: &str = "Currency";
pub const RARITY_QUEST: &str = "Quest";
pub const CANNOT_USE_ITEM: &str = "You cannot use this item. Its stats will be ignored";
pub const ITEM_LEVEL: &str = "Item Level: ";
pub const GEM_LEVEL: &str = "Level: ";
pub const STACK_SIZE: &str = "Stack Size: ";
pub const QUALITY: &str = "Quality: ";
pub const REQUIRES: &str = "Requires: ";
pub const PRICE_NOTE: &str = "Note: ";
pub const CORRUPTED: &str = "Corrupted";
pub const DOUBLE_CORRUPTED: &str = "Twice Corrupted";
pub const UNMODIFIABLE: &str = "Unmodifiable";
pub const MIRRORED: &str = "Mirrored";
pub const SANCTIFIED: &str = "Sanctified";
pub const FOIL_UNIQUE: &str = "Foil Unique";
pub const SUPERIOR: &str = "Superior ";
pub const EXCEPTIONAL: &str = "Exceptional ";
pub const GRANTS_SKILL: &str = "Grants Skill: ";
pub const UNSCALABLE_VALUE: &str = " — Unscalable Value";

// Advanced modifier descriptions.
pub const VEILED_PREFIX: &str = "Desecrated Prefix";
pub const VEILED_SUFFIX: &str = "Desecrated Suffix";
pub const PREFIX_MODIFIER: &str = "Prefix Modifier";
pub const SUFFIX_MODIFIER: &str = "Suffix Modifier";
pub const IMPLICIT_MODIFIER: &str = "Implicit Modifier";
pub const ENCHANT_MODIFIER: &str = "Enhancement";
pub const CORRUPTED_MODIFIER: &str = "Corruption Enhancement";
pub const CRAFTED_MODIFIER: &str = "Crafted";
pub const FRACTURED_MODIFIER: &str = "Fractured";
pub const DESECRATED_MODIFIER: &str = "Desecrated";
pub const VAAL_UNIQUE_MODIFIER: &str = "Vaal Unique Modifier";
/// `"20% Increased"`: the suffix after the number.
pub const MODIFIER_INCREASED: &str = "% Increased";

pub static UNIDENTIFIED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^Unidentified(?:\s*\(Tier\s*(?<tier>\d+)\))?$").expect("valid pattern")
});

pub static REQUIRES_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^Requires: \s*(?:Level[^\d,]*(?<level>\d+))?\D*(?:(?<str>\d+)[^\d,]*(Strength|Str))?\D*(?:(?<dex>\d+)[^\d,]*(Dexterity|Dex))?\D*(?:(?<int>\d+)[^\d,]*(Intelligence|Int))?$",
    )
    .expect("valid pattern")
});

/// `<<set:…>>` markup, which the game leaves in some names.
pub static MARKUP_SET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<<set:.+?>>").expect("valid pattern"));

/// `<if:…>{…}`, `<elif:…>{…}` and `<else>{…}` markup.
pub static MARKUP_CONDITION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<(if:.+?|elif:.+?|else)>\{(.+?)\}").expect("valid pattern"));

/// The `{ … }` line of a modifier, braces and tags removed: `Prefix Modifier "Name" (Tier: 1)`.
pub static MODIFIER_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^(?<type>[^"]+)(?:\s+"(?<name>[^"]*)")?(?:\s*\(Tier: (?<tier>\d+)\))?(?:\s*\(Rank: (?<rank>\d+)\))?$"#,
    )
    .expect("valid pattern")
});
