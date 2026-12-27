// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/create-item-filters.ts @ a025aebe (MIT).
//! Filters on the item itself: what to search by name, rarity, levels, sockets and its yes/no properties.

use super::common::max_useful_item_level;
use super::model::{Flag, ItemFilters, Numeric, RarityFilter, Search, Toggle};
use super::trials;
use crate::item::{Item, ItemCategory, ModifierType, Rarity};

const CANNON: &str = "Trarthan Cannon";
const LOGBOOK: &str = "Expedition Logbook";

/// Item filters of a preset. `exact` for the exact and base-item presets.
pub fn item_filters(item: &Item, exact: bool) -> ItemFilters {
    let mut filters = ItemFilters::new(search(item));
    let unique = item.rarity == Some(Rarity::Unique);
    let category = item.category;
    if gem(item) {
        return gem_filters(item, filters);
    }
    // Any rarity: an Inscribed Ultimatum is magic.
    if item.trials.is_some() {
        return trials::trial_filters(item, filters);
    }

    if item.stack_size.is_some() || item.base.trade_tag.is_some() {
        let value = item.stack_size.map_or(1, |s| s.value.max(1));
        filters.stack_size = Some(Numeric::new(value, false));
    }
    // Currency: its base and stack, nothing else.
    if category == Some(ItemCategory::Currency) {
        return filters;
    }

    if !(unique && item.base.unique.is_some()) && item.base.ref_name != CANNON {
        filters.relaxed = category.filter(|c| c.trade_id().is_some()).map(|c| Toggle {
            value: c,
            enabled: (!exact || c == ItemCategory::Map) && c != ItemCategory::Charm,
        });
    }
    if category == Some(ItemCategory::Map)
        && let Some(waystone) = &item.waystone
    {
        filters.waystone_tier = Some(Numeric::new(waystone.tier, true));
    }
    if item.base.ref_name == LOGBOOK
        && let Some(level) = item.area_level
    {
        filters.area_level = Some(Numeric::new(level, true));
    }

    if let Some(quality) = item.quality.filter(|q| *q > 0) {
        let useful = category.is_some_and(|c| {
            matches!(c, ItemCategory::Flask | ItemCategory::Charm) || c.is_weapon() || c.is_armour()
        });
        filters.quality = if quality >= 20 && category == Some(ItemCategory::Flask) {
            // Shown at 20, searched above.
            Some(Numeric::new(quality, quality > 20))
        } else if quality > 20 && useful {
            // Rares are crafted already: their quality matters less.
            Some(Numeric::new(quality, item.rarity != Some(Rarity::Rare)))
        } else if category == Some(ItemCategory::Charm) {
            Some(Numeric::new(quality, quality >= 10))
        } else {
            None
        };
    }

    if let Some(sockets) = item.rune_sockets.as_ref().filter(|s| s.available > 0) {
        filters.rune_sockets = Some(Numeric::new(
            sockets.available,
            sockets.current > sockets.normal || item.corrupted.is_some(),
        ));
    }

    if let Some(requires) = &item.requires
        && item.rarity == Some(Rarity::Rare)
        && !exact
        && requires.level > 0
        && requires.level <= 75
        && item.item_level.is_some_and(|l| l <= 75)
    {
        filters.requires_level = Some(Numeric::new(requires.level, false));
    }

    flags(item, exact, &mut filters);
    filters.rarity = rarity(item, exact);

    if let Some(level) = item.item_level
        && let Some(cap) = max_useful_item_level(category)
        && !unique
        && category != Some(ItemCategory::Map)
        && item.base.ref_name != LOGBOOK
    {
        filters.item_level = Some(Numeric::new(
            level.min(cap),
            exact && !matches!(category, Some(ItemCategory::Flask | ItemCategory::Charm)),
        ));
    }

    if item.unidentified {
        filters.unidentified = Some(match item.unidentified_tier {
            Some(tier) => Toggle {
                value: Some(tier),
                enabled: tier >= 5,
            },
            None => Toggle {
                value: None,
                enabled: unique,
            },
        });
    }

    if item.unrevealed {
        let count = item
            .modifiers
            .iter()
            .filter(|m| m.info.mod_type == ModifierType::Veiled)
            .count() as u32;
        filters.unrevealed = Some(Numeric::new(count, unique));
        if !unique && let Some(level) = &mut filters.item_level {
            level.enabled = true;
        }
    }
    filters
}

