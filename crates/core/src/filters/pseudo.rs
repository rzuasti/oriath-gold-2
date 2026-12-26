// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/pseudo/index.ts @ a025aebe (MIT), with the
// Vaal Beacons tablet line of Kalandra renderer/src/web/price-check/filters/pseudo/index.ts @ 32381f70 (AGPL-3.0).
//! Pseudo totals: resistances, attributes, life, mana, energy shield, movement speed and tablet uses.

use super::model::{HideReason, StatFilter};
use super::roll::{RangeRule, ranged};
use super::stats::{Calc, Context, stat_filter};
use crate::data::{Better, Decimals};
use crate::item::{Item, ModifierType, StatRoll, StatSource};

/// A resistance stat and what it adds to.
struct Resistance {
    stat: &'static str,
    fire: bool,
    cold: bool,
    lightning: bool,
    chaos: bool,
}

const fn res(stat: &'static str, [fire, cold, lightning, chaos]: [bool; 4]) -> Resistance {
    Resistance {
        stat,
        fire,
        cold,
        lightning,
        chaos,
    }
}

const RESISTANCES: [Resistance; 12] = [
    res("#% to All Resistances", [true, true, true, true]),
    res("#% to all Elemental Resistances", [true, true, true, false]),
    res("#% to Fire Resistance", [true, false, false, false]),
    res("#% to Cold Resistance", [false, true, false, false]),
    res("#% to Lightning Resistance", [false, false, true, false]),
    res(
        "#% to Fire and Lightning Resistances",
        [true, false, true, false],
    ),
    res(
        "#% to Fire and Cold Resistances",
        [true, true, false, false],
    ),
    res(
        "#% to Cold and Lightning Resistances",
        [false, true, true, false],
    ),
    res("#% to Chaos Resistance", [false, false, false, true]),
    res(
        "#% to Fire and Chaos Resistances",
        [true, false, false, true],
    ),
    res(
        "#% to Cold and Chaos Resistances",
        [false, true, false, true],
    ),
    res(
        "#% to Lightning and Chaos Resistances",
        [false, false, true, true],
    ),
];

impl Resistance {
    fn elements(&self) -> u32 {
        [self.fire, self.cold, self.lightning]
            .iter()
            .filter(|e| **e)
            .count() as u32
    }
}

/// An attribute stat: strength, dexterity, intelligence.
const ATTRIBUTES: [(&str, [bool; 3]); 7] = [
    ("# to all Attributes", [true, true, true]),
    ("# to Strength", [true, false, false]),
    ("# to Dexterity", [false, true, false]),
    ("# to Intelligence", [false, false, true]),
    ("# to Strength and Intelligence", [true, false, true]),
    ("# to Strength and Dexterity", [true, true, false]),
    ("# to Dexterity and Intelligence", [false, true, true]),
];

const TABLET_USES: [&str; 8] = [
    "Adds Irradiated to a Map \n# use remaining",
    "Adds Ritual Altars to a Map \n# use remaining",
    "Adds a Kalguuran Expedition to a Map \n# use remaining",
    "Adds a Mirror of Delirium to a Map \n# use remaining",
    "Adds an Otherworldy Breach to a Map \n# use remaining",
    "Empowers the Map Boss of a Map \n# use remaining",
    "Adds Abysses to a Map \n# use remaining",
    "Adds Vaal Beacons to a Map \n# use remaining",
];

/// Rules that share a post-step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    AllResistances,
    SingleResistance,
    AllAttributes,
    SingleAttribute,
}

/// A source stat of a pseudo total: its ref, multiplier, and whether the total needs it.
#[derive(Debug, Clone, Copy)]
struct Part {
    stat: &'static str,
    multiplier: f64,
    required: bool,
}

struct Rule {
    pseudo: &'static str,
    group: Option<Group>,
    enabled: bool,
    parts: Vec<Part>,
    tweak: Option<fn(&mut StatFilter, &Item)>,
}

fn part(stat: &'static str) -> Part {
    Part {
        stat,
        multiplier: 1.0,
        required: false,
    }
}

