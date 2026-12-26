// Ported from Exiled Exchange 2 renderer/src/parser/stat-translations.ts @ a025aebe (MIT).
//! Stat lines matched to the stats in the game data, with their rolls.
//!
//! A line's numbers are replaced by `#` in every combination (some stats keep a number in their text), and each
//! candidate is looked up until one names a stat for the modifier's type.

use std::borrow::Cow;

use crate::data::{GameData, Resolver, Stat, StatEntry, StatGroup, TradeData};
use crate::item::{ItemCategory, ModifierType, ParsedStat, Rarity, Roll};

/// What a stat group's resolver may test.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub category: Option<ItemCategory>,
    pub rarity: Option<Rarity>,
    pub ref_name: &'a str,
}

/// Lines of a modifier, joined in runs and matched to stats. `parse` gets a candidate text and whether its value
/// is unscalable, and says if it matched. Returns the lines no run matched.
///
/// Runs are at most `max_lines` long: no stat spans more. Lines in parentheses (reminder text) are skipped.
pub fn match_lines<'l>(
    lines: &[&'l str],
    max_lines: usize,
    mut parse: impl FnMut(&str, bool) -> bool,
) -> Vec<&'l str> {
    let mut unmatched = Vec::new();
    let mut reminder = false;
    let mut start = 0;
    while start < lines.len() {
        let line = lines[start];
        if line.trim_start().starts_with(['(', '（']) {
            reminder = true;
        }
        if reminder {
            if line.trim_end().ends_with([')', '）']) {
                reminder = false;
            }
            start += 1;
            continue;
        }
        let matched = (start..lines.len().min(start + max_lines)).find(|&end| {
            let text = lines[start..=end].join("\n");
            match text.strip_suffix(super::labels::UNSCALABLE_VALUE) {
                Some(text) => parse(text, true),
                None => parse(&text, false),
            }
        });
        match matched {
            Some(end) => start = end + 1,
            None => {
                if !line.is_empty() {
                    unmatched.push(line);
                }
                start += 1;
            }
        }
    }
    unmatched
}

/// The stat of a line of text, with its roll. `trade` is the fallback for stats the data does not have yet.
pub fn parse_stat<'d>(
    text: &str,
    unscalable: bool,
    mod_type: ModifierType,
    context: Context,
    data: &'d GameData,
    trade: Option<&'d TradeData>,
) -> Option<ParsedStat<'d>> {
    let scan = Scan::new(text);
    let mut fallback = None;
    for candidate in scan.candidates() {
        let found = find(&candidate.text, mod_type, context, data).filter(|(stat, _)| {
            stat.trade.ids.contains_key(&mod_type)
                || stat.stat_ref.starts_with(super::labels::GRANTS_SKILL)
        });
        match found {
            Some((stat, matcher)) => {
                let roll = roll(&stat, matcher, candidate.values, unscalable);
                return Some(ParsedStat {
                    stat,
                    matcher,
                    roll,
                });
            }
            None if fallback.is_none() => {
                fallback = trade
                    .and_then(|trade| trade.stat_ids(&candidate.text))
                    .map(|ids| (Stat::from_text(&candidate.text, ids.clone()), candidate));
            }
            None => {}
        }
    }
    let (stat, candidate) = fallback?;
    let roll = roll(&stat, 0, candidate.values, unscalable);
    Some(ParsedStat {
        stat: Cow::Owned(stat),
        matcher: 0,
        roll,
    })
}

/// The stat and matcher index for a candidate text.
fn find<'d>(
    text: &str,
    mod_type: ModifierType,
    context: Context,
    data: &'d GameData,
) -> Option<(Cow<'d, Stat>, usize)> {
    let stat = match data.stat_entry_by_match(text)? {
        StatEntry::Single(stat) => Cow::Borrowed(stat),
        StatEntry::Group(group) => resolve(group, text, mod_type, context)?,
    };
    let matcher = matcher_index(&stat, text)?;
    Some((stat, matcher))
}

fn matcher_index(stat: &Stat, text: &str) -> Option<usize> {
    stat.matchers
        .iter()
        .position(|m| m.string == text || m.advanced.as_deref() == Some(text))
}

