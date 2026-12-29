// Ported from Kalandra app/renderer/src/web/stash-prices/mod-text.ts @ 584d817 (AGPL-3.0).
//! Writes a listing's modifiers as the game writes them in a copied item with advanced descriptions.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::parser::labels;

/// The site's markup: `[Key|Text]` or `[Text]`.
static MARKUP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]|]+)\|?([^\]]*)\]").expect("valid pattern"));
static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[+-]?\d+(?:\.\d+)?").expect("valid pattern"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Implicit,
    Explicit,
    Fractured,
    Desecrated,
    Crafted,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Implicit => "implicit",
            Self::Explicit => "explicit",
            Self::Fractured => "fractured",
            Self::Desecrated => "desecrated",
            Self::Crafted => "crafted",
        }
    }

    /// The word before the slot in a modifier's header.
    fn label(self) -> Option<&'static str> {
        match self {
            Self::Implicit => Some(labels::IMPLICIT_MODIFIER),
            Self::Explicit => None,
            Self::Fractured => Some(labels::FRACTURED_MODIFIER),
            Self::Desecrated => Some(labels::DESECRATED_MODIFIER),
            Self::Crafted => Some(labels::CRAFTED_MODIFIER),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Slot {
    Prefix,
    Suffix,
    Other,
}

#[derive(Debug, Clone, Copy)]
struct Range {
    min: f64,
    max: f64,
}

/// One modifier: its header's parts and its lines.
struct Block {
    kind: Kind,
    slot: Slot,
    name: String,
    tier: Option<u32>,
    lines: Vec<String>,
}

impl Block {
    fn new(kind: Kind, meta: &Value) -> Self {
        // `P2`, `S4`; empty for a unique's modifier or an implicit.
        let code = text(&meta["tier"]);
        let (slot, tier) = match code.split_at_checked(1) {
            Some(("P", tier)) => (Slot::Prefix, tier.parse().ok()),
            Some(("S", tier)) => (Slot::Suffix, tier.parse().ok()),
            _ => (Slot::Other, None),
        };
        Self {
            kind,
            slot,
            name: text(&meta["name"]).to_owned(),
            tier: tier.filter(|tier| *tier > 0),
            lines: Vec::new(),
        }
    }

    /// `{ Fractured Prefix Modifier "Cremating" (Tier: 2) }`; `fallback` names a modifier without kind or slot.
    fn header(&self, fallback: &str) -> String {
        let slot = match self.slot {
            Slot::Prefix => Some(labels::PREFIX_MODIFIER),
            Slot::Suffix => Some(labels::SUFFIX_MODIFIER),
            Slot::Other => None,
        };
        let words: Vec<&str> = [self.kind.label(), slot].into_iter().flatten().collect();
        let mut header = if words.is_empty() {
            fallback.to_owned()
        } else {
            words.join(" ")
        };
        // A quote would end the name early.
        if !self.name.is_empty() && !self.name.contains('"') {
            header += &format!(" \"{}\"", self.name);
            if let Some(tier) = self.tier {
                header += &format!(" (Tier: {tier})");
            }
        }
        format!("{{ {header} }}")
    }
}

pub(super) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

pub(super) fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Text without the site's markup.
pub(super) fn plain(text: &str) -> String {
    MARKUP
        .replace_all(text, |found: &regex::Captures| {
            let shown = if found[2].is_empty() {
                &found[1]
            } else {
                &found[2]
            };
            shown.to_owned()
        })
        .into_owned()
}

/// A site line's text lines, without markup or roll ranges.
pub(super) fn stat_lines(description: &str) -> Vec<String> {
    lines_with_ranges(description, &[])
}

fn lines_with_ranges(description: &str, ranges: &[Range]) -> Vec<String> {
    plain(description)
        .lines()
        .map(|line| with_ranges(line.trim(), ranges))
        .filter(|line| !line.is_empty())
        .collect()
}

/// Writes each roll as `value(min-max)`, after the first unused range that contains it.
fn with_ranges(line: &str, ranges: &[Range]) -> String {
    let mut next = 0;
    let mut written = String::with_capacity(line.len());
    let mut copied = 0;
    for found in NUMBER.find_iter(line) {
        written += &line[copied..found.end()];
        copied = found.end();
        // A sign or number right after a digit or a bracket belongs to what is before it.
        if line[..found.start()].ends_with(|c: char| c.is_ascii_digit() || c == ')') {
            continue;
        }
        let Ok(value) = found.as_str().parse::<f64>().map(f64::abs) else {
            continue;
        };
        for (index, range) in ranges.iter().enumerate().skip(next) {
            let (a, b) = (range.min.abs(), range.max.abs());
            let (low, high) = (a.min(b), a.max(b));
            if range.min * range.max >= 0.0 && value >= low && value <= high {
                next = index + 1;
                if low < high {
                    written += &format!("({}-{})", rounded(low), rounded(high));
                }
                break;
            }
        }
    }
    written + &line[copied..]
}

fn rounded(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// A modifier's roll ranges: only those of `hash`, when the site gives a hash for each.
fn ranges(meta: &Value, hash: Option<&str>) -> Vec<Range> {
    list(&meta["magnitudes"])
        .iter()
        .filter(|magnitude| match (hash, magnitude["hash"].as_str()) {
            (Some(hash), Some(own)) => own == hash,
            _ => true,
        })
        .filter_map(|magnitude| {
            Some(Range {
                min: number(&magnitude["min"])?,
                max: number(&magnitude["max"])?,
            })
        })
        .collect()
}

/// A number the site sends as a number or as text.
fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|n: &f64| n.is_finite())
}