fn rules() -> Vec<Rule> {
    let elemental = || RESISTANCES.iter().filter(|r| r.elements() > 0);
    let element = |pick: fn(&Resistance) -> bool| {
        RESISTANCES
            .iter()
            .filter(move |r| pick(r))
            .map(|r| part(r.stat))
            .collect()
    };
    let attribute = |index: usize, multiplier: f64| {
        ATTRIBUTES
            .iter()
            .filter(move |(_, has)| has[index])
            .map(move |(stat, _)| Part {
                multiplier,
                ..part(stat)
            })
    };
    let rule = |pseudo, group, enabled, parts| Rule {
        pseudo,
        group,
        enabled,
        parts,
        tweak: None,
    };
    let required = |stat| Part {
        required: true,
        ..part(stat)
    };
    vec![
        Rule {
            tweak: Some(|f, _| f.view.hidden = Some(HideReason::TotalAllResistances)),
            ..rule(
                "#% total to all Elemental Resistances",
                Some(Group::AllResistances),
                false,
                elemental().map(|r| part(r.stat)).collect(),
            )
        },
        rule(
            "#% total Elemental Resistance",
            None,
            true,
            elemental()
                .map(|r| Part {
                    multiplier: r.elements().into(),
                    ..part(r.stat)
                })
                .collect(),
        ),
        rule(
            "#% total to Fire Resistance",
            Some(Group::SingleResistance),
            false,
            element(|r| r.fire),
        ),
        rule(
            "#% total to Cold Resistance",
            Some(Group::SingleResistance),
            false,
            element(|r| r.cold),
        ),
        rule(
            "#% total to Lightning Resistance",
            Some(Group::SingleResistance),
            false,
            element(|r| r.lightning),
        ),
        Rule {
            tweak: Some(chaos_resistance),
            ..rule(
                "#% total to Chaos Resistance",
                None,
                false,
                element(|r| r.chaos),
            )
        },
        rule(
            "+# total to all Attributes",
            Some(Group::AllAttributes),
            false,
            vec![part("# to all Attributes")],
        ),
        rule(
            "+# total to Strength",
            Some(Group::SingleAttribute),
            false,
            attribute(0, 1.0).collect(),
        ),
        rule(
            "+# total to Dexterity",
            Some(Group::SingleAttribute),
            false,
            attribute(1, 1.0).collect(),
        ),
        rule(
            "+# total to Intelligence",
            Some(Group::SingleAttribute),
            false,
            attribute(2, 1.0).collect(),
        ),
        rule(
            "+# total maximum Life",
            None,
            true,
            std::iter::once(required("# to maximum Life"))
                .chain(attribute(0, 2.0))
                .collect(),
        ),
        rule(
            "+# total maximum Mana",
            None,
            false,
            std::iter::once(required("# to maximum Mana"))
                .chain(attribute(2, 2.0))
                .collect(),
        ),
        rule(
            "#% total increased maximum Energy Shield",
            None,
            false,
            vec![part("#% increased maximum Energy Shield")],
        ),
        rule(
            "+# total maximum Energy Shield",
            None,
            false,
            vec![part("# to maximum Energy Shield")],
        ),
        Rule {
            tweak: Some(movement_speed),
            ..rule(
                "#% increased Movement Speed",
                None,
                false,
                vec![part("#% increased Movement Speed")],
            )
        },
        rule(
            "# uses remaining",
            None,
            true,
            TABLET_USES.iter().map(|s| part(s)).collect(),
        ),
    ]
}

/// Chaos resistance from a rune alone is hidden; otherwise on.
fn chaos_resistance(filter: &mut StatFilter, item: &Item) {
    let only_rune = match filter.view.sources.as_slice() {
        [only] => item
            .source_modifier(only)
            .is_some_and(|m| m.info.mod_type == ModifierType::Rune),
        _ => false,
    };
    if only_rune {
        filter.view.hidden = Some(HideReason::CraftedChaos);
    } else {
        filter.search.enabled = true;
    }
}

/// Movement speed is on unless a single implicit gives it.
fn movement_speed(filter: &mut StatFilter, item: &Item) {
    let only_implicit = match filter.view.sources.as_slice() {
        [only] => item
            .source_modifier(only)
            .is_some_and(|m| m.info.mod_type == ModifierType::Implicit),
        _ => false,
    };
    if !only_implicit {
        filter.search.enabled = true;
    }
}

