// Ported from Exiled Exchange 2 renderer/src/assets/data/index.ts @ a025aebe (MIT).
//! The item and stat tables synced from Exiled Exchange 2 (`data/`): embedded, parsed once, indexed for lookups.

mod items;
mod stats;
mod trade;

use std::collections::HashMap;
use std::collections::hash_map::Entry;

pub use items::{BaseType, Craftable, MapInfo, Namespace, RuneEffect, UniqueBase};
pub use stats::{
    Better, Decimals, Resolver, Stat, StatEntry, StatGroup, StatMatcher, StatTrade, TradeIds,
};
pub use trade::TradeData;

use crate::item::{ItemCategory, ModifierType};

pub(crate) const ITEMS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/items.ndjson"
));
pub(crate) const STATS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/stats.ndjson"
));

#[derive(Debug, thiserror::Error)]
pub enum DataError {
    #[error("{file} line {line}: {source}")]
    Json {
        file: &'static str,
        line: usize,
        source: serde_json::Error,
    },
    #[error("{file}: {key:?} is in two records")]
    Duplicate { file: &'static str, key: String },
    #[error("trade site {what} list: {source}")]
    TradeJson {
        what: &'static str,
        source: serde_json::Error,
    },
}

/// `(namespace, name)` to a run of records `(start, len)`.
type ItemIndex = HashMap<(Namespace, String), (usize, usize)>;

/// A rune and one of its effects, found by the effect's trade id.
#[derive(Debug, Clone, Copy)]
pub struct RuneRef<'d> {
    pub rune: &'d BaseType,
    pub effect: &'d RuneEffect,
}

/// The game data, with indexes for the lookups the parser makes.
pub struct GameData {
    items: Vec<BaseType>,
    /// `(namespace, name)` to a run of records: all records of a unique (one per base), else the first.
    items_by_name: ItemIndex,
    items_by_ref: ItemIndex,
    stats: Vec<StatEntry>,
    /// Every matcher string and advanced string to its entry.
    stat_by_match: HashMap<String, usize>,
    stat_by_ref: HashMap<String, usize>,
    /// Lines in the longest matcher string.
    max_matcher_lines: usize,
    /// Soul core and rune effects by their first trade id: `(item, effect)` indexes.
    runes_by_trade_id: HashMap<String, Vec<(usize, usize)>>,
    /// The first record with each exchange tag.
    items_by_trade_tag: HashMap<String, usize>,
}

impl GameData {
    /// The tables built into the binary.
    pub fn embedded() -> Result<Self, DataError> {
        Self::from_ndjson(ITEMS, STATS)
    }

    /// Tables from ndjson text: one JSON record per line.
    pub fn from_ndjson(items: &str, stats: &str) -> Result<Self, DataError> {
        let mut items: Vec<BaseType> = parse_lines("items.ndjson", items)?;
        for item in &mut items {
            own_rune_values(&mut item.augment);
        }
        let stats: Vec<StatEntry> = parse_lines("stats.ndjson", stats)?;
        Ok(Self {
            items_by_name: index_items(&items, |item| &item.name)?,
            items_by_ref: index_items(&items, |item| &item.ref_name)?,
            stat_by_match: index_stats(&stats, |stat| {
                stat.matchers
                    .iter()
                    .flat_map(StatMatcher::strings)
                    .collect()
            })?,
            stat_by_ref: index_stats(&stats, |stat| vec![&stat.stat_ref])?,
            max_matcher_lines: max_matcher_lines(&stats),
            runes_by_trade_id: index_runes(&items),
            items_by_trade_tag: index_trade_tags(&items),
            items,
            stats,
        })
    }

    /// Records with this display name: every base of a unique, else one record. Empty when unknown.
    pub fn items_by_name(&self, namespace: Namespace, name: &str) -> &[BaseType] {
        self.run(&self.items_by_name, namespace, name)
    }

