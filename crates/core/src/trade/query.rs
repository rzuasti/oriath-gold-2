// Ported from Exiled Exchange 2 renderer/src/web/price-check/trade/pathofexile-trade.ts (createTradeRequest,
// getMinMax, tradeIdToQuery) @ a025aebe (MIT).
//! The search request for a preset's filters: a pure function of the item, the filters and the options.

use super::api::{
    ExchangeRequest, Filters, GroupType, OptionValue, Query, Range, SearchRequest, Sort, StatEntry,
    StatGroup,
};
use crate::data::{GameData, Stat};
use crate::filters::mageblood::{LEGACIES, LEGACY};
use crate::filters::model::{
    Element, Extra, Flag, InternalId, ItemFilters, RarityFilter, Slot, StatFilter, StatSearch,
    Target,
};
use crate::filters::trials;
use crate::item::{Item, ItemCategory, ModifierType};
use crate::names;

const UNREVEALED_COUNT: &str = "pseudo.pseudo_number_of_unrevealed_mods";
const RING_PASSIVES: &str = "Only affects Passives in # Ring";

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum QueryError {
    #[error("no trade category for {0:?}")]
    UnknownCategory(ItemCategory),
    #[error("a value of filter {0} is not a number")]
    NotFinite(String),
    #[error("a Mageblood has four Legacies: fewer duplicates, or fewer Legacy kinds checked")]
    TooManyLegacies,
    #[error("stat missing from the data: {0}")]
    MissingStat(&'static str),
}

/// Search options the config sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TradeOptions {
    /// One listing per seller.
    pub collapse: bool,
}

/// Trade ids the builder needs from the data, looked up once.
#[derive(Debug, Clone)]
pub struct QueryRefs {
    /// `# Empty Modifiers`, `# Empty Prefix Modifiers`, `# Empty Suffix Modifiers`.
    empty: [String; 3],
    /// Every id of added fire, cold and lightning damage.
    fire: Vec<String>,
    cold: Vec<String>,
    lightning: Vec<String>,
    /// `Legacy of #` with each kind's option, in the data's order.
    legacies: Vec<String>,
}

impl QueryRefs {
    pub fn new(data: &GameData) -> Result<Self, QueryError> {
        let pseudo = |stat_ref: &'static str| {
            data.pseudo_stat(stat_ref)
                .and_then(|s| s.trade.ids.get(&ModifierType::Pseudo)?.first().cloned())
                .ok_or(QueryError::MissingStat(stat_ref))
        };
        let stat = |stat_ref: &'static str| -> Result<&Stat, QueryError> {
            data.stat_entry_by_ref(stat_ref)
                .and_then(|e| e.stats().iter().find(|s| s.stat_ref == stat_ref))
                .ok_or(QueryError::MissingStat(stat_ref))
        };
        let all_ids = |stat_ref: &'static str| -> Result<Vec<String>, QueryError> {
            Ok(stat(stat_ref)?
                .trade
                .ids
                .values()
                .flatten()
                .cloned()
                .collect())
        };
        let legacy = stat(LEGACY)?;
        let legacy_id = legacy
            .trade
            .ids
            .get(&ModifierType::Explicit)
            .and_then(|ids| ids.first())
            .ok_or(QueryError::MissingStat(LEGACY))?;
        Ok(Self {
            empty: [
                pseudo("# Empty Modifiers")?,
                pseudo("# Empty Prefix Modifiers")?,
                pseudo("# Empty Suffix Modifiers")?,
            ],
            fire: all_ids(names::stats::ADDS_FIRE)?,
            cold: all_ids(names::stats::ADDS_COLD)?,
            lightning: all_ids(names::stats::ADDS_LIGHTNING)?,
            legacies: legacy
                .matchers
                .iter()
                .filter_map(|m| m.value)
                .map(|kind| format!("{legacy_id}|{kind}"))
                .collect(),
        })
    }
}

/// The exchange request for a stackable: paid in the core currencies other than itself, at least the stack the
/// filter asks for. `None` for items the exchange does not list.
pub fn build_exchange(item: &Item, filters: &ItemFilters) -> Option<ExchangeRequest> {
    let want = item.base.trade_tag.clone()?;
    // By name: at league start many list the core currencies at wrong prices against each other.
    let have: &[&str] = match item.base.ref_name.as_str() {
        "Exalted Orb" => &["divine", "chaos"],
        "Chaos Orb" => &["divine", "exalted"],
        "Divine Orb" => &["exalted", "chaos"],
        _ => &["divine", "exalted", "chaos"],
    };
    let minimum = filters.stack_size.filter(|n| n.enabled).map(|n| n.value);
    Some(ExchangeRequest::new(
        have.iter().map(|c| (*c).to_owned()).collect(),
        vec![want],
        minimum,
    ))
}

