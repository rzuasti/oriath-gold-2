// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (parseTrials, parseAreaLevel, parseAreaLevelNested,
// parseLogbookArea) @ a025aebe (MIT).
//! Trial items (Djinn Barya, Inscribed Ultimatum) and Expedition Logbooks.

use super::modifiers::mod_type;
use super::stats::{self, Context};
use super::{Outcome, ParseState, labels};
use crate::item::{Modifier, ModifierInfo, Trials, UltimatumHint};

const DJINN_BARYA: &str = "Djinn Barya";
const INSCRIBED_ULTIMATUM: &str = "Inscribed Ultimatum";
const EXPEDITION_LOGBOOK: &str = "Expedition Logbook";

pub fn trials(section: &[&str], state: &mut ParseState) -> Outcome {
    let ref_name = state.item.base.ref_name.as_str();
    if ref_name != DJINN_BARYA && ref_name != INSCRIBED_ULTIMATUM {
        return Outcome::NotApplicable;
    }
    let ultimatum = ref_name == INSCRIBED_ULTIMATUM;
    read_area_level(section, state);
    if state.item.area_level.is_none_or(|level| level == 0) {
        return Outcome::Skipped;
    }
    let mut trials = Trials::default();
    for line in section {
        if let Some(count) = line.strip_prefix(labels::TRIAL_COUNT) {
            trials.number_of_trials = count.trim().parse().ok();
        } else if ultimatum {
            for (label, hint) in [
                (labels::ULTIMATUM_VICTORIOUS, UltimatumHint::Victorious),
                (labels::ULTIMATUM_COWARDLY, UltimatumHint::Cowardly),
                (labels::ULTIMATUM_DEADLY, UltimatumHint::Deadly),
            ] {
                if line.starts_with(label) {
                    trials.ultimatum_hint = Some(hint);
                    break;
                }
            }
        }
    }
    state.item.trials = Some(trials);
    Outcome::Parsed
}

/// A logbook's area level.
pub fn area_level(section: &[&str], state: &mut ParseState) -> Outcome {
    if state.item.base.ref_name != EXPEDITION_LOGBOOK {
        return Outcome::NotApplicable;
    }
    read_area_level(section, state);
    match state.item.area_level {
        Some(level) if level > 0 => Outcome::Parsed,
        _ => Outcome::Skipped,
    }
}

fn read_area_level(section: &[&str], state: &mut ParseState) {
    if let Some(level) = section
        .iter()
        .find_map(|line| line.strip_prefix(labels::AREA_LEVEL))
    {
        state.item.area_level = level.trim().parse().ok();
    }
}

