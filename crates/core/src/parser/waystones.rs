// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (parseWaystone) @ a025aebe (MIT), with the trade site's
// form of Kalandra renderer/src/parser/Parser.ts (parseWaystone) @ 32381f70 (AGPL-3.0).
//! A waystone's tier, from its record, and the properties section under the name plate.

use super::properties::leading_number;
use super::{Outcome, ParseState, labels};
use crate::item::WaystoneProps;

pub fn waystone(section: &[&str], state: &mut ParseState) -> Outcome {
    let tier = state.item.base.map.as_ref().and_then(|map| map.tier);
    let Some(tier) = tier.filter(|tier| *tier > 0) else {
        return Outcome::Skipped;
    };
    // The trade site's copy starts with the revives.
    if !section[0].starts_with(labels::WAYSTONE_MONSTER_LEVEL)
        && !section[0].starts_with(labels::WAYSTONE_REVIVES)
    {
        return Outcome::Skipped;
    }
    let mut props = WaystoneProps {
        tier: tier.into(),
        ..WaystoneProps::default()
    };
    for line in section {
        let fields: [(&str, &mut Option<u32>); 8] = [
            (labels::WAYSTONE_REVIVES, &mut props.revives),
            (labels::WAYSTONE_PACK_SIZE, &mut props.pack_size),
            (labels::WAYSTONE_MAGIC_MONSTERS, &mut props.magic_monsters),
            (labels::WAYSTONE_RARE_MONSTERS, &mut props.rare_monsters),
            (labels::WAYSTONE_DROP_CHANCE, &mut props.drop_chance),
            (labels::WAYSTONE_RARITY, &mut props.item_rarity),
            (labels::WAYSTONE_MONSTER_RARITY, &mut props.monster_rarity),
            (labels::WAYSTONE_EFFECTIVENESS, &mut props.effectiveness),
        ];
        if let Some((value, field)) = fields
            .into_iter()
            .find_map(|(label, field)| Some((line.strip_prefix(label)?, field)))
        {
            *field = leading_number(value);
        }
    }
    state.item.waystone = Some(props);
    Outcome::Parsed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{BaseType, GameData, MapInfo};
    use crate::fixture_items::*;
    use crate::parser::sections;
    use std::borrow::Cow;

    // From EE2 specs/Parser/mapParser.test.ts ("parseMap": tier and properties).
    #[test]
    fn waystone_sections() {
        let data = GameData::from_ndjson("", "").unwrap();
        for fixture in [&RARE_MAP, &RARE_MAP_FAKE_ALL_PROPS, &MAP8_MOD] {
            let mut state = ParseState::new(&data);
            state.item.base = Cow::Owned(BaseType {
                map: Some(MapInfo {
                    tier: fixture.waystone_tier.map(|t| t as u8),
                }),
                ..BaseType::NONE
            });
            let sections = sections::split(fixture.text);
            assert_eq!(waystone(&sections[1], &mut state), Outcome::Parsed);
            let props = state.item.waystone.unwrap();
            let name = fixture.name;
            assert_eq!(Some(props.tier), fixture.waystone_tier, "{name}");
            assert_eq!(props.pack_size, fixture.pack_size, "{name}");
            assert_eq!(props.item_rarity, fixture.item_rarity, "{name}");
            assert_eq!(props.revives, fixture.revives, "{name}");
            assert_eq!(props.drop_chance, fixture.drop_chance, "{name}");
            assert_eq!(props.magic_monsters, fixture.magic_monsters, "{name}");
            assert_eq!(props.rare_monsters, fixture.rare_monsters, "{name}");
            assert_eq!(props.monster_rarity, fixture.monster_rarity, "{name}");
        }
    }

    #[test]
    fn reads_the_trade_site_s_copy_without_a_monster_level() {
        let data = GameData::from_ndjson("", "").unwrap();
        let mut state = ParseState::new(&data);
        state.item.base = Cow::Owned(BaseType {
            map: Some(MapInfo { tier: Some(14) }),
            ..BaseType::NONE
        });
        let sections = sections::split(crate::fixture_kalandra::RARE_MAP);
        assert_eq!(waystone(&sections[1], &mut state), Outcome::Parsed);
        let props = state.item.waystone.unwrap();
        assert_eq!(
            (
                props.tier,
                props.revives,
                props.pack_size,
                props.rare_monsters,
                props.drop_chance
            ),
            (14, Some(2), Some(34), Some(28), Some(75))
        );
    }

    #[test]
    fn items_without_a_tier_are_no_waystones() {
        let data = GameData::from_ndjson("", "").unwrap();
        let mut state = ParseState::new(&data);
        let sections = sections::split(RARE_MAP.text);
        assert_eq!(waystone(&sections[1], &mut state), Outcome::Skipped);
        assert_eq!(state.item.waystone, None);
    }
}
