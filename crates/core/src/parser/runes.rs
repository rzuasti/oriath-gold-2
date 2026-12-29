// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (parseAugmentSockets, applyAugmentSockets,
// getMaxSockets, determineAugments, modifiedBfs) and renderer/src/parser/augment-builder.ts
// (selectAugmentEffectByItemCategory, buildEditorItems) @ a025aebe (MIT).
//! Rune sockets: the counts from the sockets line, and the runes that the item's rune modifiers add up to.

use super::{Outcome, ParseError, ParseState, labels};
use crate::data::{BaseType, GameData, RuneRef};
use crate::item::{Item, ItemCategory, ModifierType, RuneSockets, SocketedRune, StatSum};

/// Runes the value search adds up at most.
const MAX_RUNES: usize = 7;

/// Different values the search chooses from at most: more make it too wide.
const MAX_OPTIONS: usize = 8;

/// Rune stats above this many are not identified: the search tries every subset of them.
const MAX_RUNE_STATS: usize = 12;

pub fn sockets(section: &[&str], state: &mut ParseState) -> Outcome {
    let item = &mut state.item;
    let normal = item.max_rune_sockets();
    if normal == 0 {
        return Outcome::NotApplicable;
    }
    if let Some(sockets) = section[0].strip_prefix(labels::SOCKETS) {
        let current = sockets.trim_end().matches('S').count() as u32;
        let len = socket_count(item, current, normal);
        item.rune_sockets = Some(RuneSockets {
            empty: 0,
            current,
            available: current,
            normal,
            runes: vec![None; len as usize],
        });
        return Outcome::Parsed;
    }
    // No sockets line: none yet, if currency can add them.
    if item.is_modifiable() {
        item.rune_sockets = Some(RuneSockets {
            empty: normal,
            current: 0,
            available: 0,
            normal,
            runes: vec![None; normal as usize],
        });
    }
    Outcome::Skipped
}

/// The sockets the item has or can still get: currency adds them up to `normal`, unless the item is corrupted,
/// mirrored or sanctified.
fn socket_count(item: &Item, current: u32, normal: u32) -> u32 {
    if item.corrupted.is_some() || item.mirrored || item.sanctified {
        current
    } else {
        normal.max(current)
    }
}

/// Fills the sockets with the runes the rune modifiers add up to; the rest are empty.
pub fn identify(state: &mut ParseState) -> Result<(), ParseError> {
    let data = state.data;
    let item = &mut state.item;
    let Some(sockets) = &item.rune_sockets else {
        return Ok(());
    };
    let sockets_len = socket_count(item, sockets.current, sockets.normal) as usize;
    let category = item.category.unwrap_or(ItemCategory::Unknown);
    let has_rune_modifier = item
        .modifiers
        .iter()
        .any(|m| m.info.mod_type == ModifierType::Rune);
    let stats: Vec<&StatSum> = item
        .stats
        .iter()
        .filter(|sum| {
            sum.mod_type == ModifierType::Rune && !sum.stat.stat_ref.starts_with("Bonded")
        })
        .collect();

    let mut runes: Vec<Option<SocketedRune>> = Vec::new();
    if has_rune_modifier && stats.len() > MAX_RUNE_STATS {
        tracing::warn!(count = stats.len(), "too many rune stats to identify runes");
    } else if has_rune_modifier {
        for group in rune_groups(&stats, data, category) {
            runes.extend(
                group
                    .into_iter()
                    .filter_map(|rune| socketed(rune, category))
                    .map(Some),
            );
        }
    }

    let empty = sockets_len.saturating_sub(runes.len());
    runes.extend(std::iter::repeat_n(None, empty));
    if let Some(sockets) = &mut item.rune_sockets {
        sockets.empty = runes.iter().filter(|rune| rune.is_none()).count() as u32;
        sockets.available = runes
            .iter()
            .filter(|rune| rune.as_ref().is_none_or(|rune| !rune.socket_bound))
            .count() as u32;
        sockets.runes = runes;
    }
    Ok(())
}