    /// Every rune and soul core.
    #[cfg(test)]
    pub(crate) fn runes(&self) -> impl Iterator<Item = &BaseType> {
        self.items.iter().filter(|item| !item.augment.is_empty())
    }

    /// The item the exchange names with this tag (`exalted`).
    pub fn item_by_trade_tag(&self, tag: &str) -> Option<&BaseType> {
        self.items_by_trade_tag.get(tag).map(|&i| &self.items[i])
    }

    /// Records with this ref (English) name; as [`Self::items_by_name`].
    pub fn items_by_ref(&self, namespace: Namespace, ref_name: &str) -> &[BaseType] {
        self.run(&self.items_by_ref, namespace, ref_name)
    }

    /// The stat or group with a matcher for this line.
    pub fn stat_entry_by_match(&self, line: &str) -> Option<&StatEntry> {
        self.stat_by_match
            .get(line)
            .map(|&index| &self.stats[index])
    }

    /// The single stat with a matcher for this line, and that matcher. `None` when several stats of a group match.
    pub fn stat_by_match(&self, line: &str) -> Option<(&Stat, &StatMatcher)> {
        let mut found = self
            .stat_entry_by_match(line)?
            .stats()
            .iter()
            .filter_map(|stat| matcher_for(stat, line).map(|matcher| (stat, matcher)));
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }

    /// The stat or group holding a stat with this ref.
    pub fn stat_entry_by_ref(&self, stat_ref: &str) -> Option<&StatEntry> {
        self.stat_by_ref
            .get(stat_ref)
            .map(|&index| &self.stats[index])
    }

    /// The stat with this ref and a pseudo trade id, also inside a group.
    pub fn pseudo_stat(&self, stat_ref: &str) -> Option<&Stat> {
        self.stat_of_type(stat_ref, ModifierType::Pseudo)
    }

    /// The stat with this ref that has trade ids of this type, also inside a group.
    pub fn stat_of_type(&self, stat_ref: &str, mod_type: ModifierType) -> Option<&Stat> {
        self.stat_entry_by_ref(stat_ref)?
            .stats()
            .iter()
            .find(|stat| stat.stat_ref == stat_ref && stat.trade.ids.contains_key(&mod_type))
    }

    /// Lines in the longest matcher string: no stat spans more lines of item text.
    pub fn max_matcher_lines(&self) -> usize {
        self.max_matcher_lines
    }

    /// Rune and soul core effects with this trade id.
    pub fn runes_by_trade_id<'d>(&'d self, trade_id: &str) -> impl Iterator<Item = RuneRef<'d>> {
        self.runes_by_trade_id
            .get(trade_id)
            .into_iter()
            .flatten()
            .map(|&(item, effect)| RuneRef {
                rune: &self.items[item],
                effect: &self.items[item].augment[effect],
            })
    }

    fn run(&self, index: &ItemIndex, namespace: Namespace, name: &str) -> &[BaseType] {
        index
            .get(&(namespace, name.to_owned()))
            .map_or(&[], |&(start, len)| &self.items[start..start + len])
    }
}

fn matcher_for<'s>(stat: &'s Stat, line: &str) -> Option<&'s StatMatcher> {
    stat.matchers.iter().find(|matcher| matcher.matches(line))
}

fn parse_lines<T: serde::de::DeserializeOwned>(
    file: &'static str,
    text: &str,
) -> Result<Vec<T>, DataError> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(number, line)| {
            serde_json::from_str(line).map_err(|source| DataError::Json {
                file,
                line: number + 1,
                source,
            })
        })
        .collect()
}