/// Adds the pseudo totals and takes their source stats from the context.
pub fn filter_pseudo(ctx: &mut Context) {
    let rules = rules();
    // Built here and appended at the end: the post-steps drop some.
    let mut built: Vec<(Option<Group>, StatFilter)> = Vec::new();
    for rule in &rules {
        let sources = rule_sources(rule, &ctx.stats);
        if sources.is_empty() {
            continue;
        }
        let missing = rule.parts.iter().filter(|p| p.required).any(|p| {
            !sources.iter().any(|s| {
                ctx.item
                    .source_stat(s)
                    .is_some_and(|stat| stat.stat.stat_ref == p.stat)
            })
        });
        if missing {
            continue;
        }
        let Some(pseudo) = ctx.data.pseudo_stat(rule.pseudo) else {
            tracing::warn!(stat = rule.pseudo, "pseudo stat missing from the data");
            continue;
        };
        let calc = Calc {
            stat: pseudo,
            mod_type: ModifierType::Pseudo,
            sources,
        };
        let mut filter = stat_filter(&calc, ctx.range, ctx.item, rule.enabled);
        filter.search.enabled = rule.enabled;
        if let Some(tweak) = rule.tweak {
            tweak(&mut filter, ctx.item);
        }
        built.push((rule.group, filter));
    }

    ctx.consume(|stat_ref| {
        rules
            .iter()
            .any(|rule| rule.parts.iter().any(|p| p.stat == stat_ref))
    });

    single_resistances(&mut built);
    attributes(&mut built);
    all_resistances(&mut built, ctx);
    ctx.filters
        .extend(built.into_iter().map(|(_, filter)| filter));
}

/// The sources of a rule's stats, scaled by their multipliers. Sources without a roll are left out.
fn rule_sources(rule: &Rule, stats: &[Calc]) -> Vec<StatSource> {
    stats
        .iter()
        .filter_map(|calc| {
            let part = rule.parts.iter().find(|p| p.stat == calc.stat.stat_ref)?;
            Some(calc.sources.iter().filter_map(move |source| {
                let c = source.contributes?;
                Some(StatSource {
                    contributes: Some(StatRoll {
                        value: c.value * part.multiplier,
                        min: c.min * part.multiplier,
                        max: c.max * part.multiplier,
                        option: None,
                    }),
                    ..*source
                })
            }))
        })
        .flatten()
        .collect()
}

fn value(filter: &StatFilter) -> f64 {
    filter.view.roll.map_or(0.0, |r| r.value)
}

/// Indexes of a group's filters, highest total first.
fn group_by_value(built: &[(Option<Group>, StatFilter)], group: Group) -> Vec<usize> {
    let mut indexes: Vec<usize> = (0..built.len())
        .filter(|&i| built[i].0 == Some(group))
        .collect();
    indexes.sort_by(|&a, &b| value(&built[b].1).total_cmp(&value(&built[a].1)));
    indexes
}

fn remove(built: &mut Vec<(Option<Group>, StatFilter)>, mut indexes: Vec<usize>) {
    indexes.sort_unstable();
    for index in indexes.into_iter().rev() {
        built.remove(index);
    }
}

/// Keeps only the highest single-element total, hidden; none on a tie.
fn single_resistances(built: &mut Vec<(Option<Group>, StatFilter)>) {
    let mut res = group_by_value(built, Group::SingleResistance);
    if res.is_empty() {
        return;
    }
    let tie = res.len() > 1 && value(&built[res[0]].1) == value(&built[res[1]].1);
    if !tie {
        let top = res.remove(0);
        built[top].1.view.hidden = Some(HideReason::ElementalResistance);
    }
    remove(built, res);
}

/// Three equal attributes with a to-all total keep the total; otherwise the singles, the smallest hidden when
/// far below the largest.
fn attributes(built: &mut Vec<(Option<Group>, StatFilter)>) {
    let attrs = group_by_value(built, Group::SingleAttribute);
    if attrs.len() != 3 {
        return;
    }
    let all = group_by_value(built, Group::AllAttributes);
    let values: Vec<f64> = attrs.iter().map(|&i| value(&built[i].1)).collect();
    if !all.is_empty() && values.iter().all(|v| *v == values[0]) {
        remove(built, attrs);
        return;
    }
    if values[0] > 0.0 && values[2] / values[0] < 0.3 {
        if values[1] == values[2] {
            built[attrs[1]].1.view.hidden = Some(HideReason::AttributeSameSecondAndThird);
            built[attrs[2]].1.view.hidden = Some(HideReason::AttributeSameSecondAndThird);
        } else {
            built[attrs[2]].1.view.hidden = Some(HideReason::AttributeSmallestTotal);
        }
    }
    remove(built, all);
}

