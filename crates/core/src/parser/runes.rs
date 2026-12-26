// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (parseAugmentSockets, applyAugmentSockets,
// getMaxSockets, determineAugments, modifiedBfs) and renderer/src/parser/augment-builder.ts
// (selectAugmentEffectByItemCategory, buildEditorItems) @ a025aebe (MIT).
//! Rune sockets: the counts from the sockets line, and the runes that the item's rune modifiers add up to.

use super::{Outcome, ParseError, ParseState, labels};
use crate::data::{BaseType, GameData, RuneRef};
use crate::item::{Item, ItemCategory, ModifierType, RuneSockets, SocketedRune, StatSum};

/// Runes the value search adds up at most.
const MAX_RUNES: usize = 7;

/// Rune stats above this many are not identified: the search tries every subset of them.
const MAX_RUNE_STATS: usize = 12;

pub fn sockets(section: &[&str], state: &mut ParseState) -> Outcome {
    let item = &mut state.item;
    let normal = max_sockets(item);
    if normal == 0 {
        return Outcome::NotApplicable;
    }
    if let Some(sockets) = section[0].strip_prefix(labels::SOCKETS) {
        let current = sockets.trim_end().matches('S').count() as u32;
        let len = if item.is_modifiable() {
            normal.max(current)
        } else {
            current
        };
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

/// Sockets the item has without corruption: by unique, else by category.
fn max_sockets(item: &Item) -> u32 {
    match item.base.ref_name.as_str() {
        "Atziri's Splendour" => return 6,
        "Runeseeker's Call" => return 5,
        "Greymake" | "Morior Invictus" | "The Bringer of Rain" => return 4,
        "Serle's Grit" => return 3,
        "Darkness Enthroned" | "Mahuxotl's Machination" => return 2,
        "Grasping Ring" | "Corona Amulet" | "Stalking Belt" => return 1,
        _ => {}
    }
    use ItemCategory::*;
    match item.category {
        Some(
            BodyArmour | TwoHandAxe | TwoHandMace | TwoHandSword | Crossbow | Bow | Warstaff
            | Staff | Talisman | Trap,
        ) => 2,
        Some(
            Helmet | Gloves | Boots | OneHandAxe | OneHandMace | OneHandSword | Dagger | Focus
            | Spear | Flail | Wand | Buckler | Sceptre | TowerShield | Targe | CrestShield,
        ) => 1,
        _ => 0,
    }
}

/// Fills the sockets with the runes the rune modifiers add up to; the rest are empty.
pub fn identify(state: &mut ParseState) -> Result<(), ParseError> {
    let data = state.data;
    let item = &mut state.item;
    let Some(sockets) = item.rune_sockets.as_mut() else {
        return Ok(());
    };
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
        for group in rune_groups(&stats, data) {
            runes.extend(
                group
                    .into_iter()
                    .filter_map(|rune| socketed(rune, category))
                    .map(Some),
            );
        }
    }

    let sockets_len = sockets.current.max(sockets.normal) as usize;
    if runes.len() < sockets_len {
        let empty = if item.corrupted.is_some() {
            (sockets.current as usize).saturating_sub(runes.len())
        } else {
            sockets_len - runes.len()
        };
        runes.extend(std::iter::repeat_n(None, empty));
    }
    sockets.empty = runes.iter().filter(|rune| rune.is_none()).count() as u32;
    sockets.available = runes
        .iter()
        .filter(|rune| rune.as_ref().is_none_or(|rune| !rune.socket_bound))
        .count() as u32;
    sockets.runes = runes;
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
fn rune_groups<'d>(stats: &[&StatSum], data: &'d GameData) -> Vec<Vec<&'d BaseType>> {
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
        let runes = runes_for(&subset, data);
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

/// The runes whose effects add up to these stats.
fn runes_for<'d>(stats: &[&StatSum], data: &'d GameData) -> Vec<&'d BaseType> {
    let applied: Vec<f64> = stats
        .iter()
        .filter_map(|sum| sum.sources.first()?.contributes.map(|roll| roll.value))
        .collect();
    // Effects of each stat's trade id; only runes that have all of them.
    let by_stat: Vec<Vec<RuneRef<'d>>> = stats
        .iter()
        .filter_map(|sum| sum.stat.trade.ids.get(&ModifierType::Rune)?.first())
        .map(|id| data.runes_by_trade_id(id).collect::<Vec<_>>())
        .filter(|effects| !effects.is_empty())
        .collect();
    let in_all = |rune: &RuneRef| {
        by_stat.iter().all(|effects| {
            effects
                .iter()
                .any(|e| e.rune.ref_name == rune.rune.ref_name)
        })
    };
    let Some(possible) = by_stat
        .iter()
        .map(|effects| effects.iter().copied().filter(in_all).collect::<Vec<_>>())
        .find(|effects| !effects.is_empty())
    else {
        return Vec::new();
    };

    match applied[..] {
        // A stat without a value ("Raven-Touched"): the first rune with it.
        [] => vec![possible[0].rune],
        [value] => {
            let mut options: Vec<f64> = possible.iter().filter_map(effect_value).collect();
            options.sort_by(|a, b| b.total_cmp(a));
            value_search(value, &mut Vec::new(), &options)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|v| {
                    possible
                        .iter()
                        .find(|r| {
                            r.effect.values.contains(&v) || average(&r.effect.values) == Some(v)
                        })
                        .map(|r| r.rune)
                })
                .collect()
        }
        // Several stats from one rune: the rune with all their values.
        _ => {
            let mut distinct = applied.clone();
            distinct.sort_by(f64::total_cmp);
            distinct.dedup();
            possible
                .iter()
                .find(|r| {
                    distinct
                        .iter()
                        .filter(|v| r.effect.values.contains(v))
                        .count()
                        == applied.len()
                })
                .map(|r| vec![r.rune])
                .unwrap_or_default()
        }
    }
}