/// The rune's effects for this category, if it has any.
fn socketed(rune: &BaseType, category: ItemCategory) -> Option<SocketedRune> {
    let effects: Vec<_> = rune
        .augment
        .iter()
        .filter(|effect| effect.categories.contains(&category))
        .collect();
    (!effects.is_empty()).then(|| SocketedRune {
        ref_name: rune.ref_name.clone(),
        socket_bound: effects.iter().any(|effect| effect.socket_bound),
    })
}

/// Groups of runes, one per set of stats they explain; the largest sets are tried first.
fn rune_groups<'d>(
    stats: &[&StatSum],
    data: &'d GameData,
    category: ItemCategory,
) -> Vec<Vec<&'d BaseType>> {
    // Every non-empty subset, as a bit mask over `stats`, largest first (stable, as upstream).
    let mut subsets: Vec<u32> = (1..1u32 << stats.len()).collect();
    subsets.sort_by_key(|mask| std::cmp::Reverse(mask.count_ones()));

    let mut groups = Vec::new();
    let mut index = 0;
    while index < subsets.len() {
        let mask = subsets[index];
        let subset: Vec<&StatSum> = (0..stats.len())
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| stats[i])
            .collect();
        let runes = runes_for(&subset, data, category);
        if runes.is_empty() {
            index += 1;
            continue;
        }
        groups.push(runes);
        // Subsets before this one found nothing and still find nothing: go on from where they end.
        index = subsets[..index]
            .iter()
            .filter(|other| *other & mask == 0)
            .count();
        subsets.retain(|other| other & mask == 0);
    }
    groups
}

/// The runes whose effects on items of `category` add up to these stats.
fn runes_for<'d>(
    stats: &[&StatSum],
    data: &'d GameData,
    category: ItemCategory,
) -> Vec<&'d BaseType> {
    // Each stat's value on the item and the effects with its trade id; stats no rune has are left out.
    let by_stat: Vec<(Option<f64>, Vec<RuneRef<'d>>)> = stats
        .iter()
        .filter_map(|sum| {
            let id = sum.stat.trade.ids.get(&ModifierType::Rune)?.first()?;
            let effects: Vec<_> = data
                .runes_by_trade_id(id)
                .filter(|rune| rune.effect.categories.contains(&category))
                .collect();
            let applied = sum.sources.first()?.contributes.map(|roll| roll.value);
            (!effects.is_empty()).then_some((applied, effects))
        })
        .collect();
    let Some((applied, effects)) = by_stat.first() else {
        return Vec::new();
    };
    // Only runes that have every stat.
    let effect_of = |rune: &BaseType, effects: &[RuneRef<'d>]| {
        let same = |e: &&RuneRef| e.rune.ref_name == rune.ref_name;
        effects.iter().find(same).copied()
    };
    let has_all = |rune: &RuneRef| {
        by_stat
            .iter()
            .all(|(_, e)| effect_of(rune.rune, e).is_some())
    };
    let possible: Vec<RuneRef<'d>> = effects.iter().copied().filter(has_all).collect();

    match (&by_stat[..], applied) {
        (_, _) if possible.is_empty() => Vec::new(),
        // A stat without a value ("Raven-Touched"): the first rune with it.
        ([_], None) => vec![possible[0].rune],
        ([_], Some(value)) => {
            let mut options: Vec<f64> = possible.iter().filter_map(effect_value).collect();
            options.sort_by(|a, b| b.total_cmp(a));
            options.dedup();
            let rune_of = |value: f64| possible.iter().find(|r| effect_value(r) == Some(value));
            value_search(*value, &mut Vec::new(), &options)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|value| rune_of(value).map(|r| r.rune))
                .collect()
        }
        // Several stats from one rune, socketed once or more: every stat is the same number of its lines.
        _ => {
            let copies = |rune: &RuneRef| {
                (1..=MAX_RUNES).find(|&count| {
                    by_stat.iter().all(|(applied, effects)| {
                        let line = effect_of(rune.rune, effects)
                            .as_ref()
                            .and_then(effect_value);
                        match (applied, line) {
                            (Some(applied), Some(line)) => same(*applied, line * count as f64),
                            _ => true,
                        }
                    })
                })
            };
            let found = possible.iter().find_map(|r| Some((r.rune, copies(r)?)));
            found.map_or(Vec::new(), |(rune, count)| vec![rune; count])
        }
    }
}

