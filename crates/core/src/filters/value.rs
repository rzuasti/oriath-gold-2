// Ported from Kalandra renderer/src/web/price-check/filters/value-filters.ts, jewel-stats.ts and
// mismatched-damage.ts @ 32381f70 (AGPL-3.0).
//! Smart defaults: turn on the stats that set most of an item's price.

use super::common::max_useful_item_level;
use super::model::{FilterTag, ItemFilters, StatFilter};
use super::stats::magic_rarity_filter;
use super::waystones;
use crate::item::{Item, ItemCategory, Rarity};

const ITEM_RARITY: &str = "#% increased Rarity of Items found";

const ATTRIBUTES: [&str; 3] = ["# to Strength", "# to Dexterity", "# to Intelligence"];

/// The stats that set most of the price of a rare item or a magic crafting base, at any tier.
pub const VALUABLE_STATS: [&str; 46] = [
    "# to Level of all Skills",
    "# to Level of all Attack Skills",
    "# to Level of all Spell Skills",
    "# to Level of all Melee Skills",
    "# to Level of all Projectile Skills",
    "# to Level of all Minion Skills",
    "# to Level of all Elemental Skills",
    "# to Level of all Fire Skills",
    "# to Level of all Cold Skills",
    "# to Level of all Lightning Skills",
    "# to Level of all Chaos Skills",
    "# to Level of all Fire Spell Skills",
    "# to Level of all Cold Spell Skills",
    "# to Level of all Lightning Spell Skills",
    "# to Level of all Chaos Spell Skills",
    "# to Level of all Physical Spell Skills",
    "#% increased Critical Damage Bonus",
    "#% to Critical Damage Bonus",
    "#% increased Critical Damage Bonus for Attack Damage",
    "#% increased Critical Spell Damage Bonus",
    "#% increased Critical Hit Chance",
    "#% to Critical Hit Chance",
    "#% increased Critical Hit Chance for Attacks",
    "#% increased Critical Hit Chance for Spells",
    "#% increased Spell Damage",
    "#% increased Elemental Damage",
    "#% increased Fire Damage",
    "#% increased Cold Damage",
    "#% increased Lightning Damage",
    "#% increased Chaos Damage",
    "#% increased Elemental Damage with Attacks",
    "Gain #% of Damage as Extra Fire Damage",
    "Gain #% of Damage as Extra Cold Damage",
    "Gain #% of Damage as Extra Lightning Damage",
    "Gain #% of Damage as Extra Chaos Damage",
    "Gain #% of Damage as Extra Physical Damage",
    "Adds # to # Physical Damage to Attacks",
    "Adds # to # Fire damage to Attacks",
    "Adds # to # Cold damage to Attacks",
    "Adds # to # Lightning damage to Attacks",
    "Adds # to # Chaos Damage to Attacks",
    "#% increased Attack Speed",
    "#% increased Cast Speed",
    "# to Spirit",
    "#% of Armour also applies to Elemental Damage",
    ITEM_RARITY,
];

