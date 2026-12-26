// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/util.ts and the roll parts of
// create-stat-filters.ts (calculatedStatToFilter, filterFillMinMax, filterAdjustmentForNegate) @ a025aebe (MIT).
//! Roll maths: rounding, the range a search starts with, and negated stats.

use super::model::{FilterRoll, Range};
use crate::data::{Better, Decimals};
use crate::item::StatRoll;

/// A filter's roll and the range its search starts with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ranged {
    pub roll: FilterRoll,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// The trade site counts the roll with the opposite sign.
    pub invert: bool,
}

/// How the search range around a roll is made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangeRule {
    pub better: Better,
    pub dp: Decimals,
    /// Percent around the roll.
    pub percent: f64,
    /// Percent of the stat's roll range instead of the roll.
    pub delta: bool,
    /// Show the stat's roll range.
    pub bounds: bool,
}

pub fn decimal_places(value: f64, dp: Decimals) -> i32 {
    match dp {
        Decimals::Places(places) => places.into(),
        Decimals::None => 0,
        Decimals::Auto if value.abs() >= 10.0 => 0,
        Decimals::Auto if value.abs() < 2.3 => 2,
        Decimals::Auto => 1,
    }
}

/// The roll cut to its decimal places.
pub fn round_roll(value: f64, dp: Decimals) -> f64 {
    let rounding = 10f64.powi(decimal_places(value, dp));
    (value * rounding).trunc() / rounding
}

/// `value` moved by `percent` of itself, rounded down (`up` false) or up to its decimal places.
pub fn percent_roll(value: f64, percent: f64, up: bool, dp: Decimals) -> f64 {
    round_to(value, value + value.abs() * percent / 100.0, up, dp)
}

/// `value` moved by `percent` of `delta`, rounded as [`percent_roll`].
pub fn percent_roll_delta(value: f64, delta: f64, percent: f64, up: bool, dp: Decimals) -> f64 {
    round_to(value, value + delta * percent / 100.0, up, dp)
}

/// `result` rounded to the decimal places of `value`.
fn round_to(value: f64, result: f64, up: bool, dp: Decimals) -> f64 {
    let rounding = 10f64.powi(decimal_places(value, dp));
    let scaled = (result + f64::EPSILON) * rounding;
    (if up { scaled.ceil() } else { scaled.floor() }) / rounding
}

/// The filter roll of a stat roll, with the range its search starts with.
pub fn ranged(roll: &StatRoll, rule: RangeRule) -> Ranged {
    let dp = rule.dp;
    let bounds = Range {
        min: percent_roll(roll.min, 0.0, false, dp),
        max: percent_roll(roll.max, 0.0, true, dp),
    };
    let mut default = if rule.better == Better::Neutral {
        Range {
            min: roll.value,
            max: roll.value,
        }
    } else if rule.delta {
        let delta = roll.max - roll.min;
        Range {
            min: percent_roll_delta(roll.value, delta, -rule.percent, false, dp),
            max: percent_roll_delta(roll.value, delta, rule.percent, true, dp),
        }
    } else {
        Range {
            min: percent_roll(roll.value, -rule.percent, false, dp),
            max: percent_roll(roll.value, rule.percent, true, dp),
        }
    };
    default.min = default.min.max(bounds.min);
    default.max = default.max.min(bounds.max);

    let (min, max) = match rule.better {
        Better::Positive => (Some(default.min), None),
        Better::Negative => (None, Some(default.max)),
        Better::Neutral => (Some(default.min), Some(default.max)),
    };
    Ranged {
        roll: FilterRoll {
            value: round_roll(roll.value, dp),
            default,
            bounds: rule.bounds.then_some(bounds),
            dp,
            negated: false,
        },
        min,
        max,
        invert: false,
    }
}

impl Ranged {
    /// The same filter for a line that reads as the negative of its stat ("reduced"): signs flip, min and max swap.
    pub fn negate(&mut self) {
        self.invert = !self.invert;
        let roll = &mut self.roll;
        roll.negated = true;
        if let Some(bounds) = &mut roll.bounds {
            *bounds = flip(*bounds);
        }
        roll.default = flip(roll.default);
        roll.value = -roll.value;
        (self.min, self.max) = (self.max.map(|v| -v), self.min.map(|v| -v));
    }
}

