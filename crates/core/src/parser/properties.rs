// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (parseUnidentified, parseItemLevel,
// parseRequirements, parseGem, parseArmour, parseWeapon, parseCaster, parseQualityNested, parseFlask, parseJewelery,
// parseCharmSlots, parseSpirit, parseTimelostRadius, parseStackSize, parsePriceNote, parseCorrupted, parseFoil,
// parseMirrored, parseSanctified, applyElementalAdded) @ a025aebe (MIT).
//! Property sections: identification, levels, requirements, defences, weapon stats, quality, stack size, flags.

use super::{Outcome, ParseError, ParseState, labels};
use crate::item::{
    ArmourProps, Corruption, ItemCategory, Rarity, Requirements, StackSize, WeaponProps,
};

pub fn unidentified(section: &[&str], state: &mut ParseState) -> Outcome {
    let Some(caps) = labels::UNIDENTIFIED.captures(section[0]) else {
        return Outcome::Skipped;
    };
    state.item.unidentified = true;
    state.item.unidentified_tier = caps
        .name("tier")
        .and_then(|tier| tier.as_str().parse().ok());
    Outcome::Parsed
}

pub fn item_level(section: &[&str], state: &mut ParseState) -> Outcome {
    match section
        .iter()
        .find_map(|line| line.strip_prefix(labels::ITEM_LEVEL))
    {
        Some(level) => {
            state.item.item_level = number(level);
            Outcome::Parsed
        }
        None => Outcome::Skipped,
    }
}

pub fn requirements(section: &[&str], state: &mut ParseState) -> Outcome {
    if !section[0].starts_with(labels::REQUIRES) || state.item.category == Some(ItemCategory::Gem) {
        return Outcome::Skipped;
    }
    // A line the pattern does not know leaves the requirements unknown (decision 31).
    match labels::REQUIRES_LINE.captures(section[0]) {
        Some(caps) => {
            let value = |name| {
                caps.name(name)
                    .and_then(|m| m.as_str().parse().ok())
                    .unwrap_or(0)
            };
            state.item.requires = Some(Requirements {
                level: value("level"),
                str: value("str"),
                dex: value("dex"),
                int: value("int"),
            });
        }
        None => tracing::debug!(line = section[0], "unknown requirements line"),
    }
    Outcome::Parsed
}

pub fn gem(section: &[&str], state: &mut ParseState) -> Outcome {
    let level_line = match state.item.category {
        Some(ItemCategory::Gem) => 1,
        Some(ItemCategory::UncutGem) => 0,
        _ => return Outcome::NotApplicable,
    };
    match section
        .get(level_line)
        .and_then(|line| line.strip_prefix(labels::GEM_LEVEL))
    {
        Some(level) => {
            // "Level: 20 (Max)"
            state.item.gem_level = leading_number(level);
            quality(section, state);
            Outcome::Parsed
        }
        None => Outcome::Skipped,
    }
}

pub fn armour(section: &[&str], state: &mut ParseState) -> Outcome {
    let mut props = ArmourProps::default();
    let mut parsed = false;
    for line in section {
        let fields: [(&str, &mut Option<u32>); 5] = [
            (labels::ARMOUR, &mut props.armour),
            (labels::EVASION, &mut props.evasion),
            (labels::ENERGY_SHIELD, &mut props.energy_shield),
            (labels::BLOCK_CHANCE, &mut props.block),
            (labels::RUNIC_WARD, &mut props.ward),
        ];
        if let Some((value, field)) = fields
            .into_iter()
            .find_map(|(label, field)| Some((line.strip_prefix(label)?, field)))
        {
            *field = leading_number(value);
            parsed = true;
        }
    }
    if !parsed {
        return Outcome::Skipped;
    }
    quality(section, state);
    // A unique's defences are fixed: nothing to search by.
    if state.item.rarity != Some(Rarity::Unique) {
        state.item.armour = Some(props);
    }
    Outcome::Parsed
}