/// Whether the exchange prices the item: a stackable with no stat filter on.
pub fn uses_exchange(item: &Item, stats: &[StatFilter]) -> bool {
    item.base.trade_tag.is_some() && !stats.iter().any(|f| f.search.enabled)
}

/// The search request for these filters.
pub fn build_search(
    filters: &ItemFilters,
    stats: &[StatFilter],
    options: &TradeOptions,
    refs: &QueryRefs,
) -> Result<SearchRequest, QueryError> {
    // A relaxed search names the category instead of the item.
    let named = filters.relaxed.is_none_or(|relaxed| !relaxed.enabled);
    let mut query = Query {
        status: OptionValue::new("securable"),
        name: filters.search.name.clone().filter(|_| named),
        item_type: filters.search.base_type.clone().filter(|_| named),
        stats: vec![StatGroup::and()],
        filters: item_filters(filters, options)?,
    };
    let legacies_sent = internal_filters(stats, &mut query, refs)?;
    stat_groups(stats, &mut query, legacies_sent)?;
    if let Some(unrevealed) = filters.unrevealed.filter(|n| n.enabled) {
        query.filters.misc_filters.filters.veiled = Some(OptionValue::flag(true));
        if unrevealed.value > 0 {
            query.stats[0].filters.push(StatEntry {
                id: UNREVEALED_COUNT.into(),
                value: Some(Range::min(unrevealed.value.into())),
                disabled: Some(false),
            });
        }
    }
    Ok(SearchRequest {
        query,
        sort: Sort::default(),
    })
}

/// The filters on the item itself: its kind, levels, quality, sockets and flags.
fn item_filters(filters: &ItemFilters, options: &TradeOptions) -> Result<Filters, QueryError> {
    let mut f = Filters::default();
    if options.collapse {
        f.trade_filters.filters.collapse = Some(OptionValue::flag(true));
    }

    let types = &mut f.type_filters.filters;
    if let Some(relaxed) = filters.relaxed.filter(|r| r.enabled) {
        let id = relaxed
            .value
            .trade_id()
            .ok_or(QueryError::UnknownCategory(relaxed.value))?;
        types.category = Some(OptionValue::new(id));
    }
    if let Some(rarity) = filters.rarity {
        let value = match (rarity.enabled, rarity.value) {
            (true, RarityFilter::Normal) => "normal",
            (true, RarityFilter::Magic) => "magic",
            _ => "nonunique",
        };
        types.rarity = Some(OptionValue::new(value));
    }
    if let Some(level) = filters.item_level.filter(|n| n.enabled) {
        types.ilvl = Some(Range::min(level.value.into()));
    }
    if let Some(quality) = filters.quality.filter(|n| n.enabled) {
        types.quality = Some(Range::min(quality.value.into()));
    }
    if let Some(level) = filters.requires_level.filter(|n| n.enabled) {
        f.req_filters.filters.lvl = Some(Range {
            min: None,
            max: Some(level.value.into()),
        });
    }
    if let Some(sockets) = filters.rune_sockets.filter(|n| n.enabled) {
        f.equipment_filters.filters.rune_sockets = Some(Range::min(sockets.value.into()));
    }
    if let Some(hint) = filters.ultimatum_hint.filter(|t| t.enabled) {
        f.map_filters.filters.ultimatum_hint = Some(OptionValue::new(hint.value.trade_id()));
    }
    if let Some(tier) = filters.waystone_tier.filter(|n| n.enabled) {
        let tier = f64::from(tier.value);
        f.map_filters.filters.map_tier = Some(Range {
            min: Some(tier),
            max: Some(tier),
        });
    }

    let misc = &mut f.misc_filters.filters;
    // A trial of a lower area level awards fewer points: its level is a maximum.
    if let Some(level) = filters.area_level.filter(|n| n.enabled) {
        let level = Some(f64::from(level.value));
        misc.area_level = Some(if filters.ascendancy_points.is_some() {
            Range {
                min: None,
                max: level,
            }
        } else {
            Range {
                min: level,
                max: None,
            }
        });
    }
    if let Some(points) = filters.ascendancy_points.filter(|n| n.enabled) {
        let trial = filters.search.base_type.as_deref().unwrap_or_default();
        let min = f64::from(trials::area_level(trial, points.value));
        misc.area_level.get_or_insert_with(Range::default).min = Some(min);
    }
    if let Some(level) = filters.gem_level.filter(|n| n.enabled) {
        misc.gem_level = Some(Range::min(level.value.into()));
    }
    if let Some(unidentified) = filters.unidentified.filter(|t| t.enabled) {
        match unidentified.value {
            Some(tier) => misc.unidentified_tier = Some(Range::min(tier.into())),
            None => misc.identified = Some(OptionValue::flag(false)),
        }
    }
    misc.corrupted = flag(filters.corrupted);
    misc.twice_corrupted = flag(filters.twice_corrupted);
    misc.fractured_item = flag(filters.fractured);
    misc.mirrored = flag(filters.mirrored);
    misc.sanctified = flag(filters.sanctified);
    Ok(f)
}

