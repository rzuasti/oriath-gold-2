// Ported from Kalandra renderer/src/web/price-check/filters/base-item-resistance.ts @ 32381f70 (AGPL-3.0).
//! The base-item preset of a magic item searches its total elemental resistance, not one element's.

use super::model::{FilterTag, HideReason, StatFilter};
use super::pseudo::filter_pseudo;
use super::stats::{Context, item_stats};
use crate::data::GameData;
use crate::item::{Item, Rarity};

const ELEMENTAL_TOTAL: &str = "#% total Elemental Resistance";
const CHAOS_TOTAL: &str = "#% total to Chaos Resistance";

/// The exact filters of a magic item with the total elemental resistance in place of a modifier of one element,
/// so the search compares it with bases of every element. The replaced filters move to the hidden ones.
pub fn total_resistance_of_base(
    filters: Vec<StatFilter>,
    item: &Item,
    data: &GameData,
    stat_range: u32,
) -> Vec<StatFilter> {
    if item.rarity != Some(Rarity::Magic) {
        return filters;
    }
    let mut ctx = Context::new(
        item,
        data,
        stat_range.min(2) as f64,
        item_stats(item).collect(),
    );
    filter_pseudo(&mut ctx);
    let find = |stat_ref| ctx.filters.iter().find(|f| f.view.stat_ref == stat_ref);
    let Some(total) = find(ELEMENTAL_TOTAL) else {
        return filters;
    };
    let adds_to = |total: Option<&StatFilter>, filter: &StatFilter| {
        total.is_some_and(|t| {
            t.view.sources.iter().any(|s| {
                item.source_stat(s)
                    .is_some_and(|stat| stat.stat.stat_ref == filter.view.stat_ref)
            })
        })
    };
    // The total leaves out the chaos part of a modifier of two resistances: that one keeps its own filter.
    let replaced = |filter: &StatFilter| {
        filter.view.tag == FilterTag::Explicit
            && adds_to(Some(total), filter)
            && !adds_to(find(CHAOS_TOTAL), filter)
    };
    if !filters.iter().any(replaced) {
        return filters;
    }
    let mut total = total.clone();
    total.search.enabled = filters
        .iter()
        .filter(|f| replaced(f))
        .any(|f| f.search.enabled);

    let (mut shown, mut hidden) = (Vec::new(), Vec::new());
    for mut filter in filters {
        if replaced(&filter) {
            if hidden.is_empty() {
                shown.push(total.clone());
            }
            filter.search.enabled = false;
            filter.view.hidden = Some(HideReason::ElementalResistance);
            hidden.push(filter);
        } else {
            shown.push(filter);
        }
    }
    shown.extend(hidden);
    shown
}

#[cfg(test)]
mod tests {
    // Ported from Kalandra renderer/specs/web/price-check/filters/base-item-resistance.test.ts @ 32381f70
    // (AGPL-3.0).
    use super::*;
    use crate::filters::model::PresetKind;
    use crate::filters::test_support::{DATA, parse, preset};
    use crate::trade::api::StatEntry;
    use crate::trade::query::{QueryRefs, TradeOptions, build_search};

    const TOTAL: &str = "#% total Elemental Resistance";
    const COLD: &str = "#% to Cold Resistance";
    const COLD_AND_CHAOS: &str = "#% to Cold and Chaos Resistances";
    const ENERGY_SHIELD: &str = "#% increased Energy Shield";
    const COLD_35: &str = "{ Suffix Modifier \"of the Polar Bear\" (Tier: 3) — Elemental, Cold, Resistance }\n+35(31-35)% to Cold Resistance";
    const COLD_45: &str = "{ Suffix Modifier \"of the Ice\" (Tier: 1) — Elemental, Cold, Resistance }\n+45(41-45)% to Cold Resistance";
    const HYBRID: &str = "{ Suffix Modifier \"of the Test\" (Tier: 1) — Elemental, Cold, Chaos, Resistance }\n+15(11-15)% to Cold and Chaos Resistances";
    const SAPPHIRE_RING: &str = "Item Class: Rings\nRarity: Magic\nSapphire Ring of the Polar Bear\n--------\nRequires: Level 60\n--------\nItem Level: 82\n--------\n{ Implicit Modifier — Elemental, Cold, Resistance }\n+25(20-30)% to Cold Resistance\n--------\n{ Suffix Modifier \"of the Polar Bear\" (Tier: 3) — Elemental, Cold, Resistance }\n+35(31-35)% to Cold Resistance\n";

