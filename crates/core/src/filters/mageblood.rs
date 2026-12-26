// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/create-unique-filters.ts @ a025aebe (MIT).
//! Mageblood's preset: its stats, one filter per Legacy kind, and how many of its Legacies are duplicates.

use super::model::{
    FilterRoll, FilterTag, InternalId, ItemFilters, Preset, PresetKind, Range, StatFilter,
    StatSearch, StatView, Target,
};
use super::stats::{Calc, item_stats, search, stat_filter};
use crate::data::Decimals;
use crate::item::{Item, ModifierType, StatRoll, StatSource};

pub const MAGEBLOOD: &str = "Mageblood";
pub const LEGACY: &str = "Legacy of #";
const LEGACY_EFFECT: &str = "All Mage's Legacies";
/// A Mageblood has four Legacies.
pub const LEGACIES: u32 = 4;

/// The exact preset of a Mageblood: every filter shown is on.
pub fn preset(item: &Item, item_filters: ItemFilters, stat_range: u32) -> Preset {
    let range = stat_range.min(2) as f64;
    let mut stats: Vec<StatFilter> = item_stats(item)
        .filter(|c| {
            c.mod_type != ModifierType::Explicit || c.stat.stat_ref.starts_with(LEGACY_EFFECT)
        })
        .map(|calc| stat_filter(&calc, range, item, false))
        .collect();

    let legacies: Vec<Calc> = item_stats(item)
        .filter(|c| c.mod_type == ModifierType::Explicit && c.stat.stat_ref == LEGACY)
        .collect();
    stats.push(duplicates(&legacies));
    stats.extend(legacies.into_iter().filter_map(|mut calc| {
        // One source, as a kind rather than a roll.
        let first = calc.sources.first()?;
        calc.sources = vec![StatSource {
            contributes: Some(StatRoll {
                value: 0.0,
                min: 0.0,
                max: 0.0,
                option: first.contributes.and_then(|c| c.option),
            }),
            ..*first
        }];
        let mut filter = stat_filter(&calc, range, item, false);
        filter.view.roll = None;
        filter.search.min = None;
        filter.search.max = None;
        Some(filter)
    }));

    for filter in stats.iter_mut().filter(|f| f.view.hidden.is_none()) {
        filter.search.enabled = true;
    }
    Preset {
        kind: PresetKind::Exact,
        item: item_filters,
        stats,
    }
}

/// Legacies past the distinct kinds are duplicates.
fn duplicates(legacies: &[Calc]) -> StatFilter {
    let kinds = legacies.len().min(LEGACIES as usize) as u32;
    let count = (LEGACIES - kinds) as f64;
    StatFilter {
        search: StatSearch {
            min: Some(count),
            ..search(Target::Internal(InternalId::MagebloodDuplicates), true)
        },
        view: StatView {
            stat_ref: "Duplicates: #".into(),
            text: "Duplicates: #".into(),
            tag: FilterTag::Property,
            hidden: None,
            roll: Some(FilterRoll {
                value: count,
                default: Range {
                    min: count,
                    max: count,
                },
                bounds: Some(Range { min: 0.0, max: 3.0 }),
                dp: Decimals::None,
                negated: false,
            }),
            sources: legacies
                .iter()
                .flat_map(|c| c.sources.iter().copied())
                .collect(),
            oils: None,
        },
    }
}

#[cfg(test)]
mod tests {
    // Ported from Kalandra renderer/specs/web/price-check/filters/mageblood.test.ts @ 32381f70 (AGPL-3.0).
    use super::*;
    use crate::filters::Presets;
    use crate::filters::test_support::{DATA, OPTIONS, parse};
    use crate::trade::api::{self, GroupType, StatGroup};
    use crate::trade::query::{QueryError, QueryRefs, TradeOptions, build_search};

    const LEGACY_ID: &str = "explicit.stat_264262054";
    /// The option of each `Legacy of #` line, in the data's order.
    const ALL_OPTIONS: [u32; 14] = [5, 7, 9, 14, 2, 11, 3, 4, 6, 13, 1, 10, 12, 8];

