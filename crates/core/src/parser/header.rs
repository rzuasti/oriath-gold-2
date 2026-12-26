// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (parseNamePlate, parseSuperior, parseExceptional,
// markupConditionParser, isItemMissingItemClass) and magic-name.ts @ a025aebe (MIT).
//! The first section: rarity, name and base type; and the name cleanups before the database lookup.

use super::{ParseError, ParseState, labels};
use crate::data::{GameData, Namespace, TradeData};
use crate::item::{ItemCategory, Rarity};

/// Magic names longer than this are not split into word runs.
const MAX_NAME_WORDS: usize = 16;

/// Rarity, name and base type from the name plate.
pub fn name_plate(section: &[&str], state: &mut ParseState) -> Result<(), ParseError> {
    let mut lines = section.iter().copied().peekable();
    let missing_item_class = !lines
        .peek()
        .is_some_and(|line| line.starts_with(labels::ITEM_CLASS));
    if missing_item_class {
        // Meta skill gems have no item class line.
        if !is_missing_item_class(section) {
            return Err(ParseError::NotAnItem);
        }
    } else {
        lines.next();
    }
    let rarity = lines
        .next_if(|line| line.starts_with(labels::RARITY))
        .map(|line| &line[labels::RARITY.len()..]);
    state.name = markup(lines.next().ok_or(ParseError::NotAnItem)?);
    state.base_type = lines.next().map(markup);

    match rarity {
        Some(labels::RARITY_CURRENCY) => state.item.category = Some(ItemCategory::Currency),
        Some(labels::RARITY_GEM) => state.item.category = Some(ItemCategory::Gem),
        Some(labels::RARITY_NORMAL | labels::RARITY_QUEST) => {
            state.item.rarity = Some(Rarity::Normal)
        }
        Some(labels::RARITY_MAGIC) => state.item.rarity = Some(Rarity::Magic),
        Some(labels::RARITY_RARE) => state.item.rarity = Some(Rarity::Rare),
        Some(labels::RARITY_UNIQUE) => state.item.rarity = Some(Rarity::Unique),
        _ => {}
    }
    if missing_item_class {
        state.item.category = Some(ItemCategory::Gem);
    }
    Ok(())
}

/// A name plate without the item class line: the rarity line, then one or two names.
fn is_missing_item_class(section: &[&str]) -> bool {
    (2..=3).contains(&section.len()) && section[0].starts_with(labels::RARITY)
}

/// The game's text markup resolved: `<<set:…>>` removed, the first `<if:…>{…}` branch kept, the others removed.
fn markup(text: &str) -> String {
    let text = labels::MARKUP_SET.replace_all(text, "");
    labels::MARKUP_CONDITION
        .replace_all(&text, |caps: &regex::Captures| {
            if caps[1].starts_with("if:") {
                caps[2].to_owned()
            } else {
                String::new()
            }
        })
        .into_owned()
}

/// "Superior " and "Exceptional " dropped from names that are their base type.
pub fn quality_prefixes(state: &mut ParseState) -> Result<(), ParseError> {
    let item = &state.item;
    let name_is_base =
        item.rarity == Some(Rarity::Normal) || (item.rarity.is_some() && item.unidentified);
    if name_is_base {
        for prefix in [labels::SUPERIOR, labels::EXCEPTIONAL] {
            if let Some(rest) = state.name.strip_prefix(prefix) {
                state.name = rest.to_owned();
            }
        }
    }
    Ok(())
}

/// A magic item's base type, found in its name.
pub fn magic_name(state: &mut ParseState) -> Result<(), ParseError> {
    if state.item.rarity == Some(Rarity::Magic)
        && let Some(base) = magic_base_type(&state.name, state.data, state.trade)
    {
        state.name = base;
    }
    Ok(())
}

/// The longest run of words in `name` that is a craftable base type; the earliest one on a tie. Runs found in the
/// synced data win over runs found only in the trade site's lists.
fn magic_base_type(name: &str, data: &GameData, trade: Option<&TradeData>) -> Option<String> {
    let words: Vec<&str> = name.split(' ').collect();
    if words.len() > MAX_NAME_WORDS {
        return None;
    }
    // (found in the synced data, length, run)
    let mut best: Option<(bool, usize, String)> = None;
    for start in 0..words.len() {
        for end in start + 1..=words.len() {
            let run = words[start..end].join(" ");
            let local = match data.items_by_ref(Namespace::Item, &run) {
                [] => data.items_by_name(Namespace::Item, &run),
                found => found,
            };
            let found = match local.first() {
                Some(item) => item.craftable.is_some().then_some(true),
                None => trade
                    .and_then(|trade| trade.base_type(&run, None, None, None, true))
                    .and_then(|item| item.craftable.map(|_| false)),
            };
            if let Some(local) = found {
                let candidate = (local, run.len(), run);
                if best
                    .as_ref()
                    .is_none_or(|best| (candidate.0, candidate.1) > (best.0, best.1))
                {
                    best = Some(candidate);
                }
            }
        }
    }
    best.map(|(_, _, run)| run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;

    // From EE2 specs/Parser/magic-name.test.ts ("Check Magic Name (en)").
    #[test]
    fn magic_names_lose_their_affixes() {
        let data = GameData::embedded().unwrap();
        for (name, base) in [
            ("Rattling Sceptre", "Rattling Sceptre"),
            ("Cultist Greathammer of Nourishment", "Cultist Greathammer"),
            ("Pulsing Antler Focus", "Antler Focus"),
            ("Reaver's Temple Maul of Stunning", "Temple Maul"),
        ] {
            assert_eq!(
                magic_base_type(name, &data, None).as_deref(),
                Some(base),
                "{name}"
            );
        }
    }

    #[test]
    fn markup_keeps_the_first_branch() {
        assert_eq!(
            markup("<<set:MS>><<set:M>><<set:S>>Siphoning Charm"),
            "Siphoning Charm"
        );
        assert_eq!(
            markup("<if:MS>{Sword}<elif:S>{Axe}<else>{Mace} of Rage"),
            "Sword of Rage"
        );
    }
}