/// The resistance to all elements: all-element stats plus the weakest single element. Dropped when 0.
fn all_resistances(built: &mut Vec<(Option<Group>, StatFilter)>, ctx: &Context) {
    let Some(index) = built
        .iter()
        .position(|(g, _)| *g == Some(Group::AllResistances))
    else {
        return;
    };
    let zero = StatRoll {
        value: 0.0,
        min: 0.0,
        max: 0.0,
        option: None,
    };
    let add = |total: &mut StatRoll, c: StatRoll| {
        total.value += c.value;
        total.min += c.min;
        total.max += c.max;
    };
    let (mut all, mut elements) = (zero, [zero; 3]);
    for source in &built[index].1.view.sources {
        let (Some(stat), Some(c)) = (ctx.item.source_stat(source), source.contributes) else {
            continue;
        };
        let Some(info) = RESISTANCES.iter().find(|r| r.stat == stat.stat.stat_ref) else {
            continue;
        };
        if info.elements() == 3 {
            add(&mut all, c);
        } else {
            for (element, has) in elements
                .iter_mut()
                .zip([info.fire, info.cold, info.lightning])
            {
                if has {
                    add(element, c);
                }
            }
        }
    }
    let mut weakest = 0;
    for i in 1..3 {
        if elements[i].value < elements[weakest].value {
            weakest = i;
        }
    }
    let mut total = all;
    add(&mut total, elements[weakest]);
    if total.value == 0.0 {
        built.remove(index);
        return;
    }
    let ranged = ranged(
        &total,
        RangeRule {
            better: Better::Positive,
            dp: Decimals::None,
            percent: ctx.range,
            delta: false,
            bounds: false,
        },
    );
    let filter = &mut built[index].1;
    filter.search.min = ranged.min;
    filter.search.max = None;
    filter.view.roll = Some(ranged.roll);
}

#[cfg(test)]
mod tests {
    // Ported from Exiled Exchange 2 renderer/specs/web/price-check/filters/pseudo/index.test.ts @ a025aebe (MIT),
    // and the tablet case of Kalandra renderer/specs/web/price-check/filters/pseudo/index.test.ts
    // @ 32381f70 (AGPL-3.0).
    use super::*;
    use crate::filters::stats::item_stats;
    use crate::filters::test_support::{DATA, add_stat, item};

    const FIRE_RES: &str = "#% to Fire Resistance";
    const COLD_RES: &str = "#% to Cold Resistance";
    const MOVEMENT_SPEED: &str = "#% increased Movement Speed";
    const STRENGTH: &str = "# to Strength";
    const MAX_LIFE: &str = "# to maximum Life";
    const BREACH_TABLET: &str = "Adds an Otherworldy Breach to a Map \n# use remaining";

    /// Pseudo filters of an item with these stats, each one modifier rolled exactly `value`; and the stats left.
    fn pseudo(stats: &[(&str, f64, ModifierType)]) -> (Vec<StatFilter>, usize) {
        let mut item = item();
        for (stat, value, mod_type) in stats {
            add_stat(&mut item, stat, (*value, *value, *value), *mod_type, None);
        }
        let mut ctx = Context::new(&item, &DATA, 0.0, item_stats(&item).collect());
        filter_pseudo(&mut ctx);
        (ctx.filters, ctx.stats.len())
    }

    fn explicit(stat: &str) -> (&str, f64, ModifierType) {
        (stat, 25.0, ModifierType::Explicit)
    }