/// Skill, support and meta gems; the exchange lists none.
fn gem(item: &Item) -> bool {
    use ItemCategory::*;
    matches!(
        item.category,
        Some(Gem | ActiveSkillGem | SupportSkillGem | MetaSkillGem)
    ) && item.base.trade_tag.is_none()
}

/// Gems: their corruption, and their quality and level once near the top.
fn gem_filters(item: &Item, mut filters: ItemFilters) -> ItemFilters {
    match item.corrupted {
        None => filters.corrupted = Flag::No,
        Some(c) if !c.twice => filters.twice_corrupted = Flag::No,
        Some(_) => {}
    }
    if let Some(quality) = item.quality.filter(|q| *q > 0) {
        filters.quality = Some(Numeric::new(quality, quality >= 16));
    }
    if let Some(level) = item.gem_level {
        filters.gem_level = Some(Numeric::new(level, level >= 19));
    }
    filters
}

/// Uniques by name and base; the rest by base.
fn search(item: &Item) -> Search {
    match &item.base.unique {
        Some(unique) if item.rarity == Some(Rarity::Unique) => Search {
            name: Some(item.base.ref_name.clone()),
            base_type: Some(unique.base.clone()),
        },
        _ => Search {
            name: None,
            base_type: Some(item.base.ref_name.clone()),
        },
    }
}

/// Magic jewels are bought to be corrupted: searched as magic, corrupted or not as the item is.
fn magic_jewel(item: &Item) -> bool {
    item.rarity == Some(Rarity::Magic) && item.category == Some(ItemCategory::Jewel)
}

/// Corrupted, mirrored, sanctified and fractured, as the search asks for them.
fn flags(item: &Item, exact: bool, filters: &mut ItemFilters) {
    let common = matches!(
        item.rarity,
        Some(Rarity::Normal | Rarity::Magic | Rarity::Rare)
    );
    // Waystones: a buyer does not mind a corrupted one with the right modifiers.
    let corruption =
        !item.unmodifiable && item.category != Some(ItemCategory::Map) && item.rarity.is_some();
    let corrupted = item.corrupted.is_some();
    let jewel = magic_jewel(item);
    // A sanctified item lists the same corrupted or not.
    if corruption && !item.sanctified {
        if !corrupted {
            filters.corrupted = Flag::No;
        } else if jewel {
            filters.corrupted = Flag::Yes;
        }
        if item.corrupted.is_some_and(|c| !c.twice) {
            filters.twice_corrupted = Flag::No;
        }
    }
    if !item.mirrored && common {
        filters.mirrored = Flag::No;
    }
    let corrupted_any = corruption && corrupted && !jewel;
    if !item.sanctified && !corrupted_any && common {
        filters.sanctified = Flag::No;
    }
    if item.foil {
        filters.foil = Some(false);
    }
    if !item.fractured && exact {
        filters.fractured = Flag::No;
    }
}

