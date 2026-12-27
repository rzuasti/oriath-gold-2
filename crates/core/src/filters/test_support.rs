// Ported from Exiled Exchange 2 renderer/specs/helper.ts (createTestItem, makeCalcStat) @ a025aebe (MIT).
//! Items built by hand for the filter tests.

use std::sync::LazyLock;

use super::model::{FilterOptions, Preset, PresetKind, StatFilter};
use crate::data::{BaseType, Craftable, GameData, Stat};
use crate::item::{Item, ItemCategory, Modifier, ModifierInfo, ModifierType, ParsedStat, Roll};

pub static DATA: LazyLock<GameData> = LazyLock::new(|| GameData::embedded().unwrap());

static TEST_BASE: LazyLock<BaseType> = LazyLock::new(|| BaseType {
    ref_name: "test".into(),
    craftable: Some(Craftable {
        category: ItemCategory::Unknown,
    }),
    ..BaseType::NONE
});

pub const OPTIONS: FilterOptions = FilterOptions {
    stat_range: 10,
    smart_defaults: false,
};

/// A craftable item with nothing on it.
pub fn item() -> Item<'static> {
    Item::new(&TEST_BASE)
}

/// The first stat in the data with this ref.
pub fn stat(stat_ref: &str) -> &'static Stat {
    DATA.stat_entry_by_ref(stat_ref)
        .and_then(|entry| entry.stats().iter().find(|s| s.stat_ref == stat_ref))
        .unwrap_or_else(|| panic!("no stat {stat_ref}"))
}

/// Adds a modifier with one stat rolled `value` in `min..=max`, and sums the item's stats again.
pub fn add_stat(
    item: &mut Item<'static>,
    stat_ref: &str,
    (value, min, max): (f64, f64, f64),
    mod_type: ModifierType,
    tier: Option<u32>,
) {
    let stat = stat(stat_ref);
    let roll = Roll {
        value,
        min,
        max,
        option: None,
        dp: stat.dp.any(),
        unscalable: false,
        legacy: false,
    };
    item.modifiers.push(Modifier {
        info: ModifierInfo {
            tier,
            ..ModifierInfo::new(mod_type)
        },
        stats: vec![ParsedStat {
            stat: std::borrow::Cow::Borrowed(stat),
            matcher: 0,
            roll: Some(roll),
        }],
    });
    item.stats = crate::parser::sums::sum_by_type(&item.modifiers);
}

/// Parses an item text.
pub fn parse(text: &str) -> Item<'static> {
    crate::parser::parse(text, &DATA, None).unwrap()
}

pub fn preset(item: &Item, kind: PresetKind) -> Preset {
    super::presets(item, &DATA, &OPTIONS)
        .presets
        .into_iter()
        .find(|p| p.kind == kind)
        .unwrap_or_else(|| panic!("no {kind:?} preset"))
}

/// The filter with this ref.
pub fn find<'f>(filters: &'f [StatFilter], stat_ref: &str) -> &'f StatFilter {
    filters
        .iter()
        .find(|f| f.view.stat_ref == stat_ref)
        .unwrap_or_else(|| panic!("no filter {stat_ref}"))
}

/// A waystone text copied from the trade site, as the game writes it: with its monster level first. Only Kalandra's
/// parser reads the trade site's form.
pub fn from_game(waystone: &str) -> String {
    waystone.replacen(
        "--------\nRevives",
        "--------\nMonster Level: 78\nRevives",
        1,
    )
}
