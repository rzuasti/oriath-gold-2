// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/create-stat-filters.ts (createEmptyModifierFilter,
// maxUsefulModifiers) @ a025aebe (MIT).
//! Empty modifier slots: how many prefixes and suffixes an item can still take.

use super::common::explicit_modifier_count;
use super::model::{
    Extra, FilterRoll, FilterTag, HideReason, InternalId, Slot, SlotCounts, StatFilter, StatSearch,
    StatView, Target,
};
use super::stat::stat_sources_total;
use crate::item::{Item, ItemCategory, Rarity};

const MORE_PREFIXES: &str = "# Prefix Modifier allowed";
const MORE_SUFFIXES: &str = "# Suffix Modifier allowed";

/// The empty prefix or suffix slots of a magic or rare item that currency can still change.
pub fn empty_modifier_filter(item: &Item, exact: bool) -> Option<StatFilter> {
    if !item.is_modifiable()
        || item.category == Some(ItemCategory::Map)
        || !matches!(item.rarity, Some(Rarity::Rare | Rarity::Magic))
    {
        return None;
    }
    let count = explicit_modifier_count(item);
    // Every stat of the item counts, also those a preset does not search (a rune's).
    let stats = item.stats.iter().map(|sum| {
        let total = stat_sources_total(&sum.sources).map(|roll| roll.value);
        (sum.stat.stat_ref.as_str(), total)
    });
    let max = max_modifiers_by_slot(item, stats);
    if count.total() == max.any || count.total() == 0 {
        return None;
    }
    let slot = if count.suffixes == max.suffix {
        Slot::Prefix
    } else if count.prefixes == max.prefix {
        Slot::Suffix
    } else {
        Slot::Any
    };
    let counts = SlotCounts {
        any: max.any.saturating_sub(count.total()),
        prefix: max.prefix.saturating_sub(count.prefixes),
        suffix: max.suffix.saturating_sub(count.suffixes),
    };
    let value = counts.get(slot) as f64;
    Some(StatFilter {
        search: StatSearch {
            min: Some(value),
            extra: Some(Extra::EmptyModifier { slot, counts }),
            ..StatSearch::new(Target::Internal(InternalId::EmptyModifier), exact)
        },
        view: StatView {
            hidden: (!exact).then_some(HideReason::EmptyModifier),
            roll: Some(FilterRoll::fixed(value)),
            ..StatView::new("# Empty Modifier", "# Empty Modifier", FilterTag::Pseudo)
        },
    })
}