    fn option(kind: &str) -> f64 {
        match kind {
            "Topaz" => 14.0,
            "Gold" => 5.0,
            "Jade" => 7.0,
            "Ruby" => 9.0,
            _ => unreachable!(),
        }
    }

    /// A Mageblood in the game's advanced copy format, with one Legacy line per kind given.
    fn mageblood(legacies: &[&str]) -> String {
        let mut lines = vec![
            "Item Class: Belts",
            "Rarity: Unique",
            "Mageblood",
            "Utility Belt",
            "--------",
            "Item Level: 82",
            "--------",
            "{ Implicit Modifier }",
            "20% of Flask Recovery applied Instantly",
            "{ Implicit Modifier — Charm }",
            "Has 3(1-3) Charm Slots",
            "--------",
        ]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
        for kind in legacies {
            lines.push("{ Unique Modifier }".into());
            lines.push(format!("Legacy of {kind}(...) — Unscalable Value"));
        }
        lines.push("{ Unique Modifier }".into());
        lines.push(
            "All Mage's Legacies have 40(25-50)% increased effect per duplicate Mage's Legacy you have".into(),
        );
        lines.push(String::new());
        lines.join("\n")
    }

    fn presets_of(legacies: &[&str]) -> Presets {
        crate::filters::presets(&parse(&mageblood(legacies)), &DATA, &OPTIONS)
    }

