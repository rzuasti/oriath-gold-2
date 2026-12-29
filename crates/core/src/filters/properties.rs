// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/pseudo/item-property.ts @ a025aebe (MIT), with
// the reload speed of Kalandra renderer/src/web/price-check/filters/pseudo/item-property.ts @ 32381f70 (AGPL-3.0).
//! Item property filters: defences and weapon damage at 20% quality, attack speed, crit, reload time, spirit.

use super::model::{
    Element, ElementalDps, Extra, FilterTag, HideReason, InternalId, StatFilter, StatSearch,
    StatView, Target,
};
use super::q20::{self, PropRoll, PropStats};
use super::roll::{RangeRule, ranged};
use super::stat::{hide_constant, roll_percent};
use super::stats::Context;
use super::waystones;
use crate::data::{Better, Decimals};
use crate::item::{Item, ItemCategory, Rarity, StatRoll, WeaponProps};

/// Stats the armour properties count; their own filters are dropped.
fn armour_stat(stat_ref: &str) -> bool {
    [q20::ARMOUR, q20::EVASION, q20::ENERGY_SHIELD, q20::WARD]
        .iter()
        .any(|s| s.flat.contains(&stat_ref) || s.incr.contains(&stat_ref))
        || q20::BLOCK.incr.contains(&stat_ref)
}

/// Stats the weapon properties count; their own filters are dropped.
fn weapon_stat(stat_ref: &str) -> bool {
    q20::PHYSICAL_DAMAGE.flat.contains(&stat_ref)
        || q20::PHYSICAL_DAMAGE.incr.contains(&stat_ref)
        || q20::ELEMENTAL_DAMAGE.flat.contains(&stat_ref)
        || [
            "#% increased Attack Speed",
            "#% to Critical Hit Chance",
            "#% increased Spirit",
        ]
        .contains(&stat_ref)
}

pub fn filter_item_props(ctx: &mut Context) {
    let Some(category) = ctx.item.category else {
        return;
    };
    if category.is_armour() {
        armour_props(ctx);
    }
    if category.is_weapon() {
        weapon_props(ctx);
    }
    if category == ItemCategory::Map {
        waystones::props(ctx);
    }
}

fn armour_props(ctx: &mut Context) {
    let item = ctx.item;
    let Some(armour) = &item.armour else { return };
    let defences = [
        (armour.armour, InternalId::Armour, "Armour: #", q20::ARMOUR),
        (
            armour.evasion,
            InternalId::Evasion,
            "Evasion Rating: #",
            q20::EVASION,
        ),
        (
            armour.energy_shield,
            InternalId::EnergyShield,
            "Energy Shield: #",
            q20::ENERGY_SHIELD,
        ),
    ];
    for (value, id, label, stats) in defences {
        if let Some(prop) = nonzero(value).and_then(|v| q20::at_20_quality(v, stats, item)) {
            ctx.filters
                .push(Prop::new(id, label, prop, true).filter(ctx));
        }
    }
    let others = [
        (armour.block, InternalId::Block, "Block: #%", q20::BLOCK),
        (armour.ward, InternalId::Ward, "Runic Ward: #", q20::WARD),
    ];
    for (value, id, label, stats) in others {
        if let Some(prop) = nonzero(value).and_then(|v| q20::bounds(v, stats, item, false)) {
            ctx.filters
                .push(Prop::new(id, label, prop, false).filter(ctx));
        }
    }
    let any = [
        armour.armour,
        armour.evasion,
        armour.energy_shield,
        armour.ward,
        armour.block,
    ]
    .iter()
    .any(|v| v.is_some_and(|v| v != 0));
    if any {
        ctx.consume(armour_stat);
    }
}

fn nonzero(value: Option<u32>) -> Option<f64> {
    value.filter(|v| *v != 0).map(f64::from)
}

fn nonzero_f(value: Option<f64>) -> Option<f64> {
    value.filter(|v| *v != 0.0)
}

/// A roll times attack speed.
fn per_second(roll: StatRoll, speed: StatRoll) -> StatRoll {
    roll.zip(speed, |damage, speed| damage * speed)
}

