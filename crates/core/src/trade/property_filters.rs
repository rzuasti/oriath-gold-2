// Ported from Kalandra renderer/specs/web/price-check/trade/property-filters.test.ts @ 32381f70 (AGPL-3.0).
//! Tests: the item property filters of a trade search.

use crate::filters::model::{
    Element, ElementalDps, Extra, InternalId, PresetKind, StatFilter, Target,
};
use crate::filters::test_support::{DATA, OPTIONS, from_game, parse};
use crate::fixture_items::{
    ARMOUR_HIGH_VALUE_RARE_ITEM, ITEM_ALL_THE_MODIFIER_TYPES, RARE_MAP_FAKE_ALL_PROPS,
    SPECTRE_INC_SPIRIT,
};
use crate::fixture_kalandra::RARE_MAP;
use crate::item::Item;
use crate::trade::api::{EquipmentFilters, GroupType, MapFilters, Query, Range};
use crate::trade::query::{QueryRefs, TradeOptions, build_search};

const FIRE: &str = "stat_709508406";
const COLD: &str = "stat_1037193709";
const LIGHTNING: &str = "stat_3336890334";

fn is_prop(filter: &StatFilter) -> bool {
    matches!(
        filter.search.target,
        Target::Internal(id) if !matches!(
            id,
            InternalId::EmptyModifier | InternalId::MagicRarity | InternalId::MagebloodDuplicates
        )
    )
}

/// The search of an item's first preset, with its property filters on after `change` edits them.
fn search_of(item: &Item, change: impl FnOnce(&mut Vec<&mut StatFilter>)) -> Query {
    let mut presets = crate::filters::presets(item, &DATA, &OPTIONS);
    let preset = &mut presets.presets[0];
    assert_ne!(preset.kind, PresetKind::BaseItem);
    let mut props: Vec<&mut StatFilter> = preset.stats.iter_mut().filter(|f| is_prop(f)).collect();
    for prop in props.iter_mut() {
        prop.search.enabled = true;
    }
    change(&mut props);
    build_search(
        &preset.item,
        &preset.stats,
        &TradeOptions { collapse: false },
        &QueryRefs::new(&DATA).unwrap(),
    )
    .unwrap()
    .query
}

fn search(text: &str) -> Query {
    search_of(&parse(text), |_| {})
}

fn equipment(query: Query) -> EquipmentFilters {
    query.filters.equipment_filters.filters
}

fn map(query: Query) -> MapFilters {
    query.filters.map_filters.filters
}

fn min(value: f64) -> Option<Range> {
    Some(Range::min(value))
}

fn between(min: Option<f64>, max: f64) -> Option<Range> {
    Some(Range {
        min,
        max: Some(max),
    })
}

fn prop<'f>(props: &'f mut [&mut StatFilter], id: InternalId) -> &'f mut StatFilter {
    props
        .iter_mut()
        .find(|f| f.search.target == Target::Internal(id))
        .unwrap_or_else(|| panic!("no {id:?}"))
}

#[test]
fn sends_the_armour_of_a_body_armour() {
    assert_eq!(
        equipment(search(ARMOUR_HIGH_VALUE_RARE_ITEM.text)).ar,
        min(2927.0)
    );
}

#[test]
fn sends_the_damage_speed_critical_hit_chance_and_reload_time_of_a_crossbow() {
    let e = equipment(search(ITEM_ALL_THE_MODIFIER_TYPES.text));
    assert_eq!(e.dps, min(500.0));
    assert_eq!(e.edps, min(240.0));
    assert_eq!(e.pdps, min(268.0));
    assert_eq!(e.aps, min(1.87));
    assert_eq!(e.crit, min(5.0));
    // Kalandra asserts 0.93, the item's own time: its reload range runs the wrong way.
    assert_eq!(e.reload_time, between(None, 0.94));
}

#[test]
fn sends_the_spirit_of_a_sceptre() {
    assert_eq!(
        equipment(search(SPECTRE_INC_SPIRIT.text)).spirit,
        min(151.0)
    );
}

