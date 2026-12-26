// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (parseClipboard, the parser list) @ a025aebe (MIT).
//! Turns the text the game copies (Ctrl+C) into an [`Item`].
//!
//! The text is split into sections, the first read as the name plate, then each step runs in order. A section step
//! reads at most one section, and a section is read by at most one step.

mod header;
mod labels;
mod lookup;
mod modifiers;
mod properties;
mod sections;
mod stats;
mod sums;

use crate::data::{BaseType, GameData, TradeData};
use crate::item::Item;

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("item text is too large ({bytes} bytes, {lines} lines)")]
    TooLarge { bytes: usize, lines: usize },
    #[error("not an item: no item class or rarity line")]
    NotAnItem,
    #[error("unknown item: {name}")]
    UnknownItem { name: String },
}

/// Parses copied item text. `trade` adds the trade site's lists as a fallback for what `data` lacks.
pub fn parse<'d>(
    text: &str,
    data: &'d GameData,
    trade: Option<&'d TradeData>,
) -> Result<Item<'d>, ParseError> {
    let text = sections::clean(text)?;
    let mut sections = sections::split(&text);
    if sections.is_empty() {
        return Err(ParseError::NotAnItem);
    }
    // "You cannot use this item" goes between the name plate's header and name; move the rest after it.
    if sections[0].get(2) == Some(&labels::CANNOT_USE_ITEM) && sections.len() > 1 {
        let mut first = sections.remove(0);
        first.truncate(2);
        first.extend_from_slice(&sections[0]);
        sections[0] = first;
    }

    let mut state = ParseState::new(data);
    state.trade = trade;
    header::name_plate(&sections.remove(0), &mut state)?;
    for step in STEPS {
        match step {
            Step::Whole(step) => step(&mut state)?,
            Step::Section(step) => {
                for index in 0..sections.len() {
                    match step(&sections[index], &mut state) {
                        Outcome::Parsed => {
                            sections.remove(index);
                            break;
                        }
                        Outcome::NotApplicable => break,
                        Outcome::Skipped => {}
                    }
                }
            }
        }
    }
    Ok(state.item)
}

/// The record an item points at until the lookup finds its own.
static NO_BASE: BaseType = BaseType::NONE;

/// The item while it is parsed, with the names the lookup still needs.
pub(crate) struct ParseState<'d> {
    data: &'d GameData,
    trade: Option<&'d TradeData>,
    item: Item<'d>,
    name: String,
    base_type: Option<String>,
}

impl<'d> ParseState<'d> {
    fn new(data: &'d GameData) -> Self {
        Self {
            data,
            trade: None,
            item: Item::new(&NO_BASE),
            name: String::new(),
            base_type: None,
        }
    }
}

/// What a section step did with a section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Parsed,
    /// Not this section; try the next.
    Skipped,
    /// Not for this item; skip the step.
    NotApplicable,
}

enum Step {
    Section(fn(&[&str], &mut ParseState) -> Outcome),
    Whole(fn(&mut ParseState) -> Result<(), ParseError>),
}