    fn get<'f>(filters: &'f [StatFilter], stat_ref: &str) -> &'f StatFilter {
        filters
            .iter()
            .find(|f| f.view.stat_ref == stat_ref)
            .unwrap_or_else(|| panic!("no {stat_ref}"))
    }

    #[test]
    fn nothing_without_stats() {
        let (filters, left) = pseudo(&[]);
        assert!(filters.is_empty());
        assert_eq!(left, 0);
    }

    #[test]
    fn a_resistance_adds_its_totals() {
        let (filters, left) = pseudo(&[explicit(FIRE_RES)]);
        assert_eq!((filters.len(), left), (2, 0));
        let total = get(&filters, "#% total Elemental Resistance");
        let fire = get(&filters, "#% total to Fire Resistance");
        assert!(total.search.enabled && !fire.search.enabled);
        assert_eq!(total.view.roll.unwrap().value, 25.0);
        assert_eq!(fire.view.roll.unwrap().value, 25.0);
    }

    #[test]
    fn two_stats_add_two_kinds_of_totals() {
        let (filters, left) = pseudo(&[explicit(FIRE_RES), explicit(MOVEMENT_SPEED)]);
        assert_eq!((filters.len(), left), (3, 0));
        get(&filters, "#% total Elemental Resistance");
        get(&filters, "#% total to Fire Resistance");
        get(&filters, MOVEMENT_SPEED);
    }

    #[test]
    fn the_same_stat_twice_is_summed() {
        let mut item = item();
        add_stat(
            &mut item,
            FIRE_RES,
            (25.0, 25.0, 25.0),
            ModifierType::Explicit,
            None,
        );
        add_stat(
            &mut item,
            FIRE_RES,
            (25.0, 25.0, 25.0),
            ModifierType::Implicit,
            None,
        );
        let mut ctx = Context::new(&item, &DATA, 0.0, item_stats(&item).collect());
        filter_pseudo(&mut ctx);
        assert_eq!((ctx.filters.len(), ctx.stats.len()), (2, 0));
        for stat_ref in [
            "#% total Elemental Resistance",
            "#% total to Fire Resistance",
        ] {
            let filter = get(&ctx.filters, stat_ref);
            assert_eq!(filter.view.sources.len(), 2);
            assert_eq!(filter.view.roll.unwrap().value, 50.0);
        }
    }

    #[test]
    fn related_stats_join() {
        let (filters, left) = pseudo(&[explicit(MAX_LIFE), explicit(STRENGTH)]);
        assert_eq!((filters.len(), left), (2, 0));
        let life = get(&filters, "+# total maximum Life");
        assert_eq!(life.view.sources.len(), 2);
        assert_eq!(life.view.roll.unwrap().value, 75.0);
        let strength = get(&filters, "+# total to Strength");
        assert_eq!(strength.view.sources.len(), 1);
        assert_eq!(strength.view.roll.unwrap().value, 25.0);
    }

    #[test]
    fn only_the_highest_single_resistance_stays() {
        let (filters, left) =
            pseudo(&[explicit(FIRE_RES), (COLD_RES, 50.0, ModifierType::Explicit)]);
        assert_eq!((filters.len(), left), (2, 0));
        let total = get(&filters, "#% total Elemental Resistance");
        let cold = get(&filters, "#% total to Cold Resistance");
        assert!(total.search.enabled && !cold.search.enabled);
        assert_eq!(total.view.roll.unwrap().value, 75.0);
        assert_eq!(cold.view.roll.unwrap().value, 50.0);
    }

    #[test]
    fn tablets_total_their_uses() {
        let (filters, left) = pseudo(&[(BREACH_TABLET, 8.0, ModifierType::Implicit)]);
        assert_eq!((filters.len(), left), (1, 0));
        let uses = get(&filters, "# uses remaining");
        assert!(uses.search.enabled);
        assert_eq!(uses.view.roll.unwrap().value, 8.0);
    }

    #[test]
    fn every_tablet_stat_with_uses_counts() {
        let mut refs: Vec<&str> = Vec::new();
        for line in crate::data::STATS.lines() {
            if let Some(start) = line.find("\"ref\": \"") {
                let rest = &line[start + 8..];
                let stat_ref = &rest[..rest.find('"').unwrap()];
                if stat_ref.ends_with("\\n# use remaining") {
                    refs.push(stat_ref);
                }
            }
        }
        assert!(!refs.is_empty());
        for stat_ref in refs {
            let stat_ref = stat_ref.replace("\\n", "\n");
            let (filters, _) = pseudo(&[(&stat_ref, 5.0, ModifierType::Implicit)]);
            let uses = filters
                .iter()
                .find(|f| f.view.stat_ref == "# uses remaining");
            assert_eq!(
                uses.and_then(|f| f.view.roll).map(|r| r.value),
                Some(5.0),
                "{stat_ref}"
            );
        }
    }

    #[test]
    fn every_ref_is_in_the_data() {
        for rule in rules() {
            assert!(DATA.pseudo_stat(rule.pseudo).is_some(), "{}", rule.pseudo);
            for part in rule.parts {
                assert!(DATA.stat_entry_by_ref(part.stat).is_some(), "{}", part.stat);
            }
        }
    }
}
