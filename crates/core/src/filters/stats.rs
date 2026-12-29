// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/create-stat-filters.ts,
// pseudo/missing-fractured-rules.ts and pseudo/utils.ts (findAndResolveByRef, statToNotFilter) @ a025aebe (MIT).
//! The stat filters of a preset: one per stat of the item, with the exact and default selections and their final
//! rules.

use super::common::max_useful_item_level;
use super::empty_slots::empty_modifier_filter;
use super::model::{
    FilterOptions, FilterTag, HideReason, InternalId, StatFilter, StatSearch, StatView, Target,
};
use super::stat::{not_filter, stat_filter};
use super::{anointments, properties, pseudo, value, waystones};
use crate::data::{GameData, Stat};
use crate::item::{Item, ItemCategory, Modifier, ModifierType, Rarity, StatSource};
use crate::names::items::TRARTHAN_CANNON;
use crate::names::stats::USES_REMAINING;

const JEWEL_SOCKET_RUNE: &str = "Destroys all Augment Sockets on the item to create a Jewel Socket";
const NOT_CANNON: &str = "Cannot load or fire Ammunition";

/// A stat summed over sources, as the filters see it: steps re-type it or keep some of its sources.
#[derive(Debug, Clone)]
pub struct Calc<'a> {
    pub stat: &'a Stat,
    pub mod_type: ModifierType,
    pub sources: Vec<StatSource>,
}

/// One preset's stat filters as they are built. Steps take the stats they search from `stats`.
pub struct Context<'a, 'd> {
    pub item: &'a Item<'d>,
    pub data: &'a GameData,
    /// Percent around each roll.
    pub range: f64,
    pub filters: Vec<StatFilter>,
    pub stats: Vec<Calc<'a>>,
}

impl<'a, 'd> Context<'a, 'd> {
    pub(crate) fn new(
        item: &'a Item<'d>,
        data: &'a GameData,
        range: f64,
        stats: Vec<Calc<'a>>,
    ) -> Self {
        Self {
            item,
            data,
            range,
            filters: Vec::new(),
            stats,
        }
    }

    /// Drops the stats with these refs: a step searches them another way.
    pub fn consume(&mut self, refs: impl Fn(&str) -> bool) {
        self.stats.retain(|calc| !refs(&calc.stat.stat_ref));
    }

    fn push_stat_filters(&mut self) {
        let filters: Vec<_> = self
            .stats
            .iter()
            .map(|calc| stat_filter(calc, self.range, self.item, false))
            .collect();
        self.filters.extend(filters);
    }
}

/// The item's stats as the filters start from them.
pub(crate) fn item_stats<'a>(item: &'a Item) -> impl Iterator<Item = Calc<'a>> {
    item.stats.iter().map(|sum| Calc {
        stat: &sum.stat,
        mod_type: sum.mod_type,
        sources: sum.sources.clone(),
    })
}