/// Modifier slots of the item: by rarity and kind, changed by stats that allow more or fewer.
fn max_modifiers_by_slot<'s>(
    item: &Item,
    stats: impl IntoIterator<Item = (&'s str, Option<f64>)>,
) -> SlotCounts {
    let base: i64 = match item.rarity {
        Some(Rarity::Normal) => 0,
        Some(Rarity::Magic) => 1,
        _ => match item.category {
            Some(ItemCategory::Jewel | ItemCategory::Tablet | ItemCategory::Relic) => 2,
            _ => 3,
        },
    };
    let (mut prefix, mut suffix) = (base, base);
    for (stat_ref, value) in stats {
        let value = value.unwrap_or(0.0) as i64;
        match stat_ref {
            MORE_PREFIXES => prefix = prefix.saturating_add(value),
            MORE_SUFFIXES => suffix = suffix.saturating_add(value),
            _ => {}
        }
    }
    // Crafted text can claim any number of slots.
    let slots = |n: i64| n.clamp(0, u16::MAX.into()) as u32;
    let (prefix, suffix) = (slots(prefix), slots(suffix));
    SlotCounts {
        any: prefix + suffix,
        prefix,
        suffix,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{Generation, Modifier, ModifierInfo, ModifierType};
    use crate::test_support::{add_stat, item};

    // Ported from Exiled Exchange 2 renderer/specs/web/price-check/filters/create-stat-filters.test.ts @ a025aebe (MIT).
    #[test]
    fn modifier_slots_by_rarity() {
        for (rarity, slots) in [(Rarity::Normal, 0), (Rarity::Magic, 1), (Rarity::Rare, 3)] {
            let mut item = item();
            item.rarity = Some(rarity);
            let max = max_modifiers_by_slot(&item, []);
            assert_eq!((max.any, max.prefix, max.suffix), (2 * slots, slots, slots));
        }
    }

    #[test]
    fn stats_change_the_modifier_slots() {
        const P: &str = MORE_PREFIXES;
        const S: &str = MORE_SUFFIXES;
        type Case = (Rarity, &'static [(&'static str, f64)], u32, u32);
        let cases: [Case; 20] = [
            (Rarity::Rare, &[], 3, 3),
            (Rarity::Rare, &[("# to all Attributes", 1.0)], 3, 3),
            (Rarity::Magic, &[(S, 2.0)], 1, 3),
            (Rarity::Magic, &[(P, -1.0)], 0, 1),
            (Rarity::Rare, &[(S, 2.0)], 3, 5),
            (Rarity::Rare, &[(S, 1.0)], 3, 4),
            (Rarity::Rare, &[(S, -1.0)], 3, 2),
            (Rarity::Rare, &[(S, -2.0)], 3, 1),
            (Rarity::Rare, &[(S, -3.0)], 3, 0),
            (Rarity::Rare, &[(P, 2.0)], 5, 3),
            (Rarity::Rare, &[(P, 1.0)], 4, 3),
            (Rarity::Rare, &[(P, -1.0)], 2, 3),
            (Rarity::Rare, &[(P, -2.0)], 1, 3),
            (Rarity::Rare, &[(P, -3.0)], 0, 3),
            (Rarity::Rare, &[(P, 1.0), (S, 1.0)], 4, 4),
            (Rarity::Rare, &[(P, 2.0), (S, -1.0)], 5, 2),
            (Rarity::Rare, &[(P, -1.0), (S, 2.0)], 2, 5),
            (Rarity::Rare, &[(P, -2.0), (S, -2.0)], 1, 1),
            (Rarity::Rare, &[(P, -3.0), (S, 2.0)], 0, 5),
            (Rarity::Rare, &[(S, 2.0), (S, 2.0)], 3, 7),
        ];
        for (i, (rarity, stats, prefix, suffix)) in cases.into_iter().enumerate() {
            let mut item = item();
            item.rarity = Some(rarity);
            let max = max_modifiers_by_slot(&item, stats.iter().map(|(r, v)| (*r, Some(*v))));
            assert_eq!(
                (max.any, max.prefix, max.suffix),
                (prefix + suffix, prefix, suffix),
                "case {i}"
            );
        }
    }

    #[test]
    fn huge_slot_counts_do_not_overflow() {
        let max = max_modifiers_by_slot(
            &item(),
            [(MORE_PREFIXES, Some(1e30)), (MORE_SUFFIXES, Some(1e30))],
        );
        assert_eq!((max.prefix, max.suffix), (65535, 65535));
    }

    #[test]
    fn a_slot_a_rune_adds_counts_in_every_preset() {
        let mut item = item();
        item.rarity = Some(Rarity::Rare);
        for generation in [Generation::Prefix; 3]
            .into_iter()
            .chain([Generation::Suffix; 3])
        {
            item.modifiers.push(Modifier {
                info: ModifierInfo {
                    generation: Some(generation),
                    ..ModifierInfo::new(ModifierType::Explicit)
                },
                stats: Vec::new(),
            });
        }
        // Full: no slot to search.
        assert!(empty_modifier_filter(&item, true).is_none());
        add_stat(
            &mut item,
            MORE_SUFFIXES,
            (1.0, 1.0, 1.0),
            ModifierType::Rune,
            None,
        );
        let filter = empty_modifier_filter(&item, true).unwrap();
        let counts = SlotCounts {
            any: 1,
            prefix: 0,
            suffix: 1,
        };
        let slot = Slot::Suffix;
        assert_eq!(
            filter.search.extra,
            Some(Extra::EmptyModifier { slot, counts })
        );
    }
}