/// The filters that are no trade stat: a Mageblood's Legacies, item properties, empty slots. Says whether the
/// Legacies were sent.
fn internal_filters(
    stats: &[StatFilter],
    query: &mut Query,
    refs: &QueryRefs,
) -> Result<bool, QueryError> {
    let legacies: Vec<&StatFilter> = stats.iter().filter(|s| s.view.stat_ref == LEGACY).collect();
    let mut legacies_sent = false;
    for stat in stats {
        if stat.search.target == Target::Internal(InternalId::MagebloodDuplicates)
            && stat.search.enabled
        {
            if let Some(group) = mageblood(stat, &legacies, &mut query.stats[0], refs)? {
                query.stats.push(group);
            }
            legacies_sent = true;
        } else {
            internal_filter(stat, query, refs)?;
        }
    }
    Ok(legacies_sent)
}

/// The trade stats: each in the `and` group, in the `not` group, or as a count group over its ids.
fn stat_groups(
    stats: &[StatFilter],
    query: &mut Query,
    legacies_sent: bool,
) -> Result<(), QueryError> {
    let mut not: Option<usize> = None;
    for stat in stats {
        let Target::Stat(ids) = &stat.search.target else {
            continue;
        };
        if legacies_sent && stat.view.stat_ref == LEGACY {
            continue;
        }
        if ids.is_empty() {
            if stat.search.enabled {
                tracing::debug!(
                    stat = stat.view.stat_ref,
                    "no trade id; left out of the search"
                );
            }
            continue;
        }
        let search = &stat.search;
        let disabled = Some(!search.enabled);
        if search.not {
            let index = *not.get_or_insert_with(|| {
                query.stats.push(StatGroup {
                    disabled: Some(false),
                    ..group(GroupType::Not)
                });
                query.stats.len() - 1
            });
            query.stats[index].filters.push(entry(&ids[0], stat)?);
        } else if let Some(rings) = ring_count(stat) {
            // One choice per ring the jewel can name; the item's own is on.
            let current = search.min.unwrap_or(0.0) as u32;
            query.stats.push(StatGroup {
                value: Some(Range::min(1.0)),
                disabled,
                filters: (1..=rings)
                    .map(|ring| StatEntry {
                        id: format!("{}|{ring}", ids[0]),
                        value: None,
                        disabled: Some(ring != current),
                    })
                    .collect(),
                ..group(GroupType::Count)
            });
        } else if let [id] = ids.as_slice() {
            query.stats[0].filters.push(entry(id, stat)?);
        } else {
            query.stats.push(StatGroup {
                value: Some(Range::min(1.0)),
                disabled,
                filters: ids
                    .iter()
                    .map(|id| entry(id, stat))
                    .collect::<Result<_, _>>()?,
                ..group(GroupType::Count)
            });
        }
    }
    Ok(())
}

/// The rings a radius jewel's stat can name, from its roll's range; `None` when the filter has no range (an option
/// stat), which is searched as `id|option`.
fn ring_count(stat: &StatFilter) -> Option<u32> {
    if stat.view.stat_ref != RING_PASSIVES {
        return None;
    }
    let rings = stat.view.roll?.bounds?.max;
    (rings.is_finite() && rings >= 1.0).then_some(rings as u32)
}

