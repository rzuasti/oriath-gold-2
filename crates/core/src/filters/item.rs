// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/create-item-filters.ts @ a025aebe (MIT).
//! Filters on the item itself: what to search by name, rarity, levels, sockets and its yes/no properties.

use super::common::max_useful_item_level;
use super::model::{Flag, ItemFilters, Numeric, RarityFilter, Search, Toggle};
use super::trials;
use crate::item::{Item, ItemCategory, ModifierType, Rarity};
use crate::names::items::{EXPEDITION_LOGBOOK, IDOL_OF_ESTAZUNTI, TRARTHAN_CANNON};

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

    if !(unique && item.base.unique.is_some()) && item.base.ref_name != TRARTHAN_CANNON {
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
    if item.base.ref_name == EXPEDITION_LOGBOOK
        && let Some(level) = item.area_level
    {
        filters.area_level = Some(Numeric::new(level, true));
    }

    filters.quality = quality_filter(item);
    filters.rune_sockets = rune_sockets_filter(item);
    filters.requires_level = requires_level_filter(item, exact);
    flags(item, exact, &mut filters);
    filters.rarity = rarity(item, exact);
    filters.item_level = item_level_filter(item, exact);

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

/// Quality, on the kinds where it sets the price.
fn quality_filter(item: &Item) -> Option<Numeric> {
    let quality = item.quality.filter(|q| *q > 0)?;
    let category = item.category;
    let useful = category.is_some_and(|c| {
        matches!(c, ItemCategory::Flask | ItemCategory::Charm) || c.is_weapon() || c.is_armour()
    });
    if quality >= 20 && category == Some(ItemCategory::Flask) {
        // Shown at 20, searched above.
        Some(Numeric::new(quality, quality > 20))
    } else if quality > 20 && useful {
        // Rares are crafted already: their quality matters less.
        Some(Numeric::new(quality, item.rarity != Some(Rarity::Rare)))
    } else if category == Some(ItemCategory::Charm) {
        Some(Numeric::new(quality, quality >= 10))
    } else {
        None
    }
}

/// The sockets that can take another rune; on when the item has more than its kind, or is corrupted.
fn rune_sockets_filter(item: &Item) -> Option<Numeric> {
    let sockets = item.rune_sockets.as_ref().filter(|s| s.available > 0)?;
    let more = sockets.current > sockets.normal || item.corrupted.is_some();
    Some(Numeric::new(sockets.available, more))
}

/// A rare's required level, offered while levelling.
fn requires_level_filter(item: &Item, exact: bool) -> Option<Numeric> {
    let level = item.requires.as_ref()?.level;
    let levelling = (1..=75).contains(&level) && item.item_level.is_some_and(|l| l <= 75);
    (item.rarity == Some(Rarity::Rare) && !exact && levelling).then(|| Numeric::new(level, false))
}

/// The item level, up to the cap of its kind; uniques and logbooks are searched without.
fn item_level_filter(item: &Item, exact: bool) -> Option<Numeric> {
    let level = item.item_level?;
    let cap = max_useful_item_level(item.category)?;
    if item.rarity == Some(Rarity::Unique) || item.base.ref_name == EXPEDITION_LOGBOOK {
        return None;
    }
    let consumable = matches!(
        item.category,
        Some(ItemCategory::Flask | ItemCategory::Charm)
    );
    Some(Numeric::new(level.min(cap), exact && !consumable))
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
        Some(Rarity::Normal) if exact && item.base.ref_name != IDOL_OF_ESTAZUNTI => {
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
    use crate::fixture_game::{SKILL_GEM, WAYSTONE};
    use crate::fixture_items::{UNCUT_SKILL_GEM, UNCUT_SPIRIT_GEM, UNCUT_SUPPORT_GEM};
    use crate::test_support::{item, parse};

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

    fn flags_of(change: impl FnOnce(&mut Item), exact: bool) -> [Flag; 5] {
        let mut item = item();
        item.rarity = Some(Rarity::Rare);
        change(&mut item);
        let f = item_filters(&item, exact);
        [
            f.corrupted,
            f.twice_corrupted,
            f.mirrored,
            f.sanctified,
            f.fractured,
        ]
    }

    #[test]
    fn a_plain_rare_searches_items_that_are_none_of_the_flags() {
        let [corrupted, twice, mirrored, sanctified, fractured] = flags_of(|_| {}, true);
        assert_eq!([corrupted, mirrored, sanctified, fractured], [Flag::No; 4]);
        assert_eq!(twice, Flag::Any);
        // Only the exact presets leave fractured items out.
        assert_eq!(flags_of(|_| {}, false)[4], Flag::Any);
    }

    #[test]
    fn a_corrupted_item_searches_either_and_one_corrupted_once_not_twice() {
        use crate::item::Corruption;
        let once = flags_of(|i| i.corrupted = Some(Corruption { twice: false }), false);
        assert_eq!(once[..2], [Flag::Any, Flag::No]);
        // Corrupted items are not sanctified, so the flag says nothing.
        assert_eq!(once[3], Flag::Any);
        let twice = flags_of(|i| i.corrupted = Some(Corruption { twice: true }), false);
        assert_eq!(twice[..2], [Flag::Any, Flag::Any]);
    }

    #[test]
    fn a_magic_jewel_searches_its_own_corruption() {
        use crate::item::Corruption;
        let jewel = |corrupted: bool| {
            flags_of(
                |i| {
                    i.rarity = Some(Rarity::Magic);
                    i.category = Some(ItemCategory::Jewel);
                    i.corrupted = corrupted.then_some(Corruption { twice: false });
                },
                false,
            )
        };
        assert_eq!(jewel(true)[0], Flag::Yes);
        assert_eq!(jewel(true)[3], Flag::No);
        assert_eq!(jewel(false)[0], Flag::No);
    }

    #[test]
    fn mirrored_sanctified_and_fractured_items_search_any() {
        assert_eq!(flags_of(|i| i.mirrored = true, true)[2], Flag::Any);
        let sanctified = flags_of(|i| i.sanctified = true, true);
        // A sanctified item lists the same corrupted or not.
        assert_eq!([sanctified[0], sanctified[3]], [Flag::Any, Flag::Any]);
        assert_eq!(flags_of(|i| i.fractured = true, true)[4], Flag::Any);
        // Uniques are never mirrored or sanctified.
        let unique = flags_of(|i| i.rarity = Some(Rarity::Unique), true);
        assert_eq!([unique[2], unique[3]], [Flag::Any, Flag::Any]);
    }

    #[test]
    fn rarity_is_searched_by_kind_and_preset() {
        let rarity = |rarity: Rarity, category: Option<ItemCategory>, exact: bool| {
            let mut item = item();
            item.rarity = Some(rarity);
            item.category = category;
            item_filters(&item, exact).rarity.map(|toggle| toggle.value)
        };
        let helmet = Some(ItemCategory::Helmet);
        assert_eq!(
            rarity(Rarity::Rare, helmet, true),
            Some(RarityFilter::NonUnique)
        );
        assert_eq!(
            rarity(Rarity::Magic, helmet, false),
            Some(RarityFilter::NonUnique)
        );
        assert_eq!(
            rarity(Rarity::Magic, helmet, true),
            Some(RarityFilter::Magic)
        );
        assert_eq!(
            rarity(Rarity::Normal, helmet, true),
            Some(RarityFilter::Normal)
        );
        // Magic flasks are searched among all non-unique ones; magic jewels always as magic.
        let flask = Some(ItemCategory::Flask);
        assert_eq!(
            rarity(Rarity::Magic, flask, true),
            Some(RarityFilter::NonUnique)
        );
        let jewel = Some(ItemCategory::Jewel);
        assert_eq!(
            rarity(Rarity::Magic, jewel, false),
            Some(RarityFilter::Magic)
        );
        assert_eq!(rarity(Rarity::Unique, helmet, true), None);
    }

    #[test]
    fn quality_sockets_and_required_level_follow_their_rules() {
        use crate::item::{Requirements, RuneSockets};
        let filters = |change: &dyn Fn(&mut Item)| {
            let mut item = item();
            item.rarity = Some(Rarity::Magic);
            item.category = Some(ItemCategory::Helmet);
            change(&mut item);
            item_filters(&item, false)
        };
        // Quality counts above 20 only, and less on a rare.
        assert_eq!(filters(&|i| i.quality = Some(20)).quality, None);
        let over = filters(&|i| i.quality = Some(23)).quality;
        assert_eq!(over, Some(Numeric::new(23, true)));
        let rare = filters(&|i| {
            i.quality = Some(23);
            i.rarity = Some(Rarity::Rare);
        });
        assert_eq!(rare.quality, Some(Numeric::new(23, false)));

        // Sockets are on when the item has more than its kind, or is corrupted.
        let sockets = |current: u32| RuneSockets {
            empty: current,
            current,
            available: current,
            normal: 1,
            runes: vec![None; current as usize],
        };
        let one = filters(&|i| i.rune_sockets = Some(sockets(1))).rune_sockets;
        assert_eq!(one, Some(Numeric::new(1, false)));
        let two = filters(&|i| i.rune_sockets = Some(sockets(2))).rune_sockets;
        assert_eq!(two, Some(Numeric::new(2, true)));

        // A rare's required level is offered while levelling, and off.
        let levelling = |level: u32, item_level: u32| {
            filters(&|i| {
                i.rarity = Some(Rarity::Rare);
                i.item_level = Some(item_level);
                i.requires = Some(Requirements {
                    level,
                    ..Requirements::default()
                });
            })
            .requires_level
        };
        assert_eq!(levelling(40, 45), Some(Numeric::new(40, false)));
        assert_eq!(levelling(40, 80), None);
        assert_eq!(levelling(0, 45), None);
    }
}
