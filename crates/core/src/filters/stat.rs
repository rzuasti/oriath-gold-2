// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/create-stat-filters.ts (calculatedStatToFilter,
// hideNotVariableStat) and pseudo/utils.ts (statToNotFilter) @ a025aebe (MIT).
//! The filter of one stat: its text, tag, range, and whether a unique hides it.

use super::anointments;
use super::model::{FilterTag, HideReason, StatFilter, StatSearch, StatView, Target};
use super::roll::{RangeRule, Ranged, ranged};
use super::stats::Calc;
use crate::data::{Better, Decimals, Stat};
use crate::item::{Generation, Item, ItemCategory, ModifierType, Rarity, StatRoll, StatSource};
use crate::names::stats::USES_REMAINING;

const CHARM_SLOTS: &str = "Has # Charm Slot";

/// A filter that listings must not have this stat.
pub fn not_filter(stat: &Stat, mod_type: ModifierType) -> StatFilter {
    let text = stat
        .matchers
        .iter()
        .find(|m| !m.negate)
        .or(stat.matchers.first())
        .map_or_else(|| stat.stat_ref.clone(), |m| m.string.clone());
    StatFilter {
        search: StatSearch {
            not: true,
            ..StatSearch::new(Target::Stat(trade_ids(stat, mod_type)), true)
        },
        view: StatView::new(&stat.stat_ref, text, FilterTag::Not),
    }
}

fn trade_ids(stat: &Stat, mod_type: ModifierType) -> Vec<String> {
    stat.trade.ids.get(&mod_type).cloned().unwrap_or_default()
}

/// The total of a stat's sources: one source as it is, several summed (a source without a roll counts 1).
pub fn stat_sources_total(sources: &[StatSource]) -> Option<StatRoll> {
    if let [only] = sources {
        return only.contributes;
    }
    let mut sum = StatRoll::fixed(0.0);
    for source in sources {
        let roll = source.contributes.unwrap_or(StatRoll::fixed(1.0));
        sum += roll;
        sum.option = roll.option;
    }
    Some(sum)
}

/// The matcher text for a stat with this total roll, and whether it reads as the negative of the stat.
fn translate(stat: &Stat, roll: Option<&StatRoll>) -> (String, bool) {
    let matchers = &stat.matchers;
    let constant = || matchers.iter().find(|m| m.value.is_none());
    let found = match roll {
        None => constant().or(matchers.first()),
        Some(roll) => {
            // 0 counts as no option (upstream's truthiness test).
            let wanted = roll.option.filter(|o| *o != 0.0).unwrap_or(roll.value);
            matchers
                .iter()
                .find(|m| m.value == Some(wanted))
                .or_else(|| {
                    let same_sign = sign(roll.min) == sign(roll.max);
                    matchers.iter().find(|m| {
                        m.value.is_none()
                            && if same_sign {
                                m.negate == (roll.value < 0.0)
                            } else {
                                !m.negate
                            }
                    })
                })
                .or_else(constant)
        }
    };
    match found {
        Some(matcher) => (matcher.string.clone(), matcher.negate),
        None => {
            tracing::debug!(stat = stat.stat_ref, "no matcher for the roll");
            (stat.stat_ref.clone(), false)
        }
    }
}

/// -1, 0 or 1 (`f64::signum` gives 1 for 0).
fn sign(x: f64) -> i8 {
    if x > 0.0 {
        1
    } else if x < 0.0 {
        -1
    } else {
        0
    }
}

/// The filter of one stat. `enabled` holds unless a rule decides otherwise.
pub fn stat_filter(calc: &Calc, percent: f64, item: &Item, enabled: bool) -> StatFilter {
    let Calc {
        stat,
        mod_type,
        sources,
    } = calc;
    let roll = stat_sources_total(sources);
    let (text, negate) = translate(stat, roll.as_ref());
    let first_source = sources.first();
    let option = stat.trade.option;
    // The roll is the option itself: a kind to search, not a number.
    let is_kind = option && roll.is_some_and(|roll| roll.option == Some(roll.value));

    let mut filter = StatFilter {
        search: StatSearch::new(Target::Stat(trade_ids(stat, *mod_type)), enabled),
        view: StatView {
            sources: sources.clone(),
            oils: anointments::decode_oils(calc, item),
            ..StatView::new(&stat.stat_ref, text, tag_of(calc, item))
        },
    };
    if option {
        filter.search.enabled = true;
        filter.search.option = first_source.and_then(|s| s.contributes?.option);
        if is_kind && let Some(source) = first_source.and_then(|s| item.source_stat(s)) {
            filter.view.text = source.matcher().string.clone();
        }
    }
    if let Some(roll) = roll.filter(|_| !is_kind) {
        let mut ranged = range_of(calc, &roll, percent, item);
        if negate {
            ranged.negate();
        }
        filter.search.min = ranged.min;
        filter.search.max = ranged.max;
        filter.search.invert = ranged.invert;
        filter.view.roll = Some(ranged.roll);
    }

    let enchanted = item.any_modifier(sources, |m| m.info.mod_type == ModifierType::Enchant);
    hide_constant(&mut filter, item, enchanted);
    filter
}

