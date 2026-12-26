// Ported from Exiled Exchange 2 renderer/public/data/en/client_strings.js @ a025aebe (MIT).
//! The game's English labels in item text, and the patterns built from them.

use std::sync::LazyLock;

use regex::Regex;

use crate::item::QualityType;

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
// Properties.
pub const PHYSICAL_DAMAGE: &str = "Physical Damage: ";
pub const ELEMENTAL_DAMAGE: &str = "Elemental Damage: ";
pub const LIGHTNING_DAMAGE: &str = "Lightning Damage: ";
pub const COLD_DAMAGE: &str = "Cold Damage: ";
pub const FIRE_DAMAGE: &str = "Fire Damage: ";
pub const CRIT_CHANCE: &str = "Critical Hit Chance: ";
pub const ATTACK_SPEED: &str = "Attacks per Second: ";
pub const RELOAD_SPEED: &str = "Reload Time: ";
pub const ARMOUR: &str = "Armour: ";
pub const EVASION: &str = "Evasion Rating: ";
pub const ENERGY_SHIELD: &str = "Energy Shield: ";
pub const RUNIC_WARD: &str = "Runic Ward: ";
pub const BLOCK_CHANCE: &str = "Block chance: ";
pub const BASE_SPIRIT: &str = "Spirit: ";
pub const CHARM_SLOTS: &str = "Charm Slots: ";
pub const TIMELESS_RADIUS: &str = "Radius: ";
pub const SOCKETS: &str = "Sockets: ";
pub const HYPHEN: char = '-';

// Waystones, trials, logbooks.
pub const WAYSTONE_MONSTER_LEVEL: &str = "Monster Level: ";
pub const WAYSTONE_REVIVES: &str = "Revives Available: ";
pub const WAYSTONE_PACK_SIZE: &str = "Pack Size: ";
pub const WAYSTONE_MAGIC_MONSTERS: &str = "Magic Monsters: ";
pub const WAYSTONE_RARE_MONSTERS: &str = "Rare Monsters: ";
pub const WAYSTONE_DROP_CHANCE: &str = "Waystone Drop Chance: ";
pub const WAYSTONE_RARITY: &str = "Item Rarity: ";
pub const WAYSTONE_MONSTER_RARITY: &str = "Monster Rarity: ";
pub const WAYSTONE_EFFECTIVENESS: &str = "Monster Effectiveness: ";
pub const AREA_LEVEL: &str = "Area Level: ";
pub const TRIAL_COUNT: &str = "Number of Trials: ";
pub const ULTIMATUM_VICTORIOUS: &str = "Victorious";
pub const ULTIMATUM_COWARDLY: &str = "Cowardly";
pub const ULTIMATUM_DEADLY: &str = "Deadly";
/// `Currently has 3 Charges`.
pub const FLASK_CHARGES: (&str, &str) = ("Currently has ", " Charges");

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

/// Catalyst kinds by the words of their quality line, in the data's order (the first match wins).
pub const CATALYSTS: [(QualityType, &[&str]); 13] = [
    (QualityType::Attribute, &["Attribute"]),
    (
        QualityType::Defences,
        &["Armour", "Evasion", "Energy Shield"],
    ),
    (QualityType::Chaos, &["Chaos"]),
    (QualityType::Lightning, &["Lightning"]),
    (QualityType::Life, &["Life"]),
    (QualityType::Minion, &["Minion"]),
    (QualityType::Mana, &["Mana"]),
    (QualityType::Attack, &["Attack"]),
    (QualityType::Caster, &["Caster"]),
    (QualityType::Speed, &["Speed"]),
    (QualityType::Cold, &["Cold"]),
    (QualityType::Physical, &["Physical"]),
    (QualityType::Fire, &["Fire"]),
];

/// The `{ … }` line of a modifier, braces and tags removed: `Prefix Modifier "Name" (Tier: 1)`.
pub static MODIFIER_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^(?<type>[^"]+)(?:\s+"(?<name>[^"]*)")?(?:\s*\(Tier: (?<tier>\d+)\))?(?:\s*\(Rank: (?<rank>\d+)\))?$"#,
    )
    .expect("valid pattern")
});

#[cfg(test)]
mod tests {
    use super::*;

    /// Normal and refined catalysts in the data carry the kinds of [`CATALYSTS`], in its order.
    #[test]
    fn catalysts_match_the_data() {
        let expected: Vec<String> = CATALYSTS
            .iter()
            .map(|(kind, _)| {
                serde_json::to_value(kind)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        for group in ["catalyst", "jewel_catalyst"] {
            let found: Vec<String> = crate::data::ITEMS
                .lines()
                .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
                .filter_map(|item| {
                    let tags = item["tags"].as_array()?.clone();
                    (tags.first()?.as_str()? == group)
                        .then(|| tags.get(1)?.as_str().map(str::to_owned))?
                })
                .collect();
            assert_eq!(found, expected, "{group}");
        }
    }
}