pub fn weapon(section: &[&str], state: &mut ParseState) -> Outcome {
    let mut props = WeaponProps::default();
    let mut parsed = false;
    for line in section {
        if let Some(value) = line.strip_prefix(labels::CRIT_CHANCE) {
            props.crit = leading_decimal(value);
        } else if let Some(value) = line.strip_prefix(labels::ATTACK_SPEED) {
            props.aps = leading_decimal(value);
        } else if let Some(value) = line.strip_prefix(labels::PHYSICAL_DAMAGE) {
            props.physical = damage(value);
        } else if let Some(value) = line.strip_prefix(labels::ELEMENTAL_DAMAGE) {
            props.elemental = damage(value);
        } else if let Some(value) = [
            labels::FIRE_DAMAGE,
            labels::COLD_DAMAGE,
            labels::LIGHTNING_DAMAGE,
        ]
        .into_iter()
        .find_map(|label| line.strip_prefix(label))
        {
            props.elemental = add(props.elemental, damage(value));
        } else if let Some(value) = line.strip_prefix(labels::RELOAD_SPEED) {
            props.reload = leading_decimal(value);
        } else if let Some(value) = line.strip_prefix(labels::BASE_SPIRIT) {
            props.spirit = leading_number(value);
        } else {
            continue;
        }
        parsed = true;
    }
    if !parsed {
        return Outcome::Skipped;
    }
    quality(section, state);
    // A unique's weapon stats are fixed: nothing to search by.
    if state.item.rarity != Some(Rarity::Unique) {
        state.item.weapon = Some(props);
    }
    Outcome::Parsed
}

/// A caster weapon's lone quality section.
pub fn caster(section: &[&str], state: &mut ParseState) -> Outcome {
    if !matches!(
        state.item.category,
        Some(ItemCategory::Wand | ItemCategory::Sceptre | ItemCategory::Staff)
    ) {
        return Outcome::NotApplicable;
    }
    if section.len() == 1 && section[0].starts_with(labels::QUALITY) {
        quality(section, state);
        Outcome::Parsed
    } else {
        Outcome::Skipped
    }
}

/// Quality of items whose quality line shares a section with other text (jewellery, charms, flasks, jewels).
/// Reads the first section with a quality line and leaves it for the steps that consume it.
pub fn other_quality(section: &[&str], state: &mut ParseState) -> Outcome {
    if section.iter().any(|line| line.starts_with(labels::QUALITY)) {
        quality(section, state);
        Outcome::NotApplicable
    } else {
        Outcome::Skipped
    }
}

/// The quality line of a section, and the catalyst kind of jewellery and jewels.
pub fn quality(section: &[&str], state: &mut ParseState) {
    let Some(line) = section
        .iter()
        .find(|line| line.starts_with(labels::QUALITY))
    else {
        return;
    };
    // "Quality: +20% (augmented)"
    state.item.quality = leading_number(&line[labels::QUALITY.len()..]);
    if matches!(
        state.item.category,
        Some(ItemCategory::Ring | ItemCategory::Amulet | ItemCategory::Jewel)
    ) {
        state.item.quality_type = labels::CATALYSTS
            .iter()
            .find(|(_, words)| words.iter().any(|word| line.contains(word)))
            .map(|(kind, _)| *kind);
    }
}

/// Flask effects: kept out of the modifiers.
pub fn flask(section: &[&str], _state: &mut ParseState) -> Outcome {
    let (prefix, suffix) = labels::FLASK_CHARGES;
    let charges = |line: &&str| {
        line.strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(suffix))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    if section.iter().any(charges) {
        Outcome::Parsed
    } else {
        Outcome::Skipped
    }
}

/// The quality section of rings, amulets and belts: kept out of the modifiers.
pub fn jewellery(section: &[&str], state: &mut ParseState) -> Outcome {
    if !matches!(
        state.item.category,
        Some(ItemCategory::Amulet | ItemCategory::Ring | ItemCategory::Belt)
    ) {
        return Outcome::NotApplicable;
    }
    // Also "Quality (Life Modifiers): …".
    let label = labels::QUALITY.trim_end_matches([':', ' ']);
    consume_if(section.iter().any(|line| line.starts_with(label)))
}

/// A belt's charm slots: kept out of the modifiers.
pub fn charm_slots(section: &[&str], state: &mut ParseState) -> Outcome {
    consume_for(section, state, ItemCategory::Belt, labels::CHARM_SLOTS)
}