/// One logbook area: its name, its faction, then its modifiers, one stat per line.
pub fn logbook_area(section: &[&str], state: &mut ParseState) -> Outcome {
    if state.item.base.ref_name != EXPEDITION_LOGBOOK {
        return Outcome::NotApplicable;
    }
    // The faction line marks an area section.
    if section.len() < 3 || state.data.stat_by_match(section[1]).is_none() {
        return Outcome::Skipped;
    }
    let (mod_type, lines) = mod_type(&section[2..]);
    let context = Context {
        category: None,
        rarity: None,
        ref_name: "",
    };
    let area: Vec<Modifier> = lines
        .iter()
        .filter_map(|line| {
            stats::parse_stat(line, false, mod_type, context, state.data, state.trade)
        })
        .map(|stat| Modifier {
            info: ModifierInfo::new(mod_type),
            stats: vec![stat],
        })
        .collect();
    if !area.is_empty() {
        state.item.logbook_areas.push(area);
    }
    Outcome::Parsed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{BaseType, GameData};
    use std::borrow::Cow;

    fn state_for(ref_name: &str) -> ParseState<'static> {
        static DATA: std::sync::LazyLock<GameData> =
            std::sync::LazyLock::new(|| GameData::from_ndjson("", "").unwrap());
        let mut state = ParseState::new(&DATA);
        state.item.base = Cow::Owned(BaseType {
            ref_name: ref_name.to_owned(),
            ..BaseType::NONE
        });
        state
    }

    // From EE2 specs/Parser/sectionUnit.test.ts ("parseTrials": Djinn Barya).
    #[test]
    fn djinn_barya() {
        for (lines, area, count) in [
            (["Area Level: 25", "Number of Trials: 1"], 25, 1),
            (["Area Level: 58", "Number of Trials: 2"], 58, 2),
            (["Area Level: 70", "Number of Trials: 3"], 70, 3),
            (["Area Level: 80", "Number of Trials: 4"], 80, 4),
        ] {
            let mut state = state_for(DJINN_BARYA);
            assert_eq!(trials(&lines, &mut state), Outcome::Parsed);
            assert_eq!(state.item.area_level, Some(area));
            assert_eq!(state.item.trials.unwrap().number_of_trials, Some(count));
        }
    }

    // From EE2 specs/Parser/sectionUnit.test.ts ("parseTrials": Inscribed Ultimatum).
    #[test]
    fn inscribed_ultimatum() {
        let cases: [(&[&str], u32, u32, Option<UltimatumHint>); 6] = [
            (&["Area Level: 27", "Number of Trials: 1"], 27, 1, None),
            (&["Area Level: 56", "Number of Trials: 2"], 56, 2, None),
            (&["Area Level: 69", "Number of Trials: 3"], 69, 3, None),
            (
                &["Area Level: 75", "Number of Trials: 4", "Victorious"],
                75,
                4,
                Some(UltimatumHint::Victorious),
            ),
            (
                &["Area Level: 76", "Number of Trials: 4", "Cowardly"],
                76,
                4,
                Some(UltimatumHint::Cowardly),
            ),
            (
                &["Area Level: 79", "Number of Trials: 4", "Deadly"],
                79,
                4,
                Some(UltimatumHint::Deadly),
            ),
        ];
        for (lines, area, count, hint) in cases {
            let mut state = state_for(INSCRIBED_ULTIMATUM);
            assert_eq!(trials(lines, &mut state), Outcome::Parsed);
            assert_eq!(state.item.area_level, Some(area));
            let trials = state.item.trials.unwrap();
            assert_eq!(trials.number_of_trials, Some(count));
            assert_eq!(trials.ultimatum_hint, hint);
        }
    }

    // From EE2 specs/Parser/sectionUnit.test.ts ("parseTrials": should skip non trial items).
    #[test]
    fn other_items_have_no_trials() {
        let cases: [(&str, &[&str]); 6] = [
            ("Divine Crown", &["Area Level: 27", "Number of Trials: 1"]),
            ("Withered Wand", &["Area Level: 56", "Number of Trials: 2"]),
            (
                "Uncut Support Gem (Level 5)",
                &["Area Level: 69", "Number of Trials: 3"],
            ),
            (
                "Ornate Belt",
                &["Area Level: 75", "Number of Trials: 4", "Victorious"],
            ),
            (
                "Rider Bow",
                &["Area Level: 76", "Number of Trials: 4", "Cowardly"],
            ),
            ("", &["Area Level: 79", "Number of Trials: 4", "Deadly"]),
        ];
        for (ref_name, lines) in cases {
            let mut state = state_for(ref_name);
            assert_eq!(trials(lines, &mut state), Outcome::NotApplicable);
            assert_eq!(state.item.area_level, None);
            assert_eq!(state.item.trials, None);
        }
    }

    /// Built by hand from the data's faction and stat strings; no logbook was copied from the game yet.
    const LOGBOOK: &str = "Item Class: Expedition Logbooks\nRarity: Magic\nExpedition Logbook\n--------\n\
                           Area Level: 79\n--------\nItem Level: 79\n--------\nKolorhak's Hold\n\
                           Knights of the Sun\n25% increased Expedition Explosive Radius\n--------\n\
                           Volcanic Island\nOrder of the Chalice\n20% increased Expedition Explosive Radius\n";

    #[test]
    fn logbook_areas_and_level() {
        let data = GameData::embedded().unwrap();
        let item = crate::parser::parse(LOGBOOK, &data, None).unwrap();
        assert_eq!(item.area_level, Some(79));
        let rolls: Vec<Vec<f64>> = item
            .logbook_areas
            .iter()
            .map(|area| {
                area.iter()
                    .map(|m| m.stats[0].roll.unwrap().value)
                    .collect()
            })
            .collect();
        assert_eq!(rolls, [[25.0], [20.0]]);
        assert!(item.modifiers.is_empty());
    }
}