/// The stat of a group that applies to this item.
fn resolve<'d>(
    group: &'d StatGroup,
    text: &str,
    mod_type: ModifierType,
    context: Context,
) -> Option<Cow<'d, Stat>> {
    // Only stats with trade ids for this type; their tests, in the same order.
    let on_trade: Vec<usize> = (0..group.stats.len())
        .filter(|&i| group.stats[i].trade.ids.contains_key(&mod_type))
        .collect();
    if let [only] = on_trade[..] {
        return Some(Cow::Borrowed(&group.stats[only]));
    }
    let stat = |position: usize| Cow::Borrowed(&group.stats[on_trade[position]]);
    let tests = |test: &'d [Option<String>]| -> Vec<Option<&'d str>> {
        on_trade
            .iter()
            .map(|&i| test.get(i).and_then(Option::as_deref))
            .collect()
    };
    let any = |tests: &[Option<&str>]| tests.iter().position(Option::is_none);

    match &group.resolve {
        Resolver::Select { test } => {
            let tests = tests(test);
            tests
                .iter()
                .position(|t| t.is_some_and(|t| category_is(context.category, t)))
                .or_else(|| {
                    tests
                        .iter()
                        .position(|t| t.is_some() && *t == context.rarity.map(Rarity::as_str))
                })
                .or_else(|| any(&tests))
                .map(stat)
        }
        Resolver::Filter { test } => {
            let tests = tests(test);
            let mut pass: Vec<bool> = tests
                .iter()
                .map(|t| t.is_some_and(|t| category_is(context.category, t)))
                .collect();
            if !pass.contains(&true) {
                pass = tests.iter().map(Option::is_none).collect();
            }
            (0..pass.len())
                .find(|&i| pass[i] && matcher_index(&stat(i), text).is_some())
                .map(stat)
        }
        Resolver::OnlyType { test } => {
            let tests: Vec<_> = on_trade
                .iter()
                .map(|&i| test.get(i).and_then(Option::as_ref))
                .collect();
            tests
                .iter()
                .position(|t| {
                    t.and_then(|types| types.get(&mod_type))
                        .is_some_and(|t| category_is(context.category, t))
                })
                .or_else(|| tests.iter().position(Option::is_none))
                .map(stat)
        }
        Resolver::WithRef { test } => {
            let tests = tests(test);
            tests
                .iter()
                .position(|t| *t == Some(context.ref_name))
                .or_else(|| any(&tests))
                .map(stat)
        }
        Resolver::TrivialMerge => {
            let mut matching = on_trade
                .iter()
                .map(|&i| &group.stats[i])
                .filter(|stat| text.is_empty() || matcher_index(stat, text).is_some());
            let first = matching.next()?;
            let mut merged = Cow::Borrowed(first);
            for other in matching {
                merge_trade_ids(merged.to_mut(), other);
            }
            Some(merged)
        }
    }
}

/// Adds the first trade id of each of `source`'s types to `dest`.
fn merge_trade_ids(dest: &mut Stat, source: &Stat) {
    for (mod_type, ids) in &source.trade.ids {
        let Some(id) = ids.first() else { continue };
        let dest_ids = dest.trade.ids.entry(*mod_type).or_default();
        if !dest_ids.contains(id) {
            dest_ids.push(id.clone());
        }
    }
}

/// A resolver test: a category name, `WEAPON` or `ARMOUR`.
fn category_is(actual: Option<ItemCategory>, expected: &str) -> bool {
    let Some(actual) = actual else { return false };
    match expected {
        "WEAPON" => actual.is_weapon(),
        "ARMOUR" => actual.is_armour(),
        _ => ItemCategory::from_name(expected) == Some(actual),
    }
}

/// A number of a stat line, with the range the advanced description gives.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Value {
    roll: f64,
    bounds: Option<(f64, f64)>,
    decimal: bool,
}

/// A text to look up, with the values its `#`s stand for.
#[derive(Debug, Clone, PartialEq)]
struct Candidate {
    text: String,
    values: Vec<Value>,
}

/// A stat line with its numbers found.
struct Scan<'t> {
    original: &'t str,
    /// The line with each number (and its range) replaced by `#`.
    template: String,
    /// The numbers, with their text.
    values: Vec<(Value, String)>,
}