/// What one rune adds: its value, or the average of a range ("Adds # to # Lightning Damage").
fn effect_value(rune: &RuneRef) -> Option<f64> {
    let values = &rune.effect.values;
    if values.len() > 1 && rune.effect.string.matches('#').count() > 1 {
        return Some(average(values).unwrap_or(0.0));
    }
    values.first().copied()
}

fn average(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/// The fewest values from `options` (repeats allowed) that sum to `remaining`, preferring more repeats of one value.
/// At most 7 values and 8 options; `None` when there is no such sum.
fn value_search(remaining: f64, combo: &mut Vec<f64>, options: &[f64]) -> Option<Vec<f64>> {
    if remaining == 0.0 {
        return Some(combo.clone());
    }
    if combo.len() >= MAX_RUNES || options.len() > 8 {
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
    use std::sync::LazyLock;

    use super::*;
    use crate::item::{Modifier, ModifierInfo, ParsedStat, Roll};
    use crate::parser::sums::sum_by_type;

    static DATA: LazyLock<GameData> = LazyLock::new(|| GameData::embedded().unwrap());

    /// A rune stat with this value, as EE2's `makeCalcStat` builds it.
    fn stat(stat_ref: &str, value: f64) -> ParsedStat<'static> {
        let stat = DATA
            .stat_entry_by_ref(stat_ref)
            .and_then(|entry| entry.stats().iter().find(|s| s.stat_ref == stat_ref))
            .unwrap_or_else(|| panic!("{stat_ref}"));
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

    fn found(stats: Vec<ParsedStat<'static>>) -> Vec<String> {
        let state = state(ItemCategory::Bow, stats);
        let sums: Vec<&StatSum> = state.item.stats.iter().collect();
        runes_for(&sums, &DATA)
            .iter()
            .map(|rune| rune.ref_name.clone())
            .collect()
    }

    // The cases below are from EE2 specs/Parser/augment.test.ts ("determineAugments").

    #[test]
    fn two_runes_of_one_kind() {
        assert_eq!(
            found(vec![stat("#% increased Physical Damage", 36.0)]),
            ["Greater Iron Rune", "Greater Iron Rune"]
        );
    }

    #[test]
    fn one_rune() {
        assert_eq!(
            found(vec![stat("#% to Lightning Resistance", 10.0)]),
            ["Lesser Storm Rune"]
        );
    }

    #[test]
    fn a_range_rune() {
        assert_eq!(
            found(vec![stat("Adds # to # Lightning Damage", 15.5)]),
            ["Greater Storm Rune"]
        );
    }

    #[test]
    fn a_bonded_idol() {
        assert_eq!(
            found(vec![stat(
                "Other Idols socketed in this item gain the benefits of their Bonded modifiers",
                1.0
            )]),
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