#[test]
fn sends_the_properties_of_a_waystone() {
    let m = map(search(&from_game(RARE_MAP)));
    assert_eq!(m.map_revives, min(2.0));
    assert_eq!(m.map_packsize, min(34.0));
    assert_eq!(m.map_rare_monsters, min(28.0));
    assert_eq!(m.map_bonus, min(75.0));
    assert_eq!(map(search(RARE_MAP_FAKE_ALL_PROPS.text)).map_iir, min(17.0));
}

#[test]
fn sends_the_monster_rarity_and_monster_effectiveness_of_a_waystone_with_the_trade_site_s_ids() {
    let current = RARE_MAP_FAKE_ALL_PROPS
        .text
        .replace("Magic Monsters: +30% (augmented)\n", "")
        .replace("Rare Monsters: +71% (augmented)\n", "");
    let m = map(search(&current));
    assert_eq!(m.map_rare_monsters, min(32.0));
    assert_eq!(m.map_magic_monsters, min(45.0));
}

#[test]
fn sends_the_maximum_the_user_sets() {
    let query = search_of(&parse(ARMOUR_HIGH_VALUE_RARE_ITEM.text), |props| {
        prop(props, InternalId::Armour).search.max = Some(3000.0);
    });
    assert_eq!(equipment(query).ar, between(Some(2927.0), 3000.0));
}

#[test]
fn sends_the_maximum_the_user_sets_on_each_property_of_a_waystone() {
    let set_maximum = |props: &mut Vec<&mut StatFilter>| {
        for filter in props.iter_mut() {
            filter.search.max = Some(500.0);
        }
    };
    let m = map(search_of(&parse(&from_game(RARE_MAP)), set_maximum));
    assert_eq!(m.map_revives, between(Some(2.0), 500.0));
    assert_eq!(m.map_packsize, between(Some(34.0), 500.0));
    assert_eq!(m.map_rare_monsters, between(Some(28.0), 500.0));
    assert_eq!(m.map_bonus, between(Some(75.0), 500.0));
    let m = map(search_of(&parse(RARE_MAP_FAKE_ALL_PROPS.text), set_maximum));
    assert_eq!(m.map_magic_monsters.and_then(|r| r.max), Some(500.0));
    assert_eq!(m.map_iir, between(Some(17.0), 500.0));
}

#[test]
fn sends_no_property_the_user_turned_off() {
    let query = search_of(&parse(ITEM_ALL_THE_MODIFIER_TYPES.text), |props| {
        for filter in props.iter_mut() {
            filter.search.enabled = false;
        }
    });
    let e = equipment(query);
    assert_eq!(e.dps, None);
    assert_eq!(e.aps, None);
}

fn left_out(query: &Query) -> Vec<String> {
    query
        .stats
        .iter()
        .filter(|g| g.group_type == GroupType::Not)
        .flat_map(|g| g.filters.iter().map(|e| e.id.clone()))
        .collect()
}

#[test]
fn leaves_out_the_other_elements_when_the_elemental_damage_names_one() {
    let cases = [
        (Element::Fire, [COLD, LIGHTNING], FIRE),
        (Element::Cold, [FIRE, LIGHTNING], COLD),
        (Element::Lightning, [FIRE, COLD], LIGHTNING),
    ];
    for (element, excluded, kept) in cases {
        let query = search_of(&parse(ITEM_ALL_THE_MODIFIER_TYPES.text), |props| {
            let filter = prop(props, InternalId::ElementalDps);
            let any = filter.view.roll.unwrap();
            filter.search.extra = Some(Extra::Elemental(Box::new(ElementalDps {
                choice: element,
                any,
                fire: None,
                cold: None,
                lightning: None,
            })));
        });
        let ids = left_out(&query);
        for stat in excluded {
            assert!(ids.contains(&format!("explicit.{stat}")), "{element:?}");
        }
        assert!(!ids.iter().any(|id| id.ends_with(kept)), "{element:?}");
    }
}

#[test]
fn leaves_out_no_element_when_the_elemental_damage_names_any() {
    let query = search(ITEM_ALL_THE_MODIFIER_TYPES.text);
    assert_eq!(left_out(&query), ["implicit.stat_3663551379"]);
}