/// Which numbers to keep as text, by count of numbers: all `#` first, then fewer.
const KEPT_NUMBERS: [&[&[usize]]; 5] = [
    &[&[]],
    &[&[0], &[]],
    &[&[0, 1], &[0], &[1], &[]],
    &[&[0, 1, 2], &[1, 2], &[0, 2], &[0, 1], &[2], &[1], &[0], &[]],
    &[
        &[0, 1, 2, 3],
        &[1, 2, 3],
        &[0, 2, 3],
        &[0, 1, 3],
        &[0, 1, 2],
        &[2, 3],
        &[1, 3],
        &[1, 2],
        &[0, 3],
        &[0, 2],
        &[0, 1],
        &[3],
        &[2],
        &[1],
        &[0],
        &[],
    ],
];

impl<'t> Scan<'t> {
    fn new(original: &'t str) -> Self {
        // "()": no advanced description; "(...)": a range given in words.
        let text = original.replace("()", "").replace("(...)", "");
        let mut template = String::with_capacity(text.len());
        let mut values = Vec::new();
        let stops = Stops::new(&text);
        let mut rest = text.as_str();
        let mut previous: Option<char> = None;
        while let Some(c) = rest.chars().next() {
            // A number does not start right after a digit or a closing parenthesis.
            let found = if previous.is_some_and(|p| p.is_ascii_digit() || p == ')') {
                None
            } else {
                number_at(rest, text.len() - rest.len(), &stops)
            };
            let len = match found {
                Some(found) => {
                    template.push_str(&found.placeholder);
                    values.push((found.value, rest[..found.roll_len].to_owned()));
                    found.len
                }
                None => {
                    template.push(c);
                    c.len_utf8()
                }
            };
            previous = rest[..len].chars().next_back();
            rest = &rest[len..];
        }
        Self {
            original,
            template,
            values,
        }
    }

    /// Texts to look up, most placeholders first, ending with the line as it is.
    fn candidates(&self) -> impl Iterator<Item = Candidate> + '_ {
        let sets = KEPT_NUMBERS.get(self.values.len()).copied().unwrap_or(&[]);
        sets.iter()
            .map(|kept| self.candidate(kept))
            .chain(std::iter::once(Candidate {
                text: self.original.to_owned(),
                values: Vec::new(),
            }))
    }

    fn candidate(&self, kept: &[usize]) -> Candidate {
        let mut text = String::with_capacity(self.template.len());
        // Every `#` counts, including any the line had itself, as upstream does.
        for (index, part) in self.template.split('#').enumerate() {
            if index > 0 {
                match self.values.get(index - 1) {
                    Some((_, number)) if kept.contains(&(index - 1)) => text.push_str(number),
                    _ => text.push('#'),
                }
            }
            text.push_str(part);
        }
        let values = (0..self.values.len())
            .filter(|i| !kept.contains(i))
            .map(|i| self.values[i].0)
            .collect();
        Candidate { text, values }
    }
}

/// A number found in a stat line.
struct Number {
    value: Value,
    /// What replaces it in the template.
    placeholder: String,
    /// Bytes of the number itself, and with its range.
    roll_len: usize,
    len: usize,
}

/// For each byte of a line, where the next `)` is, and the next `)` or `-`: ranges are found without rescanning.
struct Stops {
    close: Vec<usize>,
    close_or_hyphen: Vec<usize>,
}

impl Stops {
    fn new(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut close = vec![bytes.len(); bytes.len() + 1];
        let mut close_or_hyphen = close.clone();
        for i in (0..bytes.len()).rev() {
            close[i] = if bytes[i] == b')' { i } else { close[i + 1] };
            close_or_hyphen[i] = if matches!(bytes[i], b')' | b'-') {
                i
            } else {
                close_or_hyphen[i + 1]
            };
        }
        Self {
            close,
            close_or_hyphen,
        }
    }
}