/// The exact stats of the item: the exact preset, and the base-item preset of crafting bases.
pub fn exact_stat_filters(item: &Item, data: &GameData, stat_range: u32) -> Vec<StatFilter> {
    let range = match item.category {
        Some(ItemCategory::Tablet | ItemCategory::Relic) => 0,
        Some(ItemCategory::Map) => stat_range,
        _ => stat_range.min(2),
    } as f64;

    if item.unidentified && item.rarity == Some(Rarity::Unique) {
        return item_stats(item)
            .filter(|calc| calc.mod_type == ModifierType::Implicit)
            .map(|calc| stat_filter(&calc, range, item, true))
            .collect();
    }

    let keep = |mod_type: ModifierType| {
        use ModifierType::*;
        match mod_type {
            Pseudo | Fractured | Desecrated | Crafted | Enchant | Sanctum | Skill => true,
            Implicit => !item.fractured,
            Explicit => matches!(item.rarity, Some(Rarity::Magic | Rarity::Rare)),
            Veiled | Rune => false,
        }
    };
    let stats = item_stats(item)
        .filter(|calc| keep(calc.mod_type))
        .collect();
    let mut ctx = Context::new(item, data, range, stats);

    if item.category == Some(ItemCategory::Tablet) {
        pseudo::filter_pseudo(&mut ctx);
    }
    ctx.push_stat_filters();

    if item.category == Some(ItemCategory::Map) {
        for filter in &mut ctx.filters {
            if !matches!(
                filter.view.tag,
                FilterTag::Property | FilterTag::Pseudo | FilterTag::Desecrated
            ) {
                filter.search.enabled = false;
                filter.view.hidden = Some(HideReason::ForMap);
            }
        }
        return ctx.filters;
    }

    let tablet = item.category == Some(ItemCategory::Tablet);
    for filter in &mut ctx.filters {
        filter.view.hidden = None;
        let tag = filter.view.tag;
        // Fractured items search their fractured stats; tablets do not search their implicits.
        if (item.fractured && tag == FilterTag::Explicit) || (tablet && tag == FilterTag::Implicit)
        {
            continue;
        }
        if tablet {
            filter.search.enabled = true;
        } else if tag == FilterTag::Explicit {
            let top_tier = |m: &Modifier| m.info.tier.is_some_and(|tier| tier <= 2);
            filter.search.enabled = item.any_modifier(&filter.view.sources, top_tier);
        } else if matches!(tag, FilterTag::Desecrated | FilterTag::Crafted) {
            filter.search.enabled = false;
        } else if tag != FilterTag::Property {
            filter.search.enabled = true;
        }
        if filter.view.stat_ref == USES_REMAINING
            && let Some(roll) = filter.view.roll
        {
            filter.search.min = Some(roll.value);
        }
    }

    // Fractured, but no modifier says which: search the explicits as fractured.
    if item.fractured {
        let explicits: Vec<_> = item_stats(item)
            .filter(|calc| calc.mod_type == ModifierType::Explicit)
            .map(|calc| stat_filter(&calc, range, item, false))
            .collect();
        missing_fractured(&mut ctx.filters, explicits);
    }

    ctx.filters.extend(empty_modifier_filter(item, true));

    match item.category {
        Some(ItemCategory::Flask) => flask_rules(&mut ctx.filters),
        Some(ItemCategory::Crossbow) => crossbow_rule(&mut ctx, true),
        Some(ItemCategory::Charm | ItemCategory::Relic) => enable_all(&mut ctx.filters),
        _ => {}
    }
    ctx.filters
}

/// Copies of the explicit filters, tagged fractured; they keep their explicit trade ids.
fn missing_fractured(filters: &mut Vec<StatFilter>, explicits: Vec<StatFilter>) {
    if filters.iter().any(|f| f.view.tag == FilterTag::Fractured) {
        return;
    }
    filters.extend(
        explicits
            .into_iter()
            .filter(|f| f.view.tag == FilterTag::Explicit)
            .map(|mut f| {
                f.view.tag = FilterTag::Fractured;
                f
            }),
    );
}

/// The default preset: item properties, pseudo totals and the remaining stats.
pub fn default_stat_filters(
    item: &Item,
    data: &GameData,
    options: &FilterOptions,
) -> Vec<StatFilter> {
    let range = options.stat_range as f64;
    // Fractured, desecrated and crafted stats are searched as explicit when the trade site lists them so.
    let searched_as_explicit = |calc: &Calc| {
        matches!(
            calc.mod_type,
            ModifierType::Fractured | ModifierType::Desecrated | ModifierType::Crafted
        ) && calc.stat.trade.ids.contains_key(&ModifierType::Explicit)
    };
    let stats = item_stats(item)
        .map(|mut calc| {
            if searched_as_explicit(&calc) {
                calc.mod_type = ModifierType::Explicit;
            }
            calc
        })
        .collect();
    let mut ctx = Context::new(item, data, range, stats);

    if item.base.ref_name != "Split Personality" {
        properties::filter_item_props(&mut ctx);
        // Uniques with rune sockets list with any runes; their totals say little.
        if item.rarity != Some(Rarity::Unique) || item.max_rune_sockets() == 0 {
            pseudo::filter_pseudo(&mut ctx);
        }
    }

    if item.is_modifiable() {
        let special = |t: ModifierType| {
            matches!(
                t,
                ModifierType::Fractured | ModifierType::Desecrated | ModifierType::Crafted
            )
        };
        ctx.stats.retain(|calc| !special(calc.mod_type));
        // Their own filters too, with only the sources of their type.
        let own: Vec<_> = item_stats(item)
            .filter(|calc| special(calc.mod_type))
            .map(|mut calc| {
                calc.sources.retain(|s| {
                    item.source_modifier(s)
                        .is_some_and(|m| m.info.mod_type == calc.mod_type)
                });
                calc
            })
            .collect();
        ctx.stats.extend(own);
    }

    if item.unrevealed {
        ctx.stats
            .retain(|calc| calc.mod_type != ModifierType::Veiled);
    }
    ctx.push_stat_filters();
    if item.unrevealed {
        for filter in &mut ctx.filters {
            filter.search.enabled = false;
        }
    }

    final_tweaks(&mut ctx);
    if options.smart_defaults {
        value::enable_valuable_filters(&mut ctx.filters, item);
    }
    if let Some(filter) = waystones::many_modifiers_filter(item, data) {
        ctx.filters.insert(0, filter);
    }

    if item.category == Some(ItemCategory::Crossbow) {
        crossbow_rule(&mut ctx, false);
    }
    ctx.filters
}