/// Runs of records by namespace and name. A unique's records must be next to each other; for anything else the first
/// record wins, as in EE2.
fn index_items(
    items: &[BaseType],
    name: impl Fn(&BaseType) -> &String,
) -> Result<ItemIndex, DataError> {
    let mut index = ItemIndex::new();
    for (position, item) in items.iter().enumerate() {
        if name(item).is_empty() {
            continue;
        }
        match index.entry((item.namespace, name(item).clone())) {
            Entry::Vacant(entry) => {
                entry.insert((position, 1));
            }
            Entry::Occupied(mut entry) if item.namespace == Namespace::Unique => {
                let (start, len) = entry.get_mut();
                if *start + *len != position {
                    return Err(DataError::Duplicate {
                        file: "items.ndjson",
                        key: name(item).clone(),
                    });
                }
                *len += 1;
            }
            Entry::Occupied(_) => {}
        }
    }
    Ok(index)
}

fn index_trade_tags(items: &[BaseType]) -> HashMap<String, usize> {
    let mut index = HashMap::new();
    for (position, item) in items.iter().enumerate() {
        if let Some(tag) = &item.trade_tag {
            index.entry(tag.clone()).or_insert(position);
        }
    }
    index
}

/// Strings of each entry's stats to the entry. A string in two entries is an error.
fn index_stats(
    stats: &[StatEntry],
    keys: impl Fn(&Stat) -> Vec<&String>,
) -> Result<HashMap<String, usize>, DataError> {
    let mut index = HashMap::new();
    for (position, entry) in stats.iter().enumerate() {
        for key in entry.stats().iter().flat_map(&keys) {
            if let Some(other) = index.insert(key.clone(), position)
                && other != position
            {
                return Err(DataError::Duplicate {
                    file: "stats.ndjson",
                    key: key.clone(),
                });
            }
        }
    }
    Ok(index)
}

fn max_matcher_lines(stats: &[StatEntry]) -> usize {
    stats
        .iter()
        .flat_map(StatEntry::stats)
        .flat_map(|stat| &stat.matchers)
        .flat_map(StatMatcher::strings)
        .map(|string| string.lines().count())
        .max()
        .unwrap_or(1)
}

/// Leaves each effect its own values. The data gives every line of a rune the values of all its lines on the same
/// categories, in the order of the lines: a line takes one value for each `#`, or one if it has none.
fn own_rune_values(effects: &mut [RuneEffect]) {
    let taken = |effect: &RuneEffect| effect.string.matches('#').count().max(1);
    for index in 0..effects.len() {
        let before = &effects[..index];
        let same_items = |other: &&RuneEffect| other.categories == effects[index].categories;
        let start: usize = before.iter().filter(same_items).map(taken).sum();
        let count = taken(&effects[index]);
        let values = &mut effects[index].values;
        // A list of another shape: its first values.
        let start = if start + count <= values.len() {
            start
        } else {
            0
        };
        values.truncate(start + count);
        values.drain(..start);
    }
}

