// Ported from Exiled Exchange 2 renderer/src/web/price-check/trends/getDetailsId.ts (lines 1–158) @ a025aebe (MIT).
//! Which price file entry an item or a listing's currency is priced by.

use crate::data::{GameData, Namespace};
use crate::item::{Item, ItemCategory, Rarity};

/// A price file entry: the namespace of its category, the item's name and, for uniques and tablets, its variant.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct PriceKey {
    pub namespace: Namespace,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

impl PriceKey {
    fn new(namespace: Namespace, name: &str, variant: Option<&str>) -> Self {
        Self {
            namespace,
            name: name.to_owned(),
            variant: variant.map(str::to_owned),
        }
    }
}

/// The entry an item is priced by; `None` for kinds the price file does not hold (waystones, and weapons, armour
/// and accessories that are not unique).
pub fn price_key(item: &Item) -> Option<PriceKey> {
    use ItemCategory::*;
    let base = &item.base;
    // Gems by name only: the file has one line per gem.
    if matches!(
        item.category,
        Some(Gem | ActiveSkillGem | SupportSkillGem | MetaSkillGem)
    ) {
        return Some(PriceKey::new(base.namespace, &base.ref_name, None));
    }
    if item.category == Some(Map) {
        return None;
    }
    if item.rarity == Some(Rarity::Unique) {
        // The file names every unique by its base, flasks and relics too.
        let unique = base.unique.as_ref()?;
        return Some(PriceKey::new(
            Namespace::Unique,
            &base.ref_name,
            Some(&unique.base),
        ));
    }
    if item.category == Some(Tablet) {
        return Some(PriceKey::new(
            base.namespace,
            &base.ref_name,
            item.rarity.map(Rarity::as_str),
        ));
    }
    let equipment = item.category.is_some_and(|c| {
        c.is_weapon() || c.is_armour() || matches!(c, Amulet | Ring | Belt | Quiver)
    });
    if equipment {
        return None;
    }
    Some(PriceKey::new(base.namespace, &base.ref_name, None))
}

/// The entry a currency is priced by, from its trade tag (`exalted`); `None` for tags the data does not know.
pub fn currency_key(data: &GameData, trade_tag: &str) -> Option<PriceKey> {
    let item = data.item_by_trade_tag(trade_tag)?;
    Some(PriceKey::new(Namespace::Item, &item.ref_name, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filters::test_support::{DATA, parse};
    use crate::fixture_game::{CURRENCY, RARE_HELMET, SKILL_GEM, TABLET, UNIQUE_BELT, WAYSTONE};
    use crate::fixture_items::UNCUT_SKILL_GEM;

    fn key_of(text: &str) -> Option<(Namespace, String, Option<String>)> {
        price_key(&parse(text)).map(|k| (k.namespace, k.name, k.variant))
    }

    fn key(
        namespace: Namespace,
        name: &str,
        variant: Option<&str>,
    ) -> Option<(Namespace, String, Option<String>)> {
        Some((namespace, name.into(), variant.map(Into::into)))
    }

    #[test]
    fn each_kind_has_its_entry() {
        assert_eq!(
            key_of(SKILL_GEM.text),
            key(Namespace::Gem, "Elemental Weakness", None)
        );
        let belt = parse(UNIQUE_BELT.text);
        let base = belt.base.unique.as_ref().unwrap().base.clone();
        assert_eq!(
            key_of(UNIQUE_BELT.text),
            key(Namespace::Unique, &belt.base.ref_name, Some(&base))
        );
        assert_eq!(
            key_of(TABLET.text),
            key(Namespace::Item, "Ritual Tablet", Some("Magic"))
        );
        assert_eq!(
            key_of(CURRENCY.text),
            key(Namespace::Item, "Artificer's Orb", None)
        );
        assert_eq!(
            key_of(UNCUT_SKILL_GEM.text),
            key(Namespace::Item, "Uncut Skill Gem (Level 19)", None)
        );
    }

    #[test]
    fn equipment_waystones_and_uniques_without_their_record_have_none() {
        assert_eq!(key_of(RARE_HELMET.text), None);
        assert_eq!(key_of(WAYSTONE.text), None);
        let mut unknown = parse(UNIQUE_BELT.text);
        unknown.base.to_mut().unique = None;
        assert_eq!(price_key(&unknown), None);
    }

    #[test]
    fn currencies_are_found_by_trade_tag() {
        assert_eq!(
            currency_key(&DATA, "exalted"),
            Some(PriceKey::new(Namespace::Item, "Exalted Orb", None))
        );
        assert_eq!(currency_key(&DATA, "nothing"), None);
    }
}