fn final_tweaks(ctx: &mut Context) {
    let item = ctx.item;
    if item.category == Some(ItemCategory::Flask) {
        flask_rules(&mut ctx.filters);
    }
    if item.rarity == Some(Rarity::Unique)
        && !matches!(
            item.base.ref_name.as_str(),
            "Morior Invictus" | "Darkness Enthroned"
        )
    {
        hide_runes(&mut ctx.filters);
    }
    ctx.filters.extend(empty_modifier_filter(item, false));
    if matches!(
        item.category,
        Some(ItemCategory::Amulet | ItemCategory::Ring)
    ) {
        anointments::apply_rules(&mut ctx.filters, item);
    }

    for filter in &mut ctx.filters {
        let tag = filter.view.tag;
        if matches!(
            tag,
            FilterTag::Fractured | FilterTag::Desecrated | FilterTag::Crafted
        ) {
            // Hidden when its explicit twin is searched instead.
            let twin = item
                .stats
                .iter()
                .find(|sum| sum.stat.stat_ref == filter.view.stat_ref);
            if twin.is_some_and(|sum| sum.stat.trade.ids.contains_key(&ModifierType::Explicit)) {
                filter.view.hidden = Some(HideReason::ForCrafting);
            }
        } else if tag == FilterTag::Skill
            && let Some(roll) = &filter.view.roll
        {
            filter.search.enabled = roll.value >= 19.0;
            if !filter.search.enabled {
                filter.view.hidden = Some(HideReason::NotMaxLevel);
            }
        }
        if item.category == Some(ItemCategory::Map)
            && !matches!(tag, FilterTag::Property | FilterTag::Desecrated)
        {
            filter.search.enabled = false;
            filter.view.hidden = Some(HideReason::ForMap);
        }
        // Even on unique tablets.
        if item.category == Some(ItemCategory::Tablet) && filter.view.stat_ref == USES_REMAINING {
            filter.view.hidden = None;
        }
    }

    let low_level = max_useful_item_level(item.category)
        .zip(item.item_level)
        .is_some_and(|(cap, level)| cap.saturating_sub(3) > level);
    if item.rarity == Some(Rarity::Magic) && item.is_modifiable() && low_level {
        ctx.filters
            .push(magic_rarity_filter(Some(HideReason::LowItemLevel)));
    }

    if item.rarity == Some(Rarity::Unique) {
        let visible = ctx
            .filters
            .iter()
            .filter(|f| f.view.hidden.is_none())
            .count();
        if visible <= 3 {
            enable_all(&mut ctx.filters);
        }
    }
}

/// Searches magic items only: turned off and hidden when `hidden` says why.
pub fn magic_rarity_filter(hidden: Option<HideReason>) -> StatFilter {
    StatFilter {
        search: StatSearch::new(Target::Internal(InternalId::MagicRarity), hidden.is_none()),
        view: StatView {
            hidden,
            ..StatView::new("Rarity: Magic", "Rarity: Magic", FilterTag::Pseudo)
        },
    }
}

fn enable_all(filters: &mut [StatFilter]) {
    for filter in filters.iter_mut().filter(|f| f.view.hidden.is_none()) {
        filter.search.enabled = true;
    }
}

/// Flask enchants are hidden and off.
fn flask_rules(filters: &mut [StatFilter]) {
    for filter in filters
        .iter_mut()
        .filter(|f| f.view.tag == FilterTag::Enchant)
    {
        filter.view.hidden = Some(HideReason::FlaskEnchant);
        filter.search.enabled = false;
    }
}

/// Runes of uniques are off, and hidden but for the jewel socket one.
fn hide_runes(filters: &mut [StatFilter]) {
    for filter in filters.iter_mut().filter(|f| f.view.tag == FilterTag::Rune) {
        filter.search.enabled = false;
        if filter.view.stat_ref != JEWEL_SOCKET_RUNE {
            filter.view.hidden = Some(HideReason::ConstRoll);
        }
    }
}