/// Whether two sums of rune values are the same, but for rounding.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// What one rune adds: its value, or the average of a range ("Adds # to # Lightning Damage").
fn effect_value(rune: &RuneRef) -> Option<f64> {
    let values = &rune.effect.values;
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/// The fewest values from `options` (repeats allowed) that sum to `remaining`, preferring more repeats of one value.
/// At most [`MAX_RUNES`] values and [`MAX_OPTIONS`] options; `None` when there is no such sum.
fn value_search(remaining: f64, combo: &mut Vec<f64>, options: &[f64]) -> Option<Vec<f64>> {
    if remaining == 0.0 {
        return Some(combo.clone());
    }
    if combo.len() >= MAX_RUNES || options.len() > MAX_OPTIONS {
        return None;
    }
    // Not reachable with the runes left, even with the largest (positive values only).
    let largest = options.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if remaining > 0.0 && largest > 0.0 && remaining > largest * (MAX_RUNES - combo.len()) as f64 {
        return None;
    }
    let mut best: Option<Vec<f64>> = None;
    let mut tried: Vec<f64> = Vec::new();
    for &option in options {
        // A repeated option gives the same results.
        if option > remaining || tried.contains(&option) {
            continue;
        }
        tried.push(option);
        combo.push(option);
        let result = value_search(remaining - option, combo, options);
        combo.pop();
        let Some(result) = result else { continue };
        let better = match &best {
            None => true,
            Some(best) if result.len() != best.len() => result.len() < best.len(),
            Some(best) => match most_repeats(&result).cmp(&most_repeats(best)) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Equal => distinct(&result) < distinct(best),
                std::cmp::Ordering::Less => false,
            },
        };
        if better {
            best = Some(result);
        }
    }
    best.map(|mut best| {
        best.sort_by(|a, b| b.total_cmp(a));
        best
    })
}

fn most_repeats(values: &[f64]) -> usize {
    values
        .iter()
        .map(|v| values.iter().filter(|x| *x == v).count())
        .max()
        .unwrap_or(0)
}

