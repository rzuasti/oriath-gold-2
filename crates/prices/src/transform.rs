// Ported from Kalandra priceService/price_service/transform.py @ 32381f70 (AGPL-3.0).
//! Turns poe.ninja overview responses into price file lines and rates, all in divines.

use std::collections::BTreeMap;

use og_core::prices::{Core, Line, Sparkline};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TransformError {
    #[error("exchange response has no core")]
    NoCore,
    #[error("exchange core needs rates, primary and secondary")]
    CoreShape,
    #[error("exchange core in {0} has no divine rate")]
    CoreWithoutDivine(String),
    #[error("core in {0} has no divine rate to convert its lines")]
    LinesWithoutDivine(String),
    #[error("a value in divines is not a finite number")]
    NotFinite,
}

/// Divines per unit of the response's primary currency, if known.
pub fn divine_factor(response: &Value) -> Option<f64> {
    let core = response.get("core")?.as_object()?;
    if core.get("primary").and_then(Value::as_str) == Some("divine") {
        return Some(1.0);
    }
    let rate = core.get("rates")?.as_object()?.get("divine")?.as_f64()?;
    (rate > 0.0).then_some(rate)
}

/// The exchange rates as units per divine.
pub fn core(response: &Value) -> Result<Core, TransformError> {
    let core = response
        .get("core")
        .and_then(Value::as_object)
        .ok_or(TransformError::NoCore)?;
    let (Some(rates), Some(primary), Some(secondary)) = (
        core.get("rates").and_then(Value::as_object),
        core.get("primary").and_then(Value::as_str),
        core.get("secondary").and_then(Value::as_str),
    ) else {
        return Err(TransformError::CoreShape);
    };
    let mut numbers: BTreeMap<String, f64> = rates
        .iter()
        .filter_map(|(name, rate)| Some((name.clone(), rate.as_f64()?)))
        .collect();
    if numbers.len() < rates.len() {
        let odd: Vec<&String> = rates.keys().filter(|n| !numbers.contains_key(*n)).collect();
        tracing::warn!(?odd, "exchange core rates are not numbers and are left out");
    }
    if primary == "divine" {
        return Ok(Core {
            rates: numbers,
            primary: primary.to_owned(),
            secondary: secondary.to_owned(),
        });
    }
    let factor = divine_factor(response)
        .ok_or_else(|| TransformError::CoreWithoutDivine(primary.to_owned()))?;
    numbers.remove("divine");
    let mut converted = BTreeMap::new();
    for (name, rate) in numbers {
        converted.insert(name, finite(rate / factor)?);
    }
    converted.insert(primary.to_owned(), finite(1.0 / factor)?);
    Ok(Core {
        rates: converted,
        primary: "divine".to_owned(),
        secondary: primary.to_owned(),
    })
}

/// Exchange lines joined with their item names, skipping lines without a named item or a value.
pub fn exchange_lines(response: &Value) -> Result<Vec<Line>, TransformError> {
    let entries = objects(response, "lines");
    let factor = lines_factor(response, &entries)?;
    let mut items: BTreeMap<&str, &Map<String, Value>> = BTreeMap::new();
    for item in objects(response, "items") {
        if let Some(id) = item.get("id").and_then(Value::as_str) {
            items.insert(id, item);
        }
    }
    let mut lines = Vec::new();
    for line in entries {
        let Some(id) = line.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(item) = items.get(id) else {
            continue;
        };
        let (Some(name), Some(value)) = (
            item.get("name").and_then(Value::as_str),
            line.get("primaryValue").and_then(Value::as_f64),
        ) else {
            continue;
        };
        let volume = match line.get("volumePrimaryValue").and_then(Value::as_f64) {
            Some(volume) => Some(finite(volume * factor)?),
            None => None,
        };
        lines.push(Line {
            name: name.to_owned(),
            variant: None,
            primary_value: finite(value * factor)?,
            details_id: text(item, "detailsId"),
            id: Some(id.to_owned()),
            volume_primary_value: volume,
            max_volume_currency: text(line, "maxVolumeCurrency"),
            max_volume_rate: line.get("maxVolumeRate").and_then(Value::as_f64),
            sparkline: sparkline(line.get("sparkline")),
        });
    }
    Ok(lines)
}