/// The ranges of several modifiers the site wrote as one line, added up; none when they differ in count.
fn summed(per_modifier: Vec<Vec<Range>>) -> Vec<Range> {
    let mut all = per_modifier.into_iter();
    let mut sum = all.next().unwrap_or_default();
    for other in all {
        if other.len() != sum.len() {
            return Vec::new();
        }
        for (total, range) in sum.iter_mut().zip(other) {
            total.min += range.min;
            total.max += range.max;
        }
    }
    sum
}

fn flagged(flags: &Value, kind: Kind) -> Kind {
    [Kind::Fractured, Kind::Desecrated, Kind::Crafted]
        .into_iter()
        .find(|flag| flags[flag.key()] == true)
        .unwrap_or(kind)
}

/// The lines of one kind, grouped by the modifier that makes them.
fn blocks(item: &Value, kind: Kind) -> Vec<Block> {
    let lines = list(&item[format!("{}Mods", kind.key())]);
    if lines.iter().any(Value::is_string) {
        text_blocks(item, kind, lines)
    } else {
        object_blocks(kind, lines)
    }
}

/// The older format: lines as text, with their modifiers under `extended`.
fn text_blocks(item: &Value, kind: Kind, lines: &[Value]) -> Vec<Block> {
    let extended = &item["extended"];
    // A relic's explicit modifiers are listed as sanctum ones.
    let key = if kind == Kind::Explicit && extended["mods"]["explicit"].is_null() {
        "sanctum"
    } else {
        kind.key()
    };
    let metas = list(&extended["mods"][key]);
    let hashes = list(&extended["hashes"][key]);
    let mut blocks: Vec<Block> = metas.iter().map(|meta| Block::new(kind, meta)).collect();
    for (index, line) in lines.iter().enumerate() {
        let hash = hashes.get(index).unwrap_or(&Value::Null);
        let owners: Vec<usize> = list(&hash[1])
            .iter()
            .filter_map(|owner| usize::try_from(owner.as_u64()?).ok())
            .filter(|owner| *owner < metas.len())
            .collect();
        let ranges = owners
            .iter()
            .map(|owner| ranges(&metas[*owner], hash[0].as_str()))
            .collect();
        let written = lines_with_ranges(text(line), &summed(ranges));
        match owners.first() {
            Some(owner) => blocks[*owner].lines.extend(written),
            None => {
                let mut block = Block::new(kind, &Value::Null);
                block.lines = written;
                blocks.push(block);
            }
        }
    }
    blocks
}

