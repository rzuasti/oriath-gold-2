// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/util.ts and the roll parts of
// create-stat-filters.ts (calculatedStatToFilter, filterFillMinMax, filterAdjustmentForNegate) @ a025aebe (MIT).
//! Roll maths: rounding, the range a search starts with, and negated stats.

use super::model::{FilterRoll, Range};
use crate::data::{Better, Decimals};
use crate::item::StatRoll;
use crate::rounding::{ceiled, floored, truncated};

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

fn decimal_places(value: f64, dp: Decimals) -> i32 {
    match dp {
        Decimals::Places(places) => places.into(),
        Decimals::None => 0,
        Decimals::Auto if value.abs() >= 10.0 => 0,
        Decimals::Auto if value.abs() < 2.3 => 2,
        Decimals::Auto => 1,
    }
}

/// The roll cut to its decimal places.
fn round_roll(value: f64, dp: Decimals) -> f64 {
    truncated(value, decimal_places(value, dp))
}

/// `value` moved by `percent` of itself, rounded down (`up` false) or up to its decimal places.
fn percent_roll(value: f64, percent: f64, up: bool, dp: Decimals) -> f64 {
    round_to(value, value + value.abs() * percent / 100.0, up, dp)
}

/// `value` moved by `percent` of `delta`, rounded as [`percent_roll`].
fn percent_roll_delta(value: f64, delta: f64, percent: f64, up: bool, dp: Decimals) -> f64 {
    round_to(value, value + delta * percent / 100.0, up, dp)
}

/// The value as the panel writes it: to its decimal places, without trailing zeros.
pub fn roll_text(value: f64, dp: Decimals) -> String {
    let places = decimal_places(value, dp).max(0) as usize;
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// `result` rounded to the decimal places of `value`.
fn round_to(value: f64, result: f64, up: bool, dp: Decimals) -> f64 {
    let places = decimal_places(value, dp);
    if up {
        ceiled(result, places)
    } else {
        floored(result, places)
    }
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
            bounds: rule.bounds.then_some(bounds),
            dp,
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
        if let Some(bounds) = &mut roll.bounds {
            *bounds = flip(*bounds);
        }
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
        // Values that are no exact binary fraction keep their last decimal.
        assert_eq!(round_roll(1.15, Decimals::Auto), 1.15);
        assert_eq!(round_roll(4.1, Decimals::Places(2)), 4.1);
    }

    #[test]
    fn rolls_are_written_to_their_decimal_places() {
        for (value, dp, text) in [
            (1.35, Decimals::Auto, "1.35"),
            (1.5, Decimals::Auto, "1.5"),
            (2.5, Decimals::Auto, "2.5"),
            (15.95, Decimals::Places(2), "15.95"),
            (16.0, Decimals::Places(2), "16"),
            (120.0, Decimals::Auto, "120"),
            (-25.0, Decimals::None, "-25"),
        ] {
            assert_eq!(roll_text(value, dp), text);
        }
    }

    #[test]
    fn percent_rolls_round_outwards() {
        assert_eq!(percent_roll(100.0, -10.0, false, Decimals::None), 90.0);
        assert_eq!(percent_roll(100.0, 10.0, true, Decimals::None), 110.0);
        assert_eq!(percent_roll(25.0, -10.0, false, Decimals::None), 22.0);
        assert_eq!(percent_roll(-25.0, -10.0, false, Decimals::None), -28.0);
        assert_eq!(percent_roll(1.35, -10.0, false, Decimals::Auto), 1.21);
        // A roll at its own decimal places is its own bound.
        assert_eq!(percent_roll(1.0, 0.0, true, Decimals::None), 1.0);
        assert_eq!(percent_roll(-1.0, 0.0, true, Decimals::None), -1.0);
        assert_eq!(percent_roll(0.6, 0.0, true, Decimals::Auto), 0.6);
        assert_eq!(percent_roll(2.01, 0.0, false, Decimals::Auto), 2.01);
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
        let higher = ranged(&roll(100.0, 95.0, 100.0), rule(Better::Positive, 10.0));
        assert_eq!(higher.min, Some(95.0));
        let lower = ranged(&roll(100.0, 100.0, 105.0), rule(Better::Negative, 10.0));
        assert_eq!(lower.max, Some(105.0));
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
            ranged.roll.bounds,
            Some(Range {
                min: -30.0,
                max: -10.0
            })
        );
        assert_eq!((ranged.min, ranged.max), (None, Some(-18.0)));
        assert!(ranged.invert);
    }
}