/// Stash lines with their variant (or base type), skipping lines without a name or a value.
pub fn stash_lines(response: &Value) -> Result<Vec<Line>, TransformError> {
    let entries = objects(response, "lines");
    let factor = lines_factor(response, &entries)?;
    let mut lines = Vec::new();
    for line in entries {
        let (Some(name), Some(value)) = (
            line.get("name").and_then(Value::as_str),
            line.get("primaryValue").and_then(Value::as_f64),
        ) else {
            continue;
        };
        // An empty or missing variant falls back to the base type.
        let variant = line
            .get("variant")
            .filter(|v| truthy(v))
            .or_else(|| line.get("baseType"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        lines.push(Line {
            name: name.to_owned(),
            variant,
            primary_value: finite(value * factor)?,
            details_id: text(line, "detailsId"),
            id: None,
            volume_primary_value: None,
            max_volume_currency: None,
            max_volume_rate: None,
            sparkline: sparkline(line.get("sparkLine")),
        });
    }
    Ok(lines)
}

fn lines_factor(response: &Value, lines: &[&Map<String, Value>]) -> Result<f64, TransformError> {
    match divine_factor(response) {
        Some(factor) => Ok(factor),
        None if lines.is_empty() => Ok(1.0),
        None => {
            let primary = response
                .get("core")
                .and_then(|c| c.get("primary"))
                .and_then(Value::as_str)
                .unwrap_or("an unknown currency");
            Err(TransformError::LinesWithoutDivine(primary.to_owned()))
        }
    }
}

/// The objects in a response's list; a missing list is empty, and so is a value of another type, with a warning.
fn objects<'a>(response: &'a Value, key: &str) -> Vec<&'a Map<String, Value>> {
    match response.get(key) {
        None => Vec::new(),
        Some(Value::Array(values)) => values.iter().filter_map(Value::as_object).collect(),
        Some(other) => {
            let kind = match other {
                Value::Null => "null",
                Value::Bool(_) => "a boolean",
                Value::Number(_) => "a number",
                Value::String(_) => "a string",
                Value::Object(_) => "an object",
                Value::Array(_) => "a list",
            };
            tracing::warn!(key, kind, "not a list, so it is read as empty");
            Vec::new()
        }
    }
}

fn text(object: &Map<String, Value>, key: &str) -> Option<String> {
    object.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// A sparkline of the expected shape, else the empty one.
fn sparkline(value: Option<&Value>) -> Sparkline {
    value
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

/// Python's truthiness, for the `variant or baseType` choice.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn finite(value: f64) -> Result<f64, TransformError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(TransformError::NotFinite)
    }
}

#[cfg(test)]
mod tests {
    // Ported from Kalandra priceService/tests/test_transform.py @ 32381f70 (AGPL-3.0).
    use serde_json::json;

    use super::*;
    use crate::ninja::fake::fixture;

    fn response(name: &str) -> Value {
        serde_json::from_str(&fixture(name)).unwrap()
    }

