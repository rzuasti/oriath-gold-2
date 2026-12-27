// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/pseudo/maps.ts @ a025aebe (MIT), with
// isWaystoneBonus of Kalandra renderer/src/web/price-check/filters/waystone-modifiers.ts @ 32381f70 (AGPL-3.0).
//! Waystones: their property filters, the filter for eight modifiers or more, and the bonuses players run them for.

use super::common::explicit_modifier_count;
use super::model::{HideReason, InternalId, StatFilter, Target};
use super::properties::Prop;
use super::q20::PropRoll;
use super::stats::{Calc, Context, stat_filter};
use crate::data::GameData;
use crate::item::{Item, ItemCategory, ModifierType, Rarity, StatRoll, StatSource};

const MODIFIERS: &str = "# Modifiers";
/// Only a corrupted waystone has this many modifiers, which its price depends on.
const MANY: u32 = 8;

/// The property filters of a waystone, all off; revives hidden.
pub fn props(ctx: &mut Context) {
    let item = ctx.item;
    let Some(waystone) = item.waystone else {
        return;
    };
    if item.rarity == Some(Rarity::Unique) {
        return;
    }
    let props = [
        (
            waystone.revives,
            InternalId::WaystoneRevives,
            "Revives Available: #",
        ),
        (
            waystone.pack_size,
            InternalId::WaystonePackSize,
            "Monster Pack Size: #",
        ),
        (
            waystone.magic_monsters,
            InternalId::WaystoneMagicMonsters,
            "Magic Monsters: #",
        ),
        (
            waystone.rare_monsters,
            InternalId::WaystoneRareMonsters,
            "Rare Monsters: #",
        ),
        (
            waystone.drop_chance,
            InternalId::WaystoneDropChance,
            "Waystone Drop Chance: #%",
        ),
        (
            waystone.item_rarity,
            InternalId::WaystoneItemRarity,
            "Map Item Rarity: #%",
        ),
        (
            waystone.monster_rarity,
            InternalId::WaystoneRareMonsters,
            "Monster Rarity: #%",
        ),
        (
            waystone.effectiveness,
            InternalId::WaystoneMagicMonsters,
            "Monster Effectiveness: #%",
        ),
    ];
    for (value, id, label) in props {
        let Some(value) = value.filter(|v| *v != 0).map(f64::from) else {
            continue;
        };
        let prop = PropRoll {
            roll: StatRoll {
                value,
                min: value,
                max: value,
                option: None,
            },
            sources: Vec::new(),
        };
        let hidden = (id == InternalId::WaystoneRevives).then_some(HideReason::Revives);
        let filter = Prop {
            hidden,
            ..Prop::new(id, label, prop, false)
        }
        .filter(ctx);
        ctx.filters.push(filter);
    }
}

/// The filter for the modifier count of a waystone with eight or more, on.
pub fn many_modifiers_filter(item: &Item, data: &GameData) -> Option<StatFilter> {
    let total = explicit_modifier_count(item).total();
    if item.category != Some(ItemCategory::Map) || total < MANY {
        return None;
    }
    let stat = data.pseudo_stat(MODIFIERS)?;
    // A source that is no modifier carries the roll, as a pseudo stat without sources.
    let roll = StatRoll {
        value: total.into(),
        min: 0.0,
        max: 9.0,
        option: None,
    };
    let calc = Calc {
        stat,
        mod_type: ModifierType::Pseudo,
        sources: vec![StatSource {
            modifier: usize::MAX,
            stat: 0,
            contributes: Some(roll),
        }],
    };
    let mut filter = stat_filter(&calc, 0.0, item, true);
    filter.view.sources = Vec::new();
    Some(filter)
}

/// The filter of a bonus players run a waystone for, such as its pack size.
pub fn is_bonus(filter: &StatFilter) -> bool {
    matches!(
        filter.search.target,
        Target::Internal(
            InternalId::WaystonePackSize
                | InternalId::WaystoneMagicMonsters
                | InternalId::WaystoneRareMonsters
                | InternalId::WaystoneDropChance
                | InternalId::WaystoneItemRarity
        )
    )
}

