// Ported from Exiled Exchange 2 renderer/src/parser/calc-q20.ts @ a025aebe (MIT), with the reload speed of
// Kalandra renderer/src/parser/calc-q20.ts @ 32381f70 (AGPL-3.0).
//! Item properties worked back to their base: at 20% quality, and the range the item's modifiers allow.

use super::stat::stat_sources_total;
use crate::item::{Item, StatRoll, StatSource};
use crate::names::stats::{ADDS_COLD, ADDS_FIRE, ADDS_LIGHTNING};

/// Stats that add to a property: flat ones, and percent increases.
#[derive(Debug, Clone, Copy)]
pub struct PropStats {
    pub flat: &'static [&'static str],
    pub incr: &'static [&'static str],
}

pub const ARMOUR: PropStats = PropStats {
    flat: &["# to Armour"],
    incr: &[
        "#% increased Armour",
        "#% increased Armour and Energy Shield",
        "#% increased Armour and Evasion",
        "#% increased Armour, Evasion and Energy Shield",
    ],
};

pub const EVASION: PropStats = PropStats {
    flat: &["# to Evasion Rating"],
    incr: &[
        "#% increased Evasion Rating",
        "#% increased Armour and Evasion",
        "#% increased Evasion and Energy Shield",
        "#% increased Armour, Evasion and Energy Shield",
    ],
};

pub const ENERGY_SHIELD: PropStats = PropStats {
    flat: &["# to maximum Energy Shield"],
    incr: &[
        "#% increased Energy Shield",
        "#% increased Armour and Energy Shield",
        "#% increased Evasion and Energy Shield",
        "#% increased Armour, Evasion and Energy Shield",
    ],
};

pub const PHYSICAL_DAMAGE: PropStats = PropStats {
    flat: &["Adds # to # Physical Damage"],
    incr: &["#% increased Physical Damage"],
};

pub const WARD: PropStats = PropStats {
    flat: &["# to maximum Runic Ward"],
    incr: &["#% increased Runic Ward"],
};

pub const ATTACK_SPEED: PropStats = PropStats {
    flat: &[],
    incr: &["#% increased Attack Speed"],
};

pub const ELEMENTAL_DAMAGE: PropStats = PropStats {
    flat: &[ADDS_LIGHTNING, ADDS_COLD, ADDS_FIRE],
    incr: &[],
};

pub const FIRE_DAMAGE: PropStats = PropStats {
    flat: &[ADDS_FIRE],
    incr: &[],
};

pub const COLD_DAMAGE: PropStats = PropStats {
    flat: &[ADDS_COLD],
    incr: &[],
};

pub const LIGHTNING_DAMAGE: PropStats = PropStats {
    flat: &[ADDS_LIGHTNING],
    incr: &[],
};

pub const CRIT_CHANCE: PropStats = PropStats {
    flat: &["#% to Critical Hit Chance"],
    incr: &["#% increased Critical Hit Chance"],
};

/// Kalandra counts reload speed too.
pub const RELOAD_SPEED: PropStats = PropStats {
    flat: &[],
    incr: &["#% increased Attack Speed", "#% increased Reload speed"],
};

pub const SPIRIT: PropStats = PropStats {
    flat: &[],
    incr: &["#% increased Spirit"],
};

pub const BLOCK: PropStats = PropStats {
    flat: &[],
    incr: &["#% increased Block chance"],
};

/// A property as a roll, with the modifiers that change it.
#[derive(Debug, Clone, PartialEq)]
pub struct PropRoll {
    pub roll: StatRoll,
    pub sources: Vec<StatSource>,
}

/// The property at 20% quality (or the item's quality when higher, or when it cannot change).
pub fn at_20_quality(total: f64, stats: PropStats, item: &Item) -> Option<PropRoll> {
    let (incr, flat, sources) = base(stats, item);
    let quality = item.quality.unwrap_or(0) as f64;
    let base = flat_of(total, incr.value, quality, false) - flat.value;
    let quality = if item.is_modifiable() {
        quality.max(20.0)
    } else {
        quality
    };
    let roll = flat.zip(incr, |flat, incr| {
        increased(base + flat, incr, quality, false)
    });
    let sources = sources
        .into_iter()
        .map(|s| StatSource {
            contributes: None,
            ..s
        })
        .collect();
    finite(roll).then_some(PropRoll { roll, sources })
}