fn weapon_props(ctx: &mut Context) {
    let item = ctx.item;
    let Some(weapon) = &item.weapon else { return };
    let bounds = |value: Option<f64>, stats: PropStats| {
        q20::bounds(value.unwrap_or(0.0), stats, item, false)
    };

    let speed = bounds(weapon.aps, q20::ATTACK_SPEED);
    let physical = q20::at_20_quality(weapon.physical.unwrap_or(0.0), q20::PHYSICAL_DAMAGE, item);
    let elemental = bounds(weapon.elemental, q20::ELEMENTAL_DAMAGE);
    if let (Some(speed), Some(physical), Some(elemental)) = (&speed, &physical, &elemental) {
        dps_filters(ctx, weapon, speed, physical, elemental);
    }

    if nonzero_f(weapon.aps).is_some()
        && let Some(speed) = speed
    {
        let filter = Prop {
            dp: Decimals::Auto,
            ..Prop::new(InternalId::Aps, "Attacks per Second: #", speed, false)
        }
        .filter(ctx);
        ctx.filters.push(filter);
    }
    if let Some(crit) =
        nonzero_f(weapon.crit).and_then(|v| q20::bounds(v, q20::CRIT_CHANCE, item, false))
    {
        let filter = Prop {
            dp: Decimals::Places(2),
            ..Prop::new(InternalId::Crit, "Critical Hit Chance: #%", crit, false)
        }
        .filter(ctx);
        ctx.filters.push(filter);
    }
    if let Some(reload) =
        nonzero_f(weapon.reload).and_then(|v| q20::bounds(v, q20::RELOAD_SPEED, item, true))
    {
        // Lower is better.
        let filter = Prop {
            dp: Decimals::Auto,
            better: Better::Negative,
            ..Prop::new(InternalId::ReloadTime, "Reload Time: #", reload, false)
        }
        .filter(ctx);
        ctx.filters.push(filter);
    }
    if let Some(spirit) =
        nonzero(weapon.spirit).and_then(|v| q20::bounds(v, q20::SPIRIT, item, false))
    {
        ctx.filters
            .push(Prop::new(InternalId::Spirit, "Spirit: #", spirit, true).filter(ctx));
    }

    let any = [weapon.aps, weapon.crit, weapon.elemental, weapon.physical]
        .iter()
        .any(|v| nonzero_f(*v).is_some())
        || nonzero(weapon.spirit).is_some();
    if any {
        ctx.consume(weapon_stat);
    }
}

/// Total, elemental and physical damage per second, each when the weapon has it.
fn dps_filters(
    ctx: &mut Context,
    weapon: &WeaponProps,
    speed: &PropRoll,
    physical: &PropRoll,
    elemental: &PropRoll,
) {
    let item = ctx.item;
    let bounds = |value: Option<f64>, stats: PropStats| {
        q20::bounds(value.unwrap_or(0.0), stats, item, false)
    };
    let pdps = per_second(physical.roll, speed.roll);
    let edps = per_second(elemental.roll, speed.roll);
    let dps = pdps.zip(edps, |physical, elemental| physical + elemental);
    // Low against total DPS; no DPS counts as low.
    let share_below = |part: f64, share: f64| dps.value <= 0.0 || part / dps.value < share;

    if nonzero_f(weapon.elemental).is_some() {
        let element_dps = |value: Option<f64>, stats: PropStats| {
            let roll = per_second(bounds(value, stats)?.roll, speed.roll);
            (roll.value != 0.0).then(|| element_min(roll, ctx.range, item))?
        };
        let fire = element_dps(weapon.fire, q20::FIRE_DAMAGE);
        let cold = element_dps(weapon.cold, q20::COLD_DAMAGE);
        let lightning = element_dps(weapon.lightning, q20::LIGHTNING_DAMAGE);

        let total_sources = [elemental.sources.clone(), physical.sources.clone()].concat();
        let total = PropRoll {
            roll: dps,
            sources: total_sources,
        };
        ctx.filters
            .push(Prop::new(InternalId::TotalDps, "Total DPS: #", total, true).filter(ctx));

        let low = share_below(edps.value, 0.15);
        let prop = PropRoll {
            roll: edps,
            sources: elemental.sources.clone(),
        };
        let mut filter = Prop {
            hidden: low.then_some(HideReason::ElementalDps),
            ..Prop::new(InternalId::ElementalDps, "Elemental DPS: #", prop, !low)
        }
        .filter(ctx);
        if fire.is_some() || cold.is_some() || lightning.is_some() {
            filter.search.extra = Some(Extra::Elemental(ElementalDps {
                choice: Element::Any,
                any: filter.search.min,
                fire,
                cold,
                lightning,
            }));
        }
        ctx.filters.push(filter);
    }

    if nonzero_f(weapon.physical).is_some() {
        let low = share_below(pdps.value, 0.15);
        let main = !share_below(pdps.value, 0.67);
        let prop = PropRoll {
            roll: pdps,
            sources: physical.sources.clone(),
        };
        let filter = Prop {
            hidden: low.then_some(HideReason::PhysicalDps),
            ..Prop::new(
                InternalId::PhysicalDps,
                "Physical DPS: #",
                prop,
                physical_dps_matters(item) && main,
            )
        }
        .filter(ctx);
        ctx.filters.push(filter);
    }
}