/// How the panel tags the stat: by its modifier's type, or as what sets it apart (an option, a unique's variant, a
/// mutation, a corruption).
fn tag_of(calc: &Calc, item: &Item) -> FilterTag {
    let Calc {
        stat,
        mod_type,
        sources,
    } = calc;
    let generation = |g: Generation| item.any_modifier(sources, |m| m.info.generation == Some(g));
    let unique = item.base.unique.as_ref();
    let fixed = unique.and_then(|u| u.fixed_stats.as_ref());
    let variant = fixed.is_some_and(|fixed| !fixed.contains(&stat.stat_ref));
    match mod_type {
        ModifierType::Implicit => {
            let runemastered = unique.is_some_and(|u| u.base.starts_with("Runemastered"));
            if runemastered && variant {
                return FilterTag::Variant;
            }
        }
        ModifierType::Explicit if variant => return FilterTag::Variant,
        ModifierType::Explicit => {
            if item.rarity == Some(Rarity::Unique) && generation(Generation::Mutated) {
                return FilterTag::Mutated;
            }
        }
        ModifierType::Enchant if generation(Generation::Corrupted) => return FilterTag::Corrupted,
        _ => {}
    }
    match (stat.trade.option, mod_type) {
        (true, ModifierType::Enchant) => FilterTag::Enchant,
        (true, _) => FilterTag::Variant,
        (false, _) => FilterTag::from(*mod_type),
    }
}

/// The filter's roll and the range its search starts with, in the trade site's sign.
fn range_of(calc: &Calc, roll: &StatRoll, percent: f64, item: &Item) -> Ranged {
    let Calc { stat, sources, .. } = calc;
    let unique = item.rarity == Some(Rarity::Unique);
    let perfect = match stat.better {
        Better::Positive => roll.value >= roll.max,
        Better::Negative => roll.value <= roll.min,
        Better::Neutral => false,
    };
    let fractured_t1 = item.any_modifier(sources, |m| {
        m.info.tier == Some(1) && m.info.mod_type == ModifierType::Fractured
    });
    let percent = if stat.stat_ref == CHARM_SLOTS {
        0.0
    } else {
        roll_percent(item, percent, perfect, fractured_t1)
    };

    let rolls_decimals = sources.iter().any(|s| {
        item.source_stat(s)
            .is_some_and(|p| p.stat.stat_ref == stat.stat_ref && p.roll.is_some_and(|r| r.dp))
    });
    let dp = match stat.dp {
        Decimals::None if rolls_decimals => Decimals::Auto,
        dp => dp,
    };
    let rule = RangeRule {
        better: stat.better,
        dp,
        percent,
        delta: unique || dp == Decimals::Places(2),
        bounds: unique && roll.min != roll.max && stat.better != Better::Neutral,
    };
    let mut ranged = ranged(roll, rule);
    ranged.invert = stat.trade.inverted;
    ranged
}

/// The percent around a roll: none for rolls currency cannot change, nor for perfect rolls of items bought as
/// they are (uniques, magic jewels and tablets, tier 1 fractured modifiers).
pub(crate) fn roll_percent(item: &Item, percent: f64, perfect: bool, fractured_t1: bool) -> f64 {
    let magic = item.rarity == Some(Rarity::Magic);
    let locked = magic && (item.unmodifiable || !item.is_modifiable());
    let as_is = item.rarity == Some(Rarity::Unique)
        || (magic
            && matches!(
                item.category,
                Some(ItemCategory::Jewel | ItemCategory::Tablet)
            ))
        || fractured_t1;
    if locked || (as_is && perfect) {
        0.0
    } else {
        percent
    }
}