/// A sceptre's spirit: kept out of the modifiers.
pub fn spirit(section: &[&str], state: &mut ParseState) -> Outcome {
    consume_for(section, state, ItemCategory::Sceptre, labels::BASE_SPIRIT)
}

/// A jewel's radius: kept out of the modifiers.
pub fn jewel_radius(section: &[&str], state: &mut ParseState) -> Outcome {
    consume_for(section, state, ItemCategory::Jewel, labels::TIMELESS_RADIUS)
}

fn consume_for(
    section: &[&str],
    state: &ParseState,
    category: ItemCategory,
    label: &str,
) -> Outcome {
    if state.item.category != Some(category) {
        return Outcome::NotApplicable;
    }
    consume_if(section.iter().any(|line| line.starts_with(label)))
}

fn consume_if(found: bool) -> Outcome {
    if found {
        Outcome::Parsed
    } else {
        Outcome::Skipped
    }
}

/// Fire, cold and lightning damage that modifiers add, on weapons with elemental damage.
pub fn elemental_added(state: &mut ParseState) -> Result<(), ParseError> {
    let item = &mut state.item;
    let Some(weapon) = item.weapon.as_mut() else {
        return Ok(());
    };
    if weapon.elemental.is_none_or(|e| e == 0.0) || item.rarity == Some(Rarity::Unique) {
        return Ok(());
    }
    for sum in &item.stats {
        let field = match sum.stat.stat_ref.as_str() {
            "Adds # to # Fire Damage" => &mut weapon.fire,
            "Adds # to # Cold Damage" => &mut weapon.cold,
            "Adds # to # Lightning Damage" => &mut weapon.lightning,
            _ => continue,
        };
        for source in &sum.sources {
            *field = add(*field, source.contributes.map(|roll| roll.value));
        }
    }
    Ok(())
}

/// Average damage of `"35-72"`, summed over parts like `"27-36 (fire), 9-13 (cold)"`.
fn damage(text: &str) -> Option<f64> {
    text.split(", ")
        .map(|part| {
            let values = part
                .split(labels::HYPHEN)
                .map(|n| {
                    n.chars()
                        .filter(char::is_ascii_digit)
                        .collect::<String>()
                        .parse::<f64>()
                        .ok()
                })
                .collect::<Option<Vec<_>>>()?;
            match values[..] {
                [a, b] => Some((a + b) / 2.0),
                [a, ..] => Some(a),
                [] => None,
            }
        })
        .sum()
}

/// A sum where a missing value counts as nothing, unless both are missing.
fn add(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (None, None) => None,
        _ => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
    }
}

pub fn stack_size(section: &[&str], state: &mut ParseState) -> Outcome {
    let stackable = matches!(
        state.item.category,
        Some(ItemCategory::Currency | ItemCategory::MapFragment)
    );
    if state.item.rarity != Some(Rarity::Normal) && !stackable {
        return Outcome::NotApplicable;
    }
    let Some(rest) = section[0].strip_prefix(labels::STACK_SIZE) else {
        return Outcome::Skipped;
    };
    // "Stack Size: 2,448/40": digits only, the thousands separator varies.
    let digits: String = rest
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '/')
        .collect();
    let mut parts = digits.split('/').map(str::parse::<u32>);
    if state.item.base.ref_name != "Idol of Estazunti"
        && let (Some(Ok(value)), Some(Ok(max))) = (parts.next(), parts.next())
    {
        state.item.stack_size = Some(StackSize { value, max });
    }
    Outcome::Parsed
}

pub fn price_note(section: &[&str], state: &mut ParseState) -> Outcome {
    match section
        .iter()
        .find_map(|line| line.strip_prefix(labels::PRICE_NOTE))
    {
        Some(note) => {
            state.item.note = Some(note.to_owned());
            Outcome::Parsed
        }
        None => Outcome::Skipped,
    }
}

pub fn corrupted(section: &[&str], state: &mut ParseState) -> Outcome {
    let item = &mut state.item;
    match section[0].trim() {
        labels::CORRUPTED => item.corrupted = Some(Corruption { twice: false }),
        labels::DOUBLE_CORRUPTED => item.corrupted = Some(Corruption { twice: true }),
        _ if section[0] == labels::UNMODIFIABLE => {
            item.corrupted = Some(Corruption { twice: false });
            item.unmodifiable = true;
        }
        _ => return Outcome::Skipped,
    }
    Outcome::Parsed
}