fn rarity(item: &Item, exact: bool) -> Option<Toggle<RarityFilter>> {
    let on = |value| {
        Some(Toggle {
            value,
            enabled: true,
        })
    };
    let consumable_or_magic_only = matches!(
        item.category,
        Some(ItemCategory::Map | ItemCategory::Tablet | ItemCategory::Flask | ItemCategory::Charm)
    );
    match item.rarity {
        _ if magic_jewel(item) => on(RarityFilter::Magic),
        Some(Rarity::Magic) if exact && !consumable_or_magic_only => on(RarityFilter::Magic),
        // Chance orbs work on normal items only.
        Some(Rarity::Normal) if exact && item.base.ref_name != "Idol of Estazunti" => {
            on(RarityFilter::Normal)
        }
        Some(Rarity::Normal | Rarity::Magic | Rarity::Rare) => on(RarityFilter::NonUnique),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    // Ported from Exiled Exchange 2 renderer/specs/web/price-check/filters/create-item-filters.test.ts @ a025aebe (MIT).
    use super::*;
    use crate::filters::test_support::{item, parse};
    use crate::fixture_game::{SKILL_GEM, WAYSTONE};
    use crate::fixture_items::{UNCUT_SKILL_GEM, UNCUT_SPIRIT_GEM, UNCUT_SUPPORT_GEM};

    fn unidentified(tier: Option<u32>, rarity: Option<Rarity>) -> Option<Toggle<Option<u32>>> {
        let mut item = item();
        item.unidentified = true;
        item.unidentified_tier = tier;
        item.rarity = rarity;
        item_filters(&item, false).unidentified
    }

    #[test]
    fn identified_items_have_no_unidentified_filter() {
        assert_eq!(item_filters(&item(), false).unidentified, None);
    }

    #[test]
    fn unidentified_items_search_unidentified_or_their_tier() {
        assert_eq!(unidentified(None, None).map(|t| t.value), Some(None));
        assert_eq!(unidentified(Some(4), None).map(|t| t.value), Some(Some(4)));
    }

    #[test]
    fn unidentified_is_on_for_uniques_only() {
        for (rarity, enabled) in [
            (Rarity::Magic, false),
            (Rarity::Rare, false),
            (Rarity::Unique, true),
        ] {
            assert_eq!(
                unidentified(None, Some(rarity)).unwrap().enabled,
                enabled,
                "{rarity:?}"
            );
        }
    }

    fn gem(text: &str) -> ItemFilters {
        item_filters(&parse(text), false)
    }

    #[test]
    fn gems_search_their_level_from_19_and_their_quality_from_16() {
        let low = gem(SKILL_GEM.text);
        assert_eq!(low.gem_level, Some(Numeric::new(14, false)));
        assert_eq!(low.quality, None);
        assert_eq!(low.relaxed, None);
        assert_eq!(low.search.base_type.as_deref(), Some("Elemental Weakness"));

        let high = SKILL_GEM
            .text
            .replace("Level: 14", "Level: 20\nQuality: +16% (augmented)");
        let high = gem(&high);
        assert_eq!(high.gem_level, Some(Numeric::new(20, true)));
        assert_eq!(high.quality, Some(Numeric::new(16, true)));
    }

    #[test]
    fn gems_search_their_corruption() {
        let clean = gem(SKILL_GEM.text);
        assert_eq!(
            (clean.corrupted, clean.twice_corrupted),
            (Flag::No, Flag::Any)
        );
        let once = gem(&format!("{}--------\nCorrupted\n", SKILL_GEM.text));
        assert_eq!(
            (once.corrupted, once.twice_corrupted),
            (Flag::Any, Flag::No)
        );
        let mut twice = parse(SKILL_GEM.text);
        twice.corrupted = Some(crate::item::Corruption { twice: true });
        let twice = item_filters(&twice, false);
        assert_eq!(
            (twice.corrupted, twice.twice_corrupted),
            (Flag::Any, Flag::Any)
        );
    }

    // Ported from Exiled Exchange 2 renderer/specs/Parser/skillGem.test.ts ("Create Filter for uncut gems")
    // @ a025aebe (MIT).
    #[test]
    fn uncut_gems_search_by_base_without_a_gem_level() {
        for fixture in [&UNCUT_SKILL_GEM, &UNCUT_SPIRIT_GEM, &UNCUT_SUPPORT_GEM] {
            let filters = item_filters(&parse(fixture.text), true);
            assert!(filters.search.base_type.is_some(), "{}", fixture.name);
            assert_eq!(filters.gem_level, None, "{}", fixture.name);
        }
    }

    #[test]
    fn waystones_search_their_tier_among_waystones() {
        for exact in [false, true] {
            let filters = item_filters(&parse(WAYSTONE.text), exact);
            assert_eq!(filters.waystone_tier, Some(Numeric::new(11, true)));
            assert_eq!(
                filters.relaxed,
                Some(Toggle {
                    value: ItemCategory::Map,
                    enabled: true
                })
            );
            assert_eq!(filters.item_level, None);
            assert_eq!(filters.corrupted, Flag::Any);
        }
    }

    #[test]
    fn unidentified_tier_is_on_from_tier_5() {
        for (tier, enabled) in [(2, false), (3, false), (4, false), (5, true)] {
            let filter = unidentified(Some(tier), None).unwrap();
            assert_eq!(filter.value, Some(tier));
            assert_eq!(filter.enabled, enabled, "tier {tier}");
        }
    }
}
