// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/create-item-filters.ts (createTrialsFilters,
// ascendancyPointsByAreaLevel, areaLevelByAscendancyPoints) @ a025aebe (MIT).
//! Trial items (Djinn Barya, Inscribed Ultimatum): the ascendancy points their area level awards.

use super::model::{ItemFilters, Numeric, Toggle};
use crate::item::Item;
use crate::names::items::{DJINN_BARYA, INSCRIBED_ULTIMATUM};

/// The lowest area level that awards each number of points, from one point up.
fn levels(ref_name: &str) -> Option<&'static [u32]> {
    match ref_name {
        INSCRIBED_ULTIMATUM => Some(&[1, 60, 75]),
        DJINN_BARYA => Some(&[1, 45, 60, 75]),
        _ => None,
    }
}

/// The ascendancy points a trial of this area level awards; 0 for other items.
pub fn ascendancy_points(ref_name: &str, area_level: u32) -> u32 {
    let Some(levels) = levels(ref_name) else {
        return 0;
    };
    levels
        .iter()
        .filter(|level| area_level >= **level)
        .count()
        .max(1) as u32
}

/// The lowest area level that awards these points; 0 for other items.
pub fn area_level(ref_name: &str, points: u32) -> u32 {
    let Some(levels) = levels(ref_name) else {
        return 0;
    };
    let index = (points.max(1) as usize).min(levels.len()) - 1;
    levels[index]
}

/// Trials: their base, the points they award and their area level, and the ultimatum's hint (off).
pub fn trial_filters(item: &Item, mut filters: ItemFilters) -> ItemFilters {
    let ref_name = item.base.ref_name.as_str();
    if let Some(level) = item.area_level {
        filters.ascendancy_points = Some(Numeric::new(ascendancy_points(ref_name, level), true));
        filters.area_level = Some(Numeric::new(level, true));
    }
    if ref_name == INSCRIBED_ULTIMATUM
        && let Some(hint) = item.trials.as_ref().and_then(|t| t.ultimatum_hint)
    {
        filters.ultimatum_hint = Some(Toggle {
            value: hint,
            enabled: false,
        });
    }
    filters
}

#[cfg(test)]
mod tests {
    // Ported from Exiled Exchange 2 renderer/specs/web/price-check/filters/create-item-filters.test.ts
    // ("Ascendancy Points calcs") @ a025aebe (MIT).
    use super::*;
    use crate::filters::model::{Preset, PresetKind, Toggle};
    use crate::fixture_built::{INSCRIBED_ULTIMATUM, LOGBOOK};
    use crate::fixture_game::DJINN_BARYA;
    use crate::item::UltimatumHint;
    use crate::names::items;
    use crate::test_support::{DATA, OPTIONS, parse};
    use crate::trade::api::{Query, Range};
    use crate::trade::query::uses_exchange;

    #[test]
    fn points_follow_the_area_level() {
        let cases = [
            (items::INSCRIBED_ULTIMATUM, 1, 1),
            (items::INSCRIBED_ULTIMATUM, 23, 1),
            (items::INSCRIBED_ULTIMATUM, 34, 1),
            (items::INSCRIBED_ULTIMATUM, 42, 1),
            (items::INSCRIBED_ULTIMATUM, 48, 1),
            (items::INSCRIBED_ULTIMATUM, 55, 1),
            (items::INSCRIBED_ULTIMATUM, 70, 2),
            (items::INSCRIBED_ULTIMATUM, 78, 3),
            (items::INSCRIBED_ULTIMATUM, 80, 3),
            (items::INSCRIBED_ULTIMATUM, 100, 3),
            (items::DJINN_BARYA, 1, 1),
            (items::DJINN_BARYA, 23, 1),
            (items::DJINN_BARYA, 34, 1),
            (items::DJINN_BARYA, 42, 1),
            (items::DJINN_BARYA, 48, 2),
            (items::DJINN_BARYA, 55, 2),
            (items::DJINN_BARYA, 70, 3),
            (items::DJINN_BARYA, 78, 4),
            (items::DJINN_BARYA, 80, 4),
            (items::DJINN_BARYA, 100, 4),
        ];
        for (ref_name, level, points) in cases {
            assert_eq!(
                ascendancy_points(ref_name, level),
                points,
                "{ref_name} {level}"
            );
        }
    }

