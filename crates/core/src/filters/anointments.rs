// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/pseudo/anointments.ts @ a025aebe (MIT).
//! Anointments: the oils an amulet's enchant names, and whether its filter is on.

use super::model::{Emotion, HideReason, StatFilter};
use super::stats::Calc;
use crate::item::{Item, ModifierType};

/// In the data's order: an `oils` string names them by index.
pub const EMOTIONS: [(Emotion, &str); 13] = [
    (Emotion::DilutedLiquidIre, "Diluted Liquid Ire"),
    (Emotion::DilutedLiquidGuilt, "Diluted Liquid Guilt"),
    (Emotion::DilutedLiquidGreed, "Diluted Liquid Greed"),
    (Emotion::LiquidParanoia, "Liquid Paranoia"),
    (Emotion::LiquidEnvy, "Liquid Envy"),
    (Emotion::LiquidDisgust, "Liquid Disgust"),
    (Emotion::LiquidDespair, "Liquid Despair"),
    (Emotion::ConcentratedLiquidFear, "Concentrated Liquid Fear"),
    (
        Emotion::ConcentratedLiquidSuffering,
        "Concentrated Liquid Suffering",
    ),
    (
        Emotion::ConcentratedLiquidIsolation,
        "Concentrated Liquid Isolation",
    ),
    (Emotion::PotentLiquidMelancholy, "Potent Liquid Melancholy"),
    (Emotion::PotentLiquidFerocity, "Potent Liquid Ferocity"),
    (Emotion::PotentLiquidContempt, "Potent Liquid Contempt"),
];

/// Anointments with one of these sell for their oils.
const HIGH_VALUE: [Emotion; 3] = [
    Emotion::ConcentratedLiquidIsolation,
    Emotion::PotentLiquidFerocity,
    Emotion::PotentLiquidContempt,
];

/// The oils of an enchant stat, from its matcher.
pub fn decode_oils(calc: &Calc, item: &Item) -> Option<[Emotion; 3]> {
    if calc.mod_type != ModifierType::Enchant {
        return None;
    }
    let source = item.source_stat(calc.sources.first()?)?;
    decode(source.matcher().oils.as_deref()?)
}

/// `"8,0,4"` to its three emotions; `None` if any index is not one.
pub fn decode(oils: &str) -> Option<[Emotion; 3]> {
    let mut decoded = oils
        .split(',')
        .map(|index| Some(EMOTIONS.get(index.trim().parse::<usize>().ok()?)?.0));
    let oils = [decoded.next()??, decoded.next()??, decoded.next()??];
    decoded.next().is_none().then_some(oils)
}

/// The anointment of an item currency can still change is hidden and off, unless its oils are worth it.
pub fn apply_rules(filters: &mut [StatFilter], item: &Item) {
    let Some(anointment) = filters.iter_mut().find(|f| f.view.oils.is_some()) else {
        return;
    };
    let valuable = anointment
        .view
        .oils
        .is_some_and(|oils| oils.iter().any(|oil| HIGH_VALUE.contains(oil)));
    if item.is_modifiable() && !valuable {
        anointment.view.hidden = Some(HideReason::Anointment);
        anointment.search.enabled = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{GameData, Namespace};

    #[test]
    fn oils_decode_by_index() {
        assert_eq!(
            decode("8,0,4"),
            Some([
                Emotion::ConcentratedLiquidSuffering,
                Emotion::DilutedLiquidIre,
                Emotion::LiquidEnvy
            ])
        );
        assert_eq!(decode("8,0,13"), None);
        assert_eq!(decode("8,0"), None);
        assert_eq!(decode("8,0,1,2"), None);
        assert_eq!(decode("a,0,1"), None);
    }

    #[test]
    fn every_anointment_in_the_data_decodes_and_every_emotion_is_an_item() {
        let data = GameData::embedded().unwrap();
        for (_, name) in EMOTIONS {
            assert!(
                !data.items_by_ref(Namespace::Item, name).is_empty(),
                "{name}"
            );
        }
        let entry = data.stat_entry_by_ref("Allocates #").unwrap();
        let oils: Vec<_> = entry
            .stats()
            .iter()
            .flat_map(|s| &s.matchers)
            .filter_map(|m| m.oils.as_deref())
            .collect();
        assert!(oils.len() > 900);
        for oil in oils {
            assert!(decode(oil).is_some(), "{oil}");
        }
    }
}

#[cfg(test)]
mod amulet_tests {
    // Ported from Kalandra renderer/specs/web/price-check/filters/pseudo/anointments.test.ts @ 32381f70
    // (AGPL-3.0), the cases on the data's index format.
    use super::*;
    use crate::filters::model::{PresetKind, StatFilter};
    use crate::filters::stats::item_stats;
    use crate::filters::test_support::{find, parse, preset};
    use crate::fixture_items::NEW_EXPLICIT_TYPE_DEFINITIONS;
    use crate::item::{Corruption, Item};

    fn amulet(enchant: &str) -> Item<'static> {
        parse(
            &NEW_EXPLICIT_TYPE_DEFINITIONS
                .text
                .replace("Allocates Cooked", enchant),
        )
    }

    fn anointment(item: &Item) -> StatFilter {
        find(&preset(item, PresetKind::Default).stats, "Allocates #").clone()
    }

    #[test]
    fn names_the_emotions_and_leaves_the_anointment_out() {
        let filter = anointment(&amulet("Allocates Cooked"));
        assert_eq!(
            filter.view.oils,
            Some([
                Emotion::ConcentratedLiquidSuffering,
                Emotion::DilutedLiquidIre,
                Emotion::LiquidEnvy
            ])
        );
        assert_eq!(filter.view.hidden, Some(HideReason::Anointment));
        assert!(!filter.search.enabled);
    }

    #[test]
    fn searches_an_anointment_with_a_high_value_emotion() {
        let filter = anointment(&amulet("Allocates Void"));
        assert_eq!(
            filter.view.oils,
            Some([
                Emotion::ConcentratedLiquidIsolation,
                Emotion::DilutedLiquidIre,
                Emotion::LiquidDisgust
            ])
        );
        assert_eq!(filter.view.hidden, None);
        assert!(filter.search.enabled);
    }

    #[test]
    fn searches_the_anointment_of_a_corrupted_amulet() {
        let mut item = amulet("Allocates Cooked");
        item.corrupted = Some(Corruption { twice: false });
        let filter = anointment(&item);
        assert_eq!(filter.view.hidden, None);
        assert!(filter.search.enabled);
    }

    #[test]
    fn names_the_emotions_of_an_enchant_only() {
        let item = amulet("Allocates Cooked");
        let mut enchant = item_stats(&item)
            .find(|c| c.mod_type == ModifierType::Enchant)
            .unwrap();
        assert!(decode_oils(&enchant, &item).is_some());
        enchant.mod_type = ModifierType::Explicit;
        assert_eq!(decode_oils(&enchant, &item), None);
    }
}
