// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (parseModifiers, parseStatsFromMod, parseFractured)
// and renderer/src/parser/advanced-mod-desc.ts @ a025aebe (MIT).
//! Modifier sections: the `{ … }` info lines of advanced descriptions, type suffixes and stat lines.

use super::stats::{self, Context};
use super::{Outcome, ParseError, ParseState, labels};
use crate::item::{
    Generation, ItemCategory, Modifier, ModifierInfo, ModifierType, UnknownModifier,
};

/// Line suffixes that give a modifier's type when there is no info line.
const SUFFIXES: [(&str, ModifierType); 6] = [
    (" (enchant)", ModifierType::Enchant),
    (" (implicit)", ModifierType::Implicit),
    (" (fractured)", ModifierType::Fractured),
    (" (crafted)", ModifierType::Crafted),
    (" (rune)", ModifierType::Rune),
    (" (desecrated)", ModifierType::Desecrated),
];
const ENCHANT: &str = " (enchant)";
const RUNE: &str = " (rune)";

/// Skills every item of a kind grants; not worth a modifier.
const BUILT_IN_SKILLS: [&str; 3] = [
    "Grants Skill: Parry",
    "Grants Skill: Raise Shield",
    "Grants Skill: Spear Throw",
];

/// A section of modifiers: with advanced descriptions, or enchants, runes or a granted skill.
pub fn modifiers(section: &[&str], state: &mut ParseState) -> Outcome {
    if state.item.rarity.is_none() {
        return Outcome::NotApplicable;
    }
    let Some(recognized) = section.iter().find(|line| {
        line.ends_with(ENCHANT)
            || line.ends_with(RUNE)
            || line.starts_with(labels::GRANTS_SKILL)
            || is_info_line(line)
    }) else {
        return Outcome::Skipped;
    };

    if is_info_line(recognized) {
        for (info_line, lines) in group_by_modifier(section) {
            let (mod_type, lines) = mod_type(&lines);
            let mut info = info_line_or_default(info_line, mod_type);
            if state.item.category == Some(ItemCategory::Relic)
                && info.mod_type == ModifierType::Explicit
            {
                info.mod_type = ModifierType::Sanctum;
            }
            parse_modifier(&lines, info, state);
            if mod_type == ModifierType::Veiled {
                state.item.unrevealed = true;
            }
        }
    } else {
        let (_, lines) = mod_type(section);
        let mod_type = if recognized.ends_with(ENCHANT) {
            ModifierType::Enchant
        } else if recognized.starts_with(labels::GRANTS_SKILL) {
            ModifierType::Skill
        } else {
            ModifierType::Rune
        };
        parse_modifier(&lines, ModifierInfo::new(mod_type), state);
    }
    Outcome::Parsed
}

/// Marks the item fractured when a modifier is.
pub fn fractured(state: &mut ParseState) -> Result<(), ParseError> {
    if state
        .item
        .modifiers
        .iter()
        .any(|modifier| modifier.info.mod_type == ModifierType::Fractured)
    {
        state.item.fractured = true;
    }
    Ok(())
}

fn is_info_line(line: &str) -> bool {
    line.starts_with('{') && line.ends_with('}')
}

/// Each info line with the lines up to the next. Nothing when the section does not start with one.
fn group_by_modifier<'s>(section: &[&'s str]) -> Vec<(&'s str, Vec<&'s str>)> {
    if !section.first().is_some_and(|line| is_info_line(line)) {
        return Vec::new();
    }
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in section {
        match groups.last_mut() {
            Some((_, lines)) if !is_info_line(line) => lines.push(line),
            _ => groups.push((line, Vec::new())),
        }
    }
    groups
}