    fn legacy<'f>(stats: &'f mut [StatFilter], kind: &str) -> &'f mut StatFilter {
        stats
            .iter_mut()
            .find(|f| f.search.option == Some(option(kind)))
            .unwrap()
    }

    fn duplicates(stats: &mut [StatFilter]) -> &mut StatFilter {
        stats
            .iter_mut()
            .find(|f| f.search.target == Target::Internal(InternalId::MagebloodDuplicates))
            .unwrap()
    }

    fn search_of(
        legacies: &[&str],
        change: impl FnOnce(&mut Vec<StatFilter>),
    ) -> Result<Vec<StatGroup>, QueryError> {
        let mut presets = presets_of(legacies);
        let preset = presets.presets.remove(0);
        let mut stats = preset.stats;
        change(&mut stats);
        let refs = QueryRefs::new(&DATA).unwrap();
        build_search(
            &preset.item,
            &stats,
            &TradeOptions { collapse: false },
            &refs,
        )
        .map(|r| r.query.stats)
    }

    fn search(legacies: &[&str]) -> Vec<StatGroup> {
        search_of(legacies, |_| {}).unwrap()
    }

    fn id(kind: &str) -> String {
        format!("{LEGACY_ID}|{}", option(kind))
    }

    /// Each Legacy entry of the `and` group: its id and its range as JSON.
    fn and_legacies(groups: &[StatGroup]) -> Vec<(String, serde_json::Value)> {
        groups[0]
            .filters
            .iter()
            .filter(|e| e.id.starts_with(LEGACY_ID))
            .map(|e| (e.id.clone(), serde_json::to_value(e.value).unwrap()))
            .collect()
    }

    fn values(group: &StatGroup) -> Vec<(String, serde_json::Value)> {
        group
            .filters
            .iter()
            .map(|e| (e.id.clone(), serde_json::to_value(e.value).unwrap()))
            .collect()
    }

    #[test]
    fn one_exact_preset_with_a_filter_per_legacy_kind_and_the_duplicates() {
        let presets = presets_of(&["Topaz", "Topaz", "Gold", "Topaz"]);
        assert_eq!(presets.active, PresetKind::Exact);
        assert_eq!(presets.presets.len(), 1);
        let stats = &presets.presets[0].stats;
        let rows: Vec<_> = stats
            .iter()
            .map(|f| (f.view.stat_ref.as_str(), f.search.option, f.search.enabled))
            .collect();
        assert_eq!(
            rows,
            [
                ("#% of Flask Recovery applied Instantly", None, false),
                ("Has # Charm Slot", None, true),
                (
                    "All Mage's Legacies have #% increased effect per duplicate Mage's Legacy you have",
                    None,
                    true
                ),
                ("Duplicates: #", None, true),
                (LEGACY, Some(14.0), true),
                (LEGACY, Some(5.0), true),
            ]
        );
        let mut stats = stats.clone();
        let dup = duplicates(&mut stats);
        assert_eq!(dup.view.hidden, None);
        assert_eq!(dup.search.min, Some(2.0));
        let roll = dup.view.roll.unwrap();
        assert_eq!(roll.value, 2.0);
        assert_eq!(roll.bounds, Some(Range { min: 0.0, max: 3.0 }));
        assert_eq!(legacy(&mut stats, "Topaz").view.roll, None);
        assert_eq!(legacy(&mut stats, "Gold").view.roll, None);
    }

    #[test]
    fn a_legacy_filter_has_one_source_as_its_kind() {
        let item = parse(&mageblood(&["Topaz", "Gold", "Topaz", "Jade"]));
        let before = format!("{:?}", item.stats);
        let mut stats = crate::filters::presets(&item, &DATA, &OPTIONS)
            .presets
            .remove(0)
            .stats;
        assert_eq!(format!("{:?}", item.stats), before);
        let sources = &legacy(&mut stats, "Topaz").view.sources;
        assert_eq!(sources.len(), 1);
        assert_eq!(
            sources[0].contributes,
            Some(StatRoll {
                value: 0.0,
                min: 0.0,
                max: 0.0,
                option: Some(14.0)
            })
        );
    }

    #[test]
    fn two_kinds_with_two_duplicates_count_four_rolls() {
        let groups = search(&["Topaz", "Topaz", "Gold", "Topaz"]);
        let and: Vec<_> = groups[0].filters.iter().map(|e| e.id.clone()).collect();
        assert!(and.contains(&id("Topaz")) && and.contains(&id("Gold")));
        let count = &groups[1];
        assert_eq!(count.group_type, GroupType::Count);
        assert_eq!(count.value, Some(api::Range::min(4.0)));
        let expected: Vec<_> = ["Topaz", "Gold"]
            .iter()
            .flat_map(|k| (1..=3).map(move |m| (id(k), serde_json::json!({ "min": m as f64 }))))
            .collect();
        assert_eq!(values(count), expected);
    }

    #[test]
    fn three_kinds_with_one_duplicate_count_seven_rolls() {
        let groups = search(&["Topaz", "Gold", "Topaz", "Jade"]);
        assert_eq!(groups[1].value, Some(api::Range::min(7.0)));
        let expected: Vec<_> = ["Topaz", "Gold", "Jade"]
            .iter()
            .flat_map(|k| {
                [
                    (id(k), serde_json::json!({ "min": 1.0 })),
                    (id(k), serde_json::json!({ "min": 2.0 })),
                    (id(k), serde_json::json!({ "max": 2.0 })),
                ]
            })
            .collect();
        assert_eq!(values(&groups[1]), expected);
    }

    #[test]
    fn one_kind_searches_four_of_it() {
        let groups = search(&["Topaz", "Topaz", "Topaz", "Topaz"]);
        assert_eq!(groups.len(), 1);
        let topaz = groups[0]
            .filters
            .iter()
            .find(|e| e.id == id("Topaz"))
            .unwrap();
        assert_eq!(
            serde_json::to_value(topaz).unwrap(),
            serde_json::json!({
                "id": id("Topaz"), "value": { "min": 4.0 }, "disabled": false
            })
        );
    }

    #[test]
    fn four_kinds_search_without_a_count() {
        let groups = search(&["Topaz", "Gold", "Jade", "Ruby"]);
        assert_eq!(groups.len(), 1);
        let mut ids: Vec<_> = and_legacies(&groups)
            .into_iter()
            .map(|(id, v)| {
                assert_eq!(v, serde_json::json!({}));
                id
            })
            .collect();
        ids.sort();
        let mut expected: Vec<_> = ["Topaz", "Gold", "Jade", "Ruby"]
            .iter()
            .map(|k| id(k))
            .collect();
        expected.sort();
        assert_eq!(ids, expected);
    }

    #[test]
    fn each_kind_is_sent_once_in_the_and_group() {
        let empty = serde_json::json!({});
        type Case = (
            &'static [&'static str],
            Vec<(&'static str, serde_json::Value)>,
        );
        let cases: [Case; 4] = [
            (
                &["Topaz", "Topaz", "Gold", "Topaz"],
                vec![("Topaz", empty.clone()), ("Gold", empty.clone())],
            ),
            (
                &["Topaz", "Gold", "Topaz", "Jade"],
                vec![
                    ("Topaz", empty.clone()),
                    ("Gold", empty.clone()),
                    ("Jade", empty.clone()),
                ],
            ),
            (
                &["Topaz", "Gold", "Jade", "Ruby"],
                vec![
                    ("Topaz", empty.clone()),
                    ("Gold", empty.clone()),
                    ("Jade", empty.clone()),
                    ("Ruby", empty.clone()),
                ],
            ),
            (
                &["Topaz", "Topaz", "Topaz", "Topaz"],
                vec![("Topaz", serde_json::json!({ "min": 4.0 }))],
            ),
        ];
        for (belt, sent) in cases {
            let expected: Vec<_> = sent.into_iter().map(|(k, v)| (id(k), v)).collect();
            assert_eq!(and_legacies(&search(belt)), expected, "{belt:?}");
        }
    }

    #[test]
    fn duplicates_off_leaves_out_the_count() {
        let groups = search_of(&["Topaz", "Topaz", "Gold", "Topaz"], |stats| {
            let dup = duplicates(stats);
            dup.search.min = Some(3.0);
            dup.search.enabled = false;
        })
        .unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(
            and_legacies(&groups),
            [
                (id("Topaz"), serde_json::json!({})),
                (id("Gold"), serde_json::json!({}))
            ]
        );
    }

    fn any_kind(min: f64) -> Vec<(String, serde_json::Value)> {
        ALL_OPTIONS
            .iter()
            .map(|o| {
                (
                    format!("{LEGACY_ID}|{o}"),
                    serde_json::json!({ "min": min }),
                )
            })
            .collect()
    }

    #[test]
    fn one_checked_kind_and_one_duplicate_search_any_kind_twice() {
        let groups = search_of(&["Topaz", "Gold", "Topaz", "Jade"], |stats| {
            legacy(stats, "Gold").search.enabled = false;
            legacy(stats, "Jade").search.enabled = false;
        })
        .unwrap();
        assert_eq!(groups[1].value, Some(api::Range::min(1.0)));
        assert_eq!(values(&groups[1]), any_kind(2.0));
        assert!(groups[1].filters.iter().all(|e| e.disabled.is_none()));
    }

    #[test]
    fn one_checked_kind_and_two_duplicates_search_any_kind_once() {
        let groups = search_of(&["Topaz", "Topaz", "Gold", "Topaz"], |stats| {
            legacy(stats, "Gold").search.enabled = false;
        })
        .unwrap();
        assert_eq!(groups[1].value, Some(api::Range::min(1.0)));
        assert_eq!(values(&groups[1]), any_kind(1.0));
        assert!(groups[1].filters.iter().all(|e| e.disabled.is_none()));
    }

    #[test]
    fn more_than_four_legacies_fail_the_search() {
        let result = search_of(&["Topaz", "Gold", "Topaz", "Jade"], |stats| {
            duplicates(stats).search.min = Some(2.0);
        });
        assert_eq!(result, Err(QueryError::TooManyLegacies));
    }

    #[test]
    fn other_uniques_get_the_default_preset() {
        let presets = crate::filters::presets(
            &parse(crate::fixture_items::UNIQUE_ITEM.text),
            &DATA,
            &OPTIONS,
        );
        assert_eq!(presets.active, PresetKind::Default);
        assert!(
            presets.presets[0]
                .stats
                .iter()
                .all(|f| f.search.target != Target::Internal(InternalId::MagebloodDuplicates))
        );
    }
}