/// A Mageblood's Legacies, given how many are duplicates: each kind in the `and` group, and a count group that
/// asks for the duplicates when the kinds alone do not pin them down.
fn mageblood(
    duplicates: &StatFilter,
    legacies: &[&StatFilter],
    and: &mut StatGroup,
    refs: &QueryRefs,
) -> Result<Option<StatGroup>, QueryError> {
    let id = |s: &StatFilter| match &s.search.target {
        Target::Stat(ids) => ids.first().cloned(),
        Target::Internal(_) => None,
    };
    // Legacies without an id are left out, as elsewhere.
    let with_value = |s: &StatFilter, value: Range| -> Option<Result<StatEntry, QueryError>> {
        let entry = entry(&id(s)?, s).map(|e| StatEntry {
            value: Some(value),
            ..e
        });
        Some(entry)
    };
    let mut plain = || -> Result<(), QueryError> {
        for legacy in legacies {
            if let Some(id) = id(legacy) {
                and.filters.push(entry(&id, legacy)?);
            }
        }
        Ok(())
    };
    let known = legacies.iter().filter(|s| s.search.enabled).count() as u32;
    let count = duplicates
        .search
        .min
        .or(duplicates.view.roll.map(|r| r.value))
        .filter(|c| c.is_finite() && *c >= 0.0)
        .unwrap_or(0.0) as u32;
    if count.saturating_add(known) > LEGACIES {
        return Err(QueryError::TooManyLegacies);
    }
    let count_group = |min: f64, filters: Vec<StatEntry>| {
        (!filters.is_empty()).then(|| StatGroup {
            value: Some(Range::min(min)),
            filters,
            ..group(GroupType::Count)
        })
    };
    match (count, known + count == LEGACIES) {
        (0, _) => plain().map(|_| None),
        // One kind and three duplicates: four of that kind.
        (3, true) => {
            for entry in legacies
                .iter()
                .filter_map(|s| with_value(s, Range::min(4.0)))
            {
                and.filters.push(entry?);
            }
            Ok(None)
        }
        // Each kind at least once, and the duplicates as a count of rolls over them.
        (1 | 2, true) => {
            plain()?;
            let (min, values): (f64, &[Range]) = if count == 2 {
                (4.0, &[Range::min(1.0), Range::min(2.0), Range::min(3.0)])
            } else {
                let at_most_2 = Range {
                    min: None,
                    max: Some(2.0),
                };
                (7.0, &[Range::min(1.0), Range::min(2.0), at_most_2])
            };
            let filters = legacies
                .iter()
                .flat_map(|s| values.iter().filter_map(move |v| with_value(s, *v)))
                .collect::<Result<_, _>>()?;
            Ok(count_group(min, filters))
        }
        // Kinds left unchecked: any kind repeated.
        _ => {
            plain()?;
            let min = match count {
                1 => 2.0,
                2 => 1.0,
                _ => return Ok(None),
            };
            let filters = refs
                .legacies
                .iter()
                .map(|id| StatEntry {
                    id: id.clone(),
                    value: Some(Range::min(min)),
                    disabled: None,
                })
                .collect();
            Ok(count_group(1.0, filters))
        }
    }
}

fn flag(flag: Flag) -> Option<OptionValue> {
    match flag {
        Flag::Any => None,
        Flag::No => Some(OptionValue::flag(false)),
        Flag::Yes => Some(OptionValue::flag(true)),
    }
}

fn group(group_type: GroupType) -> StatGroup {
    StatGroup {
        group_type,
        ..StatGroup::and()
    }
}

/// The search range, in the trade site's sign for inverted stats.
fn range(search: &StatSearch, name: &str) -> Result<Range, QueryError> {
    let finite = |v: Option<f64>| match v {
        Some(v) if !v.is_finite() => Err(QueryError::NotFinite(name.to_owned())),
        v => Ok(v),
    };
    let (min, max) = (finite(search.min)?, finite(search.max)?);
    Ok(if search.invert {
        Range {
            min: max.map(|v| -v),
            max: min.map(|v| -v),
        }
    } else {
        Range { min, max }
    })
}

/// A stat entry: the id with its option, the range, and whether it is off.
fn entry(id: &str, stat: &StatFilter) -> Result<StatEntry, QueryError> {
    let id = match stat.search.option {
        Some(option) if !option.is_finite() => {
            return Err(QueryError::NotFinite(stat.view.stat_ref.clone()));
        }
        Some(option) => format!("{id}|{option}"),
        None => id.to_owned(),
    };
    Ok(StatEntry {
        id,
        value: Some(range(&stat.search, &stat.view.stat_ref)?),
        disabled: Some(!stat.search.enabled),
    })
}

/// One filter of an item property, an empty slot or the like, which is no trade stat.
fn internal_filter(
    stat: &StatFilter,
    query: &mut Query,
    refs: &QueryRefs,
) -> Result<(), QueryError> {
    let search = &stat.search;
    if let Some(Extra::EmptyModifier { slot, .. }) = &search.extra {
        query.stats.push(empty_modifier_group(stat, *slot, refs)?);
    }
    let Target::Internal(id) = search.target else {
        return Ok(());
    };
    if !search.enabled {
        return Ok(());
    }
    if let Some(slot) = property_slot(id, &mut query.filters) {
        *slot = Some(range(search, &stat.view.stat_ref)?);
    }
    match (id, &search.extra) {
        (InternalId::ElementalDps, Some(Extra::Elemental(elemental))) => {
            query.stats.extend(other_elements(elemental.choice, refs));
        }
        (InternalId::MagicRarity, _) => {
            query.filters.type_filters.filters.rarity = Some(OptionValue::new("magic"));
        }
        _ => {}
    }
    Ok(())
}

/// A count of one over the empty slots of one kind, with the filter's range.
fn empty_modifier_group(
    stat: &StatFilter,
    slot: Slot,
    refs: &QueryRefs,
) -> Result<StatGroup, QueryError> {
    let id = match slot {
        Slot::Any => &refs.empty[0],
        Slot::Prefix => &refs.empty[1],
        Slot::Suffix => &refs.empty[2],
    };
    let disabled = Some(!stat.search.enabled);
    Ok(StatGroup {
        value: Some(Range {
            min: Some(1.0),
            max: Some(1.0),
        }),
        disabled,
        filters: vec![StatEntry {
            id: id.clone(),
            value: Some(range(&stat.search, &stat.view.stat_ref)?),
            disabled,
        }],
        ..group(GroupType::Count)
    })
}