fn flip(range: Range) -> Range {
    Range {
        min: -range.max,
        max: -range.min,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roll(value: f64, min: f64, max: f64) -> StatRoll {
        StatRoll {
            value,
            min,
            max,
            option: None,
        }
    }

    fn rule(better: Better, percent: f64) -> RangeRule {
        RangeRule {
            better,
            dp: Decimals::None,
            percent,
            delta: false,
            bounds: false,
        }
    }

    #[test]
    fn decimals_follow_the_size_of_the_value() {
        assert_eq!(decimal_places(15.0, Decimals::Auto), 0);
        assert_eq!(decimal_places(2.3, Decimals::Auto), 1);
        assert_eq!(decimal_places(2.29, Decimals::Auto), 2);
        assert_eq!(decimal_places(-1.5, Decimals::Auto), 2);
        assert_eq!(decimal_places(0.5, Decimals::None), 0);
        assert_eq!(decimal_places(150.0, Decimals::Places(2)), 2);
        assert_eq!(round_roll(1.359, Decimals::Auto), 1.35);
        assert_eq!(round_roll(-1.359, Decimals::Auto), -1.35);
        assert_eq!(round_roll(15.95, Decimals::Places(2)), 15.95);
    }

    #[test]
    fn percent_rolls_round_outwards() {
        assert_eq!(percent_roll(100.0, -10.0, false, Decimals::None), 90.0);
        assert_eq!(percent_roll(100.0, 10.0, true, Decimals::None), 110.0);
        assert_eq!(percent_roll(25.0, -10.0, false, Decimals::None), 22.0);
        assert_eq!(percent_roll(-25.0, -10.0, false, Decimals::None), -28.0);
        assert_eq!(percent_roll(1.35, -10.0, false, Decimals::Auto), 1.21);
        assert_eq!(
            percent_roll_delta(50.0, 20.0, -10.0, false, Decimals::None),
            48.0
        );
    }

    #[test]
    fn the_range_starts_on_the_better_side() {
        let higher = ranged(&roll(100.0, 80.0, 120.0), rule(Better::Positive, 10.0));
        assert_eq!((higher.min, higher.max), (Some(90.0), None));
        let lower = ranged(&roll(100.0, 80.0, 120.0), rule(Better::Negative, 10.0));
        assert_eq!((lower.min, lower.max), (None, Some(110.0)));
        let neutral = ranged(&roll(100.0, 80.0, 120.0), rule(Better::Neutral, 10.0));
        assert_eq!((neutral.min, neutral.max), (Some(100.0), Some(100.0)));
    }

    #[test]
    fn the_default_stays_inside_the_rolls_range() {
        let ranged = ranged(&roll(100.0, 95.0, 100.0), rule(Better::Positive, 10.0));
        assert_eq!(
            ranged.roll.default,
            Range {
                min: 95.0,
                max: 100.0
            }
        );
    }

    #[test]
    fn unique_ranges_take_a_share_of_the_rolls_range() {
        let rule = RangeRule {
            delta: true,
            bounds: true,
            ..rule(Better::Positive, 10.0)
        };
        let ranged = ranged(&roll(50.0, 40.0, 60.0), rule);
        assert_eq!(ranged.min, Some(48.0));
        assert_eq!(
            ranged.roll.bounds,
            Some(Range {
                min: 40.0,
                max: 60.0
            })
        );
    }

    #[test]
    fn negating_flips_signs_and_sides() {
        let rule = RangeRule {
            bounds: true,
            ..rule(Better::Positive, 10.0)
        };
        let mut ranged = ranged(&roll(20.0, 10.0, 30.0), rule);
        ranged.negate();
        assert_eq!(ranged.roll.value, -20.0);
        assert_eq!(
            ranged.roll.default,
            Range {
                min: -22.0,
                max: -18.0
            }
        );
        assert_eq!(
            ranged.roll.bounds,
            Some(Range {
                min: -30.0,
                max: -10.0
            })
        );
        assert_eq!((ranged.min, ranged.max), (None, Some(-18.0)));
        assert!(ranged.invert && ranged.roll.negated);
    }
}