    fn robe(suffix: &str, rarity: &str) -> String {
        format!(
            "Item Class: Body Armours\nRarity: {rarity}\n--------\nEnergy Shield: 312 (augmented)\n--------\nRequires: Level 65, 157 Int\n--------\nItem Level: 82\n--------\n{{ Prefix Modifier \"Incandescent\" (Tier: 1) — Energy Shield }}\n100(92-100)% increased Energy Shield\n{suffix}\n"
        )
    }

    fn magic_robe(suffix: &str) -> String {
        robe(suffix, "Magic\nIncandescent Vile Robe")
    }

    #[derive(Debug, PartialEq)]
    struct Row {
        stat_ref: String,
        tag: FilterTag,
        min: Option<f64>,
        on: bool,
        hidden: bool,
    }

    fn row(stat_ref: &str, tag: FilterTag, min: f64, on: bool, hidden: bool) -> Row {
        Row {
            stat_ref: stat_ref.into(),
            tag,
            min: Some(min),
            on,
            hidden,
        }
    }

    fn base_item(text: &str) -> (Vec<Row>, Vec<StatEntry>) {
        let item = parse(text);
        let preset = preset(&item, PresetKind::BaseItem);
        let rows = preset
            .stats
            .iter()
            .map(|f| Row {
                stat_ref: f.view.stat_ref.clone(),
                tag: f.view.tag,
                min: f.search.min,
                on: f.search.enabled,
                hidden: f.view.hidden.is_some(),
            })
            .collect();
        let refs = QueryRefs::new(&DATA).unwrap();
        let request = build_search(
            &preset.item,
            &preset.stats,
            &TradeOptions { collapse: false },
            &refs,
        )
        .unwrap();
        (rows, request.query.stats[0].filters.clone())
    }

    #[test]
    fn is_the_total_of_every_element_and_the_single_one_is_hidden() {
        assert_eq!(
            base_item(&magic_robe(COLD_35)).0,
            [
                row(ENERGY_SHIELD, FilterTag::Explicit, 98.0, true, false),
                row(TOTAL, FilterTag::Pseudo, 34.0, false, false),
                row(COLD, FilterTag::Explicit, 34.0, false, true),
            ]
        );
    }

    #[test]
    fn is_searched_by_its_total_alone_when_its_tier_turns_it_on() {
        let (_, searched) = base_item(&magic_robe(COLD_45));
        let searched: Vec<_> = searched
            .into_iter()
            .filter(|e| e.id != "explicit.stat_4015621042")
            .map(|e| (e.id, e.value.and_then(|v| v.min), e.disabled))
            .collect();
        assert_eq!(
            searched,
            [
                (
                    "pseudo.pseudo_total_elemental_resistance".to_string(),
                    Some(44.0),
                    Some(false)
                ),
                (
                    "explicit.stat_4220027924".to_string(),
                    Some(44.0),
                    Some(true)
                ),
            ]
        );
    }

    #[test]
    fn adds_the_resistance_of_the_base() {
        let (rows, _) = base_item(SAPPHIRE_RING);
        assert_eq!(
            rows.iter().find(|r| r.stat_ref == TOTAL).unwrap().min,
            Some(58.0)
        );
        assert!(rows.contains(&row(COLD, FilterTag::Implicit, 24.0, true, false)));
    }

    #[test]
    fn keeps_the_filter_of_a_modifier_with_chaos_resistance() {
        let (rows, _) = base_item(&magic_robe(HYBRID));
        let refs: Vec<_> = rows.iter().map(|r| r.stat_ref.as_str()).collect();
        assert_eq!(refs, [ENERGY_SHIELD, COLD_AND_CHAOS]);
    }

    #[test]
    fn stays_a_single_one_on_a_rare() {
        let (rows, _) = base_item(&robe(COLD_45, "Rare\nDoom Shell\nVile Robe"));
        assert!(rows.iter().all(|r| r.stat_ref != TOTAL));
        assert!(rows.iter().any(|r| r.stat_ref == COLD && r.on && !r.hidden));
    }
}