pub fn foil(section: &[&str], state: &mut ParseState) -> Outcome {
    if state.item.rarity != Some(Rarity::Unique) {
        return Outcome::NotApplicable;
    }
    flag(section, labels::FOIL_UNIQUE, &mut state.item.foil)
}

pub fn mirrored(section: &[&str], state: &mut ParseState) -> Outcome {
    single_line_flag(section, labels::MIRRORED, &mut state.item.mirrored)
}

pub fn sanctified(section: &[&str], state: &mut ParseState) -> Outcome {
    single_line_flag(section, labels::SANCTIFIED, &mut state.item.sanctified)
}

fn flag(section: &[&str], label: &str, field: &mut bool) -> Outcome {
    if section[0] == label {
        *field = true;
        Outcome::Parsed
    } else {
        Outcome::Skipped
    }
}

fn single_line_flag(section: &[&str], label: &str, field: &mut bool) -> Outcome {
    if section.len() == 1 {
        flag(section, label, field)
    } else {
        Outcome::Skipped
    }
}

/// A whole-text number; `None` if the text is not one.
fn number(text: &str) -> Option<u32> {
    text.trim().parse().ok()
}

/// The decimal a text starts with, as `parseFloat` reads it: "5.00% (augmented)" is 5.
fn leading_decimal(text: &str) -> Option<f64> {
    let text = text.trim_start();
    let end = text
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(text.len());
    text[..end].parse().ok()
}

/// The number a text starts with, after an optional `+`, as `parseInt` reads it: "+20% (augmented)" is 20.
pub(crate) fn leading_number(text: &str) -> Option<u32> {
    let text = text.trim_start().trim_start_matches('+');
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text[..end].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;

    fn state(data: &GameData) -> ParseState<'_> {
        ParseState::new(data)
    }

    // From EE2 specs/Parser/sectionUnit.test.ts ("Parse Unidentified Sections").
    #[test]
    fn unidentified_with_and_without_tier() {
        let data = GameData::from_ndjson("", "").unwrap();
        let mut plain = state(&data);
        assert_eq!(unidentified(&["Unidentified"], &mut plain), Outcome::Parsed);
        assert!(plain.item.unidentified);
        assert_eq!(plain.item.unidentified_tier, None);

        let mut tiered = state(&data);
        assert_eq!(
            unidentified(&["Unidentified (Tier 4)"], &mut tiered),
            Outcome::Parsed
        );
        assert_eq!(tiered.item.unidentified_tier, Some(4));

        for lines in [
            &["Item Level: 54"][..],
            &[
                "{ Implicit Modifier — Elemental, Cold, Resistance }",
                "+23(20-30)% to Cold Resistance",
            ],
            &["Item Class: Rings", "Rarity: Magic", "Sapphire Ring"],
        ] {
            let mut other = state(&data);
            assert_eq!(unidentified(lines, &mut other), Outcome::Skipped);
            assert!(!other.item.unidentified);
        }
    }

    // From EE2 specs/Parser/parsers.test.ts ("en requires regex works").
    #[test]
    fn requirements_line() {
        let data = GameData::from_ndjson("", "").unwrap();
        let mut parsed = state(&data);
        assert_eq!(
            requirements(&["Requires: Level 28, 57 (augmented) Str"], &mut parsed),
            Outcome::Parsed
        );
        assert_eq!(
            parsed.item.requires,
            Some(Requirements {
                level: 28,
                str: 57,
                dex: 0,
                int: 0
            })
        );
    }

    #[test]
    fn requirements_without_values_read_as_zero() {
        let data = GameData::from_ndjson("", "").unwrap();
        let mut parsed = state(&data);
        assert_eq!(
            requirements(&["Requires: something new"], &mut parsed),
            Outcome::Parsed
        );
        assert_eq!(parsed.item.requires, Some(Requirements::default()));
        assert_eq!(leading_number("+20% (augmented)"), Some(20));
        assert_eq!(leading_number("20 (Max)"), Some(20));
        assert_eq!(number("x"), None);
    }
}