    #[test]
    fn the_area_level_follows_the_points() {
        let cases = [
            (items::INSCRIBED_ULTIMATUM, 0, 1),
            (items::INSCRIBED_ULTIMATUM, 1, 1),
            (items::INSCRIBED_ULTIMATUM, 2, 60),
            (items::INSCRIBED_ULTIMATUM, 3, 75),
            (items::INSCRIBED_ULTIMATUM, 4, 75),
            (items::INSCRIBED_ULTIMATUM, 5, 75),
            (items::DJINN_BARYA, 0, 1),
            (items::DJINN_BARYA, 1, 1),
            (items::DJINN_BARYA, 2, 45),
            (items::DJINN_BARYA, 3, 60),
            (items::DJINN_BARYA, 4, 75),
            (items::DJINN_BARYA, 5, 75),
        ];
        for (ref_name, points, level) in cases {
            assert_eq!(area_level(ref_name, points), level, "{ref_name} {points}");
        }
    }

    #[test]
    fn other_items_award_nothing() {
        assert_eq!(ascendancy_points("Chaos Orb", 80), 0);
        assert_eq!(area_level("Chaos Orb", 2), 0);
    }

    fn presets(text: &str) -> Vec<Preset> {
        crate::filters::presets(&parse(text), &DATA, &OPTIONS).presets
    }

    fn query(preset: &Preset) -> Query {
        crate::test_support::search(preset).query
    }

    #[test]
    fn a_trial_searches_the_area_levels_that_award_its_points() {
        let [preset] = presets(DJINN_BARYA.text).try_into().unwrap();
        assert_eq!(preset.kind, PresetKind::Exact);
        assert_eq!(preset.item.ascendancy_points, Some(Numeric::new(3, true)));
        assert_eq!(preset.item.area_level, Some(Numeric::new(74, true)));
        assert_eq!(preset.item.ultimatum_hint, None);
        assert_eq!(
            query(&preset).filters.misc_filters.filters.area_level,
            Some(Range {
                min: Some(60.0),
                max: Some(74.0)
            })
        );
    }

    #[test]
    fn a_magic_ultimatum_searches_its_points_and_offers_its_hint_off() {
        let [mut preset] = presets(INSCRIBED_ULTIMATUM).try_into().unwrap();
        assert_eq!(preset.kind, PresetKind::Exact);
        assert_eq!(preset.item.ascendancy_points, Some(Numeric::new(3, true)));
        assert_eq!(preset.item.area_level, Some(Numeric::new(80, true)));
        let hint = Toggle {
            value: UltimatumHint::Cowardly,
            enabled: false,
        };
        assert_eq!(preset.item.ultimatum_hint, Some(hint));
        let filters = query(&preset).filters;
        assert_eq!(filters.map_filters.filters.ultimatum_hint, None);
        assert_eq!(
            filters.misc_filters.filters.area_level,
            Some(Range {
                min: Some(75.0),
                max: Some(80.0)
            })
        );
        preset.item.ultimatum_hint = Some(Toggle {
            enabled: true,
            ..hint
        });
        let sent = query(&preset).filters.map_filters.filters.ultimatum_hint;
        assert_eq!(sent.map(|o| o.option), Some("Cowardly".to_string()));
    }

    #[test]
    fn a_logbook_goes_to_the_exchange_and_a_search_sends_its_area_level() {
        let item = parse(LOGBOOK);
        let presets = crate::filters::presets(&item, &DATA, &OPTIONS);
        let preset = presets.active();
        assert_eq!(preset.item.area_level, Some(Numeric::new(79, true)));
        assert!(uses_exchange(&item, &preset.stats));
        assert_eq!(
            query(preset).filters.misc_filters.filters.area_level,
            Some(Range::min(79.0))
        );
    }
}
