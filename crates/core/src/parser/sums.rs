// Ported from Exiled Exchange 2 renderer/src/parser/modifiers.ts (sumStatsByModType) and
// renderer/src/parser/advanced-mod-desc.ts (applyIncr) @ a025aebe (MIT).
//! Each stat summed over the modifiers that share its type; explicit kinds count as one type.

use super::{ParseError, ParseState};
use crate::item::{
    Modifier, ModifierInfo, ModifierType, ParsedStat, StatRoll, StatSource, StatSum,
};

/// Stats that stay apart per text: each names a different passive.
const PER_TEXT: [&str; 2] = ["Allocates #", "Legacy of #"];

pub fn sum_stats(state: &mut ParseState) -> Result<(), ParseError> {
    state.item.stats = sum_by_type(&state.item.modifiers);
    Ok(())
}

pub(crate) fn sum_by_type<'d>(modifiers: &[Modifier<'d>]) -> Vec<StatSum<'d>> {
    let mut sums: Vec<StatSum<'d>> = Vec::new();
    for modifier in modifiers {
        let mod_type = modifier.info.mod_type;
        for stat in &modifier.stats {
            let same = |other: &ParsedStat| {
                other.stat.stat_ref == stat.stat.stat_ref
                    && (!PER_TEXT.contains(&stat.stat.stat_ref.as_str())
                        || other.matcher().string == stat.matcher().string)
            };
            let summed = sums.iter().any(|sum| {
                grouped(sum.mod_type, mod_type)
                    && sum
                        .sources
                        .iter()
                        .any(|source| same(&modifiers[source.modifier].stats[source.stat]))
            });
            if summed {
                continue;
            }

            let mut fractured = false;
            let mut sources = Vec::new();
            for (index, other) in modifiers.iter().enumerate() {
                if !grouped(other.info.mod_type, mod_type) {
                    continue;
                }
                let Some(position) = other.stats.iter().position(same) else {
                    continue;
                };
                fractured |= other.info.mod_type == ModifierType::Fractured;
                sources.push(StatSource {
                    modifier: index,
                    stat: position,
                    contributes: contribution(&other.info, &other.stats[position]),
                });
            }
            sums.push(StatSum {
                stat: stat.stat.clone(),
                mod_type: if fractured {
                    ModifierType::Fractured
                } else {
                    mod_type
                },
                sources,
            });
        }
    }
    sums
}

fn grouped(a: ModifierType, b: ModifierType) -> bool {
    a == b || (a.is_explicit() && b.is_explicit())
}

/// The stat's roll, raised by the modifier's roll increase unless unscalable.
fn contribution(info: &ModifierInfo, stat: &ParsedStat) -> Option<StatRoll> {
    let roll = stat.roll?;
    match info
        .roll_incr
        .filter(|incr| *incr != 0.0 && !roll.unscalable)
    {
        Some(incr) => {
            let decimals = if roll.dp { 2 } else { 0 };
            Some(StatRoll {
                value: increase(roll.value, incr, decimals),
                min: increase(roll.min, incr, decimals),
                max: increase(roll.max, incr, decimals),
                // Upstream drops the option with the increase.
                option: None,
            })
        }
        None => Some(StatRoll {
            value: roll.value,
            min: roll.min,
            max: roll.max,
            option: roll.option,
        }),
    }
}

/// `value` raised by `percent`, truncated to `decimals`.
fn increase(value: f64, percent: f64, decimals: i32) -> f64 {
    let raised = value + value * percent / 100.0;
    let scale = 10f64.powi(decimals);
    ((raised + f64::EPSILON) * scale).trunc() / scale
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;
    use crate::item::Rarity;
    use crate::parser::parse;

    fn sums(text: &str) -> Vec<(String, ModifierType, Vec<f64>)> {
        let data = GameData::embedded().unwrap();
        let item = parse(text, &data, None).unwrap();
        assert_eq!(item.unknown_modifiers, []);
        item.stats
            .iter()
            .map(|sum| {
                let values = sum
                    .sources
                    .iter()
                    .map(|source| source.contributes.unwrap().value)
                    .collect();
                (sum.stat.stat_ref.clone(), sum.mod_type, values)
            })
            .collect()
    }

    const HEADER: &str = "Item Class: Belts\nRarity: Rare\nGale Snare\nHeavy Belt\n--------\nItem Level: 80\n--------\n";

    #[test]
    fn explicit_kinds_sum_together() {
        let text = format!(
            "{HEADER}{{ Implicit Modifier }}\n+20 to Strength\n--------\n\
             {{ Prefix Modifier \"A\" }}\n+10 to Strength\n\
             {{ Fractured Suffix Modifier \"B\" }}\n+5 to Strength\n"
        );
        assert_eq!(
            sums(&text),
            [
                (
                    "# to Strength".to_owned(),
                    ModifierType::Implicit,
                    vec![20.0]
                ),
                (
                    "# to Strength".to_owned(),
                    ModifierType::Fractured,
                    vec![10.0, 5.0]
                ),
            ]
        );
    }

    #[test]
    fn roll_increase_raises_contributions() {
        let text = format!("{HEADER}{{ Implicit Modifier — 20% Increased }}\n+21 to Strength\n");
        assert_eq!(sums(&text)[0].2, [25.0]);
        let decimals = increase(4.95, 20.0, 2);
        assert_eq!(decimals, 5.94);
    }

    #[test]
    fn allocations_stay_apart() {
        let data = GameData::embedded().unwrap();
        let text = "Item Class: Jewels\nRarity: Rare\nX\nTime-Lost Diamond\n--------\nItem Level: 80\n--------\n\
                    { Prefix Modifier }\nAllocates Heavy Buffer\n{ Prefix Modifier }\nAllocates Heavy Buffer\n\
                    { Suffix Modifier }\nAllocates Dreamcatcher\n";
        let item = parse(text, &data, None).unwrap();
        assert_eq!(item.rarity, Some(Rarity::Rare));
        let allocations: Vec<_> = item
            .stats
            .iter()
            .filter(|sum| sum.stat.stat_ref == "Allocates #")
            .map(|sum| sum.sources.len())
            .collect();
        assert_eq!(allocations, [2, 1]);
    }
}