/// Where the trade site takes the range of an item property; `None` for filters it takes another way.
fn property_slot(id: InternalId, filters: &mut Filters) -> Option<&mut Option<Range>> {
    let e = &mut filters.equipment_filters.filters;
    let m = &mut filters.map_filters.filters;
    match id {
        InternalId::Armour => Some(&mut e.ar),
        InternalId::Evasion => Some(&mut e.ev),
        InternalId::EnergyShield => Some(&mut e.es),
        InternalId::Ward => Some(&mut e.ward),
        InternalId::Block => Some(&mut e.block),
        InternalId::TotalDps => Some(&mut e.dps),
        InternalId::PhysicalDps => Some(&mut e.pdps),
        InternalId::ElementalDps => Some(&mut e.edps),
        InternalId::Crit => Some(&mut e.crit),
        InternalId::Aps => Some(&mut e.aps),
        InternalId::Spirit => Some(&mut e.spirit),
        InternalId::ReloadTime => Some(&mut e.reload_time),
        InternalId::WaystoneRevives => Some(&mut m.map_revives),
        InternalId::WaystonePackSize => Some(&mut m.map_packsize),
        InternalId::WaystoneMagicMonsters => Some(&mut m.map_magic_monsters),
        InternalId::WaystoneRareMonsters => Some(&mut m.map_rare_monsters),
        InternalId::WaystoneDropChance => Some(&mut m.map_bonus),
        InternalId::WaystoneItemRarity => Some(&mut m.map_iir),
        InternalId::EmptyModifier | InternalId::MagicRarity | InternalId::MagebloodDuplicates => {
            None
        }
    }
}