    fn names(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|l| l.name.as_str()).collect()
    }

    const CURRENCY_NAMES: [&str; 3] = ["Orb of Alchemy", "Exalted Orb", "Chaos Orb"];

    #[test]
    fn joins_lines_with_item_names() {
        let lines = exchange_lines(&response("exchange_currency.json")).unwrap();
        assert_eq!(names(&lines), CURRENCY_NAMES);
        assert_eq!(lines[1].details_id.as_deref(), Some("exalted-orb"));
        assert_eq!(lines[1].id.as_deref(), Some("exalted"));
        assert_eq!(lines[1].max_volume_currency.as_deref(), Some("divine"));
        assert!(!lines[1].sparkline.data.is_empty());
    }

    #[test]
    fn reads_a_null_items_or_lines_as_empty() {
        for key in ["items", "lines"] {
            let mut response = response("exchange_currency.json");
            response[key] = Value::Null;
            assert_eq!(exchange_lines(&response).unwrap(), [], "{key}");
        }
    }

    #[test]
    fn skips_lines_without_an_item_or_a_numeric_value() {
        let mut response = response("exchange_currency.json");
        let lines = response["lines"].as_array_mut().unwrap();
        lines.push(json!({"id": "unknown", "primaryValue": 1}));
        lines.push(json!({"id": "alch", "primaryValue": true}));
        lines.push(json!("not a line"));
        assert_eq!(exchange_lines(&response).unwrap().len(), 3);
    }

    #[test]
    fn skips_items_and_lines_without_a_string_id() {
        let pairs = [
            (json!({"name": "No id"}), json!({"primaryValue": 1})),
            (
                json!({"id": null, "name": "Null id"}),
                json!({"id": null, "primaryValue": 1}),
            ),
            (
                json!({"id": ["x"], "name": "List id"}),
                json!({"id": "x", "primaryValue": 1}),
            ),
            (
                json!({"id": "x", "name": "Named"}),
                json!({"id": ["x"], "primaryValue": 1}),
            ),
        ];
        for (item, line) in pairs {
            let mut response = response("exchange_currency.json");
            response["items"].as_array_mut().unwrap().push(item.clone());
            response["lines"].as_array_mut().unwrap().push(line);
            let lines = exchange_lines(&response).unwrap();
            assert_eq!(names(&lines), CURRENCY_NAMES, "{item}");
        }
    }

    #[test]
    fn core_drops_the_item_list() {
        let core = core(&response("exchange_currency.json")).unwrap();
        assert_eq!(core.primary, "divine");
        assert_eq!(core.secondary, "chaos");
        assert_eq!(
            core.rates,
            BTreeMap::from([("exalted".into(), 541.6), ("chaos".into(), 8.53)])
        );
    }

    #[test]
    fn core_keeps_only_the_rates_that_are_numbers() {
        let odd = json!({"flag": true, "tiers": {"high": "x"}, "mirror": "n/a"});
        let cases = [
            (
                "divine",
                json!({"exalted": 541.6, "chaos": 8.53}),
                [("exalted", 541.6), ("chaos", 8.53)],
            ),
            (
                "exalted",
                json!({"chaos": 3, "divine": 0.5}),
                [("chaos", 6.0), ("exalted", 2.0)],
            ),
        ];
        for (primary, rates, expected) in cases {
            let mut all = rates.as_object().unwrap().clone();
            all.extend(odd.as_object().unwrap().clone());
            let response =
                json!({"core": {"rates": all, "primary": primary, "secondary": "chaos"}});
            let core = core(&response).unwrap();
            let expected: BTreeMap<String, f64> = expected
                .iter()
                .map(|(n, r)| ((*n).to_owned(), *r))
                .collect();
            assert_eq!(core.rates, expected, "{primary}");
        }
    }

    #[test]
    fn core_requires_rates_and_currencies() {
        let responses = [
            json!({}),
            json!({"core": {"rates": {}, "primary": null, "secondary": "chaos"}}),
            json!({"core": {"rates": {"chaos": 3}, "primary": "exalted", "secondary": "chaos"}}),
        ];
        for response in responses {
            assert!(core(&response).is_err(), "{response}");
        }
    }

    #[test]
    fn core_in_exalted_becomes_rates_per_divine() {
        let core = core(&response("hardcore_exchange_currency.json")).unwrap();
        assert_eq!(
            core,
            Core {
                rates: BTreeMap::from([
                    ("chaos".into(), 39.99759990399616),
                    ("exalted".into(), 120.00480019200768)
                ]),
                primary: "divine".into(),
                secondary: "exalted".into(),
            }
        );
    }

    #[test]
    fn exchange_values_in_exalted_become_divines() {
        let lines = exchange_lines(&response("hardcore_exchange_currency.json")).unwrap();
        let value = |name: &str| {
            let line = lines.iter().find(|l| l.name == name).unwrap();
            (line.primary_value, line.volume_primary_value.unwrap())
        };
        assert_eq!(value("Exalted Orb"), (0.008333, 0.16666));
        assert_eq!(value("Chaos Orb"), (0.024999, 0.0124995));
        assert_eq!(value("Orb of Alchemy"), (0.04049838, 0.6958055));
    }

    #[test]
    fn stash_values_follow_their_own_core() {
        let response = json!({
            "core": {"rates": {"divine": 0.5}, "primary": "chaos"},
            "lines": [{"name": "Rune", "primaryValue": 4}],
        });
        assert_eq!(stash_lines(&response).unwrap()[0].primary_value, 2.0);
    }

    #[test]
    fn rejects_lines_it_cannot_convert() {
        let mut response = response("hardcore_exchange_currency.json");
        response["core"]["rates"]
            .as_object_mut()
            .unwrap()
            .remove("divine");
        assert_eq!(
            exchange_lines(&response).unwrap_err().to_string(),
            "core in exalted has no divine rate to convert its lines"
        );
        let lines = json!([{"name": "Rune", "primaryValue": 4}]);
        let cores = [
            json!({"primary": "chaos", "rates": {}}),
            json!({"primary": "chaos", "rates": {"divine": 0}}),
            json!({"primary": "chaos", "rates": {"divine": -0.5}}),
            json!({"primary": "chaos", "rates": {"divine": "0.5"}}),
            Value::Null,
        ];
        for core in cores {
            let response = json!({"core": core, "lines": lines});
            assert!(stash_lines(&response).is_err(), "{core}");
        }
    }

    #[test]
    fn needs_no_divine_rate_for_a_category_without_lines() {
        let mut response = response("hardcore_exchange_currency.json");
        response["core"]["rates"]
            .as_object_mut()
            .unwrap()
            .remove("divine");
        response["lines"] = json!([]);
        assert_eq!(exchange_lines(&response).unwrap(), []);
        let chaos = json!({"core": {"primary": "chaos", "rates": {}}, "lines": []});
        assert_eq!(stash_lines(&chaos).unwrap(), []);
        assert_eq!(stash_lines(&json!({})).unwrap(), []);
    }

    #[test]
    fn uses_the_base_type_as_variant_and_drops_other_fields() {
        let lines = stash_lines(&response("stash_unique_weapons.json")).unwrap();
        assert_eq!(lines[0].name, "Redbeak");
        assert_eq!(lines[0].variant.as_deref(), Some("Shortsword"));
        assert_eq!(lines[0].id, None);
        assert_eq!(lines[0].volume_primary_value, None);
    }

    #[test]
    fn prefers_the_variant_field_when_there_is_one() {
        let lines = stash_lines(&response("stash_precursor_tablets.json")).unwrap();
        let variants: Vec<_> = lines.iter().map(|l| l.variant.as_deref()).collect();
        assert_eq!(variants, [Some("Normal"), Some("Magic")]);
    }

    #[test]
    fn skips_lines_without_a_text_name_or_a_numeric_value() {
        let mut response = response("stash_unique_weapons.json");
        let before = stash_lines(&response).unwrap();
        response["lines"].as_array_mut().unwrap().extend([
            json!({"name": null, "primaryValue": 2}),
            json!({"primaryValue": 2}),
            json!({"name": "Rune", "primaryValue": "2"}),
            json!({"name": "Rune", "primaryValue": true}),
            json!({"name": "Rune"}),
        ]);
        assert_eq!(stash_lines(&response).unwrap(), before);
    }

    #[test]
    fn reads_null_lines_as_empty() {
        let response = json!({"core": {"primary": "divine"}, "lines": null});
        assert_eq!(stash_lines(&response).unwrap(), []);
    }

    #[test]
    fn omits_a_missing_variant_and_fills_a_missing_sparkline() {
        let response = json!({
            "core": {"primary": "divine"},
            "lines": [{"name": "Rune", "primaryValue": 2, "detailsId": "rune"}],
        });
        let lines = stash_lines(&response).unwrap();
        assert_eq!(
            lines,
            [Line {
                name: "Rune".into(),
                variant: None,
                primary_value: 2.0,
                details_id: Some("rune".into()),
                id: None,
                volume_primary_value: None,
                max_volume_currency: None,
                max_volume_rate: None,
                sparkline: Sparkline::default(),
            }]
        );
    }

    #[test]
    fn a_malformed_sparkline_or_field_becomes_empty() {
        let response = json!({
            "core": {"primary": "divine"},
            "lines": [{"name": "Rune", "primaryValue": 2, "detailsId": {"x": "}}"},
                       "sparkLine": {"totalChange": "up", "data": [1]}}],
        });
        let line = &stash_lines(&response).unwrap()[0];
        assert_eq!(line.details_id, None);
        assert_eq!(line.sparkline, Sparkline::default());
    }

    #[test]
    fn rejects_values_out_of_range() {
        let response = json!({
            "core": {"primary": "chaos", "rates": {"divine": 10}},
            "lines": [{"name": "Rune", "primaryValue": 1e308}],
        });
        assert_eq!(stash_lines(&response), Err(TransformError::NotFinite));
        let core = json!({"core": {"rates": {"chaos": 1e308, "divine": 1e-10}, "primary": "exalted", "secondary": "chaos"}});
        assert_eq!(super::core(&core), Err(TransformError::NotFinite));
    }
}
