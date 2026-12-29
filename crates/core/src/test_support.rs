// Ported from Exiled Exchange 2 renderer/specs/helper.ts (createTestItem, makeCalcStat) @ a025aebe (MIT).
//! What the crate's tests share: the game data loaded once, items built by hand, presets and their searches.

use std::sync::LazyLock;

use crate::data::{BaseType, Craftable, GameData, Stat, TradeData};
use crate::filters::{FilterOptions, Preset, PresetKind, StatFilter};
use crate::item::{Item, ItemCategory, Modifier, ModifierInfo, ModifierType, ParsedStat, Roll};
use crate::trade::api::SearchRequest;
use crate::trade::query::{QueryRefs, TradeOptions, build_search};

pub static DATA: LazyLock<GameData> = LazyLock::new(|| GameData::embedded().unwrap());

/// Game data without a record, for steps that look nothing up.
pub static EMPTY: LazyLock<GameData> = LazyLock::new(|| GameData::from_ndjson("", "").unwrap());

/// The trade site's item and stat lists, as recorded (EE2 loads them in every parser test).
pub static TRADE: LazyLock<TradeData> = LazyLock::new(|| {
    TradeData::from_api(
        include_str!("../tests/fixtures/trade/items.json"),
        include_str!("../tests/fixtures/trade/stats.json"),
    )
    .unwrap()
});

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
    crate::filters::presets(item, &DATA, &OPTIONS)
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

/// The search request of a preset as it is built, without the one-listing-per-seller option.
pub fn search(preset: &Preset) -> SearchRequest {
    let options = TradeOptions { collapse: false };
    let refs = QueryRefs::new(&DATA).unwrap();
    build_search(&preset.item, &preset.stats, &options, &refs).unwrap()
}