/// Effects of soul cores and runes that have a trade id, by that id.
fn index_runes(items: &[BaseType]) -> HashMap<String, Vec<(usize, usize)>> {
    let mut index: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
    let soul_cores = items.iter().enumerate().filter(|(_, item)| {
        item.craftable
            .as_ref()
            .is_some_and(|craftable| craftable.category == ItemCategory::SoulCore)
    });
    for (item, base) in soul_cores {
        for (effect, rune_effect) in base.augment.iter().enumerate() {
            if let Some(trade_id) = rune_effect.trade_id.as_ref().and_then(|ids| ids.first()) {
                index
                    .entry(trade_id.clone())
                    .or_default()
                    .push((item, effect));
            }
        }
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    fn embedded() -> &'static GameData {
        &crate::test_support::DATA
    }

    // From EE2 specs/data/dataLoader.test.ts: "Random stats should be present".
    #[test]
    fn random_stats_are_present() {
        let data = embedded();
        for stat_ref in [
            "Adds # to # Physical Damage",
            "Adds # to # Lightning Damage",
            "#% to Fire Resistance",
            "Knockback direction is reversed",
            "Regenerate # Life per second per Maximum Energy Shield",
            "Increases and Reductions to Minion Attack Speed also affect you",
            "Notable Passive Skills in Radius also grant Projectiles have #% chance for an additional Projectile when \
             Forking",
            "Every Rage also grants #% increased Armour",
            "Recover #% of maximum Life for each Endurance Charge consumed",
            "#% increased Freeze Buildup",
            "Has Purple Smoke",
            "On Corruption, Item gains two Enchantments",
        ] {
            assert!(data.stat_entry_by_ref(stat_ref).is_some(), "{stat_ref}");
        }
    }

    /// Stat refs and item names the code names exist in the data (EE2 checks its own at start and only logs).
    #[test]
    fn hard_coded_names_exist() {
        let data = embedded();
        let parser_only = [
            "Grants Skill: Parry",
            "Grants Skill: Raise Shield",
            "Grants Skill: Spear Throw",
            "Blood Magic",
        ];
        for stat_ref in crate::names::stats::ALL.into_iter().chain(parser_only) {
            assert!(data.stat_entry_by_ref(stat_ref).is_some(), "{stat_ref}");
        }
        for name in crate::names::items::ALL {
            let found = [Namespace::Item, Namespace::Unique]
                .iter()
                .any(|namespace| !data.items_by_ref(*namespace, name).is_empty());
            assert!(found, "{name}");
        }
    }

    // From EE2 specs/data/dataLoader.test.ts: "should not throw with empty list", retargeted to the rune index.
    #[test]
    fn empty_tables_load() {
        let data = &*crate::test_support::EMPTY;
        assert_eq!(data.runes_by_trade_id("rune.stat_1").count(), 0);
        assert!(data.items_by_name(Namespace::Item, "Anything").is_empty());
    }

    #[test]
    fn every_category_is_known() {
        let data = embedded();
        for item in &data.items {
            if let Some(craftable) = &item.craftable {
                assert_ne!(
                    craftable.category,
                    ItemCategory::Unknown,
                    "{}",
                    item.ref_name
                );
            }
        }
    }

    /// EE2 picks between variants of a base by `disc`; that step is not ported (decision 31).
    #[test]
    fn no_record_needs_a_variant_pick() {
        assert!(!ITEMS.contains("\"disc\""));
    }

    #[test]
    fn a_unique_finds_all_its_bases() {
        let data = embedded();
        let bases: Vec<_> = data
            .items_by_name(Namespace::Unique, "Ab Aeterno")
            .iter()
            .map(|item| item.unique.as_ref().unwrap().base.as_str())
            .collect();
        assert_eq!(bases, ["Grand Cuisses", "Runemastered Grand Cuisses"]);
    }

    #[test]
    fn a_base_finds_one_record() {
        let data = embedded();
        let found = data.items_by_ref(Namespace::Gem, "Accelerated Growth");
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn a_line_resolves_to_its_stat_and_matcher() {
        let data = embedded();
        let (stat, matcher) = data.stat_by_match("#% to Fire Resistance").unwrap();
        assert_eq!(stat.stat_ref, "#% to Fire Resistance");
        assert!(!matcher.negate);
    }

    /// A group whose stats share the line needs the item to pick one (the parser's resolvers).
    #[test]
    fn a_line_shared_by_a_group_does_not_resolve_alone() {
        let data = embedded();
        let line = "#% reduced Evasion Rating";
        assert!(matches!(
            data.stat_entry_by_match(line),
            Some(StatEntry::Group(_))
        ));
        assert!(data.stat_by_match(line).is_none());
    }

    #[test]
    fn tower_shield_runes_apply_to_shields_and_claws_to_nothing() {
        let data = embedded();
        let mut categories = data
            .items
            .iter()
            .flat_map(|item| &item.augment)
            .flat_map(|effect| &effect.categories);
        assert!(
            categories
                .clone()
                .any(|category| *category == ItemCategory::TowerShield)
        );
        assert!(categories.all(|category| *category != ItemCategory::Unknown));
    }

    #[test]
    fn rune_lines_keep_their_own_values() {
        let data = embedded();
        let effect = |rune: &str, line: &str| {
            let rune = &data.items_by_ref(Namespace::Item, rune)[0];
            let effect = rune.augment.iter().find(|effect| effect.string == line);
            effect.unwrap_or_else(|| panic!("{line}")).values.clone()
        };
        // One line.
        assert_eq!(
            effect("Greater Iron Rune", "#% increased Physical Damage"),
            [18.0]
        );
        // A range.
        assert_eq!(
            effect("Greater Storm Rune", "Adds # to # Lightning Damage"),
            [1.0, 30.0]
        );
        // Lines that share a list: 30, 30 and 10.
        assert_eq!(effect("Rune of Foundations", "# to Armour"), [30.0]);
        assert_eq!(
            effect("Rune of Foundations", "# to maximum Energy Shield"),
            [10.0]
        );
        // A line without a number takes a value too.
        let line = "#% to Chaos Resistance for each Corrupted Item Equipped";
        assert_eq!(effect("Atziri's Soul Core of Inoculation", line), [2.0]);
        assert_eq!(
            effect("Legacy of Erian's Cobble", "# to maximum Mana"),
            [10.0]
        );
        // Every line gets as many values as it has numbers.
        for effect in data.items.iter().flat_map(|item| &item.augment) {
            let numbers = effect.string.matches('#').count().max(1);
            assert_eq!(effect.values.len(), numbers, "{}", effect.string);
        }
    }

    #[test]
    fn runes_are_found_by_trade_id() {
        let data = embedded();
        let trade_id = data
            .items
            .iter()
            .flat_map(|item| &item.augment)
            .find_map(|effect| effect.trade_id.as_ref()?.first().cloned())
            .unwrap();
        assert!(data.runes_by_trade_id(&trade_id).count() > 0);
    }

    #[test]
    fn fields_for_the_filters_load() {
        let data = embedded();
        let stat = |stat_ref| {
            data.stat_entry_by_ref(stat_ref)
                .and_then(|entry| entry.stats().iter().find(|s| s.stat_ref == stat_ref))
                .unwrap()
        };
        assert_eq!(stat("#% to Critical Hit Chance").dp, Decimals::Places(2));
        assert_eq!(stat("# to maximum Life").better, Better::Positive);
        let tagged = data.items_by_ref(Namespace::Item, "Divine Orb")[0]
            .trade_tag
            .as_deref();
        assert_eq!(tagged, Some("divine"));
        let exalted = data
            .item_by_trade_tag("exalted")
            .map(|i| i.ref_name.as_str());
        assert_eq!(exalted, Some("Exalted Orb"));
        assert!(data.item_by_trade_tag("nothing").is_none());
        let all = || data.stats.iter().flat_map(StatEntry::stats);
        assert_eq!(all().filter(|s| s.trade.option).count(), 7);
        assert_eq!(all().filter(|s| s.trade.inverted).count(), 6);
        assert!(all().any(|s| s.better == Better::Negative));
        assert!(all().flat_map(|s| &s.matchers).any(|m| m.oils.is_some()));
        assert_eq!(
            data.items
                .iter()
                .filter_map(|i| i.unique.as_ref())
                .filter_map(|u| u.fixed_stats.as_ref())
                .map(|fixed| fixed.is_empty())
                .fold([0, 0], |[full, empty], e| if e {
                    [full, empty + 1]
                } else {
                    [full + 1, empty]
                }),
            [16, 9]
        );
    }

    #[test]
    fn stats_span_a_few_lines_at_most() {
        assert_eq!(embedded().max_matcher_lines(), 4);
    }

    #[test]
    fn a_line_error_names_file_and_line() {
        let error = GameData::from_ndjson("", "{\"ref\": \"a\"}\nnot json")
            .err()
            .unwrap();
        assert!(
            error.to_string().starts_with("stats.ndjson line 1"),
            "{error}"
        );
    }
}
