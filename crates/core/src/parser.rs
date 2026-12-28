// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (parseClipboard, the parser list) @ a025aebe (MIT).
//! Turns the text the game copies (Ctrl+C) into an [`Item`].
//!
//! The text is split into sections, the first read as the name plate, then each step runs in order. A section step
//! reads at most one section, and a section is read by at most one step.

mod header;
pub(crate) mod labels;
mod lookup;
mod modifiers;
mod properties;
mod runes;
mod sections;
mod stats;
pub(crate) mod sums;
mod trials;
mod waystones;

use crate::data::{BaseType, GameData, TradeData};
use crate::item::Item;

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("item text is too large ({bytes} bytes, {lines:?} lines)")]
    TooLarge { bytes: usize, lines: Option<usize> },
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
    Step::Section(properties::armour),
    Step::Section(properties::weapon),
    Step::Section(properties::caster),
    Step::Section(properties::other_quality),
    Step::Section(properties::flask),
    Step::Section(properties::jewellery),
    Step::Section(properties::charm_slots),
    Step::Section(properties::spirit),
    Step::Section(properties::price_note),
    Step::Section(properties::jewel_radius),
    Step::Section(properties::stack_size),
    Step::Section(properties::corrupted),
    Step::Section(properties::foil),
    Step::Section(waystones::waystone),
    // Before the sockets: a mirrored or sanctified item gains no sockets.
    Step::Section(properties::mirrored),
    Step::Section(properties::sanctified),
    Step::Section(runes::sockets),
    Step::Section(trials::trials),
    Step::Section(trials::area_level),
    Step::Section(trials::logbook_area),
    Step::Section(trials::logbook_area),
    Step::Section(trials::logbook_area),
    // Enchants, runes, implicits, a granted skill, explicits.
    Step::Section(modifiers::modifiers),
    Step::Section(modifiers::modifiers),
    Step::Section(modifiers::modifiers),
    Step::Section(modifiers::modifiers),
    Step::Section(modifiers::modifiers),
    Step::Whole(sums::sum_stats),
    Step::Whole(modifiers::fractured),
    Step::Whole(runes::identify),
    Step::Whole(properties::elemental_added),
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

    // From EE2 specs/Parser/parsers.test.ts ("parseWeapon").
    #[test]
    fn weapon_sections() {
        let data = GameData::from_ndjson("", "").unwrap();
        for fixture in [
            &MAGIC_ITEM,
            &RARE_ITEM,
            &HIGH_DAMAGE_RARE_ITEM,
            &HIGH_CRIT_WEAPON,
        ] {
            let mut state = ParseState::new(&data);
            let sections = sections::split(fixture.text);
            assert_eq!(
                properties::weapon(&sections[1], &mut state),
                Outcome::Parsed
            );
            let weapon = state.item.weapon.unwrap();
            assert_eq!(weapon.physical, fixture.physical, "{}", fixture.name);
            assert_eq!(weapon.elemental, fixture.elemental, "{}", fixture.name);
            assert_eq!(weapon.aps, fixture.aps, "{}", fixture.name);
            assert_eq!(weapon.crit, fixture.crit, "{}", fixture.name);
            assert_eq!(weapon.reload, fixture.reload, "{}", fixture.name);
        }
    }

    // From EE2 specs/Parser/parsers.test.ts ("parseArmour"). The unique case runs without a rarity, as upstream.
    #[test]
    fn armour_sections() {
        let data = GameData::from_ndjson("", "").unwrap();
        for fixture in [&NORMAL_ITEM, &UNIQUE_ITEM, &ARMOUR_HIGH_VALUE_RARE_ITEM] {
            let mut state = ParseState::new(&data);
            let sections = sections::split(fixture.text);
            assert_eq!(
                properties::armour(&sections[1], &mut state),
                Outcome::Parsed
            );
            let armour = state.item.armour.unwrap();
            assert_eq!(armour.armour, fixture.armour, "{}", fixture.name);
            assert_eq!(armour.evasion, fixture.evasion, "{}", fixture.name);
            assert_eq!(
                armour.energy_shield, fixture.energy_shield,
                "{}",
                fixture.name
            );
            assert_eq!(armour.block, fixture.block, "{}", fixture.name);
            assert_eq!(state.item.quality, fixture.quality, "{}", fixture.name);
        }
    }

    // From EE2 specs/Parser/integration.test.ts ("parses bow dps", "parses a spectre's spirit",
    // "parses armour props", "parses charm quality").
    #[test]
    fn whole_item_properties() {
        let (data, trade) = (data(), trade());
        let bow = parse(RARE_ITEM.text, &data, Some(&trade)).unwrap();
        let weapon = bow.weapon.unwrap();
        assert_eq!(
            (weapon.physical, weapon.elemental, weapon.aps, weapon.crit),
            (
                RARE_ITEM.physical,
                RARE_ITEM.elemental,
                RARE_ITEM.aps,
                RARE_ITEM.crit
            )
        );
        assert_eq!(
            bow.requires.map(|r| [r.level, r.str, r.dex, r.int]),
            RARE_ITEM.requires
        );

        let sceptre = parse(SPECTRE_INC_SPIRIT.text, &data, Some(&trade)).unwrap();
        assert_eq!(sceptre.weapon.unwrap().spirit, SPECTRE_INC_SPIRIT.spirit);
        assert_eq!(
            sceptre.requires.map(|r| [r.level, r.str, r.dex, r.int]),
            SPECTRE_INC_SPIRIT.requires
        );

        let helmet = parse(NORMAL_ITEM.text, &data, Some(&trade)).unwrap();
        let armour = helmet.armour.unwrap();
        assert_eq!(
            (armour.armour, armour.evasion, armour.energy_shield),
            (
                NORMAL_ITEM.armour,
                NORMAL_ITEM.evasion,
                NORMAL_ITEM.energy_shield
            )
        );

        let charm = parse(CHARM_QUALITY.text, &data, Some(&trade)).unwrap();
        assert_eq!(charm.quality, CHARM_QUALITY.quality);
    }

    #[test]
    fn catalyst_quality_on_jewellery() {
        let data = data();
        let text = "Item Class: Rings\nRarity: Rare\nX\nRuby Ring\n--------\nQuality: +20% (Life Modifiers)\n\
                    --------\nItem Level: 80\n--------\n{ Implicit Modifier }\n+20% to Fire Resistance\n";
        let ring = parse(text, &data, None).unwrap();
        assert_eq!(ring.quality, Some(20));
        assert_eq!(ring.quality_type, Some(crate::item::QualityType::Life));
        assert_eq!(ring.unknown_modifiers, []);
    }

    #[test]
    fn unique_weapons_keep_no_properties() {
        let data = data();
        let text = "Item Class: Bows\nRarity: Unique\nDeath's Harp\nDualstring Bow\n--------\nQuality: +20%\n\
                    Physical Damage: 10-20\n--------\nItem Level: 80\n";
        let bow = parse(text, &data, None).unwrap();
        assert_eq!(bow.weapon, None);
        assert_eq!(bow.quality, Some(20));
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

    /// Items copied from the game: modifier counts, stack size and trials (the rest is in `fixtures_parse`).
    #[test]
    fn game_items() {
        use crate::fixture_game::*;
        use crate::item::{Generation, StackSize};
        let data = data();
        for fixture in ALL {
            let item = parse(fixture.text, &data, None).unwrap();
            let count = |f: &dyn Fn(&crate::item::ModifierInfo) -> bool| {
                Some(item.modifiers.iter().filter(|m| f(&m.info)).count() as u32).filter(|n| *n > 0)
            };
            let name = fixture.name;
            assert_eq!(
                count(&|i| i.generation == Some(Generation::Prefix)),
                fixture.prefixes,
                "{name}"
            );
            assert_eq!(
                count(&|i| i.generation == Some(Generation::Suffix)),
                fixture.suffixes,
                "{name}"
            );
            assert_eq!(
                count(&|i| i.mod_type == ModifierType::Implicit),
                fixture.implicits,
                "{name}"
            );
            assert_eq!(
                count(&|i| i.mod_type == ModifierType::Skill),
                fixture.skills,
                "{name}"
            );
            if item.rarity == Some(crate::item::Rarity::Unique) {
                assert_eq!(
                    count(&|i| i.mod_type == ModifierType::Explicit),
                    fixture.unique_affixes,
                    "{name}"
                );
            }
            assert_eq!(item.gem_level, fixture.gem_level, "{name}");
            assert_eq!(item.unknown_modifiers, [], "{name}");
        }
        let currency = parse(CURRENCY.text, &data, None).unwrap();
        assert_eq!(currency.stack_size, Some(StackSize { value: 27, max: 20 }));
        let barya = parse(DJINN_BARYA.text, &data, None).unwrap();
        assert_eq!(barya.area_level, Some(74));
        assert_eq!(barya.trials.unwrap().number_of_trials, Some(3));
        let tablet = parse(TABLET.text, &data, None).unwrap();
        assert_eq!(tablet.modifiers[0].stats[0].roll.unwrap().value, 10.0);
    }

    /// Clipboard text is untrusted: cut or mangled item text must parse or fail, never panic.
    #[test]
    fn mangled_text_never_panics() {
        let (data, trade) = (data(), trade());
        let odd_lines = [
            "{",
            "}",
            "{ — — — }",
            "Sockets: ",
            "1(",
            "+5(-",
            "5(é-",
            "(…",
            "Adds 1(2-3) to 4(5-6) to 7(8-9) to 10(11-12) to 13 Fire Damage",
            "Quality: ",
            "Physical Damage: -",
            "Elemental Damage: , ",
            "Area Level: x",
        ];
        for fixture in ALL {
            let text = fixture.text;
            let cuts = text
                .char_indices()
                .map(|(i, _)| i)
                .step_by(11)
                .map(|i| text[..i].to_owned());
            let lines: Vec<&str> = text.lines().collect();
            let doubled = (0..lines.len()).map(|i| {
                let mut lines = lines.clone();
                lines.insert(i, lines[i]);
                lines.join("\n")
            });
            let odd = odd_lines.iter().flat_map(|odd| {
                (1..lines.len()).map(|i| {
                    let mut lines = lines.clone();
                    lines.insert(i, odd);
                    lines.join("\n")
                })
            });
            for mangled in cuts.chain(doubled).chain(odd) {
                let _ = parse(&mangled, &data, Some(&trade));
            }
        }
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
        // 381-705 averages to 543, as FracturedItemNoModMarked expects.
        ("FracturedItem", "physical"),
        // One empty socket, counted as none.
        ("SpectreIncSpirit", "rune sockets"),
        // The data renamed the base ("Delirium Tablet"); only the trade lists know it, without a category.
        ("TwoLineOneImplicitItem", "category"),
    ];

    /// Every fixture parses, with the values read so far: category, rarity, item level, record, flags, quality,
    /// defences, weapon stats, waystone properties, rune sockets; and every modifier line matches a stat.
    #[test]
    fn fixtures_parse() {
        let (data, trade) = (data(), trade());
        let mut wrong = Vec::new();
        for fixture in ALL.iter().chain(crate::fixture_game::ALL) {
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
            let waystone = item.waystone.unwrap_or_default();
            for (field, actual, expected) in [
                ("waystone tier", Some(waystone.tier), fixture.waystone_tier),
                ("revives", waystone.revives, fixture.revives),
                ("pack size", waystone.pack_size, fixture.pack_size),
                ("item rarity", waystone.item_rarity, fixture.item_rarity),
                ("drop chance", waystone.drop_chance, fixture.drop_chance),
                (
                    "magic monsters",
                    waystone.magic_monsters,
                    fixture.magic_monsters,
                ),
                (
                    "rare monsters",
                    waystone.rare_monsters,
                    fixture.rare_monsters,
                ),
                (
                    "monster rarity",
                    waystone.monster_rarity,
                    fixture.monster_rarity,
                ),
                (
                    "effectiveness",
                    waystone.effectiveness,
                    fixture.effectiveness,
                ),
            ] {
                check(field, expected.is_none() || actual == expected);
            }
            if let Some(expected) = &fixture.rune_sockets {
                let ok = item.rune_sockets.as_ref().is_some_and(|actual| {
                    let runes: Vec<_> = actual
                        .runes
                        .iter()
                        .map(|rune| rune.as_ref().map(|r| r.ref_name.as_str()))
                        .collect();
                    (
                        actual.empty,
                        actual.current,
                        actual.available,
                        actual.normal,
                    ) == (
                        expected.empty,
                        expected.current,
                        expected.available,
                        expected.normal,
                    ) && runes == expected.runes
                });
                check("rune sockets", ok);
            }
            check(
                "quality",
                fixture.quality.is_none() || item.quality == fixture.quality,
            );
            // Uniques keep no defences or weapon stats.
            if item.rarity != Some(crate::item::Rarity::Unique) {
                let armour = item.armour.unwrap_or_default();
                let weapon = item.weapon.unwrap_or_default();
                for (field, actual, expected) in [
                    ("armour", armour.armour, fixture.armour),
                    ("evasion", armour.evasion, fixture.evasion),
                    ("energy shield", armour.energy_shield, fixture.energy_shield),
                    ("block", armour.block, fixture.block),
                    ("spirit", weapon.spirit, fixture.spirit),
                ] {
                    check(field, expected.is_none() || actual == expected);
                }
                for (field, actual, expected) in [
                    ("physical", weapon.physical, fixture.physical),
                    ("elemental", weapon.elemental, fixture.elemental),
                    ("fire", weapon.fire, fixture.fire),
                    ("cold", weapon.cold, fixture.cold),
                    ("lightning", weapon.lightning, fixture.lightning),
                    ("crit", weapon.crit, fixture.crit),
                    ("aps", weapon.aps, fixture.aps),
                    ("reload", weapon.reload, fixture.reload),
                ] {
                    check(field, expected.is_none() || actual == expected);
                }
            }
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