/// The steps, in EE2's order; steps for PoE 1 and out-of-scope features are left out.
const STEPS: &[Step] = &[
    Step::Section(properties::unidentified),
    Step::Whole(header::quality_prefixes),
    Step::Whole(header::magic_name),
    Step::Whole(lookup::find_in_database),
    Step::Section(properties::item_level),
    Step::Section(properties::requirements),
    Step::Section(properties::gem),
    Step::Section(properties::price_note),
    Step::Section(properties::stack_size),
    Step::Section(properties::corrupted),
    Step::Section(properties::foil),
    Step::Section(properties::mirrored),
    Step::Section(properties::sanctified),
    // Enchants, runes, implicits, a granted skill, explicits.
    Step::Section(modifiers::modifiers),
    Step::Section(modifiers::modifiers),
    Step::Section(modifiers::modifiers),
    Step::Section(modifiers::modifiers),
    Step::Section(modifiers::modifiers),
    Step::Whole(sums::sum_stats),
    Step::Whole(modifiers::fractured),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture_items::*;
    use crate::item::{ItemCategory, ModifierType, Requirements};

    fn data() -> GameData {
        GameData::embedded().unwrap()
    }

    /// EE2 loads the trade-site snapshots in every parser test.
    fn trade() -> TradeData {
        TradeData::from_api(
            include_str!("../tests/fixtures/trade/items.json"),
            include_str!("../tests/fixtures/trade/stats.json"),
        )
        .unwrap()
    }

    // From EE2 specs/Parser/parsers.test.ts ("itemTextToSections": "standard item").
    #[test]
    fn standard_items_split_into_their_sections() {
        for fixture in [
            &RARE_ITEM,
            &MAGIC_ITEM,
            &NORMAL_ITEM,
            &UNIQUE_ITEM,
            &RARE_WITH_IMPLICIT,
            &HIGH_DAMAGE_RARE_ITEM,
            &ARMOUR_HIGH_VALUE_RARE_ITEM,
            &WAND_RARE_ITEM,
        ] {
            let count = sections::split(fixture.text).len() as u32;
            assert_eq!(Some(count), fixture.section_count, "{}", fixture.name);
        }
    }

    // From EE2 specs/Parser/parsers.test.ts ("items parse requirements").
    #[test]
    fn items_parse_requirements() {
        let data = data();
        for fixture in [
            &NORMAL_ITEM,
            &MAGIC_ITEM,
            &RARE_ITEM,
            &UNIQUE_ITEM,
            &RARE_WITH_IMPLICIT,
            &HIGH_DAMAGE_RARE_ITEM,
            &ARMOUR_HIGH_VALUE_RARE_ITEM,
            &WAND_RARE_ITEM,
            &REQUIRES_ONE_ATTRIBUTE,
        ] {
            let sections = sections::split(fixture.text);
            let section = sections
                .iter()
                .find(|s| s.iter().any(|l| l.starts_with(labels::REQUIRES)))
                .unwrap();
            let mut state = ParseState::new(&data);
            assert_eq!(
                properties::requirements(section, &mut state),
                Outcome::Parsed
            );
            let [level, str, dex, int] = fixture.requires.unwrap();
            assert_eq!(
                state.item.requires,
                Some(Requirements {
                    level,
                    str,
                    dex,
                    int
                }),
                "{}",
                fixture.name
            );
        }
    }

    // From EE2 specs/Parser/skillGem.test.ts ("isItemMissingItemClass").
    #[test]
    fn meta_gems_have_no_item_class_line() {
        let data = data();
        let trade = trade();
        let meta = parse(META_SKILL_GEM.text, &data, Some(&trade)).unwrap();
        assert_eq!(meta.category, Some(ItemCategory::Gem));
        assert_eq!(meta.gem_level, META_SKILL_GEM.gem_level);
        assert!(matches!(
            parse("Item Text\nRarity: Rare\nSomething", &data, None),
            Err(ParseError::NotAnItem)
        ));
    }

    // From EE2 specs/Parser/skillGem.test.ts ("Uncut gems parse correctly").
    #[test]
    fn uncut_gems_are_currency_without_a_gem_level() {
        let (data, trade) = (data(), trade());
        for fixture in [&UNCUT_SKILL_GEM, &UNCUT_SPIRIT_GEM, &UNCUT_SUPPORT_GEM] {
            let item = parse(fixture.text, &data, Some(&trade)).unwrap();
            assert_eq!(
                item.category,
                Some(ItemCategory::Currency),
                "{}",
                fixture.name
            );
            assert_eq!(item.gem_level, None, "{}", fixture.name);
        }
    }

    // From EE2 specs/Parser/integration.test.ts ("parses filter resolve strat").
    #[test]
    fn filter_resolver_picks_the_stat_for_the_item() {
        let (data, trade) = (data(), trade());
        let item = parse(BLOOD_MAGIC_HELMET.text, &data, Some(&trade)).unwrap();
        let sum = item
            .stats
            .iter()
            .find(|sum| sum.stat.stat_ref == "Blood Magic")
            .unwrap();
        assert_eq!(
            sum.stat.trade.ids,
            [(
                ModifierType::Explicit,
                vec!["explicit.stat_2801937280".to_owned()]
            )]
            .into()
        );
    }

    // From EE2 specs/Parser/integration.test.ts ("parses Mageblood unique affixes").
    #[test]
    fn mageblood_legacies_have_rolls() {
        let (data, trade) = (data(), trade());
        let item = parse(MAGEBLOOD.text, &data, Some(&trade)).unwrap();
        let legacies: Vec<_> = item
            .modifiers
            .iter()
            .filter(|m| m.stats.iter().any(|s| s.stat.stat_ref == "Legacy of #"))
            .collect();
        assert_eq!(legacies.len(), 4);
        assert!(
            legacies
                .iter()
                .all(|m| m.stats.iter().any(|s| s.roll.is_some()))
        );
    }

    /// Expected values in EE2's fixtures that EE2 never checks and that are wrong.
    const UPSTREAM_FIXTURE_ERRORS: &[(&str, &str)] = &[
        // Contradict the item text.
        ("NormalShield", "item level"),
        ("RareMap", "rarity"),
        ("RareMapFakeAllProps", "rarity"),
        ("UnidentifiedTier", "record"),
        // Fractured by its text, without the flag; and flagged without a fractured modifier.
        ("HighDamageRareItem", "fractured"),
        ("FracturedItemNoModMarked", "fractured"),
        // The data renamed the base ("Delirium Tablet"); only the trade lists know it, without a category.
        ("TwoLineOneImplicitItem", "category"),
    ];

    /// Every fixture parses, with the values read so far: category, rarity, item level, record, flags; and every
    /// modifier line matches a stat.
    #[test]
    fn fixtures_parse() {
        let (data, trade) = (data(), trade());
        let mut wrong = Vec::new();
        for fixture in ALL {
            let item = parse(fixture.text, &data, Some(&trade))
                .unwrap_or_else(|e| panic!("{}: {e}", fixture.name));
            let mut check = |field: &str, ok: bool| {
                if !ok && !UPSTREAM_FIXTURE_ERRORS.contains(&(fixture.name, field)) {
                    wrong.push(format!("{} {field}", fixture.name));
                }
            };
            check(
                "category",
                fixture.category.is_none() || item.category == fixture.category,
            );
            check(
                "rarity",
                fixture.rarity.is_none() || item.rarity == fixture.rarity,
            );
            check(
                "record",
                fixture
                    .ref_name
                    .is_none_or(|name| item.base.ref_name == name),
            );
            check(
                "item level",
                fixture.item_level.is_none() || item.item_level == fixture.item_level,
            );
            check("unidentified", item.unidentified == fixture.unidentified);
            check(
                "unidentified tier",
                item.unidentified_tier == fixture.unidentified_tier,
            );
            check("note", item.note.as_deref() == fixture.note);
            check("fractured", item.fractured == fixture.fractured);
            check("unrevealed", item.unrevealed == fixture.unrevealed);
            check("unknown modifiers", item.unknown_modifiers.is_empty());
            check(
                "corrupted",
                fixture
                    .corrupted
                    .is_none_or(|twice| item.corrupted.map(|c| c.twice) == Some(twice)),
            );
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
