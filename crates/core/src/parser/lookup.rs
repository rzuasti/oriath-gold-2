// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (findInDatabase) @ a025aebe (MIT).
//! The item's record in the game data, and the category it gives.

use std::borrow::Cow;

use super::{ParseError, ParseState};
use crate::data::{BaseType, Namespace};
use crate::item::{ItemCategory, Rarity};

pub fn find_in_database(state: &mut ParseState) -> Result<(), ParseError> {
    let data = state.data;
    let item = &state.item;
    let (namespace, key) = if item.category == Some(ItemCategory::Gem) {
        (Namespace::Gem, &state.name)
    } else if item.rarity == Some(Rarity::Unique) && !item.unidentified {
        (Namespace::Unique, &state.name)
    } else {
        (
            Namespace::Item,
            state.base_type.as_ref().unwrap_or(&state.name),
        )
    };
    let records = match data.items_by_ref(namespace, key) {
        [] => data.items_by_name(namespace, key),
        found => found,
    };

    let record: Cow<BaseType> = if records.is_empty() {
        let found = state.trade.and_then(|trade| {
            trade.base_type(
                &state.name,
                state.base_type.as_deref(),
                item.rarity,
                item.category,
            )
        });
        Cow::Owned(found.ok_or_else(|| ParseError::UnknownItem { name: key.clone() })?)
    } else {
        Cow::Borrowed(&records[unique_on_base(records, state)])
    };

    let category = state.item.category;
    if category.is_none()
        || record
            .craftable
            .as_ref()
            .is_some_and(|c| c.category == ItemCategory::Wombgift)
    {
        if let Some(craftable) = &record.craftable {
            state.item.category = Some(craftable.category);
        } else if let Some(unique) = &record.unique {
            state.item.category = data
                .items_by_ref(Namespace::Item, &unique.base)
                .first()
                .and_then(|base| base.craftable.as_ref())
                .map(|craftable| craftable.category)
                .or(category);
        }
    }
    state.item.base = record;
    Ok(())
}

/// For a unique on several bases, the record of this item's base; else the first record.
fn unique_on_base(records: &[BaseType], state: &ParseState) -> usize {
    if records[0].unique.is_none() {
        return 0;
    }
    if let Some(index) = records
        .iter()
        .position(|record| base_of(record) == state.base_type.as_deref())
    {
        return index;
    }
    // The base type line may be translated: match the base's ref name instead.
    state
        .base_type
        .as_ref()
        .and_then(|base_type| state.data.items_by_name(Namespace::Item, base_type).first())
        .and_then(|base| {
            records
                .iter()
                .position(|record| base_of(record) == Some(base.ref_name.as_str()))
        })
        .unwrap_or(0)
}

fn base_of(record: &BaseType) -> Option<&str> {
    record.unique.as_ref().map(|unique| unique.base.as_str())
}