/// Listings must have no added damage of the elements other than the one chosen.
fn other_elements(choice: Element, refs: &QueryRefs) -> Option<StatGroup> {
    let others: Vec<&String> = match choice {
        Element::Any => return None,
        Element::Fire => refs.cold.iter().chain(&refs.lightning).collect(),
        Element::Cold => refs.fire.iter().chain(&refs.lightning).collect(),
        Element::Lightning => refs.fire.iter().chain(&refs.cold).collect(),
    };
    let filters = others.into_iter().map(|id| StatEntry {
        id: id.clone(),
        value: None,
        disabled: None,
    });
    Some(StatGroup {
        filters: filters.collect(),
        ..group(GroupType::Not)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filters::item::item_filters;
    use crate::filters::model::PresetKind;
    use crate::test_support::{DATA, parse, preset};
    use serde_json::{Value, json};

    const OPTIONS: TradeOptions = TradeOptions { collapse: true };

    fn refs() -> QueryRefs {
        QueryRefs::new(&DATA).unwrap()
    }

    fn body(item: &Item, kind: PresetKind) -> Value {
        let preset = preset(item, kind);
        let request = build_search(&preset.item, &preset.stats, &OPTIONS, &refs()).unwrap();
        serde_json::to_value(request).unwrap()
    }

    /// The default preset of a game item, as the live check built it.
    fn recorded_body(fixture: &str, text: &str) {
        let recorded: Value = serde_json::from_str(
            &std::fs::read_to_string(format!("tests/fixtures/trade/recorded/{fixture}.json"))
                .unwrap(),
        )
        .unwrap();
        let item = parse(text);
        let options = crate::filters::FilterOptions {
            stat_range: 10,
            smart_defaults: true,
        };
        let presets = crate::filters::presets(&item, &DATA, &options);
        let preset = presets.active();
        let request = build_search(&preset.item, &preset.stats, &OPTIONS, &refs()).unwrap();
        assert_eq!(
            serde_json::to_value(request).unwrap(),
            recorded["request"]["body"]
        );
    }

    #[test]
    fn builds_the_recorded_searches() {
        recorded_body(
            "search-rare-helmet-filters",
            crate::fixture_game::RARE_HELMET.text,
        );
        recorded_body(
            "search-magic-crossbow",
            crate::fixture_game::MAGIC_CROSSBOW.text,
        );
        recorded_body("search-unique-belt", crate::fixture_game::UNIQUE_BELT.text);
        recorded_body(
            "search-corrupted-gem",
            &format!(
                "{}--------\nCorrupted\n",
                crate::fixture_game::SKILL_GEM.text
            ),
        );
        recorded_body("search-rare-waystone", crate::fixture_game::WAYSTONE.text);
        recorded_body("search-magic-tablet", crate::fixture_game::TABLET.text);
        recorded_body("search-djinn-barya", crate::fixture_game::DJINN_BARYA.text);
    }

    #[test]
    fn every_ref_is_in_the_data() {
        let refs = refs();
        assert!(refs.empty.iter().all(|id| id.starts_with("pseudo.")));
        assert!(!refs.fire.is_empty() && !refs.cold.is_empty() && !refs.lightning.is_empty());
    }

    #[test]
    fn a_rare_searches_its_category_and_the_stats_that_are_on() {
        let item = parse(crate::fixture_game::RARE_HELMET.text);
        let body = body(&item, PresetKind::Default);
        assert_eq!(
            body["query"]["filters"],
            json!({
                "type_filters": { "filters": {
                    "category": { "option": "armour.helmet" },
                    "rarity": { "option": "nonunique" },
                } },
                "equipment_filters": { "filters": { "es": { "min": 222.0 } } },
                "misc_filters": { "filters": {
                    "corrupted": { "option": "false" },
                    "mirrored": { "option": "false" },
                    "sanctified": { "option": "false" },
                } },
                "trade_filters": { "filters": { "collapse": { "option": "true" } } },
            })
        );
        assert_eq!(body["query"].get("type"), None);
        let and = &body["query"]["stats"][0];
        assert_eq!(and["type"], "and");
        let on: Vec<&str> = and["filters"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["disabled"] == false)
            .map(|f| f["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            on,
            [
                "pseudo.pseudo_total_elemental_resistance",
                "pseudo.pseudo_total_life"
            ]
        );
        assert_eq!(body["sort"], json!({ "price": "asc" }));
    }

    #[test]
    fn the_base_item_preset_searches_the_base_type() {
        let item = parse(crate::fixture_game::RARE_HELMET.text);
        let body = body(&item, PresetKind::BaseItem);
        assert_eq!(body["query"]["type"], "Kamasan Tiara");
        assert_eq!(
            body["query"]["filters"]["type_filters"]["filters"]["ilvl"],
            json!({ "min": 78.0 })
        );
        assert_eq!(
            body["query"]["filters"]["misc_filters"]["filters"]["fractured_item"],
            json!({ "option": "false" })
        );
    }

    #[test]
    fn a_magic_crossbow_searches_no_cannons_and_its_damage() {
        let item = parse(crate::fixture_game::MAGIC_CROSSBOW.text);
        let body = body(&item, PresetKind::Default);
        let equipment = &body["query"]["filters"]["equipment_filters"]["filters"];
        assert_eq!(equipment["dps"], json!({ "min": 100.0 }));
        assert_eq!(equipment["edps"], json!({ "min": 31.0 }));
        assert_eq!(equipment["pdps"], json!({ "min": 69.0 }));
        let not = &body["query"]["stats"][1];
        assert_eq!(
            not,
            &json!({ "type": "not", "filters": [
                { "id": "implicit.stat_3663551379", "value": {}, "disabled": false }
            ], "disabled": false })
        );
    }

    #[test]
    fn inverted_stats_swap_and_negate_their_range() {
        let item = parse(crate::fixture_game::RARE_HELMET.text);
        let mut stat = preset(&item, PresetKind::Default).stats.remove(1);
        stat.search.min = Some(10.0);
        stat.search.max = None;
        stat.search.invert = true;
        stat.search.option = Some(2.0);
        let entry = entry("explicit.stat_1", &stat).unwrap();
        assert_eq!(entry.id, "explicit.stat_1|2");
        assert_eq!(
            entry.value,
            Some(Range {
                min: None,
                max: Some(-10.0)
            })
        );
    }

    #[test]
    fn a_value_that_is_not_a_number_fails_the_query() {
        let item = parse(crate::fixture_game::RARE_HELMET.text);
        let mut preset = preset(&item, PresetKind::Default);
        preset.stats[1].search.min = Some(f64::NAN);
        let result = build_search(&preset.item, &preset.stats, &OPTIONS, &refs());
        assert!(matches!(result, Err(QueryError::NotFinite(_))));
    }

    fn misc(body: &Value) -> &Value {
        &body["query"]["filters"]["misc_filters"]["filters"]
    }

    #[test]
    fn a_corrupted_rare_excludes_twice_corrupted_only() {
        let item = parse(&format!(
            "{}--------\nCorrupted\n",
            crate::fixture_game::RARE_HELMET.text
        ));
        let body = body(&item, PresetKind::Default);
        assert_eq!(
            misc(&body),
            &json!({ "twice_corrupted": { "option": "false" }, "mirrored": { "option": "false" } })
        );
    }

    #[test]
    fn a_corrupted_magic_jewel_searches_corrupted_jewels() {
        let item = parse(&format!(
            "{}--------\nCorrupted\n",
            crate::fixture_kalandra::MAGIC_EMERALD
        ));
        let body = body(&item, PresetKind::Default);
        assert_eq!(
            misc(&body),
            &json!({
                "corrupted": { "option": "true" },
                "twice_corrupted": { "option": "false" },
                "mirrored": { "option": "false" },
                "sanctified": { "option": "false" },
            })
        );
    }

    #[test]
    fn foil_and_magic_rarity_override_the_rarity() {
        let item = parse(crate::fixture_game::MAGIC_CROSSBOW.text);
        let mut preset = preset(&item, PresetKind::Default);
        let rarity = |preset: &crate::filters::Preset| {
            let request = build_search(&preset.item, &preset.stats, &OPTIONS, &refs()).unwrap();
            serde_json::to_value(request).unwrap()["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"]
                .clone()
        };
        assert_eq!(rarity(&preset), "nonunique");
        let magic = preset
            .stats
            .iter_mut()
            .find(|f| f.view.stat_ref == "Rarity: Magic")
            .unwrap();
        magic.search.enabled = true;
        assert_eq!(rarity(&preset), "magic");
    }

    #[test]
    fn one_element_excludes_the_others() {
        use crate::filters::model::ElementalDps;
        let item = parse(crate::fixture_game::MAGIC_CROSSBOW.text);
        let mut preset = preset(&item, PresetKind::Default);
        let edps = preset
            .stats
            .iter_mut()
            .find(|f| f.search.target == Target::Internal(InternalId::ElementalDps))
            .unwrap();
        edps.search.extra = Some(Extra::Elemental(ElementalDps {
            choice: Element::Any,
            any: edps.search.min,
            fire: None,
            cold: Some(12.0),
            lightning: None,
        }));
        edps.search.choose_element(Element::Cold);
        assert_eq!(edps.search.min, Some(12.0));
        let refs = refs();
        let request = build_search(&preset.item, &preset.stats, &OPTIONS, &refs).unwrap();
        let not = request
            .query
            .stats
            .iter()
            .find(|g| g.group_type == GroupType::Not && g.disabled.is_none())
            .unwrap();
        let ids: Vec<&String> = not.filters.iter().map(|e| &e.id).collect();
        let expected: Vec<&String> = refs.fire.iter().chain(&refs.lightning).collect();
        assert_eq!(ids, expected);
    }

    #[test]
    fn empty_slots_search_a_count() {
        let mut item = parse(crate::fixture_game::MAGIC_CROSSBOW.text);
        item.modifiers
            .retain(|m| m.info.generation != Some(crate::item::Generation::Suffix));
        let body = body(&item, PresetKind::Default);
        let group = body["query"]["stats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["type"] == "count")
            .unwrap()
            .clone();
        assert_eq!(
            group,
            json!({
                "type": "count",
                "value": { "min": 1.0, "max": 1.0 },
                "filters": [{ "id": refs().empty[2], "value": { "min": 1.0 }, "disabled": true }],
                "disabled": true,
            })
        );
    }

    #[test]
    fn a_ring_jewel_without_a_range_searches_its_ring_as_an_option() {
        let item = parse(crate::fixture_game::RARE_HELMET.text);
        let mut preset = preset(&item, PresetKind::Default);
        let ring = &mut preset.stats[0];
        ring.view.stat_ref = RING_PASSIVES.into();
        ring.view.roll = None;
        ring.search.target = Target::Stat(vec!["explicit.stat_3642528642".into()]);
        ring.search.option = Some(4.0);
        ring.search.min = None;
        let request = build_search(&preset.item, &preset.stats, &OPTIONS, &refs()).unwrap();
        assert!(
            request.query.stats[0]
                .filters
                .iter()
                .any(|e| e.id == "explicit.stat_3642528642|4")
        );
        assert!(
            request
                .query
                .stats
                .iter()
                .all(|g| g.group_type != GroupType::Count)
        );
    }

    #[test]
    fn currency_goes_to_the_exchange_paid_in_the_other_core_currencies() {
        let item = parse(crate::fixture_game::CURRENCY.text);
        let preset = crate::filters::presets(&item, &DATA, &crate::test_support::OPTIONS)
            .active()
            .clone();
        assert!(uses_exchange(&item, &preset.stats));
        assert_eq!(
            preset.item.search.base_type.as_deref(),
            Some("Artificer's Orb")
        );
        assert_eq!(preset.item.item_level, None);
        let request = build_exchange(&item, &preset.item).unwrap();
        let recorded: Value = serde_json::from_str(
            &std::fs::read_to_string("tests/fixtures/trade/recorded/exchange-artificers-orb.json")
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            recorded["request"]["body"]
        );

        for (name, have) in [
            ("Exalted Orb", ["divine", "chaos"]),
            ("Chaos Orb", ["divine", "exalted"]),
            ("Divine Orb", ["exalted", "chaos"]),
        ] {
            let text = crate::fixture_game::CURRENCY
                .text
                .replace("Artificer's Orb", name);
            let item = parse(&text);
            assert_eq!(
                build_exchange(&item, &preset.item).unwrap().query.have,
                have,
                "{name}"
            );
        }
    }

    #[test]
    fn an_enabled_stack_asks_a_minimum() {
        let item = parse(crate::fixture_game::CURRENCY.text);
        let mut filters = item_filters(&item, true);
        let stack = filters.stack_size.as_mut().unwrap();
        stack.value = 20;
        stack.enabled = true;
        assert_eq!(
            build_exchange(&item, &filters).unwrap().query.minimum,
            Some(20)
        );
    }

    #[test]
    fn items_without_a_trade_tag_are_searched() {
        let item = parse(crate::fixture_game::RARE_HELMET.text);
        assert!(!uses_exchange(&item, &[]));
        assert_eq!(build_exchange(&item, &item_filters(&item, true)), None);
    }

    #[test]
    fn every_category_has_a_trade_id_or_none_on_purpose() {
        use ItemCategory::*;
        let none = [
            AssassinCoin,
            Breachstone,
            Wombgift,
            Currency,
            ExpeditionLogbook,
            Incubator,
            MiscMapItem,
            Omen,
            PinnacleKey,
            QuestItem,
            Relic,
            SoulCore,
            UncutGem,
            VaultKey,
            Gem,
            Unknown,
        ];
        for category in none {
            assert_eq!(category.trade_id(), None, "{category:?}");
        }
        let ids = [
            (Map, "map.waystone"),
            (Amulet, "accessory.amulet"),
            (Belt, "accessory.belt"),
            (Ring, "accessory.ring"),
            (BodyArmour, "armour.chest"),
            (Boots, "armour.boots"),
            (Gloves, "armour.gloves"),
            (Helmet, "armour.helmet"),
            (Quiver, "armour.quiver"),
            (TowerShield, "armour.towershield"),
            (Targe, "armour.targe"),
            (CrestShield, "armour.crestshield"),
            (Focus, "armour.focus"),
            (Buckler, "armour.buckler"),
            (Bow, "weapon.bow"),
            (Dagger, "weapon.dagger"),
            (OneHandAxe, "weapon.oneaxe"),
            (OneHandMace, "weapon.onemace"),
            (OneHandSword, "weapon.onesword"),
            (Sceptre, "weapon.sceptre"),
            (Staff, "weapon.staff"),
            (Trap, "weapon.trap"),
            (TwoHandAxe, "weapon.twoaxe"),
            (TwoHandMace, "weapon.twomace"),
            (TwoHandSword, "weapon.twosword"),
            (Wand, "weapon.wand"),
            (Warstaff, "weapon.warstaff"),
            (Crossbow, "weapon.crossbow"),
            (Spear, "weapon.spear"),
            (Flail, "weapon.flail"),
            (Talisman, "weapon.talisman"),
            (Flask, "flask"),
            (Charm, "flask.charm"),
            (Jewel, "jewel"),
            (ActiveSkillGem, "gem.activegem"),
            (SupportSkillGem, "gem.supportgem"),
            (MetaSkillGem, "gem.metagem"),
            (Tablet, "map.tablet"),
            (MapFragment, "map.fragment"),
        ];
        for (category, id) in ids {
            assert_eq!(category.trade_id(), Some(id), "{category:?}");
        }
    }

    // Ported from Exiled Exchange 2 renderer/specs/web/price-check/trade/pathofexile-trade.test.ts
    // ("unrevealed mods count") @ a025aebe (MIT).
    fn unrevealed(count: u32) -> Value {
        let item = parse(crate::fixture_items::HEART_OF_THE_WELL.text);
        let mut filters = item_filters(&item, false);
        let unrevealed = filters.unrevealed.as_mut().unwrap();
        assert_eq!((unrevealed.value, unrevealed.enabled), (5, true));
        unrevealed.value = count;
        let request = build_search(&filters, &[], &OPTIONS, &refs()).unwrap();
        serde_json::to_value(request).unwrap()
    }

    #[test]
    fn unrevealed_modifiers_search_the_count_shown() {
        let body = unrevealed(2);
        assert_eq!(
            body["query"]["stats"][0]["filters"][0],
            json!({ "id": UNREVEALED_COUNT, "value": { "min": 2.0 }, "disabled": false })
        );
        assert_eq!(
            body["query"]["filters"]["misc_filters"]["filters"]["veiled"],
            json!({ "option": "true" })
        );
    }

    #[test]
    fn unrevealed_modifiers_drop_a_count_of_0() {
        let body = unrevealed(0);
        assert_eq!(body["query"]["stats"][0]["filters"], json!([]));
        assert_eq!(
            body["query"]["filters"]["misc_filters"]["filters"]["veiled"],
            json!({ "option": "true" })
        );
    }
}