/// The number at the start of `text`: `[+-]?\d+(\.\d+)?`, then an optional range `(min-max)` or `(value)`.
/// `at` is where `text` starts in the line `stops` was built from.
fn number_at(text: &str, at: usize, stops: &Stops) -> Option<Number> {
    let bytes = text.as_bytes();
    let digits = |from: usize| {
        bytes[from..]
            .iter()
            .position(|b| !b.is_ascii_digit())
            .map_or(bytes.len(), |n| from + n)
    };
    let start = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let mut end = digits(start);
    if end == start {
        return None;
    }
    if bytes.get(end) == Some(&b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
        end = digits(end + 1);
    }
    let roll_text = &text[..end];
    let range = text[end..]
        .strip_prefix('(')
        .and_then(|rest| range(rest, at + end + 1, stops));
    let (min, max, len) = match range {
        Some((min, max, range_len)) => (Some(min), Some(max.unwrap_or(min)), end + 1 + range_len),
        None => (None, None, end),
    };
    let decimal = [Some(roll_text), min, max]
        .into_iter()
        .flatten()
        .any(|part| part.contains('.'));
    let bounds = min.and_then(js_number).zip(max.and_then(js_number));
    let placeholder = match (bounds, min, max) {
        (None, Some(min), Some(max)) => format!("#({min}-{max})"),
        _ => "#".to_owned(),
    };
    Some(Number {
        value: Value {
            roll: js_number(roll_text)?,
            bounds,
            decimal,
        },
        placeholder,
        roll_len: end,
        len,
    })
}

/// A range after its `(`: one character, then up to `-` or `)`; with `-`, the max up to `)`.
/// Returns min, max and the bytes read including the `)`.
fn range<'t>(text: &'t str, at: usize, stops: &Stops) -> Option<(&'t str, Option<&'t str>, usize)> {
    let first = text.chars().next().filter(|c| *c != '\n')?;
    let min_end = stops.close_or_hyphen[at + first.len_utf8()] - at;
    if min_end >= text.len() {
        return None;
    }
    let min = &text[..min_end];
    if text[min_end..].starts_with(')') {
        return Some((min, None, min_end + 1));
    }
    let max_start = min_end + 1;
    let max_len = (stops.close[at + max_start] - at - max_start).min(text.len() - max_start);
    if max_len == 0 || max_start + max_len >= text.len() {
        return None;
    }
    Some((
        min,
        Some(&text[max_start..max_start + max_len]),
        max_start + max_len + 1,
    ))
}

/// A number as JavaScript's `Number()` reads plain decimals: blank is 0, anything else not a number is `None`.
fn js_number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0.0);
    }
    if !text
        .bytes()
        .all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b))
    {
        return None;
    }
    text.parse().ok()
}

/// The roll of a matched line, from its values or the matcher's fixed value.
fn roll(stat: &Stat, matcher: usize, mut values: Vec<Value>, unscalable: bool) -> Option<Roll> {
    let matcher = &stat.matchers[matcher];
    if matcher.negate {
        for value in &mut values {
            value.roll = -value.roll;
            value.bounds = value.bounds.map(|(min, max)| (-min, -max));
        }
    }
    if stat.stat_ref == "# uses remaining"
        && let Some(uses) = values.first_mut()
    {
        uses.bounds = Some((1.0, uses.bounds.map_or(uses.roll, |(_, max)| max)));
    }
    let mut legacy = false;
    for value in &mut values {
        let Some((mut min, mut max)) = value.bounds else {
            continue;
        };
        // Older modifiers can share a line with the sign the other way round: not a legacy roll.
        if min > max {
            (min, max) = (max, min);
        }
        if value.roll > max {
            max = value.roll;
            legacy = true;
        }
        if value.roll < min {
            min = value.roll;
            legacy = true;
        }
        value.bounds = Some((min, max));
    }
    if values.is_empty()
        && let Some(fixed) = matcher.value.filter(|v| *v != 0.0)
    {
        values.push(Value {
            roll: fixed,
            bounds: Some((fixed, fixed)),
            decimal: false,
        });
    }
    if values.is_empty() {
        return None;
    }
    let average = |part: fn(&Value) -> f64| average(&values.iter().map(part).collect::<Vec<_>>());
    Some(Roll {
        value: average(|v| v.roll),
        min: average(|v| v.bounds.map_or(v.roll, |(min, _)| min)),
        max: average(|v| v.bounds.map_or(v.roll, |(_, max)| max)),
        option: matcher.value,
        dp: stat.dp.any() || values.iter().any(|v| v.decimal),
        unscalable,
        legacy,
    })
}