/// The type the lines' suffix gives, and the lines without it.
pub(crate) fn mod_type<'s>(lines: &[&'s str]) -> (ModifierType, Vec<&'s str>) {
    if matches!(
        lines.first(),
        Some(&labels::VEILED_PREFIX | &labels::VEILED_SUFFIX)
    ) {
        return (ModifierType::Veiled, lines.to_vec());
    }
    for (suffix, mod_type) in SUFFIXES {
        if lines.iter().any(|line| line.ends_with(suffix)) {
            let lines = lines
                .iter()
                .map(|line| line.strip_suffix(suffix).unwrap_or(line))
                .collect();
            return (mod_type, lines);
        }
    }
    (ModifierType::Explicit, lines.to_vec())
}

/// An info line that does not match the pattern counts as missing (decision 31).
fn info_line_or_default(line: &str, mod_type: ModifierType) -> ModifierInfo {
    info_line(line, mod_type).unwrap_or_else(|| {
        tracing::debug!(line, "unknown modifier info line");
        ModifierInfo::new(mod_type)
    })
}

/// `{ Prefix Modifier "Name" (Tier: 1) — Tag, Tag — 20% Increased }`.
pub(crate) fn info_line(line: &str, mod_type: ModifierType) -> Option<ModifierInfo> {
    let inner = line.strip_prefix('{')?.strip_suffix('}')?;
    let mut parts = inner.split('—').map(str::trim);
    let head = parts.next().unwrap_or_default();
    let (second, third) = (parts.next(), parts.next());

    let caps = labels::MODIFIER_LINE.captures(head)?;
    let mut info = ModifierInfo::new(mod_type);
    let mut kind = caps.name("type").map_or("", |m| m.as_str());
    if let Some(rest) = kind.strip_prefix(labels::FRACTURED_MODIFIER) {
        kind = rest.trim();
        info.mod_type = ModifierType::Fractured;
    }
    for (label, mod_type) in [
        (labels::DESECRATED_MODIFIER, ModifierType::Desecrated),
        (labels::CRAFTED_MODIFIER, ModifierType::Crafted),
    ] {
        if let Some(rest) = kind.strip_prefix(label) {
            kind = rest.trim();
            if info.mod_type != ModifierType::Fractured {
                info.mod_type = mod_type;
            }
            break;
        }
    }
    match kind {
        labels::PREFIX_MODIFIER => info.generation = Some(Generation::Prefix),
        labels::SUFFIX_MODIFIER => info.generation = Some(Generation::Suffix),
        labels::CORRUPTED_MODIFIER => {
            info.generation = Some(Generation::Corrupted);
            info.mod_type = ModifierType::Enchant;
        }
        labels::IMPLICIT_MODIFIER => info.mod_type = ModifierType::Implicit,
        labels::ENCHANT_MODIFIER => info.mod_type = ModifierType::Enchant,
        labels::VAAL_UNIQUE_MODIFIER => info.generation = Some(Generation::Mutated),
        _ => {}
    }
    let positive = |name| {
        caps.name(name)
            .and_then(|m| m.as_str().parse().ok())
            .filter(|n| *n != 0)
    };
    info.name = caps
        .name("name")
        .map(|m| m.as_str().to_owned())
        .filter(|name| !name.is_empty());
    info.tier = positive("tier");
    info.rank = positive("rank");

    // The second part is tags, or the roll increase when there are no tags.
    let (tags, incr) = match (second, third) {
        (Some(tags), Some(incr)) => (Some(tags), Some(incr)),
        (Some(second), None) if increase(second).is_some() => (None, Some(second)),
        (second, _) => (second, None),
    };
    info.tags = tags
        .filter(|tags| !tags.is_empty())
        .map(|tags| tags.split(", ").map(str::to_owned).collect())
        .unwrap_or_default();
    info.roll_incr = incr.and_then(increase).and_then(|n| n.trim().parse().ok());
    Some(info)
}

/// The number of `"20% Increased"`.
fn increase(text: &str) -> Option<&str> {
    text.strip_suffix(labels::MODIFIER_INCREASED)
}