/// The newer format: each line lists its own modifiers.
fn object_blocks(kind: Kind, lines: &[Value]) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut keys: Vec<Option<(Kind, [&Value; 3])>> = Vec::new();
    for line in lines {
        let kind = flagged(&line["flags"], kind);
        let modifiers = list(&line["mods"]);
        let mut target = None;
        for meta in modifiers {
            let key = Some((kind, [&meta["name"], &meta["tier"], &meta["level"]]));
            let index = keys
                .iter()
                .position(|known| *known == key)
                .unwrap_or_else(|| {
                    keys.push(key);
                    blocks.push(Block::new(kind, meta));
                    blocks.len() - 1
                });
            target.get_or_insert(index);
        }
        let target = target.unwrap_or_else(|| {
            keys.push(None);
            blocks.push(Block::new(kind, &Value::Null));
            blocks.len() - 1
        });
        // Several modifiers on one line list their ranges in no known order.
        let ranges = match modifiers {
            [only] => ranges(only, None),
            _ => Vec::new(),
        };
        blocks[target]
            .lines
            .extend(lines_with_ranges(text(&line["description"]), &ranges));
    }
    blocks
}

/// Unrevealed modifiers, which the site names by their slot (`Prefix05`).
fn veiled_blocks(item: &Value) -> Vec<Block> {
    list(&item["veiledMods"])
        .iter()
        .map(|veiled| {
            let (slot, line) = if text(veiled).starts_with("Prefix") {
                (Slot::Prefix, labels::VEILED_PREFIX)
            } else {
                (Slot::Suffix, labels::VEILED_SUFFIX)
            };
            Block {
                kind: Kind::Explicit,
                slot,
                name: String::new(),
                tier: None,
                lines: vec![line.to_owned()],
            }
        })
        .collect()
}

/// The implicit section, each modifier after its header.
pub(super) fn implicit_lines(item: &Value) -> Vec<String> {
    blocks(item, Kind::Implicit)
        .into_iter()
        .filter(|block| !block.lines.is_empty())
        .flat_map(|block| [vec![block.header("")], block.lines].concat())
        .collect()
}