/// The damage, speed and critical hit modifiers of a jewel, besides [`VALUABLE_STATS`].
pub const VALUABLE_JEWEL_STATS: [&str; 30] = [
    "#% increased Attack Damage",
    "#% increased Global Physical Damage",
    "#% increased Melee Damage",
    "#% increased Projectile Damage",
    "#% increased Damage with Bows",
    "#% increased Damage with Crossbows",
    "#% increased Damage with Daggers",
    "#% increased Damage with Maces",
    "#% increased Damage with Quarterstaves",
    "#% increased Damage with Spears",
    "#% increased Damage with Swords",
    "#% increased Damage with Unarmed Attacks",
    "#% increased Damage with Warcries",
    "#% increased Damage with Hits against Rare and Unique Enemies",
    "#% increased Hazard Damage",
    "#% increased Totem Damage",
    "#% increased Trap Damage",
    "Companions deal #% increased Damage",
    "Empowered Attacks deal #% increased Damage",
    "Herald Skills deal #% increased Damage",
    "Minions deal #% increased Damage",
    "Triggered Spells deal #% increased Spell Damage",
    "#% increased Attack Speed with Bows",
    "#% increased Attack Speed with Crossbows",
    "#% increased Attack Speed with Quarterstaves",
    "#% increased Attack Speed with Spears",
    "Minions have #% increased Attack and Cast Speed",
    "#% increased Critical Damage Bonus with Spears",
    "Minions have #% increased Critical Damage Bonus",
    "Minions have #% increased Critical Hit Chance",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Damage {
    Physical,
    Fire,
    Cold,
    Lightning,
    Chaos,
}

const ADDED_TO_ATTACKS: [(&str, Damage); 5] = [
    ("Adds # to # Physical Damage to Attacks", Damage::Physical),
    ("Adds # to # Fire damage to Attacks", Damage::Fire),
    ("Adds # to # Cold damage to Attacks", Damage::Cold),
    ("Adds # to # Lightning damage to Attacks", Damage::Lightning),
    ("Adds # to # Chaos Damage to Attacks", Damage::Chaos),
];

/// Stats attacks of another damage type do not use; `None`: attacks of any type.
const NOT_FOR_ATTACKS: [(&str, Option<Damage>); 6] = [
    ("#% increased Fire Damage", Some(Damage::Fire)),
    ("#% increased Cold Damage", Some(Damage::Cold)),
    ("#% increased Lightning Damage", Some(Damage::Lightning)),
    ("#% increased Chaos Damage", Some(Damage::Chaos)),
    ("#% increased Spell Damage", None),
    ("#% increased Cast Speed", None),
];

fn shown_explicit(filter: &StatFilter) -> bool {
    filter.view.hidden.is_none()
        && matches!(
            filter.view.tag,
            FilterTag::Explicit | FilterTag::Fractured | FilterTag::Desecrated
        )
}

fn valuable(filter: &StatFilter, item: &Item) -> bool {
    let stat_ref = filter.view.stat_ref.as_str();
    shown_explicit(filter)
        && (VALUABLE_STATS.contains(&stat_ref)
            || (item.category == Some(ItemCategory::Jewel)
                && VALUABLE_JEWEL_STATS.contains(&stat_ref)))
}

/// A shown filter that a modifier of the best tier adds to.
fn best_tier(filter: &StatFilter, item: &Item) -> bool {
    filter.view.hidden.is_none()
        && filter.view.sources.iter().any(|s| {
            item.source_modifier(s)
                .is_some_and(|m| m.info.tier == Some(1))
        })
}

/// The total of an attribute that one modifier of the best tier gives a rare ring. Two modifiers would leave too few
/// listings to compare with.
fn best_ring_attribute(filter: &StatFilter, item: &Item) -> bool {
    let [only] = filter.view.sources.as_slice() else {
        return false;
    };
    item.rarity == Some(Rarity::Rare)
        && item.category == Some(ItemCategory::Ring)
        && filter.view.tag == FilterTag::Pseudo
        && best_tier(filter, item)
        && item
            .source_stat(only)
            .is_some_and(|s| ATTRIBUTES.contains(&s.stat.stat_ref.as_str()))
}

/// A magic item whose item level lets it roll nearly every modifier, so buyers craft on it.
pub fn magic_crafting_base(item: &Item) -> bool {
    item.rarity == Some(Rarity::Magic)
        && item.is_modifiable()
        && max_useful_item_level(item.category)
            .is_some_and(|cap| item.item_level.unwrap_or(0) >= cap.saturating_sub(3))
}

/// Turns on the shown filters of the stats that set most of the price of a rare item or a magic crafting base:
///
/// - a magic crafting base is searched among magic items;
/// - of two kinds of damage builds do not use together, only the better one (rares);
/// - a rare's implicit item rarity when a modifier adds to it;
/// - every shown modifier of a magic jewel;
/// - a rare with nothing on: its modifiers of the best tier;
/// - a rare ring: an attribute of the best tier;
/// - a rare waystone: its bonuses.
pub fn enable_valuable_filters(filters: &mut Vec<StatFilter>, item: &Item) {
    if item.rarity == Some(Rarity::Magic) && item.category == Some(ItemCategory::Jewel) {
        for filter in filters.iter_mut().filter(|f| shown_explicit(f)) {
            filter.search.enabled = true;
        }
        return;
    }
    let magic_base = magic_crafting_base(item);
    if item.unrevealed || (item.rarity != Some(Rarity::Rare) && !magic_base) {
        return;
    }
    if magic_base {
        filters.push(magic_rarity_filter(None));
    }
    let valuable: Vec<usize> = (0..filters.len())
        .filter(|&i| valuable(&filters[i], item))
        .collect();
    let left_out = if magic_base {
        Vec::new()
    } else {
        mismatched_damage(filters, &valuable, item)
    };
    let rarity_added = valuable
        .iter()
        .any(|&i| filters[i].view.stat_ref == ITEM_RARITY);
    for (i, filter) in filters.iter_mut().enumerate() {
        let base_rarity = item.rarity == Some(Rarity::Rare)
            && filter.view.tag == FilterTag::Implicit
            && filter.view.stat_ref == ITEM_RARITY
            && rarity_added;
        if (valuable.contains(&i) && !left_out.contains(&i))
            || base_rarity
            || waystones::is_bonus(filter)
        {
            filter.search.enabled = true;
        }
    }
    // The skill a wand or staff grants names its base and says nothing about its modifiers.
    if filters
        .iter()
        .all(|f| !f.search.enabled || f.view.tag == FilterTag::Skill)
    {
        for filter in filters.iter_mut() {
            if best_tier(filter, item) {
                filter.search.enabled = true;
            }
        }
    }
    // After the check above: an attribute alone says too little about a ring.
    for filter in filters.iter_mut() {
        if best_ring_attribute(filter, item) {
            filter.search.enabled = true;
        }
    }
}

/// Turns on the item level of a magic crafting base without a valuable stat, whose search would otherwise match
/// cheap bases of any level.
pub fn enable_base_item_level(item_filters: &mut ItemFilters, stats: &[StatFilter], item: &Item) {
    if let Some(level) = &mut item_filters.item_level
        && magic_crafting_base(item)
        && !stats.iter().any(|f| valuable(f, item))
    {
        level.enabled = true;
    }
}

fn added_to_attacks(stat_ref: &str) -> Option<Damage> {
    ADDED_TO_ATTACKS
        .iter()
        .find(|(stat, _)| *stat == stat_ref)
        .map(|(_, damage)| *damage)
}

fn not_for_attacks(stat_ref: &str) -> Option<Option<Damage>> {
    NOT_FOR_ATTACKS
        .iter()
        .find(|(stat, _)| *stat == stat_ref)
        .map(|(_, damage)| *damage)
}

/// Of damage added to attacks and damage those attacks do not use, the filters to leave out: the kind with the
/// worse tier, or the attack damage on a tie. Few builds use both.
fn mismatched_damage(filters: &[StatFilter], valuable: &[usize], item: &Item) -> Vec<usize> {
    let stat_ref = |i: usize| filters[i].view.stat_ref.as_str();
    let (added, other): (Vec<usize>, Vec<usize>) = (
        valuable
            .iter()
            .copied()
            .filter(|&i| added_to_attacks(stat_ref(i)).is_some())
            .collect(),
        valuable
            .iter()
            .copied()
            .filter(|&i| not_for_attacks(stat_ref(i)).is_some())
            .collect(),
    );
    let used_together = other.iter().any(|&i| {
        not_for_attacks(stat_ref(i))
            .flatten()
            .is_some_and(|damage| {
                added
                    .iter()
                    .any(|&a| added_to_attacks(stat_ref(a)) == Some(damage))
            })
    });
    if added.is_empty() || other.is_empty() || used_together {
        return Vec::new();
    }
    // A modifier without a tier counts as the worst.
    let tier = |indexes: &[usize]| {
        indexes
            .iter()
            .flat_map(|&i| &filters[i].view.sources)
            .map(|s| {
                item.source_modifier(s)
                    .and_then(|m| m.info.tier)
                    .unwrap_or(u32::MAX)
            })
            .min()
            .unwrap_or(u32::MAX)
    };
    if tier(&added) < tier(&other) {
        other
    } else {
        added
    }
}

#[cfg(test)]
mod tests {
    // Ported from Kalandra renderer/specs/web/price-check/filters/value-filters.test.ts @ 32381f70 (AGPL-3.0).
    use super::*;
    use crate::filters::model::FilterOptions;
    use crate::filters::test_support::{DATA, from_game, parse};
    use crate::fixture_items::WAND_RARE_ITEM;
    use crate::fixture_kalandra::*;
    use crate::trade::query::{QueryRefs, TradeOptions, build_search};

    const PHYSICAL: &str = "Adds # to # Physical Damage to Attacks";
    const CRIT_BONUS: &str = "#% increased Critical Damage Bonus";
    const MANA_ON_KILL: &str = "Gain # Mana per enemy killed";
    const MAGIC: &str = "Rarity: Magic";
    const ARMOUR_FOR_ELEMENTAL: &str = "#% of Armour also applies to Elemental Damage";

    fn active(item: &Item, smart: bool) -> super::super::model::Preset {
        let options = FilterOptions {
            stat_range: 10,
            smart_defaults: smart,
        };
        let presets = super::super::presets(item, &DATA, &options);
        presets.active().clone()
    }

    fn active_stats(text: &str, smart: bool) -> Vec<StatFilter> {
        active(&parse(text), smart).stats
    }

    /// Refs of the explicit filters that are on.
    fn ticked_explicits(text: &str, smart: bool) -> Vec<String> {
        ticked_explicits_of(&parse(text), smart)
    }

    fn ticked_explicits_of(item: &Item, smart: bool) -> Vec<String> {
        active(item, smart)
            .stats
            .into_iter()
            .filter(|f| f.view.tag == FilterTag::Explicit && f.search.enabled)
            .map(|f| f.view.stat_ref)
            .collect()
    }

    /// Refs of every filter that is on, the rarity the search sends, and its item level.
    struct DefaultSearch {
        ticked: Vec<String>,
        rarity: Option<String>,
        item_level: Option<f64>,
    }

    fn default_search_of(item: &Item, smart: bool) -> DefaultSearch {
        let preset = active(item, smart);
        let refs = QueryRefs::new(&DATA).unwrap();
        let request = build_search(
            &preset.item,
            &preset.stats,
            &TradeOptions { collapse: false },
            &refs,
        )
        .unwrap();
        let types = request.query.filters.type_filters.filters;
        DefaultSearch {
            ticked: preset
                .stats
                .into_iter()
                .filter(|f| f.search.enabled)
                .map(|f| f.view.stat_ref)
                .collect(),
            rarity: types.rarity.map(|r| r.option),
            item_level: types.ilvl.and_then(|r| r.min),
        }
    }

    fn default_search(text: &str, smart: bool) -> DefaultSearch {
        default_search_of(&parse(text), smart)
    }

    fn refs(refs: &[&str]) -> Vec<String> {
        refs.iter().map(|r| r.to_string()).collect()
    }

    #[test]
    fn turns_on_the_valuable_stats_of_a_rare_and_no_other() {
        let stats = active_stats(HYPNOTIC_KNUCKLE, true);
        let mana = stats
            .iter()
            .find(|f| f.view.stat_ref == MANA_ON_KILL)
            .unwrap();
        assert!(!mana.search.enabled);
        assert_eq!(
            ticked_explicits(HYPNOTIC_KNUCKLE, true),
            [PHYSICAL, CRIT_BONUS]
        );
        assert!(ticked_explicits(HYPNOTIC_KNUCKLE, false).is_empty());
    }

    #[test]
    fn turns_on_a_valuable_stat_at_any_tier_and_no_other_at_any() {
        let low_crit =
            HYPNOTIC_KNUCKLE.replace("\"of Ferocity\" (Tier: 1)", "\"of Ferocity\" (Tier: 5)");
        let top_mana = HYPNOTIC_KNUCKLE.replace(
            "\"of Consumption\" (Tier: 4)",
            "\"of Consumption\" (Tier: 1)",
        );
        assert_eq!(ticked_explicits(&low_crit, true), [PHYSICAL, CRIT_BONUS]);
        assert_eq!(ticked_explicits(&top_mana, true), [PHYSICAL, CRIT_BONUS]);
    }

    #[test]
    fn searches_a_magic_crafting_base_among_magic_items() {
        let on = default_search(MAGIC_GOLD_RING, true);
        assert_eq!(
            on.ticked,
            refs(&["#% total Elemental Resistance", PHYSICAL, MAGIC])
        );
        assert_eq!(on.rarity.as_deref(), Some("magic"));
        assert_eq!(on.item_level, None);
        let off = default_search(MAGIC_GOLD_RING, false);
        assert_eq!(off.ticked, refs(&["#% total Elemental Resistance"]));
        assert_eq!(off.rarity.as_deref(), Some("nonunique"));
    }

    #[test]
    fn searches_the_suffix_of_a_magic_armour_and_not_its_implicit_with_the_same_text() {
        let ticked: Vec<(String, FilterTag)> = active_stats(MAGIC_WARLORD_CUIRASS, true)
            .into_iter()
            .filter(|f| f.search.enabled)
            .map(|f| (f.view.stat_ref, f.view.tag))
            .collect();
        assert_eq!(
            ticked,
            [
                ("Armour: #".to_string(), FilterTag::Property),
                (ARMOUR_FOR_ELEMENTAL.to_string(), FilterTag::Explicit),
                (MAGIC.to_string(), FilterTag::Pseudo),
            ]
        );
        assert_eq!(default_search(MAGIC_WARLORD_CUIRASS, true).item_level, None);
    }

    #[test]
    fn searches_a_magic_crafting_base_without_a_valuable_stat_from_its_item_level() {
        let thorns_only = |level: u32| {
            let text =
                MAGIC_WARLORD_CUIRASS.replace("Item Level: 81", &format!("Item Level: {level}"));
            text[..text.find("{ Suffix").unwrap()].to_string()
        };
        let on = default_search(&thorns_only(81), true);
        assert_eq!(on.ticked, refs(&["Armour: #", MAGIC]));
        assert_eq!(on.rarity.as_deref(), Some("magic"));
        assert_eq!(on.item_level, Some(81.0));
        assert_eq!(default_search(&thorns_only(81), false).item_level, None);
        assert_eq!(default_search(&thorns_only(78), true).item_level, None);
    }

    #[test]
    fn a_crafting_base_from_3_levels_below_the_highest_useful_level() {
        let rarity = |level: u32| {
            let text = MAGIC_GOLD_RING.replace("Item Level: 82", &format!("Item Level: {level}"));
            default_search(&text, true).rarity
        };
        assert_eq!(rarity(79).as_deref(), Some("magic"));
        assert_eq!(rarity(78).as_deref(), Some("nonunique"));
    }

    #[test]
    fn leaves_a_magic_item_that_cannot_be_crafted_on_as_it_is() {
        let corrupted = format!("{MAGIC_GOLD_RING}--------\nCorrupted\n");
        assert!(parse(&corrupted).corrupted.is_some());
        assert!(ticked_explicits(&corrupted, true).is_empty());
        assert_eq!(
            default_search(&corrupted, true).rarity.as_deref(),
            Some("nonunique")
        );
    }

    #[test]
    fn searches_a_magic_jewel_by_all_its_modifiers() {
        let on = default_search(MAGIC_EMERALD, true);
        assert_eq!(
            on.ticked,
            refs(&[
                "#% increased Projectile Damage",
                "#% increased Attack Speed"
            ])
        );
        assert_eq!(on.rarity.as_deref(), Some("magic"));
        assert_eq!(on.item_level, None);
        assert!(ticked_explicits(MAGIC_EMERALD, false).is_empty());
    }

    #[test]
    fn searches_a_corrupted_magic_jewel_by_its_modifiers_too() {
        let corrupted = format!("{MAGIC_EMERALD}--------\nCorrupted\n");
        assert_eq!(ticked_explicits(&corrupted, true).len(), 2);
    }

    #[test]
    fn searches_a_rare_jewel_by_its_damage_and_speed() {
        assert_eq!(
            ticked_explicits(RARE_EMERALD, true),
            ["#% increased Damage with Bows", "#% increased Attack Speed"]
        );
    }

    #[test]
    fn jewel_damage_is_valuable_on_no_other_item() {
        let gloves = HYPNOTIC_KNUCKLE.replace(
            "Gain 15(15-20) Mana per enemy killed",
            "10(9-12)% increased Damage with Bows",
        );
        assert!(
            active_stats(&gloves, true)
                .iter()
                .any(|f| f.view.stat_ref == "#% increased Damage with Bows")
        );
        assert_eq!(ticked_explicits(&gloves, true), [PHYSICAL, CRIT_BONUS]);
    }

    #[test]
    fn searches_a_rare_wand_by_the_damage_it_gains() {
        assert_eq!(
            default_search(RARE_WAND, true).ticked,
            refs(&["Gain #% of Damage as Extra Lightning Damage"])
        );
    }

    #[test]
    fn searches_a_rare_with_mismatched_damage_by_the_better_one() {
        for (chaos_tier, physical_tier, damage) in [
            (3, 4, "#% increased Chaos Damage"),
            (4, 3, PHYSICAL),
            (4, 4, "#% increased Chaos Damage"),
        ] {
            let ring = RARE_RUBY_RING
                .replace(
                    "\"Darkened\" (Tier: 3)",
                    &format!("\"Darkened\" (Tier: {chaos_tier})"),
                )
                .replace(
                    "\"Annealed\" (Tier: 4)",
                    &format!("\"Annealed\" (Tier: {physical_tier})"),
                );
            let mut ticked = ticked_explicits(&ring, true);
            ticked.sort();
            let mut expected = refs(&[damage, "#% increased Rarity of Items found"]);
            expected.sort();
            assert_eq!(
                ticked, expected,
                "chaos {chaos_tier}, physical {physical_tier}"
            );
        }
    }

    #[test]
    fn keeps_attack_damage_beside_increased_damage_of_its_type() {
        for (line, increased, kind) in [
            (
                "28(24-28)% increased Fire Damage",
                "#% increased Fire Damage",
                "Fire damage",
            ),
            (
                "28(24-28)% increased Chaos Damage",
                "#% increased Chaos Damage",
                "Chaos Damage",
            ),
        ] {
            let ring = RARE_RUBY_RING
                .replace("28(24-28)% increased Chaos Damage", line)
                .replace("Physical Damage to Attacks", &format!("{kind} to Attacks"));
            let ticked = ticked_explicits(&ring, true);
            assert!(ticked.contains(&increased.to_string()), "{ticked:?}");
            assert!(
                ticked.contains(&format!("Adds # to # {kind} to Attacks")),
                "{ticked:?}"
            );
        }
    }

    #[test]
    fn keeps_only_the_better_of_cast_speed_and_attack_damage() {
        let ring = RARE_RUBY_RING.replace(
            "28(24-28)% increased Chaos Damage",
            "20(17-20)% increased Cast Speed",
        );
        let mut ticked = ticked_explicits(&ring, true);
        ticked.sort();
        assert_eq!(
            ticked,
            [
                "#% increased Cast Speed",
                "#% increased Rarity of Items found"
            ]
        );
    }

    fn attributes_on(text: &str, smart: bool) -> Vec<String> {
        active_stats(text, smart)
            .into_iter()
            .filter(|f| f.search.enabled)
            .map(|f| f.view.stat_ref)
            .filter(|r| {
                ["Strength", "Dexterity", "Intelligence", "Attributes"]
                    .iter()
                    .any(|a| r.contains(a))
            })
            .collect()
    }

    const ALL_ATTRIBUTES: &str =
        "{ Suffix Modifier \"of the Comet\" (Tier: 1) }\n+13(11-13) to all Attributes\n";

    /// The text up to `marker` and from `until` on (`None`: to the end).
    fn cut(text: &str, marker: &str, until: Option<&str>) -> String {
        let start = text.find(marker).unwrap();
        let after = start + marker.len();
        let end = until.map_or(text.len(), |u| after + text[after..].find(u).unwrap());
        format!("{}{}", &text[..start], &text[end..])
    }

    #[test]
    fn a_ring_attribute_of_tier_1_from_one_modifier_is_searched() {
        assert_eq!(
            attributes_on(RARE_GOLD_RING, true),
            ["+# total to Dexterity"]
        );
        assert!(attributes_on(RARE_GOLD_RING, false).is_empty());
    }

    #[test]
    fn a_ring_attribute_stays_off_otherwise() {
        let ring = RARE_GOLD_RING;
        let phantom = "{ Suffix Modifier \"of the Phantom\"";
        let cases = [
            (
                "of a worse tier",
                ring.replace(
                    "\"of the Phantom\" (Tier: 1)",
                    "\"of the Phantom\" (Tier: 2)",
                ),
            ),
            ("from two modifiers", format!("{ring}{ALL_ATTRIBUTES}")),
            (
                "from a modifier to all attributes",
                format!("{}{ALL_ATTRIBUTES}", cut(ring, phantom, None)),
            ),
            (
                "of an amulet",
                ring.replace("Item Class: Rings", "Item Class: Amulets")
                    .replace("Gold Ring", "Gold Amulet"),
            ),
            (
                "of a magic ring",
                cut(
                    &ring.replace(
                        "Rarity: Rare\nFate Circle\nGold Ring",
                        "Rarity: Magic\nAlpine Gold Ring of the Phantom",
                    ),
                    "{ Prefix Modifier \"Rotund\"",
                    Some(phantom),
                ),
            ),
        ];
        for (case, text) in cases {
            assert!(parse(&text).unknown_modifiers.is_empty(), "{case}");
            assert!(
                attributes_on(&text, true).is_empty(),
                "{case}: {:?}",
                attributes_on(&text, true)
            );
        }
    }

    #[test]
    fn a_rings_other_best_tier_modifiers_stay_on() {
        let plain = format!(
            "{}{{ Suffix Modifier \"of Euphoria\" (Tier: 1) }}\n59(50-59)% increased Mana Regeneration Rate\n",
            cut(
                RARE_GOLD_RING,
                "{ Prefix Modifier \"Alpine\"",
                Some("{ Suffix Modifier \"of the P")
            )
        );
        assert_eq!(
            default_search(&plain, true).ticked,
            refs(&[
                "+# total to Dexterity",
                "#% increased Mana Regeneration Rate"
            ])
        );
    }

    fn rarities_on(text: &str, smart: bool) -> Vec<FilterTag> {
        let mut tags: Vec<FilterTag> = active_stats(text, smart)
            .into_iter()
            .filter(|f| f.view.stat_ref == ITEM_RARITY && f.search.enabled)
            .map(|f| f.view.tag)
            .collect();
        tags.sort_by_key(|t| format!("{t:?}"));
        tags
    }

    #[test]
    fn the_base_item_rarity_is_searched_with_a_rare_modifier_that_adds_to_it() {
        assert_eq!(
            rarities_on(RARE_GOLD_AMULET, true),
            [FilterTag::Explicit, FilterTag::Implicit]
        );
        assert!(rarities_on(RARE_GOLD_AMULET, false).is_empty());
    }

    #[test]
    fn the_base_item_rarity_stays_off_without_such_a_modifier_and_on_magic_items() {
        let without = cut(
            RARE_GOLD_AMULET,
            "{ Prefix Modifier \"Collector's",
            Some("{"),
        );
        let magic = cut(
            &RARE_GOLD_AMULET.replace(
                "Rarity: Rare\nAgony Medallion\nGold Amulet",
                "Rarity: Magic\nCollector's Gold Amulet",
            ),
            "{ Prefix Modifier \"Countess'",
            None,
        );
        assert!(rarities_on(&without, true).is_empty());
        assert_eq!(rarities_on(&magic, true), [FilterTag::Explicit]);
    }

    #[test]
    fn a_rare_without_a_valuable_stat_searches_its_best_tier() {
        let wand = cut(RARE_WAND, "{ Prefix Modifier \"Electrifying", Some("{"));
        assert_eq!(
            default_search(&wand, true).ticked,
            refs(&[
                "# to maximum number of Elemental Infusions",
                "#% increased Freeze Buildup"
            ])
        );
        assert!(default_search(&wand, false).ticked.is_empty());
    }

    #[test]
    fn so_does_a_rare_whose_only_filter_on_is_its_granted_skill() {
        let wand = cut(
            WAND_RARE_ITEM.text,
            "{ Prefix Modifier \"Malignant",
            Some("{ Suffix Modifier \"of the Hearth"),
        );
        assert_eq!(
            default_search(&wand, true).ticked,
            refs(&[
                "Grants Skill: Level # Chaos Bolt",
                "#% increased Mana Regeneration Rate",
                "#% increased Light Radius"
            ])
        );
    }

    #[test]
    fn a_magic_jewel_gets_no_rarity_filter() {
        assert!(
            active_stats(MAGIC_JEWEL, true)
                .iter()
                .all(|f| f.view.stat_ref != MAGIC)
        );
    }

    #[test]
    fn a_veiled_rare_stays_off() {
        let mut item = parse(HYPNOTIC_KNUCKLE);
        item.unrevealed = true;
        assert!(ticked_explicits_of(&item, true).is_empty());
    }

    #[test]
    fn a_hidden_filter_stays_off() {
        let fractured = format!(
            "{}--------\nFractured Item\n",
            HYPNOTIC_KNUCKLE.replace(
                "31(30-34)% increased Critical Damage Bonus",
                "31(30-34)% increased Critical Damage Bonus (fractured)",
            )
        );
        let fractured: Vec<StatFilter> = active_stats(&fractured, true)
            .into_iter()
            .filter(|f| f.view.tag == FilterTag::Fractured)
            .collect();
        assert_eq!(fractured.len(), 1);
        assert_eq!(fractured[0].view.stat_ref, CRIT_BONUS);
        assert_eq!(
            fractured[0].view.hidden,
            Some(super::super::model::HideReason::ForCrafting)
        );
        assert!(!fractured[0].search.enabled);
    }

    #[test]
    fn searches_a_rare_waystone_by_its_bonuses_and_not_by_its_revives_or_modifiers() {
        let preset = active(&parse(MAP_8_MOD_DROP_CHANCE), true);
        let request = build_search(
            &preset.item,
            &preset.stats,
            &TradeOptions { collapse: false },
            &QueryRefs::new(&DATA).unwrap(),
        )
        .unwrap();
        let ticked: Vec<_> = preset
            .stats
            .iter()
            .filter(|f| f.search.enabled)
            .map(|f| f.view.stat_ref.as_str())
            .collect();
        assert_eq!(
            ticked,
            [
                "# Modifiers",
                "Monster Pack Size: #",
                "Waystone Drop Chance: #%",
                "Monster Rarity: #%",
                "Monster Effectiveness: #%",
            ]
        );
        let map = request.query.filters.map_filters.filters;
        let min = |r: Option<crate::trade::api::Range>| r.and_then(|r| r.min);
        assert_eq!(min(map.map_packsize), Some(26.0));
        assert_eq!(min(map.map_rare_monsters), Some(43.0));
        assert_eq!(min(map.map_magic_monsters), Some(39.0));
        assert_eq!(min(map.map_bonus), Some(125.0));
    }

    #[test]
    fn leaves_the_bonuses_of_a_waystone_off_without_smart_defaults_and_of_a_magic_waystone() {
        let rare = from_game(RARE_MAP);
        let magic = rare.replace("Rarity: Rare\nDesolate Route\n", "Rarity: Magic\n");
        let start = magic.find("{ Prefix Modifier \"Painful").unwrap();
        let end = magic.find("{ Suffix Modifier \"of Destruction").unwrap();
        let magic = format!("{}{}", &magic[..start], &magic[end..]);
        let ticked = |text: &str, smart| {
            active_stats(text, smart)
                .into_iter()
                .filter(|f| f.search.enabled)
                .count()
        };
        assert_eq!(ticked(&rare, true), 3);
        assert_eq!(ticked(&rare, false), 0);
        assert_eq!(ticked(&magic, true), 0);
    }

    #[test]
    fn every_ref_is_in_the_data() {
        let all = VALUABLE_STATS
            .iter()
            .chain(&VALUABLE_JEWEL_STATS)
            .chain(&ATTRIBUTES)
            .chain(ADDED_TO_ATTACKS.iter().map(|(s, _)| s))
            .chain(NOT_FOR_ATTACKS.iter().map(|(s, _)| s));
        for stat in all {
            assert!(DATA.stat_entry_by_ref(stat).is_some(), "{stat}");
        }
    }
}