/// Matches the modifier's lines to stats and adds it to the item. Lines no stat matches are kept as unknown.
fn parse_modifier(lines: &[&str], info: ModifierInfo, state: &mut ParseState) {
    let mod_type = info.mod_type;
    let mut modifier = Modifier {
        info,
        stats: Vec::new(),
    };
    if mod_type != ModifierType::Veiled {
        let context = Context {
            category: state.item.category,
            rarity: state.item.rarity,
            ref_name: &state.item.base.ref_name,
        };
        let max_lines = state
            .data
            .max_matcher_lines()
            .max(state.trade.map_or(1, |trade| trade.max_stat_lines()));
        let unknown = stats::match_lines(lines, max_lines, |text, unscalable| {
            let Some(stat) =
                stats::parse_stat(text, unscalable, mod_type, context, state.data, state.trade)
            else {
                return false;
            };
            if !BUILT_IN_SKILLS.contains(&stat.stat.stat_ref.as_str()) {
                modifier.stats.push(stat);
            }
            true
        });
        state
            .item
            .unknown_modifiers
            .extend(unknown.into_iter().map(|text| UnknownModifier {
                text: text.to_owned(),
                mod_type,
            }));
    }
    state.item.modifiers.push(modifier);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;
    use crate::fixture_items::*;
    use crate::fixture_mods::MODS;
    use crate::item::Rarity;
    use crate::parser::sections;

    fn lines(text: &str) -> Vec<&str> {
        text.split('\n').collect()
    }

    // From EE2 specs/Parser/advanced-mod-desc.test.ts ("parseModType").
    #[test]
    fn mod_type_from_suffixes() {
        for (index, fixture) in MODS.iter().enumerate() {
            let (mod_type, _) = mod_type(&lines(fixture.text));
            // Types the info line gives may read as explicit from the suffixes.
            let allowed: &[ModifierType] = match fixture.mod_type {
                ModifierType::Implicit
                | ModifierType::Fractured
                | ModifierType::Desecrated
                | ModifierType::Crafted => &[ModifierType::Explicit, fixture.mod_type],
                other => &[other],
            };
            assert!(allowed.contains(&mod_type), "{index}: {mod_type:?}");
        }
    }

    // From EE2 specs/Parser/advanced-mod-desc.test.ts ("parseModInfoLine": type, generation, name, tags, tier).
    #[test]
    fn info_lines() {
        for (index, fixture) in MODS.iter().enumerate() {
            let (mod_type, lines) = mod_type(&lines(fixture.text));
            let info = info_line(lines[0], mod_type).unwrap();
            assert_eq!(info.mod_type, fixture.mod_type, "{index}: type");
            assert_eq!(info.generation, fixture.generation, "{index}: generation");
            assert_eq!(info.name.as_deref(), fixture.name, "{index}: name");
            assert_eq!(info.tags, fixture.tags, "{index}: tags");
            assert_eq!(info.tier, fixture.tier, "{index}: tier");
        }
    }

    #[test]
    fn info_line_with_roll_increase() {
        let info = info_line(
            "{ Implicit Modifier — Life — 20% Increased }",
            ModifierType::Explicit,
        )
        .unwrap();
        assert_eq!(info.mod_type, ModifierType::Implicit);
        assert_eq!(info.tags, ["Life"]);
        assert_eq!(info.roll_incr, Some(20.0));
        let untagged = info_line(
            "{ Implicit Modifier — 30% Increased }",
            ModifierType::Explicit,
        );
        assert_eq!(untagged.unwrap().roll_incr, Some(30.0));
        let corrupted = info_line("{ Corruption Enhancement }", ModifierType::Explicit).unwrap();
        assert_eq!(corrupted.mod_type, ModifierType::Enchant);
        assert_eq!(corrupted.generation, Some(Generation::Corrupted));
    }

    #[test]
    fn an_unknown_info_line_counts_as_missing() {
        assert_eq!(info_line("{ \"odd\" }", ModifierType::Explicit), None);
        assert_eq!(
            info_line_or_default("{ \"odd\" }", ModifierType::Rune),
            ModifierInfo::new(ModifierType::Rune)
        );
    }

    fn state_for<'d>(data: &'d GameData, fixture: &Fixture) -> ParseState<'d> {
        let mut state = ParseState::new(data);
        state.item.rarity = fixture.rarity;
        state.item.category = fixture.category;
        state.item.item_level = fixture.item_level;
        state
    }

    // From EE2 specs/Parser/modifiersParsers.test.ts ("[e2e] parseModifiers": each mod section is recognized).
    #[test]
    fn each_modifier_section_is_recognized() {
        let data = GameData::embedded().unwrap();
        let cases: [(&Fixture, &[usize]); 9] = [
            (&MAGIC_ITEM, &[4]),
            (&RARE_ITEM, &[4]),
            (&UNIQUE_ITEM, &[4]),
            (&RARE_WITH_IMPLICIT, &[3, 4]),
            (&HIGH_DAMAGE_RARE_ITEM, &[5, 6, 7]),
            (&ARMOUR_HIGH_VALUE_RARE_ITEM, &[5, 6]),
            (&WAND_RARE_ITEM, &[3, 4]),
            (&TWO_IMPLICIT_ITEM, &[3, 4]),
            (&TWO_LINE_ONE_IMPLICIT_ITEM, &[2, 3]),
        ];
        for (fixture, indexes) in cases {
            let sections = sections::split(fixture.text);
            let mut state = state_for(&data, fixture);
            for &index in indexes {
                assert_eq!(
                    modifiers(&sections[index], &mut state),
                    Outcome::Parsed,
                    "{} section {index}",
                    fixture.name
                );
            }
        }
    }

    // From EE2 specs/Parser/modifiersParsers.test.ts ("[e2e] parseModifiers": each mod section adds correct count).
    #[test]
    fn each_modifier_section_adds_its_modifiers() {
        let data = GameData::embedded().unwrap();
        let explicits = |f: &Fixture| {
            f.prefixes.unwrap_or(0) + f.suffixes.unwrap_or(0) + f.unique_affixes.unwrap_or(0)
        };
        let implicits = |f: &Fixture| f.implicits.unwrap_or(0);
        let cases: [(&Fixture, usize, u32); 17] = [
            (&MAGIC_ITEM, 4, explicits(&MAGIC_ITEM)),
            (&RARE_ITEM, 4, explicits(&RARE_ITEM)),
            (&UNIQUE_ITEM, 4, UNIQUE_ITEM.unique_affixes.unwrap()),
            (&RARE_WITH_IMPLICIT, 3, implicits(&RARE_WITH_IMPLICIT)),
            (&RARE_WITH_IMPLICIT, 4, explicits(&RARE_WITH_IMPLICIT)),
            (&HIGH_DAMAGE_RARE_ITEM, 5, 1),
            (&HIGH_DAMAGE_RARE_ITEM, 6, implicits(&HIGH_DAMAGE_RARE_ITEM)),
            (&HIGH_DAMAGE_RARE_ITEM, 7, explicits(&HIGH_DAMAGE_RARE_ITEM)),
            (&ARMOUR_HIGH_VALUE_RARE_ITEM, 5, 1),
            (
                &ARMOUR_HIGH_VALUE_RARE_ITEM,
                6,
                explicits(&ARMOUR_HIGH_VALUE_RARE_ITEM),
            ),
            (&WAND_RARE_ITEM, 3, implicits(&WAND_RARE_ITEM)),
            (&WAND_RARE_ITEM, 4, explicits(&WAND_RARE_ITEM)),
            (&NORMAL_SHIELD, 4, implicits(&NORMAL_SHIELD)),
            (&TWO_IMPLICIT_ITEM, 3, implicits(&TWO_IMPLICIT_ITEM)),
            (&TWO_IMPLICIT_ITEM, 4, explicits(&TWO_IMPLICIT_ITEM)),
            (
                &TWO_LINE_ONE_IMPLICIT_ITEM,
                2,
                implicits(&TWO_LINE_ONE_IMPLICIT_ITEM),
            ),
            (
                &TWO_LINE_ONE_IMPLICIT_ITEM,
                3,
                explicits(&TWO_LINE_ONE_IMPLICIT_ITEM),
            ),
        ];
        for (fixture, index, count) in cases {
            let sections = sections::split(fixture.text);
            let mut state = state_for(&data, fixture);
            assert_eq!(modifiers(&sections[index], &mut state), Outcome::Parsed);
            let name = format!("{} section {index}", fixture.name);
            assert_eq!(state.item.modifiers.len(), count as usize, "{name}");
            assert_eq!(state.item.unknown_modifiers, [], "{name}");
        }
    }

    /// A rare bow, as EE2's unit cases set it up.
    fn parse_bow_section<'d>(data: &'d GameData, text: &str) -> ParseState<'d> {
        let mut state = ParseState::new(data);
        state.item.rarity = Some(Rarity::Rare);
        state.item.category = Some(ItemCategory::Bow);
        assert_eq!(modifiers(&lines(text), &mut state), Outcome::Parsed);
        assert_eq!(state.item.unknown_modifiers, [], "{text}");
        state
    }

    // The cases below are from EE2 specs/Parser/modifiersParsers.test.ts ("[unit] parseModifiers").

    #[test]
    fn explicit_modifiers() {
        let data = GameData::embedded().unwrap();
        let state = parse_bow_section(
            &data,
            "{ Fractured Prefix Modifier \"Electrocuting\" (Tier: 2) — Damage, Elemental, Lightning, Attack }
Adds 10(1-16) to 273(239-300) Lightning Damage
{ Prefix Modifier \"Razor-sharp\" (Tier: 3) — Damage, Physical, Attack }
Adds 24(23-35) to 51(39-59) Physical Damage
{ Master Crafted Prefix Modifier \"Overpowering\" (Tier: 2) — Damage, Elemental, Attack }
109(100-119)% increased Elemental Damage with Attacks
{ Suffix Modifier \"of the Drought\" (Tier: 1) — Mana, Physical, Attack }
Leeches 7.59(7-7.9)% of Physical Damage as Mana
{ Desecrated Suffix Modifier \"of Siphoning\" (Tier: 3) — Mana }
Gain 21(21-27) Mana per enemy killed
{ Suffix Modifier \"of Acclaim\" (Tier: 1) — Attack, Speed }
18(17-19)% increased Attack Speed
",
        );
        let types: Vec<_> = state
            .item
            .modifiers
            .iter()
            .map(|m| m.info.mod_type)
            .collect();
        use ModifierType::*;
        assert_eq!(
            types,
            [
                Fractured, Explicit, Explicit, Explicit, Desecrated, Explicit
            ]
        );
    }

    #[test]
    fn implicit_modifiers() {
        let data = GameData::embedded().unwrap();
        let state = parse_bow_section(
            &data,
            "{ Implicit Modifier — Attack }\nLoads an additional bolt\n",
        );
        assert_eq!(state.item.modifiers.len(), 1);
        assert_eq!(
            state.item.modifiers[0].info.mod_type,
            ModifierType::Implicit
        );
    }

    #[test]
    fn granted_skill_modifiers() {
        let data = GameData::embedded().unwrap();
        let state = parse_bow_section(&data, "Grants Skill: Level 18 Cackling Companions\n");
        assert_eq!(state.item.modifiers.len(), 1);
        assert_eq!(state.item.modifiers[0].info.mod_type, ModifierType::Skill);
    }

    #[test]
    fn rune_modifiers() {
        let data = GameData::embedded().unwrap();
        let state = parse_bow_section(
            &data,
            "18% increased Physical Damage (rune)\nGain 24 Mana per enemy killed (rune)\n",
        );
        assert_eq!(state.item.modifiers.len(), 1);
        assert_eq!(state.item.modifiers[0].info.mod_type, ModifierType::Rune);
        assert_eq!(state.item.modifiers[0].stats.len(), 2);
    }

    #[test]
    fn enchant_modifiers() {
        let data = GameData::embedded().unwrap();
        parse_bow_section(
            &data,
            "45% increased Elemental Damage with Attacks (enchant)\n",
        );
    }

    #[test]
    fn new_enchant_modifiers() {
        let data = GameData::embedded().unwrap();
        let state = parse_bow_section(
            &data,
            "{ Enhancement }\nAllocates Core of the Guardian — Unscalable Value\n",
        );
        assert_eq!(state.item.modifiers.len(), 1);
        assert_eq!(state.item.modifiers[0].info.mod_type, ModifierType::Enchant);
        assert!(state.item.modifiers[0].stats[0].roll.unwrap().unscalable);
    }

    // Own cases.

    #[test]
    fn built_in_skills_add_no_stat() {
        let data = GameData::embedded().unwrap();
        let state = parse_bow_section(&data, "Grants Skill: Raise Shield");
        assert_eq!(state.item.modifiers.len(), 1);
        assert!(state.item.modifiers[0].stats.is_empty());
    }

    #[test]
    fn unknown_lines_are_kept() {
        let data = GameData::embedded().unwrap();
        let mut state = ParseState::new(&data);
        state.item.rarity = Some(Rarity::Rare);
        let section = lines("{ Prefix Modifier \"X\" (Tier: 1) }\nNo such stat 5\n");
        assert_eq!(modifiers(&section, &mut state), Outcome::Parsed);
        assert_eq!(
            state.item.unknown_modifiers,
            [UnknownModifier {
                text: "No such stat 5".to_owned(),
                mod_type: ModifierType::Explicit
            }]
        );
    }

    #[test]
    fn unrevealed_modifiers_mark_the_item() {
        let data = GameData::embedded().unwrap();
        let mut state = ParseState::new(&data);
        state.item.rarity = Some(Rarity::Rare);
        let section = lines("{ Prefix Modifier }\nDesecrated Prefix");
        assert_eq!(modifiers(&section, &mut state), Outcome::Parsed);
        assert!(state.item.unrevealed);
        assert_eq!(state.item.modifiers[0].info.mod_type, ModifierType::Veiled);
    }

    #[test]
    fn relic_explicits_are_sanctum_modifiers() {
        let data = GameData::embedded().unwrap();
        let mut state = ParseState::new(&data);
        state.item.rarity = Some(Rarity::Magic);
        state.item.category = Some(ItemCategory::Relic);
        let section = lines("{ Prefix Modifier }\n+10 to something unknown");
        modifiers(&section, &mut state);
        assert_eq!(state.item.modifiers[0].info.mod_type, ModifierType::Sanctum);
    }

    #[test]
    fn items_without_rarity_have_no_modifiers() {
        let data = GameData::embedded().unwrap();
        let mut state = ParseState::new(&data);
        assert_eq!(
            modifiers(&["{ Implicit Modifier }"], &mut state),
            Outcome::NotApplicable
        );
    }

    fn with_types(types: &[ModifierType]) -> ParseState<'static> {
        static DATA: std::sync::LazyLock<GameData> =
            std::sync::LazyLock::new(|| GameData::from_ndjson("", "").unwrap());
        let mut state = ParseState::new(&DATA);
        state.item.modifiers = types
            .iter()
            .map(|t| Modifier {
                info: ModifierInfo::new(*t),
                stats: Vec::new(),
            })
            .collect();
        state
    }

    // From EE2 specs/Parser/fractureParsers.test.ts.
    #[test]
    fn fractured_if_a_modifier_is() {
        use ModifierType::*;
        let mut state = with_types(&[Fractured, Explicit, Explicit]);
        fractured(&mut state).unwrap();
        assert!(state.item.fractured);
        let mut state = with_types(&[Implicit, Explicit]);
        fractured(&mut state).unwrap();
        assert!(!state.item.fractured);
    }
}