/// Weapons bought for their physical damage.
fn physical_dps_matters(item: &Item) -> bool {
    use ItemCategory::*;
    matches!(
        item.category,
        Some(
            OneHandAxe
                | TwoHandAxe
                | OneHandSword
                | TwoHandSword
                | OneHandMace
                | TwoHandMace
                | Bow
                | Warstaff
                | Crossbow
                | Spear
                | Flail
                | Trap
        )
    )
}

/// Where the search of one element's DPS starts, for the elemental choice.
fn element_min(roll: StatRoll, percent: f64, item: &Item) -> Option<f64> {
    let rule = RangeRule {
        better: Better::Positive,
        dp: Decimals::None,
        percent,
        delta: false,
        bounds: item.rarity == Some(Rarity::Unique) && roll.min != roll.max,
    };
    ranged(&roll, rule).min
}

/// A property filter before it is built.
pub(super) struct Prop {
    pub id: InternalId,
    pub label: &'static str,
    pub prop: PropRoll,
    pub enabled: bool,
    pub hidden: Option<HideReason>,
    pub dp: Decimals,
    /// Which side the search starts on.
    pub better: Better,
}

impl Prop {
    pub(super) fn new(id: InternalId, label: &'static str, prop: PropRoll, enabled: bool) -> Self {
        Self {
            id,
            label,
            prop,
            enabled,
            hidden: None,
            dp: Decimals::None,
            better: Better::Positive,
        }
    }

    /// The filter, with the range of a pseudo stat on the side `better` names.
    pub(super) fn filter(self, ctx: &Context) -> StatFilter {
        let item = ctx.item;
        let roll = self.prop.roll;
        let unique = item.rarity == Some(Rarity::Unique);
        let perfect = match self.better {
            Better::Negative => roll.value <= roll.min,
            _ => roll.value >= roll.max,
        };
        let percent = roll_percent(item, ctx.range, perfect, false);
        let ranged = ranged(
            &roll,
            RangeRule {
                better: self.better,
                dp: self.dp,
                percent,
                delta: unique || self.dp == Decimals::Places(2),
                bounds: unique && roll.min != roll.max,
            },
        );
        let mut filter = StatFilter {
            search: StatSearch {
                min: ranged.min,
                max: ranged.max,
                ..StatSearch::new(Target::Internal(self.id), self.enabled)
            },
            view: StatView {
                roll: Some(ranged.roll),
                ..StatView::new(self.label, self.label, FilterTag::Pseudo)
            },
        };
        hide_constant(&mut filter, item, false);
        filter.view.tag = FilterTag::Property;
        filter.view.sources = self.prop.sources;
        filter.search.enabled = self.enabled;
        if self.hidden.is_some() {
            filter.view.hidden = self.hidden;
        }
        filter
    }
}