/// The explicit section: prefixes, suffixes, then the rest, each after its header. A modifier without a slot gets the
/// header `fallback`; with no fallback, no line gets a header.
pub(super) fn explicit_lines(item: &Value, fallback: Option<&str>) -> Vec<String> {
    let mut all: Vec<Block> = [
        Kind::Explicit,
        Kind::Fractured,
        Kind::Desecrated,
        Kind::Crafted,
    ]
    .into_iter()
    .flat_map(|kind| blocks(item, kind))
    .chain(veiled_blocks(item))
    .collect();
    all.sort_by_key(|block| block.slot);
    all.into_iter()
        .flat_map(|block| match fallback {
            Some(fallback) => [vec![block.header(fallback)], block.lines].concat(),
            None => block.lines,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn range(min: f64, max: f64) -> Range {
        Range { min, max }
    }

    fn bounds(ranges: &[Range]) -> Vec<(f64, f64)> {
        ranges.iter().map(|r| (r.min, r.max)).collect()
    }

    #[test]
    fn markup_gives_way_to_its_text() {
        assert_eq!(
            plain("[Critical|Critical Hit] chance with [Spells]"),
            "Critical Hit chance with Spells"
        );
        assert_eq!(
            stat_lines(" +5 to [Strength]\n\n second "),
            ["+5 to Strength", "second"]
        );
    }

    #[test]
    fn each_roll_gets_the_first_unused_range_that_holds_it() {
        let ranges = [range(1.0, 4.0), range(46.0, 66.0)];
        assert_eq!(
            with_ranges("Adds 1 to 50 Lightning Damage", &ranges),
            "Adds 1(1-4) to 50(46-66) Lightning Damage"
        );
        // A range is used once, in order.
        assert_eq!(
            with_ranges("Adds 50 to 1 Lightning Damage", &ranges),
            "Adds 50(46-66) to 1 Lightning Damage"
        );
        assert_eq!(
            with_ranges("Leeches 7.59% of Damage", &[range(7.0, 7.9)]),
            "Leeches 7.59(7-7.9)% of Damage"
        );
        // A reduction is written by its size.
        assert_eq!(
            with_ranges("-12% to Fire Resistance", &[range(-15.0, -10.0)]),
            "-12(10-15)% to Fire Resistance"
        );
    }

    #[test]
    fn a_roll_without_a_range_of_its_own_is_left_as_it_is() {
        // A roll that cannot vary, one outside every range, and a range across zero.
        for ranges in [[range(5.0, 5.0)], [range(1.0, 4.0)], [range(-9.0, 9.0)]] {
            assert_eq!(with_ranges("+5 to Strength", &ranges), "+5 to Strength");
        }
        // What follows a digit or a bracket is part of the roll before it.
        let ranges = [range(1.0, 5.0), range(5.0, 9.0)];
        assert_eq!(
            with_ranges("Adds 3-7 Damage", &ranges),
            "Adds 3(1-5)-7 Damage"
        );
        assert_eq!(with_ranges("", &ranges), "");
    }

    #[test]
    fn ranges_of_modifiers_on_one_line_add_up() {
        let two = vec![
            vec![range(1.0, 2.0), range(10.0, 20.0)],
            vec![range(3.0, 4.0), range(30.0, 40.0)],
        ];
        assert_eq!(bounds(&summed(two)), [(4.0, 6.0), (40.0, 60.0)]);
        // A different number of rolls: no range can be told.
        let uneven = vec![vec![range(1.0, 2.0)], Vec::new()];
        assert!(summed(uneven).is_empty());
        assert!(summed(Vec::new()).is_empty());
    }

    #[test]
    fn a_modifiers_ranges_are_numbers_or_text_and_go_by_hash() {
        let meta = json!({ "magnitudes": [
            { "hash": "a", "min": 1, "max": "4" },
            { "hash": "b", "min": "x", "max": 2 },
            { "hash": "b", "min": 5, "max": 9.5 },
        ]});
        assert_eq!(bounds(&ranges(&meta, None)), [(1.0, 4.0), (5.0, 9.5)]);
        assert_eq!(bounds(&ranges(&meta, Some("b"))), [(5.0, 9.5)]);
        // Without a hash on the site's side, every range is the line's.
        let unhashed = json!({ "magnitudes": [{ "min": 1, "max": 2 }] });
        assert_eq!(bounds(&ranges(&unhashed, Some("b"))), [(1.0, 2.0)]);
        assert!(ranges(&json!({}), None).is_empty());
    }

    #[test]
    fn a_lines_flags_name_its_kind() {
        for (flags, kind) in [
            (json!({ "fractured": true }), Kind::Fractured),
            (json!({ "desecrated": true }), Kind::Desecrated),
            (json!({ "crafted": true }), Kind::Crafted),
            (json!({ "fractured": false }), Kind::Explicit),
            (json!({ "fractured": "yes" }), Kind::Explicit),
            (json!(null), Kind::Explicit),
        ] {
            assert_eq!(flagged(&flags, Kind::Explicit), kind, "{flags}");
        }
    }

    #[test]
    fn a_header_names_the_kind_the_slot_the_name_and_the_tier() {
        let header = |kind, meta: Value| Block::new(kind, &meta).header("Unique Modifier");
        assert_eq!(
            header(
                Kind::Fractured,
                json!({ "name": "Cremating", "tier": "P2" })
            ),
            "{ Fractured Prefix Modifier \"Cremating\" (Tier: 2) }"
        );
        assert_eq!(
            header(Kind::Explicit, json!({ "name": "of Fire", "tier": "S0" })),
            "{ Suffix Modifier \"of Fire\" }"
        );
        assert_eq!(header(Kind::Implicit, json!({})), "{ Implicit Modifier }");
        // Neither kind nor slot: the fallback. A name with a quote is left out.
        assert_eq!(header(Kind::Explicit, json!({})), "{ Unique Modifier }");
        assert_eq!(
            header(Kind::Explicit, json!({ "name": "a \"b\"", "tier": "P1" })),
            "{ Prefix Modifier }"
        );
    }

    #[test]
    fn veiled_modifiers_are_written_by_their_slot() {
        let item = json!({ "veiledMods": ["Suffix01", "Prefix05"] });
        // Prefixes first; no header without a fallback.
        assert_eq!(
            explicit_lines(&item, None),
            [labels::VEILED_PREFIX, labels::VEILED_SUFFIX]
        );
        let with_headers = explicit_lines(&item, Some("Unique Modifier"));
        assert_eq!(with_headers[0], "{ Prefix Modifier }");
        assert_eq!(with_headers.len(), 4);
    }
}