/// On uniques, stats every copy rolls the same are hidden. `enchanted`: a source is an enchant.
pub fn hide_constant(filter: &mut StatFilter, item: &Item, enchanted: bool) {
    if item.rarity != Some(Rarity::Unique) {
        return;
    }
    let tag = filter.view.tag;
    if tag == FilterTag::Implicit && item.category == Some(ItemCategory::Jewel) {
        return;
    }
    let checked = matches!(tag, FilterTag::Implicit | FilterTag::Explicit)
        || (tag == FilterTag::Pseudo && !enchanted);
    if !checked || filter.view.stat_ref == USES_REMAINING {
        return;
    }
    match &filter.view.roll {
        None => filter.view.hidden = Some(HideReason::ConstRoll),
        Some(roll) if roll.bounds.is_none() => {
            filter.search.min = None;
            filter.search.max = None;
            filter.view.hidden = Some(HideReason::ConstRoll);
        }
        Some(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{StatMatcher, TradeIds};

    /// A stat written with these matchers: text, whether it negates, and the fixed value it stands for.
    fn stat(matchers: &[(&str, bool, Option<f64>)]) -> Stat {
        let mut stat = Stat::from_text("the stat", TradeIds::default());
        let matcher = |(string, negate, value): &(&str, bool, Option<f64>)| StatMatcher {
            string: (*string).to_owned(),
            advanced: None,
            negate: *negate,
            value: *value,
            oils: None,
        };
        stat.matchers = matchers.iter().map(matcher).collect();
        stat
    }

    fn roll(value: f64, min: f64, max: f64) -> StatRoll {
        StatRoll {
            value,
            min,
            max,
            option: None,
        }
    }

    #[test]
    fn a_stat_reads_as_increased_or_reduced_by_the_sign_of_its_roll() {
        let stat = stat(&[("#% increased", false, None), ("#% reduced", true, None)]);
        let text = |roll: StatRoll| translate(&stat, Some(&roll));
        assert_eq!(text(roll(10.0, 5.0, 15.0)), ("#% increased".into(), false));
        assert_eq!(text(roll(-10.0, -15.0, -5.0)), ("#% reduced".into(), true));
        // A range across zero is written the plain way, whatever the roll.
        assert_eq!(text(roll(-2.0, -5.0, 5.0)), ("#% increased".into(), false));
        assert_eq!(translate(&stat, None), ("#% increased".into(), false));
    }

    #[test]
    fn a_fixed_value_or_an_option_picks_its_own_line() {
        let stat = stat(&[
            ("# Charm Slots", false, None),
            ("One Charm Slot", false, Some(1.0)),
            ("Legacy of the Kind", false, Some(7.0)),
        ]);
        let text = |roll: StatRoll| translate(&stat, Some(&roll)).0;
        assert_eq!(text(roll(1.0, 1.0, 3.0)), "One Charm Slot");
        assert_eq!(text(roll(2.0, 1.0, 3.0)), "# Charm Slots");
        let kind = StatRoll {
            option: Some(7.0),
            ..roll(0.0, 0.0, 0.0)
        };
        assert_eq!(text(kind), "Legacy of the Kind");
        // An option of 0 is no option.
        let none = StatRoll {
            option: Some(0.0),
            ..roll(2.0, 1.0, 3.0)
        };
        assert_eq!(text(none), "# Charm Slots");
    }

    #[test]
    fn a_stat_without_a_line_for_the_roll_falls_back_to_its_ref() {
        let fixed_only = stat(&[("One Charm Slot", false, Some(1.0))]);
        assert_eq!(
            translate(&fixed_only, Some(&roll(2.0, 1.0, 3.0))),
            ("the stat".into(), false)
        );
        assert_eq!(translate(&fixed_only, None).0, "One Charm Slot");
    }

    #[test]
    fn sources_add_up_and_one_without_a_roll_counts_once() {
        let source = |contributes| StatSource {
            modifier: 0,
            stat: 0,
            contributes,
        };
        assert_eq!(stat_sources_total(&[]), Some(StatRoll::fixed(0.0)));
        assert_eq!(stat_sources_total(&[source(None)]), None);
        let total = stat_sources_total(&[source(Some(roll(5.0, 1.0, 9.0))), source(None)]);
        assert_eq!(total, Some(roll(6.0, 2.0, 10.0)));
    }
}
