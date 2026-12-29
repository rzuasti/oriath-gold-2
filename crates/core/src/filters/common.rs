// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/common.ts @ a025aebe (MIT), with the item level
// cap of Kalandra renderer/src/web/price-check/filters/common.ts (hasCraftingValue) @ 32381f70 (AGPL-3.0).
//! What an item is worth to a crafter: item level caps, finished items, open modifier slots.

use crate::item::{Generation, Item, ItemCategory, Rarity};

/// The item level above which no more modifiers unlock; `None` for kinds searched without item level.
pub fn max_useful_item_level(category: Option<ItemCategory>) -> Option<u32> {
    match category {
        Some(ItemCategory::Wand | ItemCategory::Staff) => Some(81),
        Some(ItemCategory::Relic) => Some(80),
        Some(
            ItemCategory::Tablet
            | ItemCategory::Jewel
            | ItemCategory::Map
            | ItemCategory::AssassinCoin,
        ) => None,
        _ => Some(82),
    }
}

/// Unlikely to be crafted on further.
pub fn likely_finished(item: &Item) -> bool {
    item.rarity == Some(Rarity::Unique)
        // Quality above 20 sells bases; below 20 drops that way.
        || (item.quality == Some(20) && item.quality_type.is_none())
        || !item.is_modifiable()
}

/// Worth searching as a crafting base.
pub fn has_crafting_value(item: &Item) -> bool {
    // Kinds without a cap: item level makes no crafting base.
    let high_level = item.item_level.is_some_and(|level| {
        max_useful_item_level(item.category).is_some_and(|cap| level >= cap.saturating_sub(15))
    });
    let exceptional = item
        .rune_sockets
        .as_ref()
        .is_some_and(|s| s.current > s.normal);
    item.is_modifiable()
        && (item.fractured
            || (item.category == Some(ItemCategory::Jewel) && item.rarity == Some(Rarity::Magic))
            || high_level
            || exceptional
            || item.quality.is_some_and(|q| q > 20))
}

/// Explicit prefixes and suffixes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModifierCount {
    pub prefixes: u32,
    pub suffixes: u32,
}

impl ModifierCount {
    pub fn total(self) -> u32 {
        self.prefixes + self.suffixes
    }
}

pub fn explicit_modifier_count(item: &Item) -> ModifierCount {
    let mut count = ModifierCount {
        prefixes: 0,
        suffixes: 0,
    };
    for modifier in item
        .modifiers
        .iter()
        .filter(|m| m.info.mod_type.is_explicit())
    {
        match modifier.info.generation {
            Some(Generation::Prefix) => count.prefixes += 1,
            Some(Generation::Suffix) => count.suffixes += 1,
            _ => {}
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{QualityType, RuneSockets};
    use crate::test_support::item;

    fn rare(change: impl FnOnce(&mut Item)) -> Item<'static> {
        let mut item = item();
        item.rarity = Some(Rarity::Rare);
        item.category = Some(ItemCategory::Helmet);
        change(&mut item);
        item
    }

    #[test]
    fn finished_items_are_crafted_on_no_further() {
        assert!(!likely_finished(&rare(|_| {})));
        assert!(likely_finished(&rare(|i| i.rarity = Some(Rarity::Unique))));
        assert!(likely_finished(&rare(|i| i.mirrored = true)));
        // Quality 20 was put there; a catalyst's or any other was not.
        assert!(likely_finished(&rare(|i| i.quality = Some(20))));
        assert!(!likely_finished(&rare(|i| i.quality = Some(19))));
        let catalysed = rare(|i| {
            i.quality = Some(20);
            i.quality_type = Some(QualityType::Attribute);
        });
        assert!(!likely_finished(&catalysed));
    }

    #[test]
    fn a_crafting_base_has_the_level_a_fracture_a_socket_or_the_quality() {
        assert!(!has_crafting_value(&rare(|i| i.item_level = Some(66))));
        assert!(has_crafting_value(&rare(|i| i.item_level = Some(67))));
        assert!(has_crafting_value(&rare(|i| i.fractured = true)));
        assert!(has_crafting_value(&rare(|i| i.quality = Some(21))));
        assert!(!has_crafting_value(&rare(|i| i.quality = Some(20))));
        let sockets = |current: u32| RuneSockets {
            empty: current,
            current,
            available: current,
            normal: 1,
            runes: vec![None; current as usize],
        };
        assert!(has_crafting_value(&rare(
            |i| i.rune_sockets = Some(sockets(2))
        )));
        assert!(!has_crafting_value(&rare(
            |i| i.rune_sockets = Some(sockets(1))
        )));
        // Kinds without an item level cap: only magic jewels are bases.
        let jewel = |rarity: Rarity| {
            rare(|i| {
                i.category = Some(ItemCategory::Jewel);
                i.rarity = Some(rarity);
                i.item_level = Some(82);
            })
        };
        assert!(has_crafting_value(&jewel(Rarity::Magic)));
        assert!(!has_crafting_value(&jewel(Rarity::Rare)));
        // What currency cannot change is no base.
        let mirrored = rare(|i| {
            i.fractured = true;
            i.mirrored = true;
        });
        assert!(!has_crafting_value(&mirrored));
    }
}