fn distinct(values: &[f64]) -> usize {
    let mut seen: Vec<f64> = Vec::new();
    for v in values {
        if !seen.contains(v) {
            seen.push(*v);
        }
    }
    seen.len()
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::*;
    use crate::item::{Modifier, ModifierInfo, ParsedStat, Roll};
    use crate::parser::sums::sum_by_type;

    use crate::test_support::DATA;

    /// A rune stat with this value, as EE2's `makeCalcStat` builds it.
    fn stat(stat_ref: &str, value: f64) -> ParsedStat<'static> {
        let stat = DATA
            .stat_entry_by_ref(stat_ref)
            .and_then(|entry| entry.stats().iter().find(|s| s.stat_ref == stat_ref))
            .unwrap_or_else(|| panic!("{stat_ref}"));
        parsed(stat, value)
    }

    fn parsed(stat: &'static crate::data::Stat, value: f64) -> ParsedStat<'static> {
        ParsedStat {
            stat: Cow::Borrowed(stat),
            matcher: 0,
            roll: Some(Roll {
                value,
                min: value,
                max: value,
                option: None,
                dp: stat.dp.any(),
                unscalable: false,
                legacy: false,
            }),
        }
    }

    /// An item with one rune modifier holding these stats, summed.
    fn state(category: ItemCategory, stats: Vec<ParsedStat<'static>>) -> ParseState<'static> {
        let mut state = ParseState::new(&DATA);
        state.item.category = Some(category);
        state.item.modifiers = vec![Modifier {
            info: ModifierInfo::new(ModifierType::Rune),
            stats,
        }];
        state.item.stats = sum_by_type(&state.item.modifiers);
        state
    }

    fn found(category: ItemCategory, stats: Vec<ParsedStat<'static>>) -> Vec<String> {
        let state = state(category, stats);
        let sums: Vec<&StatSum> = state.item.stats.iter().collect();
        runes_for(&sums, &DATA, category)
            .iter()
            .map(|rune| rune.ref_name.clone())
            .collect()
    }

    // The cases below are from EE2 specs/Parser/augment.test.ts ("determineAugments").

    #[test]
    fn two_runes_of_one_kind() {
        assert_eq!(
            found(
                ItemCategory::Bow,
                vec![stat("#% increased Physical Damage", 36.0)]
            ),
            ["Greater Iron Rune", "Greater Iron Rune"]
        );
    }

    #[test]
    fn one_rune() {
        assert_eq!(
            found(
                ItemCategory::Helmet,
                vec![stat("#% to Lightning Resistance", 10.0)]
            ),
            ["Lesser Storm Rune"]
        );
    }

    #[test]
    fn a_range_rune() {
        assert_eq!(
            found(
                ItemCategory::Bow,
                vec![stat("Adds # to # Lightning Damage", 15.5)]
            ),
            ["Greater Storm Rune"]
        );
    }

    #[test]
    fn a_bonded_idol() {
        assert_eq!(
            found(
                ItemCategory::BodyArmour,
                vec![stat(
                    "Other Idols socketed in this item gain the benefits of their Bonded modifiers",
                    1.0
                )]
            ),
            ["Fox Idol"]
        );
    }

    // From EE2 specs/Parser/augment.test.ts ("BFS"). The two "should not infinite loop" cases expect `None`, not an
    // empty list.
    #[test]
    fn value_search_cases() {
        type Case<'a> = (f64, &'a [f64], Option<&'a [f64]>);
        let cases: [Case; 9] = [
            (36.0, &[14.0, 16.0, 18.0, 20.0], Some(&[18.0, 18.0])),
            (40.0, &[14.0, 16.0, 18.0, 20.0], Some(&[20.0, 20.0])),
            (20.0, &[14.0, 16.0, 18.0, 20.0], Some(&[20.0])),
            (19.0, &[14.0, 16.0, 18.0, 20.0], None),
            (15.0, &[5.0, 7.5, 10.0], Some(&[7.5, 7.5])),
            (34.0, &[14.0, 16.0, 18.0], Some(&[18.0, 16.0])),
            (10.0, &[10.0], Some(&[10.0])),
            (10.0, &[], None),
            (40.0, &[10.0, 20.0, 30.0], Some(&[20.0, 20.0])),
        ];
        for (target, options, expected) in cases {
            assert_eq!(
                value_search(target, &mut Vec::new(), options).as_deref(),
                expected,
                "{target} {options:?}"
            );
        }
        assert_eq!(value_search(100.0, &mut Vec::new(), &[0.0; 100]), None);
        assert_eq!(value_search(15.5, &mut Vec::new(), &[1.0; 4]), None);
    }

    fn sockets_state(category: Option<ItemCategory>) -> ParseState<'static> {
        let mut state = ParseState::new(&DATA);
        state.item.category = category;
        state.item.base = Cow::Owned(BaseType {
            craftable: Some(crate::data::Craftable {
                category: ItemCategory::Unknown,
            }),
            ..BaseType::NONE
        });
        state
    }

    // The cases below are from EE2 specs/Parser/augment.test.ts ("parseAugmentSockets").

    #[test]
    fn no_sockets_for_items_that_have_none() {
        let mut state = sockets_state(None);
        assert_eq!(sockets(&["text"], &mut state), Outcome::NotApplicable);
        assert_eq!(state.item.rune_sockets, None);
    }

    #[test]
    fn socket_counts() {
        for (line, count) in [
            ("Sockets: S", 1),
            ("Sockets: S S", 2),
            ("Sockets: S S S", 3),
            ("Sockets: S S S S", 4),
            ("Sockets: S S S S S", 5),
        ] {
            let mut state = sockets_state(Some(ItemCategory::Gloves));
            assert_eq!(sockets(&[line], &mut state), Outcome::Parsed);
            let found = state.item.rune_sockets.unwrap();
            assert_eq!((found.normal, found.empty, found.current), (1, 0, count));
            assert_eq!(found.runes, vec![None; count as usize]);
        }
    }

    #[test]
    fn sockets_to_come_without_a_sockets_line() {
        let mut state = sockets_state(Some(ItemCategory::Gloves));
        assert_eq!(sockets(&["text"], &mut state), Outcome::Skipped);
        let found = state.item.rune_sockets.unwrap();
        assert_eq!((found.normal, found.empty, found.current), (1, 1, 0));
        assert_eq!(found.runes, [None]);
    }

    // The cases below are from EE2 specs/Parser/augment.test.ts ("applyAugmentSockets").

    fn identified(
        category: ItemCategory,
        stats: Vec<ParsedStat<'static>>,
        sockets: [u32; 4],
    ) -> RuneSockets {
        let mut state = state(category, stats);
        let [empty, current, available, normal] = sockets;
        state.item.rune_sockets = Some(RuneSockets {
            empty,
            current,
            available,
            normal,
            runes: vec![None; normal as usize],
        });
        identify(&mut state).unwrap();
        state.item.rune_sockets.unwrap()
    }

    fn names(sockets: &RuneSockets) -> Vec<Option<&str>> {
        sockets
            .runes
            .iter()
            .map(|rune| rune.as_ref().map(|r| r.ref_name.as_str()))
            .collect()
    }

    #[test]
    fn nothing_without_sockets() {
        let mut state = state(ItemCategory::Gloves, Vec::new());
        identify(&mut state).unwrap();
        assert_eq!(state.item.rune_sockets, None);
    }

    #[test]
    fn empty_without_rune_stats() {
        let found = identified(ItemCategory::Gloves, Vec::new(), [0, 2, 2, 2]);
        assert_eq!((found.empty, found.current, found.normal), (2, 2, 2));
        assert_eq!(names(&found), [None, None]);
    }

    #[test]
    fn one_rune_and_an_empty_socket() {
        let found = identified(
            ItemCategory::Bow,
            vec![stat("#% increased Physical Damage", 18.0)],
            [0, 2, 2, 2],
        );
        assert_eq!((found.empty, found.current, found.normal), (1, 2, 2));
        assert_eq!(names(&found), [Some("Greater Iron Rune"), None]);
    }

    #[test]
    fn different_runes() {
        let found = identified(
            ItemCategory::Bow,
            vec![
                stat("#% increased Physical Damage", 18.0),
                stat("Bow Attacks fire # additional Arrows", 1.0),
            ],
            [0, 2, 2, 2],
        );
        assert_eq!(found.empty, 0);
        let names = names(&found);
        assert!(names.contains(&Some("Greater Iron Rune")), "{names:?}");
        assert!(
            names.contains(&Some("Countess Seske's Rune of Archery")),
            "{names:?}"
        );
    }

    #[test]
    fn a_rune_with_several_lines() {
        let found = identified(
            ItemCategory::Staff,
            vec![
                stat("Meta Skills gain #% increased Energy", 40.0),
                stat("#% increased Spirit", -25.0),
                stat("#% increased Mana Regeneration Rate", 20.0),
            ],
            [0, 2, 2, 2],
        );
        assert_eq!(found.empty, 0);
        let names = names(&found);
        assert!(names.contains(&Some("Idol of the Martyr")), "{names:?}");
        assert!(
            names.contains(&Some("Lesser Inspiration Rune")),
            "{names:?}"
        );
    }

    #[test]
    fn bonded_stats_are_left_out() {
        let found = identified(
            ItemCategory::BodyArmour,
            vec![
                stat("Bonded: #% to Quality of all Skills", 5.0),
                stat(
                    "Other Idols socketed in this item gain the benefits of their Bonded modifiers",
                    1.0,
                ),
            ],
            [1, 1, 2, 2],
        );
        assert_eq!((found.empty, found.current, found.normal), (1, 1, 2));
        assert_eq!(names(&found), [Some("Fox Idol"), None]);
    }

    /// The stats a rune gives an item of `category`, as the item shows them with `count` of it socketed.
    fn stats_of(rune: &BaseType, category: ItemCategory, count: u32) -> Vec<ParsedStat<'static>> {
        let on_item = |effect: &&crate::data::RuneEffect| effect.categories.contains(&category);
        let stats = rune.augment.iter().filter(on_item).filter_map(|effect| {
            let id = effect.trade_id.as_ref()?.first()?;
            let entry = DATA.stat_entry_by_match(&effect.string)?;
            let rune_id = |s: &&crate::data::Stat| {
                let ids = s.trade.ids.get(&ModifierType::Rune);
                ids.and_then(|ids| ids.first()) == Some(id)
            };
            let stat = entry.stats().iter().find(rune_id)?;
            let value = effect.values.iter().sum::<f64>() / effect.values.len() as f64;
            Some(parsed(stat, value * f64::from(count)))
        });
        stats.collect()
    }

    /// The runes found in an item of `category` with `count` of `rune` in as many sockets.
    fn socketing(rune: &BaseType, category: ItemCategory, count: u32) -> Vec<Option<String>> {
        let stats = stats_of(rune, category, count);
        let found = identified(category, stats, [0, count, count, count]);
        names(&found)
            .into_iter()
            .map(|n| n.map(str::to_owned))
            .collect()
    }

    #[test]
    fn mind_runes_are_identified() {
        let rune = &DATA.items_by_ref(crate::data::Namespace::Item, "Greater Mind Rune")[0];
        for category in [ItemCategory::Helmet, ItemCategory::Staff] {
            for count in [1, 2] {
                assert_eq!(
                    socketing(rune, category, count),
                    vec![Some("Greater Mind Rune".to_owned()); count as usize],
                    "{category:?}"
                );
            }
        }
    }

    #[test]
    fn a_rune_with_several_lines_counts_once_per_socket() {
        let rune = &DATA.items_by_ref(crate::data::Namespace::Item, "Rune of Foundations")[0];
        for count in [1, 2] {
            assert_eq!(
                socketing(rune, ItemCategory::BodyArmour, count),
                vec![Some("Rune of Foundations".to_owned()); count as usize]
            );
        }
    }

    /// Runes that give some items the same stat and value as another: the first in the data is found.
    const TWINS: [(&str, &str); 2] = [
        ("Soul Core of Vizoma", "Perfect Vision Rune"),
        ("Vision Rune", "Soul Core of Vizoma"),
    ];

    #[test]
    fn every_rune_is_identified_alone() {
        for rune in DATA.runes() {
            let mut categories: Vec<ItemCategory> = rune
                .augment
                .iter()
                .flat_map(|effect| effect.categories.clone())
                .collect();
            categories.sort_by_key(|category| format!("{category:?}"));
            categories.dedup();
            for category in categories {
                if stats_of(rune, category, 1).is_empty() {
                    continue;
                }
                let name = rune.ref_name.as_str();
                let found = socketing(rune, category, 1);
                let twin = TWINS.iter().find(|(twin, _)| *twin == name);
                let is_twin = twin.is_some_and(|(_, other)| found == [Some((*other).to_owned())]);
                assert!(
                    found == [Some(name.to_owned())] || is_twin,
                    "{name} on {category:?}: {found:?}"
                );
            }
        }
    }

    #[test]
    fn mirrored_and_sanctified_items_gain_no_sockets() {
        let sockets = [0, 1, 1, 2];
        let open = identified(ItemCategory::BodyArmour, Vec::new(), sockets);
        assert_eq!(open.empty, 2);
        for close in [
            |item: &mut Item| item.mirrored = true,
            |item: &mut Item| item.sanctified = true,
        ] {
            let mut state = state(ItemCategory::BodyArmour, Vec::new());
            close(&mut state.item);
            state.item.rune_sockets = Some(RuneSockets {
                empty: 0,
                current: 1,
                available: 1,
                normal: 2,
                runes: Vec::new(),
            });
            identify(&mut state).unwrap();
            assert_eq!(state.item.rune_sockets.unwrap().empty, 1);
        }
    }

    #[test]
    fn too_many_rune_stats_are_not_identified() {
        let stats = (0..=MAX_RUNE_STATS)
            .map(|_| stat("#% increased Physical Damage", 18.0))
            .collect::<Vec<_>>();
        let mut state = state(ItemCategory::Bow, Vec::new());
        // Distinct sums, so the count is over the limit.
        state.item.stats = stats
            .iter()
            .map(|s| StatSum {
                stat: s.stat.clone(),
                mod_type: ModifierType::Rune,
                sources: Vec::new(),
            })
            .collect();
        state.item.rune_sockets = Some(RuneSockets {
            empty: 0,
            current: 2,
            available: 2,
            normal: 2,
            runes: vec![None; 2],
        });
        identify(&mut state).unwrap();
        assert_eq!(state.item.rune_sockets.unwrap().empty, 2);
    }
}