/// The mean of two or four values ("Adds # to #"); otherwise the first.
fn average(values: &[f64]) -> f64 {
    match values {
        [a, b] => (a + b) / 2.0,
        [a, b, c, d] => (a + b + c + d) / 4.0,
        _ => values[0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHYS_DAMAGE: &str = r##"{"ref":"#% increased Physical Damage","matchers":[{"string":"#% increased Physical Damage"},{"string":"#% reduced Physical Damage","negate":true},{"string":"No Physical Damage","value":-100}],"trade":{"ids":{"explicit":["explicit.stat_1509134228"],"fractured":["fractured.stat_1509134228"],"enchant":["enchant.stat_1509134228"],"rune":["rune.stat_1509134228"],"desecrated":["desecrated.stat_1509134228"]}}}"##;
    const EXACT_MATCH: &str = r##"{"ref":"Players are Cursed with Enfeeble","matchers":[{"string":"Players are Cursed with Enfeeble"}],"trade":{"ids":{"explicit":["explicit.stat_4103440490"]}}}"##;
    const OPTION: &str = r##"{"ref":"Upgrades Radius to #","matchers":[{"string":"Upgrades Radius to Large","value":2},{"string":"Upgrades Radius to Medium","value":1}],"trade":{"ids":{"explicit":["explicit.stat_3891355829"],"fractured":["fractured.stat_3891355829"],"desecrated":["desecrated.stat_3891355829"]},"option":true}}"##;
    const CRIT: &str = r##"{"ref":"#% to Critical Hit Chance","dp":true,"matchers":[{"string":"#% to Critical Hit Chance"}],"trade":{"ids":{"explicit":["explicit.stat_518292764"],"fractured":["fractured.stat_518292764"],"rune":["rune.stat_518292764"],"desecrated":["desecrated.stat_518292764"],"crafted":["crafted.stat_518292764"]}}}"##;
    const FILTER_GROUP: &str = r##"{"resolve":{"strat":"filter","test":["Jewel",null,null]},"stats":[{"ref":"Jewel Stat #","matchers":[{"string":"Jewel Str #","advanced":"Jewel Str #(Ancestral Bond-Zealot's Oath)"},{"string":"Sword Str #"},{"string":"Divine Str #"}],"trade":{"ids":{"explicit":["explicit.stat_111111"]}}},{"ref":"Sword Stat #","matchers":[{"string":"Sword Str #"}],"trade":{"ids":{"explicit":["explicit.stat_555555"]}}},{"ref":"Divine Stat #","matchers":[{"string":"Divine Str #"}],"trade":{"ids":{"explicit":["explicit.stat_888888"]}}}]}"##;

    const CONTEXT: Context = Context {
        category: None,
        rarity: None,
        ref_name: "",
    };

    fn data(stats: &[&str]) -> GameData {
        GameData::from_ndjson("", &stats.join("\n")).unwrap()
    }

    /// The trade site's stat list with explicit stats of these texts and ids.
    fn trade(stats: &[(&str, &str)]) -> TradeData {
        let entries: Vec<_> = stats
            .iter()
            .map(|(text, id)| serde_json::json!({ "id": id, "text": text }))
            .collect();
        let body = serde_json::json!({ "result": [{ "id": "explicit", "entries": entries }] });
        TradeData::from_api(r#"{"result":[]}"#, &body.to_string()).unwrap()
    }

    fn parse<'d>(
        text: &str,
        data: &'d GameData,
        trade: &'d TradeData,
        context: Context,
    ) -> Option<ParsedStat<'d>> {
        parse_stat(
            text,
            false,
            ModifierType::Explicit,
            context,
            data,
            Some(trade),
        )
    }

    // The cases below are from EE2 specs/Parser/stat-translation.test.ts ("tryParseTranslation"). Its mocks become
    // tables holding the stats; assertions on how often a lookup ran are dropped, which merges two pairs of cases.

    #[test]
    fn no_translation_is_none() {
        let (data, trade) = (data(&[]), trade(&[]));
        assert!(parse("180% increased Physical Damage", &data, &trade, CONTEXT).is_none());
    }

    #[test]
    fn found_in_the_game_data() {
        let (data, trade) = (data(&[PHYS_DAMAGE]), trade(&[]));
        let found = parse(
            "180(170-190)% increased Physical Damage",
            &data,
            &trade,
            CONTEXT,
        )
        .unwrap();
        assert!(matches!(found.stat, Cow::Borrowed(_)));
        assert_eq!(found.matcher, 0);
        assert_eq!(found.roll.unwrap().value, 180.0);
    }

    #[test]
    fn found_in_the_trade_stats() {
        let data = data(&[]);
        let trade = trade(&[("#% increased Physical Damage", "explicit.stat_1509134228")]);
        let found = parse(
            "180(170-190)% increased Physical Damage",
            &data,
            &trade,
            CONTEXT,
        )
        .unwrap();
        assert!(matches!(found.stat, Cow::Owned(_)));
        assert_eq!(found.matcher().string, "#% increased Physical Damage");
        assert_eq!(found.roll.unwrap().value, 180.0);
    }

    #[test]
    fn legacy_rolls() {
        let (data, trade) = (data(&[PHYS_DAMAGE]), trade(&[]));
        let roll = parse(
            "220(170-190)% increased Physical Damage",
            &data,
            &trade,
            CONTEXT,
        )
        .unwrap()
        .roll
        .unwrap();
        assert_eq!(roll.value, 220.0);
        assert_eq!((roll.min, roll.max), (170.0, 220.0));
        assert!(roll.legacy);
    }

    #[test]
    fn exact_match_prefers_the_game_data() {
        let data = data(&[EXACT_MATCH]);
        let trade = trade(&[(
            "Players are Cursed with Enfeeble",
            "explicit.stat_4103440490",
        )]);
        let found = parse("Players are Cursed with Enfeeble", &data, &trade, CONTEXT).unwrap();
        assert!(matches!(found.stat, Cow::Borrowed(_)));
        assert_eq!(found.roll, None);
    }

    #[test]
    fn exact_match_in_the_trade_stats() {
        let data = data(&[]);
        let trade = trade(&[(
            "Players are Cursed with Enfeeble",
            "explicit.stat_4103440490",
        )]);
        let found = parse("Players are Cursed with Enfeeble", &data, &trade, CONTEXT).unwrap();
        assert_eq!(found.roll, None);
    }

    #[test]
    fn options_in_the_game_data() {
        let (data, trade) = (data(&[OPTION]), trade(&[]));
        let found = parse("Upgrades Radius to Large", &data, &trade, CONTEXT).unwrap();
        assert_eq!(found.matcher, 0);
        let roll = found.roll.unwrap();
        assert_eq!((roll.value, roll.option), (2.0, Some(2.0)));
    }

    #[test]
    fn options_in_the_trade_stats() {
        let data = data(&[]);
        let trade = trade(&[("Upgrades Radius to Large", "explicit.stat_3891355829|2")]);
        let found = parse("Upgrades Radius to Large", &data, &trade, CONTEXT).unwrap();
        assert!(matches!(found.stat, Cow::Owned(_)));
        assert_eq!(
            found.stat.trade.ids[&ModifierType::Explicit],
            ["explicit.stat_3891355829|2"]
        );
    }

    #[test]
    fn decimal_values() {
        let (data, trade) = (data(&[CRIT]), trade(&[]));
        let roll = parse(
            "+4.95(4.41-5)% to Critical Hit Chance",
            &data,
            &trade,
            CONTEXT,
        )
        .unwrap()
        .roll
        .unwrap();
        assert_eq!((roll.value, roll.min, roll.max), (4.95, 4.41, 5.0));
        assert!(roll.dp);
        assert!(!roll.legacy);
    }

    #[test]
    fn filter_group_picks_the_stat_with_the_line() {
        let (data, trade) = (data(&[FILTER_GROUP]), trade(&[]));
        let context = Context {
            category: Some(ItemCategory::Amulet),
            ..CONTEXT
        };
        let found = parse("Divine Str 333", &data, &trade, context).unwrap();
        assert_eq!(
            found.stat.trade.ids[&ModifierType::Explicit],
            ["explicit.stat_888888"]
        );
    }

    // Own cases.

    #[test]
    fn negated_lines_flip_the_roll() {
        let (data, trade) = (data(&[PHYS_DAMAGE]), trade(&[]));
        let found = parse("20(15-25)% reduced Physical Damage", &data, &trade, CONTEXT).unwrap();
        assert_eq!(found.matcher, 1);
        let roll = found.roll.unwrap();
        assert_eq!((roll.value, roll.min, roll.max), (-20.0, -25.0, -15.0));
        assert!(!roll.legacy);
    }

    #[test]
    fn a_fixed_value_line_rolls_its_value() {
        let (data, trade) = (data(&[PHYS_DAMAGE]), trade(&[]));
        let roll = parse("No Physical Damage", &data, &trade, CONTEXT)
            .unwrap()
            .roll
            .unwrap();
        assert_eq!((roll.value, roll.option), (-100.0, Some(-100.0)));
    }

    #[test]
    fn a_stat_without_ids_for_the_type_does_not_match() {
        let (data, trade) = (data(&[EXACT_MATCH]), trade(&[]));
        let found = parse_stat(
            "Players are Cursed with Enfeeble",
            false,
            ModifierType::Implicit,
            CONTEXT,
            &data,
            Some(&trade),
        );
        assert!(found.is_none());
    }

    fn candidates(text: &str) -> Vec<String> {
        Scan::new(text).candidates().map(|c| c.text).collect()
    }

    #[test]
    fn numbers_become_placeholders_in_every_combination() {
        assert_eq!(
            candidates("Adds 1(1-4) to 50(46-66) Lightning Damage"),
            [
                "Adds 1 to 50 Lightning Damage",
                "Adds 1 to # Lightning Damage",
                "Adds # to 50 Lightning Damage",
                "Adds # to # Lightning Damage",
                "Adds 1(1-4) to 50(46-66) Lightning Damage",
            ]
        );
        let scan = Scan::new("Adds 1(1-4) to 50(46-66) Lightning Damage");
        let all = scan.candidate(&[]);
        assert_eq!(
            all.values,
            [
                Value {
                    roll: 1.0,
                    bounds: Some((1.0, 4.0)),
                    decimal: false
                },
                Value {
                    roll: 50.0,
                    bounds: Some((46.0, 66.0)),
                    decimal: false
                },
            ]
        );
    }

    #[test]
    fn scan_edge_cases() {
        // A sign right after a parenthesis is not part of the number.
        assert_eq!(candidates("(x)+5 y")[1], "(x)+# y");
        // A range given in words, and an empty one.
        assert_eq!(candidates("Has 2(...) Charges()")[1], "Has # Charges");
        // A range that is not numbers stays in the text.
        assert_eq!(candidates("Gain 3(a-b) Rage")[1], "Gain #(a-b) Rage");
        // A single value in parentheses is both bounds.
        assert_eq!(
            Scan::new("17(25) uses").candidate(&[]).values[0].bounds,
            Some((25.0, 25.0))
        );
        // No digits after the point: the point is text.
        assert_eq!(candidates("1. x")[1], "#. x");
        // Five numbers or more: only the line as it is.
        assert_eq!(candidates("1 2 3 4 5"), ["1 2 3 4 5"]);
    }

    #[test]
    fn reminder_text_and_long_runs_are_skipped() {
        let lines = ["(reminder", "text)", "a", "b", "c"];
        let mut tried = Vec::new();
        let unmatched = match_lines(&lines, 2, |text, _| {
            tried.push(text.to_owned());
            text == "b\nc"
        });
        assert_eq!(unmatched, ["a"]);
        assert_eq!(tried, ["a", "a\nb", "b", "b\nc"]);
    }

    #[test]
    fn unscalable_lines_are_marked() {
        let mut seen = None;
        match_lines(
            &["Allocates X — Unscalable Value"],
            1,
            |text, unscalable| {
                seen = Some((text.to_owned(), unscalable));
                true
            },
        );
        assert_eq!(seen, Some(("Allocates X".to_owned(), true)));
    }
}