/// Crossbows other than cannons search crossbows that are not cannons.
fn crossbow_rule(ctx: &mut Context, exact: bool) {
    if ctx.item.base.ref_name == TRARTHAN_CANNON {
        return;
    }
    let Some(stat) = ctx.data.stat_of_type(NOT_CANNON, ModifierType::Implicit) else {
        tracing::debug!(stat = NOT_CANNON, "stat missing; no cannon filter");
        return;
    };
    let mut filter = not_filter(stat, ModifierType::Implicit);
    if !exact {
        filter.view.hidden = Some(HideReason::NotCannon);
    }
    ctx.filters.push(filter);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filters::model::{Extra, Flag, PresetKind, Slot, SlotCounts};
    use crate::item::Generation;
    use crate::test_support::{DATA, OPTIONS, add_stat, find, item, parse, preset};

    // Ported from Exiled Exchange 2 renderer/specs/web/price-check/filters/missing-fracture-rules.test.ts
    // @ a025aebe (MIT), with real assertions.
    fn tagged(stat_ref: &str, tag: FilterTag) -> StatFilter {
        let mut filter = magic_rarity_filter(None);
        filter.view.stat_ref = stat_ref.into();
        filter.view.tag = tag;
        filter
    }

    #[test]
    fn missing_fractured_leaves_fractured_filters_alone() {
        let mut filters = vec![
            tagged("a", FilterTag::Fractured),
            tagged("b", FilterTag::Explicit),
        ];
        missing_fractured(&mut filters, vec![tagged("b", FilterTag::Explicit)]);
        assert_eq!(filters.len(), 2);
    }

    #[test]
    fn missing_fractured_copies_explicits_as_fractured() {
        let mut filters = vec![
            tagged("a", FilterTag::Explicit),
            tagged("b", FilterTag::Explicit),
        ];
        let explicits = vec![
            tagged("a", FilterTag::Explicit),
            tagged("b", FilterTag::Explicit),
            tagged("c", FilterTag::Implicit),
        ];
        missing_fractured(&mut filters, explicits);
        assert_eq!(filters.len(), 4);
        let fractured: Vec<_> = filters
            .iter()
            .filter(|f| f.view.tag == FilterTag::Fractured)
            .map(|f| f.view.stat_ref.as_str())
            .collect();
        assert_eq!(fractured, ["a", "b"]);
    }

    #[test]
    fn a_fractured_item_without_marked_modifiers_searches_its_explicits_as_fractured() {
        let mut item = parse(crate::fixture_items::FRACTURED_ITEM_NO_MOD_MARKED.text);
        // The parser marks an item fractured by its modifiers only.
        item.fractured = true;
        let stats = preset(&item, PresetKind::BaseItem).stats;
        let fractured = stats
            .iter()
            .filter(|f| f.view.tag == FilterTag::Fractured)
            .count();
        let explicit = item
            .stats
            .iter()
            .filter(|s| s.mod_type == ModifierType::Explicit)
            .count();
        assert!(fractured > 0);
        assert_eq!(fractured, explicit);
    }

    #[test]
    fn exact_filters_turn_on_top_tier_explicits() {
        let item = parse(crate::fixture_game::RARE_HELMET.text);
        let stats = exact_stat_filters(&item, &DATA, 10);
        let on = |stat_ref| find(&stats, stat_ref).search.enabled;
        assert!(on("#% increased Rarity of Items found"));
        assert!(on("#% increased Energy Shield"));
        assert!(on("#% to Fire Resistance"));
        assert!(!on("# to maximum Life"));
        assert!(!on("# Life Regeneration per second"));
        // The exact range is 2%.
        assert_eq!(find(&stats, "# to maximum Life").search.min, Some(71.0));
    }

    #[test]
    fn default_filters_total_the_stats_and_keep_the_rest() {
        let item = parse(crate::fixture_game::RARE_HELMET.text);
        let stats = default_stat_filters(&item, &DATA, &OPTIONS);
        let refs: Vec<_> = stats.iter().map(|f| f.view.stat_ref.as_str()).collect();
        assert_eq!(
            refs,
            [
                "Energy Shield: #",
                "#% total Elemental Resistance",
                "#% total to Fire Resistance",
                "+# total to Intelligence",
                "+# total maximum Life",
                "#% increased Rarity of Items found",
                "# Life Regeneration per second",
            ]
        );
        let life = find(&stats, "+# total maximum Life");
        assert!(life.search.enabled);
        assert_eq!(life.search.min, Some(65.0));
        assert_eq!(life.view.roll.unwrap().value, 73.0);
        let fire = find(&stats, "#% total to Fire Resistance");
        assert_eq!(fire.view.hidden, Some(HideReason::ElementalResistance));
    }

    #[test]
    fn open_slots_add_an_empty_modifier_filter() {
        let item = parse(crate::fixture_game::MAGIC_CROSSBOW.text);
        let stats = exact_stat_filters(&item, &DATA, 10);
        assert!(
            stats
                .iter()
                .all(|f| f.search.target != Target::Internal(InternalId::EmptyModifier))
        );

        let mut item = item;
        item.modifiers
            .retain(|m| m.info.generation != Some(Generation::Suffix));
        let stats = exact_stat_filters(&item, &DATA, 10);
        let empty = find(&stats, "# Empty Modifier");
        assert_eq!(empty.search.min, Some(1.0));
        assert!(matches!(
            empty.search.extra,
            Some(Extra::EmptyModifier {
                slot: Slot::Suffix,
                counts: SlotCounts {
                    any: 1,
                    prefix: 0,
                    suffix: 1
                }
            })
        ));
        assert!(empty.search.enabled);
        let stats = default_stat_filters(&item, &DATA, &OPTIONS);
        let empty = find(&stats, "# Empty Modifier");
        assert!(!empty.search.enabled);
        assert_eq!(empty.view.hidden, Some(HideReason::EmptyModifier));
    }

    #[test]
    fn crossbows_other_than_cannons_search_no_cannons() {
        let item = parse(crate::fixture_game::MAGIC_CROSSBOW.text);
        let exact = exact_stat_filters(&item, &DATA, 10);
        let not = find(&exact, NOT_CANNON);
        assert!(not.search.not && not.search.enabled && not.view.hidden.is_none());
        let default = default_stat_filters(&item, &DATA, &OPTIONS);
        assert_eq!(
            find(&default, NOT_CANNON).view.hidden,
            Some(HideReason::NotCannon)
        );
    }

    #[test]
    fn low_level_magic_items_offer_magic_rarity() {
        let item = parse(crate::fixture_game::MAGIC_CROSSBOW.text);
        let stats = default_stat_filters(&item, &DATA, &OPTIONS);
        let magic = find(&stats, "Rarity: Magic");
        assert_eq!(magic.view.hidden, Some(HideReason::LowItemLevel));
        assert!(!magic.search.enabled);
    }

    #[test]
    fn huge_item_levels_and_slot_counts_do_not_overflow() {
        let mut item = parse(crate::fixture_game::RARE_HELMET.text);
        item.item_level = Some(u32::MAX);
        crate::filters::presets(&item, &DATA, &OPTIONS);
    }

    #[test]
    fn negated_lines_search_the_other_way() {
        let mut item = item();
        item.rarity = Some(Rarity::Rare);
        add_stat(
            &mut item,
            "#% increased Movement Speed",
            (-10.0, -12.0, -8.0),
            ModifierType::Explicit,
            None,
        );
        let calc = item_stats(&item).next().unwrap();
        let filter = stat_filter(&calc, 10.0, &item, false);
        let roll = filter.view.roll.unwrap();
        assert!(filter.search.invert);
        assert_eq!(filter.view.text, "#% reduced Movement Speed");
        assert_eq!(roll.value, 10.0);
        assert_eq!((filter.search.min, filter.search.max), (None, Some(11.0)));
    }

    #[test]
    fn uniques_hide_stats_every_copy_has() {
        let item = parse(crate::fixture_game::UNIQUE_BELT.text);
        let stats = default_stat_filters(&item, &DATA, &OPTIONS);
        for filter in &stats {
            let roll = filter.view.roll;
            let constant = roll.is_none_or(|r| r.bounds.is_none());
            if constant && matches!(filter.view.tag, FilterTag::Implicit | FilterTag::Explicit) {
                assert_eq!(
                    filter.view.hidden,
                    Some(HideReason::ConstRoll),
                    "{}",
                    filter.view.stat_ref
                );
                assert_eq!((filter.search.min, filter.search.max), (None, None));
            }
        }
    }

    #[test]
    fn item_flags_of_a_rare() {
        let item = parse(crate::fixture_game::RARE_HELMET.text);
        let filters = preset(&item, PresetKind::Default).item;
        assert_eq!(
            [
                filters.corrupted,
                filters.twice_corrupted,
                filters.mirrored,
                filters.sanctified,
                filters.fractured
            ],
            [Flag::No, Flag::Any, Flag::No, Flag::No, Flag::Any]
        );
        let base = preset(&item, PresetKind::BaseItem).item;
        assert_eq!(base.fractured, Flag::No);
    }
}
