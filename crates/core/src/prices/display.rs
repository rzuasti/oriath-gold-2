// Ported from Kalandra renderer/src/web/background/Prices.ts (autoCurrency, displayRounding) and
// renderer/src/web/price-check/trade/suggested-price.ts (suggestedPriceText) @ 32381f70 (AGPL-3.0).
//! A value in divines as the panel writes it: in divines, Exalted Orbs or Chaos Orbs, rounded for reading.

use serde::Serialize;

/// From this share of a Chaos Orb on, a value is written as one.
const ONE_CHAOS: f64 = 0.95;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Orb {
    Divine,
    Exalted,
    Chaos,
}

impl Orb {
    pub fn abbrev(self) -> &'static str {
        match self {
            Self::Divine => "div",
            Self::Exalted => "ex",
            Self::Chaos => "c",
        }
    }
}

/// A value in one orb.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Shown {
    pub amount: f64,
    pub orb: Orb,
}

impl Shown {
    /// `12 div`, `3.5 ex`.
    pub fn text(self) -> String {
        format!("{} {}", rounded(self.amount), self.orb.abbrev())
    }
}

/// Exalted and Chaos Orbs per divine, from the price file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rates {
    pub exalted: f64,
    pub chaos: f64,
}

/// Divines from about one up; below, the more valuable of Exalted and Chaos Orbs, in chaos from one on.
pub fn shown(divines: f64, rates: Rates) -> Shown {
    let exalted = divines * rates.exalted;
    if exalted > rates.exalted * 0.94 {
        let amount = if exalted < rates.exalted * 1.06 {
            1.0
        } else {
            divines
        };
        return Shown {
            amount,
            orb: Orb::Divine,
        };
    }
    let chaos = divines * rates.chaos;
    if chaos >= ONE_CHAOS && chaos < exalted {
        return Shown {
            amount: chaos.max(1.0),
            orb: Orb::Chaos,
        };
    }
    Shown {
        amount: exalted,
        orb: Orb::Exalted,
    }
}

/// One decimal below 10, whole numbers from 10 on.
pub fn rounded(value: f64) -> String {
    if value.abs() < 10.0 {
        let tenths = (value * 10.0).round() / 10.0;
        format!("{tenths}")
    } else {
        format!("{}", value.round())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: Rates = Rates {
        exalted: 400.0,
        chaos: 25.0,
    };

    fn text(divines: f64, rates: Rates) -> String {
        shown(divines, rates).text()
    }

    #[test]
    fn writes_about_one_divine_as_one() {
        assert_eq!(text(0.95, RATES), "1 div");
        assert_eq!(text(1.05, RATES), "1 div");
        assert_eq!(text(1.2, RATES), "1.2 div");
        assert_eq!(text(150.0, RATES), "150 div");
    }

    #[test]
    fn writes_less_than_a_divine_in_chaos_orbs_while_a_chaos_is_worth_more() {
        assert_eq!(text(0.5, RATES), "13 c");
        assert_eq!(text(0.038, RATES), "1 c");
    }

    #[test]
    fn writes_less_than_one_chaos_in_exalted_orbs() {
        assert_eq!(text(0.01, RATES), "4 ex");
        assert_eq!(text(0.0001, RATES), "0 ex");
    }

    #[test]
    fn writes_exalted_orbs_while_a_chaos_is_worth_less() {
        let early = Rates {
            exalted: 20.0,
            chaos: 40.0,
        };
        assert_eq!(text(0.1, early), "2 ex");
    }

    #[test]
    fn rounds_to_one_decimal_below_ten() {
        assert_eq!(rounded(3.24), "3.2");
        assert_eq!(rounded(3.0), "3");
        assert_eq!(rounded(12.6), "13");
    }
}
