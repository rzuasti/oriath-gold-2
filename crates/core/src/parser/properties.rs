// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (parseUnidentified, parseItemLevel,
// parseRequirements, parseGem, parseQualityNested, parseStackSize, parsePriceNote, parseCorrupted, parseFoil,
// parseMirrored, parseSanctified) @ a025aebe (MIT).
//! Sections that hold one property each: identification, levels, requirements, stack size, flags.

use super::{Outcome, ParseState, labels};
use crate::item::{Corruption, ItemCategory, Rarity, Requirements, StackSize};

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

/// The quality line of a section that another step parses.
pub fn quality(section: &[&str], state: &mut ParseState) {
    if let Some(line) = section
        .iter()
        .find_map(|line| line.strip_prefix(labels::QUALITY))
    {
        // "Quality: +20% (augmented)"
        state.item.quality = leading_number(line);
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

/// The number a text starts with, after an optional `+`, as `parseInt` reads it: "+20% (augmented)" is 20.
fn leading_number(text: &str) -> Option<u32> {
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
