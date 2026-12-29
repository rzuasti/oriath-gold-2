//! Rounding to decimal places without the errors of binary fractions.

/// `value` moved up by `places` decimal places. A product that misses a whole number only by float error is that
/// number: 1.15 gives 115, where the multiplication alone gives 114.99999999999999.
fn shifted(value: f64, places: i32) -> f64 {
    let shifted = value * 10f64.powi(places);
    let nearest = shifted.round();
    if (shifted - nearest).abs() <= nearest.abs().max(1.0) * 1e-9 {
        nearest
    } else {
        shifted
    }
}

/// `value` cut to `places` decimal places.
pub fn truncated(value: f64, places: i32) -> f64 {
    shifted(value, places).trunc() / 10f64.powi(places)
}

/// `value` rounded down to `places` decimal places.
pub fn floored(value: f64, places: i32) -> f64 {
    shifted(value, places).floor() / 10f64.powi(places)
}

/// `value` rounded up to `places` decimal places.
pub fn ceiled(value: f64, places: i32) -> f64 {
    shifted(value, places).ceil() / 10f64.powi(places)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_at_its_decimal_places_stays() {
        // Each of these loses or gains a step when the product is cut or raised as it is.
        for value in [0.29, 0.57, 0.6, 1.15, 2.01, 4.1, 8.03, 19.99] {
            assert_eq!(truncated(value, 2), value, "{value}");
            assert_eq!(floored(value, 2), value, "{value}");
            assert_eq!(ceiled(value, 2), value, "{value}");
            assert_eq!(truncated(-value, 2), -value, "{value}");
        }
        for value in [-1.0, 0.0, 1.0, 2.0, 150.0] {
            assert_eq!(ceiled(value, 0), value);
            assert_eq!(floored(value, 0), value);
        }
    }

    #[test]
    fn rounds_towards_the_named_side() {
        assert_eq!(truncated(1.359, 2), 1.35);
        assert_eq!(truncated(-1.359, 2), -1.35);
        assert_eq!(floored(-1.359, 2), -1.36);
        assert_eq!(ceiled(1.351, 2), 1.36);
        assert_eq!(floored(22.5, 0), 22.0);
        assert_eq!(ceiled(22.5, 0), 23.0);
        assert_eq!(ceiled(22.000001, 0), 23.0);
    }
}
