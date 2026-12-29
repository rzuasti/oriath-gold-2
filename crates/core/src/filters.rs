// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/create-presets.ts @ a025aebe (MIT), with the
// hooks of Kalandra renderer/src/web/price-check/filters/create-presets.ts @ 32381f70 (AGPL-3.0).
//! Builds trade-search filters and their default selection from a parsed item.

mod anointments;
mod base_resistance;
mod common;
mod empty_slots;
pub(crate) mod item;
pub(crate) mod mageblood;
pub(crate) mod model;
mod properties;
mod pseudo;
mod q20;
mod roll;
mod stat;
mod stats;
pub(crate) mod trials;
pub(crate) mod value;
mod waystones;

pub use model::*;
pub use roll::roll_text;

use crate::data::GameData;
use crate::item::{Item, ItemCategory, Rarity};
use common::{has_crafting_value, likely_finished};

/// The presets of an item: the exact one for kinds without a default view; else the default one, and the
/// base-item one for crafting bases.
pub fn presets(item: &Item, data: &GameData, options: &FilterOptions) -> Presets {
    let exact = |kind| Preset {
        kind,
        item: item::item_filters(item, true),
        stats: stats::exact_stat_filters(item, data, options.stat_range),
    };
    let base_item = || {
        let mut preset = exact(PresetKind::BaseItem);
        preset.stats =
            base_resistance::total_resistance_of_base(preset.stats, item, data, options.stat_range);
        preset
    };
    if exact_only(item) {
        return Presets {
            active: PresetKind::Exact,
            presets: vec![exact(PresetKind::Exact)],
        };
    }
    if item.rarity == Some(Rarity::Unique) && item.base.ref_name == mageblood::MAGEBLOOD {
        return Presets {
            active: PresetKind::Exact,
            presets: vec![mageblood::preset(
                item,
                item::item_filters(item, true),
                options.stat_range,
            )],
        };
    }
    let mut default = Preset {
        kind: PresetKind::Default,
        item: item::item_filters(item, false),
        stats: stats::default_stat_filters(item, data, options),
    };
    if options.smart_defaults {
        value::enable_base_item_level(&mut default.item, &default.stats, item);
    }
    let mut presets = vec![default];
    if !likely_finished(item) && has_crafting_value(item) {
        presets.push(base_item());
    }
    Presets {
        active: PresetKind::Default,
        presets,
    }
}

/// Kinds searched by their exact stats only.
fn exact_only(item: &Item) -> bool {
    use ItemCategory::*;
    let unique = item.rarity == Some(Rarity::Unique);
    item.unidentified
        || item.rarity == Some(Rarity::Normal)
        || (item.base.craftable.is_none() && !unique)
        || (matches!(
            item.category,
            Some(Flask | Relic | Tablet | Wombgift | AssassinCoin)
        ) && !unique)
        || item
            .trials
            .as_ref()
            .is_some_and(|t| t.number_of_trials.is_some())
}

#[cfg(test)]
mod tests {
    // The base item cases are ported from Kalandra renderer/specs/web/price-check/filters/create-presets.test.ts
    // @ 32381f70 (AGPL-3.0).
    use super::*;
    use crate::fixture_game::SKILL_GEM;
    use crate::fixture_items::{CHARM_QUALITY, RARE_WITH_IMPLICIT, TWO_LINE_ONE_IMPLICIT_ITEM};
    use crate::fixture_kalandra::{MAGIC_JEWEL, RARE_JEWEL, RARE_MAP};
    use crate::test_support::{DATA, OPTIONS, parse};

    fn kinds(text: &str) -> (PresetKind, Vec<PresetKind>) {
        let presets = presets(&parse(text), &DATA, &OPTIONS);
        (
            presets.active,
            presets.presets.iter().map(|p| p.kind).collect(),
        )
    }

    #[test]
    fn gives_crafting_bases_the_base_item_preset() {
        let cases = [
            ("rare waystone", false, RARE_MAP, 80),
            ("rare jewel", false, RARE_JEWEL, 79),
            ("magic jewel", true, MAGIC_JEWEL, 79),
            (
                "rare ring of a high item level",
                true,
                RARE_WITH_IMPLICIT.text,
                79,
            ),
        ];
        for (name, base_item, text, item_level) in cases {
            assert_eq!(parse(text).item_level, Some(item_level), "{name}");
            let expected = if base_item {
                vec![PresetKind::Default, PresetKind::BaseItem]
            } else {
                vec![PresetKind::Default]
            };
            assert_eq!(kinds(text), (PresetKind::Default, expected), "{name}");
        }
    }

    // Ported from Kalandra renderer/specs/web/price-check/filters/pseudo/index.test.ts (Temple Tablet) and
    // exact-preset.test.ts @ 32381f70 (AGPL-3.0).
    fn temple_tablet() -> String {
        TWO_LINE_ONE_IMPLICIT_ITEM
            .text
            .replace("Delirium Precursor Tablet", "Temple Tablet")
            .replace(
                "Adds a Mirror of Delirium to a Map",
                "Adds Vaal Beacons to a Map",
            )
    }

    #[test]
    fn a_temple_tablet_searches_its_uses() {
        let item = parse(&temple_tablet());
        assert_eq!(item.category, Some(ItemCategory::Tablet));
        let presets = presets(&item, &DATA, &OPTIONS);
        let uses = crate::test_support::find(&presets.active().stats, "# uses remaining");
        assert!(uses.search.enabled);
        assert_eq!(uses.view.roll.map(|r| r.value), Some(17.0));
        assert_eq!(uses.search.min, Some(17.0));
    }

    #[test]
    fn a_rare_tablet_with_five_modifiers_has_their_filters() {
        let text = temple_tablet().replace(
            "{ Suffix Modifier \"of Phobia\"",
            "{ Prefix Modifier \"Breeding\" }\n7(4-10)% increased Pack Size in Map\n{ Suffix Modifier \"of Phobia\"",
        );
        let presets = presets(&parse(&text), &DATA, &OPTIONS).presets;
        assert_eq!(presets.len(), 1);
        let explicit = presets[0]
            .stats
            .iter()
            .filter(|f| f.view.tag == FilterTag::Explicit)
            .count();
        // The fifth repeats a stat: one filter per stat.
        assert_eq!(explicit, 4);
    }

    #[test]
    fn a_charm_searches_its_base_in_every_preset() {
        let item = parse(CHARM_QUALITY.text);
        for preset in presets(&item, &DATA, &OPTIONS).presets {
            assert_eq!(
                preset.item.relaxed,
                Some(Toggle {
                    value: ItemCategory::Charm,
                    enabled: false
                })
            );
        }
    }

    #[test]
    fn a_gem_gets_the_default_preset_only() {
        assert_eq!(
            kinds(SKILL_GEM.text),
            (PresetKind::Default, vec![PresetKind::Default])
        );
    }
}
