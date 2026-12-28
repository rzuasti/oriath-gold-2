//! Stash pricing: the user's own listings, read as the items the game would copy, and how they are searched.

mod item_text;
mod mod_text;

pub use item_text::{Unreadable, item_text};

use crate::filters::StatFilter;
use crate::item::{ItemCategory, Rarity};

/// Whether the price file's price of an item's name says what the item is worth: not where rolls or modifiers do.
pub fn priced_by_name(category: Option<ItemCategory>, rarity: Option<Rarity>) -> bool {
    !matches!(rarity, Some(Rarity::Unique | Rarity::Rare | Rarity::Magic))
        && !matches!(category, Some(ItemCategory::Tablet | ItemCategory::Map))
}

/// Turns on every roll with a range of its own (uniques), so that a search finds copies at least about as good.
pub fn search_every_roll(filters: &mut [StatFilter]) {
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
    use crate::filters::PresetKind;
    use crate::filters::test_support::{parse, preset};
    use crate::fixture_game::UNIQUE_BELT;

    #[test]
    fn a_unique_is_searched_by_every_roll_that_varies() {
        let mut stats = preset(&parse(UNIQUE_BELT.text), PresetKind::Default).stats;
        search_every_roll(&mut stats);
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