/// The property with the lowest and highest rolls of its modifiers. `inverted`: lower is better (reload time).
pub fn bounds(total: f64, stats: PropStats, item: &Item, inverted: bool) -> Option<PropRoll> {
    let (incr, flat, sources) = base(stats, item);
    let base = flat_of(total, incr.value, 0.0, inverted) - flat.value;
    let rolled = flat.zip(incr, |flat, incr| {
        increased(base + flat, incr, 0.0, inverted)
    });
    // Inverted, the lowest rolls give the highest value.
    let roll = StatRoll {
        min: rolled.min.min(rolled.max),
        max: rolled.min.max(rolled.max),
        ..rolled
    };
    let sources = match (stats.flat.is_empty(), stats.incr.is_empty()) {
        (false, false) => sources
            .into_iter()
            .map(|s| StatSource {
                contributes: None,
                ..s
            })
            .collect(),
        // Each increase as its share of the base.
        (true, false) => sources
            .into_iter()
            .map(|s| StatSource {
                contributes: s
                    .contributes
                    .map(|c| c.map(|percent| base * percent / 100.0)),
                ..s
            })
            .collect(),
        _ => sources,
    };
    finite(roll).then_some(PropRoll { roll, sources })
}

/// The item's increases and flat additions to a property, and their sources.
fn base(stats: PropStats, item: &Item) -> (StatRoll, StatRoll, Vec<StatSource>) {
    let zero = StatRoll::fixed(0.0);
    let (mut incr, mut flat, mut sources) = (zero, zero, Vec::new());
    for sum in &item.stats {
        let total = if stats.flat.contains(&sum.stat.stat_ref.as_str()) {
            &mut flat
        } else if stats.incr.contains(&sum.stat.stat_ref.as_str()) {
            &mut incr
        } else {
            continue;
        };
        // A single source without a roll adds nothing.
        if let Some(roll) = stat_sources_total(&sum.sources) {
            *total += roll;
        }
        sources.extend_from_slice(&sum.sources);
    }
    (incr, flat, sources)
}

/// The flat value before increases.
fn flat_of(total: f64, incr_pct: f64, more_pct: f64, inverted: bool) -> f64 {
    if inverted {
        return increased(total, incr_pct, more_pct, false);
    }
    total / (1.0 + more_pct / 100.0) / (1.0 + incr_pct / 100.0)
}

/// The value after increases.
pub fn increased(flat: f64, incr_pct: f64, more_pct: f64, inverted: bool) -> f64 {
    if inverted {
        return flat_of(flat, incr_pct, more_pct, false);
    }
    flat * (1.0 + incr_pct / 100.0) * (1.0 + more_pct / 100.0)
}

fn finite(roll: StatRoll) -> bool {
    let ok = roll.value.is_finite() && roll.min.is_finite() && roll.max.is_finite();
    if !ok {
        tracing::debug!(?roll, "property roll is not finite");
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn increases_undo_and_redo() {
        assert_eq!(flat_of(150.0, 50.0, 0.0, false), 100.0);
        assert_eq!(increased(100.0, 50.0, 20.0, false), 180.0);
        // Reload time shrinks with increases.
        assert_eq!(increased(0.75, 50.0, 0.0, true), 0.5);
        assert_eq!(flat_of(0.5, 50.0, 0.0, true), 0.75);
    }

    #[test]
    fn a_minus_100_percent_increase_drops_the_property() {
        use crate::item::ModifierType;
        use crate::test_support::{add_stat, item};
        let mut item = item();
        add_stat(
            &mut item,
            "#% increased Armour",
            (-100.0, -100.0, -100.0),
            ModifierType::Explicit,
            None,
        );
        assert_eq!(at_20_quality(100.0, ARMOUR, &item), None);
        assert_eq!(bounds(100.0, ARMOUR, &item, false), None);
    }
}
