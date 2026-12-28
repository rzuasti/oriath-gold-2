//! Stash pricing: the user's own listings, read as the items the game would copy, and how they are searched.

mod item_text;
mod mod_text;

pub use item_text::{Unreadable, item_text};

use crate::filters::value::VALUABLE_STATS;
use crate::filters::{FilterTag, StatFilter};
use crate::item::{Item, ItemCategory, ParsedStat, Rarity};

/// Whether the price file's price of an item's name says what the item is worth: not where rolls or modifiers do.
pub fn priced_by_name(category: Option<ItemCategory>, rarity: Option<Rarity>) -> bool {
    !matches!(rarity, Some(Rarity::Unique | Rarity::Rare | Rarity::Magic))
        && !matches!(category, Some(ItemCategory::Tablet | ItemCategory::Map))
}

/// Modifiers of this tier or better are searched, whatever they do.
const GOOD_TIER: u32 = 2;

/// Stats buyers rarely search for, at any tier.
const FILLER: [&str; 27] = [
    "#% increased Attribute Requirements",
    "# Life Regeneration per second",
    "#% increased Mana Regeneration Rate",
    "#% increased Light Radius",
    "# to Stun Threshold",
    "Causes #% increased Stun Buildup",
    "# to # Physical Thorns damage",
    "#% increased Flammability Magnitude",
    "Gain # Life per Enemy Hit with Attacks",
    "Gain # Mana per Enemy Hit with Attacks",
    "Grants # Life per Enemy Hit",
    "Gain # Life per enemy killed",
    "Gain # Mana per enemy killed",
    "#% increased Poison Duration on you",
    "#% increased Duration of Bleeding on You",
    "#% reduced Ignite Duration on you",
    "#% reduced Chill Duration on you",
    "#% reduced Freeze Duration on you",
    "#% increased Flask Charges gained",
    "#% reduced Flask Charges used",
    "Flasks gain # charges per Second",
    "#% increased Flask Life Recovery rate",
    "#% increased Flask Mana Recovery rate",
    "#% increased Life Recovery from Flasks",
    "#% increased Mana Recovery from Flasks",
    "#% increased Charm Charges gained",
    "#% reduced Charm Charges used",
];

/// Turns on, besides the defaults, what sets this item's price: every roll of a unique, and the well-rolled modifiers
/// of a rare or magic item that are no filler.
pub fn search_what_sells(filters: &mut [StatFilter], item: &Item) {
    match item.rarity {
        Some(Rarity::Unique) => search_every_roll(filters),
        // Waystones and tablets have rules of their own.
        Some(Rarity::Rare | Rarity::Magic)
            if !matches!(
                item.category,
                Some(ItemCategory::Map | ItemCategory::Tablet)
            ) =>
        {
            for filter in filters {
                // Off on purpose: damage of a kind the rest of the item does not use.
                let mismatched = item.rarity == Some(Rarity::Rare)
                    && VALUABLE_STATS.contains(&filter.view.stat_ref.as_str());
                if !mismatched && is_well_rolled(filter, item) {
                    filter.search.enabled = true;
                }
            }
        }
        _ => {}
    }
}

/// A shown modifier of a good tier that is no filler. Properties such as DPS count their modifiers already.
fn is_well_rolled(filter: &StatFilter, item: &Item) -> bool {
    filter.view.hidden.is_none()
        && filter.view.tag != FilterTag::Property
        && filter.view.sources.iter().any(|source| {
            item.source_modifier(source).is_some_and(|modifier| {
                // Next to filler a stat rolls low at any tier: the accuracy that comes with light radius.
                let filler = |s: &ParsedStat| FILLER.contains(&s.stat.stat_ref.as_str());
                modifier.info.tier.is_some_and(|tier| tier <= GOOD_TIER)
                    && !modifier.stats.iter().any(filler)
            })
        })
}