#[cfg(test)]
mod tests {
    // Ported from Exiled Exchange 2 renderer/specs/web/price-check/filters/pseudo/item-property.test.ts
    // @ a025aebe (MIT), on a crossbow instead of a PoE 1 fishing rod; and the reload time cases of Kalandra
    // renderer/specs/web/price-check/filters/pseudo/item-property.test.ts @ 32381f70 (AGPL-3.0).
    use super::*;
    use crate::filters::stats::item_stats;
    use crate::fixture_items::{HIGH_DAMAGE_RARE_ITEM, RARE_ITEM};
    use crate::item::{ModifierType, WeaponProps};
    use crate::test_support::{DATA, add_stat, item, parse};

    fn props(item: &Item) -> Vec<StatFilter> {
        let mut ctx = Context::new(item, &DATA, 10.0, item_stats(item).collect());
        filter_item_props(&mut ctx);
        ctx.filters
    }

    fn crossbow(weapon: WeaponProps) -> Item<'static> {
        let mut item = item();
        item.category = Some(ItemCategory::Crossbow);
        item.weapon = Some(weapon);
        item
    }

    fn value(filters: &[StatFilter], id: InternalId) -> f64 {
        let filter = filters
            .iter()
            .find(|f| f.search.target == Target::Internal(id))
            .unwrap_or_else(|| panic!("no {id:?}"));
        filter.view.roll.unwrap().value
    }

    #[test]
    fn nothing_without_weapon_properties() {
        assert!(props(&crossbow(WeaponProps::default())).is_empty());
    }

    #[test]
    fn every_weapon_property_has_a_filter() {
        let filters = props(&crossbow(WeaponProps {
            aps: Some(1.0),
            crit: Some(4.0),
            physical: Some(100.0),
            reload: Some(100.0),
            spirit: Some(100),
            ..WeaponProps::default()
        }));
        assert_eq!(filters.len(), 5);
        // At 20% quality.
        assert_eq!(value(&filters, InternalId::PhysicalDps), 120.0);
        assert_eq!(value(&filters, InternalId::Aps), 1.0);
        assert_eq!(value(&filters, InternalId::Crit), 4.0);
        assert_eq!(value(&filters, InternalId::ReloadTime), 100.0);
        assert_eq!(value(&filters, InternalId::Spirit), 100.0);
    }

    #[test]
    fn each_element_searches_from_its_own_dps() {
        let mut filters = props(&parse(RARE_ITEM.text));
        let edps = filters
            .iter_mut()
            .find(|f| f.search.target == Target::Internal(InternalId::ElementalDps))
            .unwrap();
        let all = edps.search.min.unwrap();
        let Some(Extra::Elemental(elemental)) = edps.search.extra.clone() else {
            panic!("no elements to choose from");
        };
        assert_eq!(elemental.elements().count(), 4);
        let mut sum = 0.0;
        for element in [Element::Fire, Element::Cold, Element::Lightning] {
            edps.search.choose_element(element);
            let min = edps.search.min.unwrap();
            assert!(min > 0.0 && min < all, "{element:?}");
            sum += min;
        }
        // Each is rounded down on its own.
        assert!((all - sum).abs() <= 3.0, "{all} {sum}");
        edps.search.choose_element(Element::Any);
        assert_eq!(edps.search.min, Some(all));
    }

    #[test]
    fn a_small_part_of_the_dps_is_hidden() {
        let state = |physical: f64, fire: f64| {
            let filters = props(&crossbow(WeaponProps {
                aps: Some(1.0),
                physical: Some(physical),
                elemental: Some(fire),
                fire: Some(fire),
                ..WeaponProps::default()
            }));
            [InternalId::PhysicalDps, InternalId::ElementalDps].map(|id| {
                let filter = filters
                    .iter()
                    .find(|f| f.search.target == Target::Internal(id))
                    .unwrap();
                (filter.search.enabled, filter.view.hidden)
            })
        };
        // Physical counts at 20% quality: 120 of 220, 240 of 340, 12 of 112, 120 of 130.
        assert_eq!(state(100.0, 100.0), [(false, None), (true, None)]);
        assert_eq!(state(200.0, 100.0), [(true, None), (true, None)]);
        assert_eq!(
            state(10.0, 100.0),
            [(false, Some(HideReason::PhysicalDps)), (true, None)]
        );
        assert_eq!(
            state(100.0, 10.0),
            [(true, None), (false, Some(HideReason::ElementalDps))]
        );
    }

    #[test]
    fn crit_keeps_two_decimals() {
        let mut item = crossbow(WeaponProps {
            crit: Some(15.95),
            ..WeaponProps::default()
        });
        add_stat(
            &mut item,
            "#% to Critical Hit Chance",
            (4.95, 4.41, 5.0),
            ModifierType::Explicit,
            Some(1),
        );
        let filters = props(&item);
        assert_eq!(filters.len(), 1);
        assert_eq!(value(&filters, InternalId::Crit), 15.95);
    }

    #[test]
    fn attack_speed_keeps_its_decimals() {
        let mut item = crossbow(WeaponProps {
            aps: Some(1.35),
            ..WeaponProps::default()
        });
        add_stat(
            &mut item,
            "#% increased Attack Speed",
            (15.0, 14.0, 16.0),
            ModifierType::Explicit,
            Some(2),
        );
        let filters = props(&item);
        assert_eq!(filters.len(), 1);
        assert_eq!(value(&filters, InternalId::Aps), 1.35);
    }

    fn reload_filter(item: &Item) -> (StatFilter, Vec<String>) {
        let filters = props(item);
        let filter = filters
            .into_iter()
            .find(|f| f.search.target == Target::Internal(InternalId::ReloadTime))
            .unwrap();
        let mut refs: Vec<String> = filter
            .view
            .sources
            .iter()
            .map(|s| item.source_stat(s).unwrap().stat.stat_ref.clone())
            .collect();
        refs.sort();
        (filter, refs)
    }

    #[test]
    fn reload_time_counts_reload_speed() {
        let text = HIGH_DAMAGE_RARE_ITEM
            .text
            .replace(
                "Reload Time: 0.60 (augmented)",
                "Reload Time: 0.50 (augmented)",
            )
            .replace(
                "+7 to Level of all Projectile Skills",
                "24(20-25)% increased Reload speed",
            );
        let item = parse(&text);
        assert_eq!(item.weapon.unwrap().reload, Some(0.5));
        let (filter, refs) = reload_filter(&item);
        let roll = filter.view.roll.unwrap();
        assert_eq!(roll.value, 0.5);
        assert_eq!(
            refs,
            ["#% increased Attack Speed", "#% increased Reload speed"]
        );
        // Kalandra asserts {0.52, 0.5}: both upstreams invert the range, so the search starts at the item's own time.
        assert_eq!((filter.search.min, filter.search.max), (None, Some(0.53)));
    }

    #[test]
    fn reload_time_counts_attack_speed_without_reload_speed() {
        let item = parse(HIGH_DAMAGE_RARE_ITEM.text);
        let (filter, refs) = reload_filter(&item);
        assert_eq!(refs, ["#% increased Attack Speed"]);
        assert_eq!((filter.search.min, filter.search.max), (None, Some(0.61)));
    }

    #[test]
    fn every_ref_is_in_the_data() {
        let all = [
            q20::ARMOUR,
            q20::EVASION,
            q20::ENERGY_SHIELD,
            q20::PHYSICAL_DAMAGE,
            q20::WARD,
            q20::ATTACK_SPEED,
            q20::ELEMENTAL_DAMAGE,
            q20::CRIT_CHANCE,
            q20::RELOAD_SPEED,
            q20::SPIRIT,
            q20::BLOCK,
        ];
        for stat in all.iter().flat_map(|s| s.flat.iter().chain(s.incr)) {
            assert!(DATA.stat_entry_by_ref(stat).is_some(), "{stat}");
        }
    }
}