#[cfg(test)]
mod tests {
    // The modifier count cases are ported from Kalandra
    // renderer/specs/web/price-check/filters/waystone-modifiers.test.ts @ 32381f70 (AGPL-3.0), on EE2's filter.
    use super::*;
    use crate::filters::model::{FilterTag, PresetKind};
    use crate::filters::test_support::{DATA, parse, preset};
    use crate::fixture_items::{MAP8_MOD, RARE_MAP, RARE_MAP_FAKE_ALL_PROPS};
    use crate::trade::api::StatEntry;
    use crate::trade::query::{QueryRefs, TradeOptions, build_search};

    const MODIFIER_COUNT: &str = "pseudo.pseudo_number_of_affix_mods";

    fn count_filters(text: &str) -> Vec<StatEntry> {
        let preset = preset(&parse(text), PresetKind::Default);
        let request = build_search(
            &preset.item,
            &preset.stats,
            &TradeOptions { collapse: false },
            &QueryRefs::new(&DATA).unwrap(),
        )
        .unwrap();
        request.query.stats[0]
            .filters
            .iter()
            .filter(|e| e.id == MODIFIER_COUNT)
            .cloned()
            .collect()
    }

    #[test]
    fn searches_at_least_eight_modifiers_when_the_waystone_has_eight() {
        let [entry] = count_filters(MAP8_MOD.text).try_into().unwrap();
        assert_eq!(entry.value.and_then(|v| v.min), Some(8.0));
        assert_eq!(entry.value.and_then(|v| v.max), None);
        assert_eq!(entry.disabled, Some(false));
    }

    #[test]
    fn has_no_modifier_count_for_fewer_modifiers() {
        assert!(count_filters(RARE_MAP.text).is_empty());
    }

    #[test]
    fn every_property_is_off_and_revives_are_hidden() {
        let stats = preset(&parse(RARE_MAP_FAKE_ALL_PROPS.text), PresetKind::Default).stats;
        let props: Vec<_> = stats
            .iter()
            .filter(|f| f.view.tag == FilterTag::Property)
            .map(|f| {
                let Target::Internal(id) = f.search.target else {
                    panic!("{f:?}")
                };
                (f.view.stat_ref.as_str(), id, f.search.min, f.view.hidden)
            })
            .collect();
        use InternalId::*;
        assert_eq!(
            props,
            [
                ("Monster Pack Size: #", WaystonePackSize, Some(20.0), None),
                ("Magic Monsters: #", WaystoneMagicMonsters, Some(30.0), None),
                ("Rare Monsters: #", WaystoneRareMonsters, Some(71.0), None),
                (
                    "Waystone Drop Chance: #%",
                    WaystoneDropChance,
                    Some(90.0),
                    None
                ),
                ("Map Item Rarity: #%", WaystoneItemRarity, Some(17.0), None),
                ("Monster Rarity: #%", WaystoneRareMonsters, Some(32.0), None),
                (
                    "Monster Effectiveness: #%",
                    WaystoneMagicMonsters,
                    Some(45.0),
                    None
                ),
            ]
        );
        assert!(stats.iter().all(|f| !f.search.enabled));

        let revives = preset(&parse(RARE_MAP.text), PresetKind::Default).stats;
        let revives = revives
            .iter()
            .find(|f| f.search.target == Target::Internal(WaystoneRevives))
            .unwrap();
        assert_eq!(revives.view.hidden, Some(HideReason::Revives));
    }

    #[test]
    fn a_waystone_s_modifiers_are_hidden_and_off() {
        let stats = preset(&parse(RARE_MAP.text), PresetKind::Default).stats;
        let explicit: Vec<_> = stats
            .iter()
            .filter(|f| f.view.tag == FilterTag::Explicit)
            .collect();
        assert!(!explicit.is_empty());
        assert!(
            explicit
                .iter()
                .all(|f| !f.search.enabled && f.view.hidden == Some(HideReason::ForMap))
        );
    }

    #[test]
    fn the_modifier_count_ref_is_in_the_data() {
        assert!(DATA.pseudo_stat(MODIFIERS).is_some());
    }
}