/// Turns on every roll with a range of its own, so that a search finds copies at least about as good.
fn search_every_roll(filters: &mut [StatFilter]) {
    for filter in filters {
        let rolls = filter
            .view
            .roll
            .as_ref()
            .is_some_and(|r| r.bounds.is_some());
        if rolls && filter.view.hidden.is_none() {
            filter.search.enabled = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filters::test_support::{DATA, parse, preset};
    use crate::filters::{FilterOptions, PresetKind, presets};
    use crate::fixture_game::UNIQUE_BELT;

    #[test]
    fn a_unique_is_searched_by_every_roll_that_varies() {
        let item = parse(UNIQUE_BELT.text);
        let mut stats = preset(&item, PresetKind::Default).stats;
        search_what_sells(&mut stats, &item);
        let on: Vec<(&str, Option<f64>)> = stats
            .iter()
            .filter(|f| f.search.enabled)
            .map(|f| (f.view.stat_ref.as_str(), f.search.min))
            .collect();
        assert_eq!(on.len(), 5, "{on:?}");
        assert!(on.contains(&("#% increased Light Radius", Some(13.0))));
        assert!(
            stats.iter().any(|f| !f.search.enabled),
            "fixed stats stay off"
        );
    }

    /// A made-up sceptre whose best modifiers help allies.
    const SCEPTRE: &str = "Item Class: Sceptres\nRarity: Rare\nSkull Song\nShrine Sceptre\n--------\nSpirit: 100\n--------\nItem Level: 79\n--------\n{ Prefix Modifier \"Arcing\" (Tier: 4) — Damage, Elemental, Lightning, Attack }\nAllies in your Presence deal 2(1-2) to 34(33-40) added Attack Lightning Damage\n{ Prefix Modifier \"Opalescent\" (Tier: 1) — Mana }\n+83(80-89) to maximum Mana\n{ Suffix Modifier \"of Excitement\" (Tier: 1) — Mana }\n18(10-19)% increased Mana Regeneration Rate\n{ Suffix Modifier \"of Speed\" (Tier: 2) — Attack, Speed }\nAllies in your Presence have 14(14-16)% increased Attack Speed\n";

    fn turned_on(text: &str) -> Vec<String> {
        let item = parse(text);
        let options = FilterOptions {
            stat_range: 10,
            smart_defaults: true,
        };
        let mut stats = presets(&item, &DATA, &options).active().stats.clone();
        let before: Vec<bool> = stats.iter().map(|f| f.search.enabled).collect();
        search_what_sells(&mut stats, &item);
        stats
            .into_iter()
            .zip(before)
            .filter(|(f, before)| f.search.enabled && !before)
            .map(|(f, _)| f.view.stat_ref)
            .collect()
    }

    #[test]
    fn a_well_rolled_modifier_is_searched_unless_it_is_filler() {
        let on = turned_on(SCEPTRE);
        let is_on = |part: &str| on.iter().any(|stat| stat.contains(part));
        assert_eq!(on.len(), 2, "{on:?}");
        assert!(is_on("increased Attack Speed") && is_on("maximum Mana"));
        let poor = SCEPTRE.replace("(Tier: 2)", "(Tier: 3)");
        assert_eq!(turned_on(&poor).len(), 1);
    }

    #[test]
    fn a_stat_next_to_filler_is_filler() {
        let accuracy = "{ Suffix Modifier \"of Shining\" (Tier: 1) — Attack }\n+58(41-60) to Accuracy Rating\n";
        assert!(
            turned_on(&format!("{SCEPTRE}{accuracy}"))
                .iter()
                .any(|stat| stat.contains("Accuracy"))
        );
        let with_light = format!("{SCEPTRE}{accuracy}15% increased Light Radius\n");
        assert_eq!(turned_on(&with_light), turned_on(SCEPTRE));
    }

    #[test]
    fn waystones_and_tablets_keep_their_own_filters() {
        use crate::fixture_game::{TABLET, WAYSTONE};
        assert!(turned_on(TABLET.text).is_empty());
        assert!(turned_on(WAYSTONE.text).is_empty());
    }

    #[test]
    fn every_filler_stat_is_in_the_data() {
        for stat in FILLER {
            assert!(DATA.stat_entry_by_ref(stat).is_some(), "{stat}");
        }
    }

    #[test]
    fn rolls_and_modifiers_need_a_search() {
        assert!(!priced_by_name(
            Some(ItemCategory::Belt),
            Some(Rarity::Unique)
        ));
        assert!(!priced_by_name(
            Some(ItemCategory::Tablet),
            Some(Rarity::Magic)
        ));
        assert!(!priced_by_name(Some(ItemCategory::Map), Some(Rarity::Rare)));
        assert!(priced_by_name(Some(ItemCategory::Currency), None));
        assert!(priced_by_name(Some(ItemCategory::Gem), None));
    }
}
