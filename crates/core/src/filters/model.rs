// Ported from Exiled Exchange 2 renderer/src/web/price-check/filters/interfaces.ts @ a025aebe (MIT).
//! The filters of a price check: what the query reads and what the panel shows and edits.

use serde::Serialize;

use crate::data::Decimals;
use crate::item::{ItemCategory, ModifierType, StatSource, UltimatumHint};

/// The filter sets of one item; the panel starts on `active`.
#[derive(Debug, Clone)]
pub struct Presets {
    pub active: PresetKind,
    pub presets: Vec<Preset>,
}

impl Presets {
    /// The preset the panel starts on. Presets are never empty.
    pub fn active(&self) -> &Preset {
        self.presets
            .iter()
            .find(|p| p.kind == self.active)
            .unwrap_or(&self.presets[0])
    }

    /// The same preset, to edit.
    pub fn active_mut(&mut self) -> &mut Preset {
        let index = self.presets.iter().position(|p| p.kind == self.active);
        &mut self.presets[index.unwrap_or(0)]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetKind {
    /// Properties, pseudo totals and the item's stats.
    Default,
    /// The item as a crafting base: its exact stats.
    BaseItem,
    /// The item's exact stats, for kinds that have no default view.
    Exact,
}

#[derive(Debug, Clone)]
pub struct Preset {
    pub kind: PresetKind,
    pub item: ItemFilters,
    pub stats: Vec<StatFilter>,
}

/// Settings that change the filters (config keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilterOptions {
    /// Percent below (or above) a roll that a stat search starts from.
    pub stat_range: u32,
    /// Turn on the valuable stats of an item.
    pub smart_defaults: bool,
}

/// Filters on the item itself. `None` means the panel does not offer the filter.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ItemFilters {
    pub search: Search,
    /// Search the category instead of the base type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relaxed: Option<Toggle<ItemCategory>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity: Option<Toggle<RarityFilter>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_level: Option<Numeric>,
    /// Searched as a maximum.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires_level: Option<Numeric>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<Numeric>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rune_sockets: Option<Numeric>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gem_level: Option<Numeric>,
    /// Searched as an exact tier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waystone_tier: Option<Numeric>,
    /// Trials and logbooks; a trial searches it as a maximum.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area_level: Option<Numeric>,
    /// Trials: searched as the lowest area level that awards them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ascendancy_points: Option<Numeric>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ultimatum_hint: Option<Toggle<UltimatumHint>>,
    /// The exchange's minimum stock.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_size: Option<Numeric>,
    /// Unidentified items: `Some(tier)` searches the tier, `None` unidentified items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unidentified: Option<Toggle<Option<u32>>>,
    /// Unrevealed modifiers: their count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unrevealed: Option<Numeric>,
    pub corrupted: Flag,
    pub twice_corrupted: Flag,
    pub mirrored: Flag,
    pub sanctified: Flag,
    pub fractured: Flag,
}

impl ItemFilters {
    pub fn new(search: Search) -> Self {
        Self {
            search,
            relaxed: None,
            rarity: None,
            item_level: None,
            requires_level: None,
            quality: None,
            rune_sockets: None,
            gem_level: None,
            waystone_tier: None,
            area_level: None,
            ascendancy_points: None,
            ultimatum_hint: None,
            stack_size: None,
            unidentified: None,
            unrevealed: None,
            corrupted: Flag::Any,
            twice_corrupted: Flag::Any,
            mirrored: Flag::Any,
            sanctified: Flag::Any,
            fractured: Flag::Any,
        }
    }
}

/// What the search names, by English (trade) names.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Search {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_type: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Numeric {
    pub value: u32,
    pub enabled: bool,
}

impl Numeric {
    pub fn new(value: u32, enabled: bool) -> Self {
        Self { value, enabled }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Toggle<T> {
    pub value: T,
    pub enabled: bool,
}

/// A yes/no property of the item, as the search asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    Any,
    No,
    Yes,
}

/// The rarity searched; a turned-off filter searches non-unique items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RarityFilter {
    Normal,
    Magic,
    NonUnique,
}

/// One stat filter: what the query reads and what the panel shows.
#[derive(Debug, Clone, PartialEq)]
pub struct StatFilter {
    pub search: StatSearch,
    pub view: StatView,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StatSearch {
    pub target: Target,
    /// Searched as `id|option`.
    pub option: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// The trade site counts the roll with the opposite sign.
    pub invert: bool,
    /// Listings must not have it.
    pub not: bool,
    pub enabled: bool,
    pub extra: Option<Extra>,
}

impl StatSearch {
    /// A search part with nothing but a target.
    pub fn new(target: Target, enabled: bool) -> Self {
        Self {
            target,
            option: None,
            min: None,
            max: None,
            invert: false,
            not: false,
            enabled,
            extra: None,
        }
    }

    /// Searches the DPS of one element, or of all: from that element's minimum.
    pub fn choose_element(&mut self, element: Element) {
        if let Some(Extra::Elemental(elemental)) = &mut self.extra {
            elemental.choice = element;
            self.min = elemental.min(element);
        }
    }
}

/// What a filter searches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Trade stat ids; empty when the trade site does not list the stat for this type.
    Stat(Vec<String>),
    Internal(InternalId),
}

/// Filters that search an item property rather than a trade stat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InternalId {
    Armour,
    Evasion,
    EnergyShield,
    Ward,
    Block,
    TotalDps,
    PhysicalDps,
    ElementalDps,
    Crit,
    Aps,
    ReloadTime,
    Spirit,
    EmptyModifier,
    MagicRarity,
    /// How many of a Mageblood's Legacies repeat a kind.
    MagebloodDuplicates,
    WaystoneRevives,
    WaystonePackSize,
    /// Also Monster Effectiveness, which took over its trade id.
    WaystoneMagicMonsters,
    /// Also Monster Rarity, which took over its trade id.
    WaystoneRareMonsters,
    WaystoneDropChance,
    WaystoneItemRarity,
}

/// Choices some filters carry besides their roll.
#[derive(Debug, Clone, PartialEq)]
pub enum Extra {
    /// Elemental DPS: which element is searched.
    Elemental(ElementalDps),
    /// Empty modifier slots: which kind, and how many of each.
    EmptyModifier { slot: Slot, counts: SlotCounts },
}

/// Where the search of each element's DPS starts; `None` for an element the weapon has none of.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementalDps {
    pub choice: Element,
    /// All elements together.
    pub any: Option<f64>,
    pub fire: Option<f64>,
    pub cold: Option<f64>,
    pub lightning: Option<f64>,
}

impl ElementalDps {
    /// The minimum a search of `element` starts with.
    pub fn min(&self, element: Element) -> Option<f64> {
        match element {
            Element::Any => self.any,
            Element::Fire => self.fire,
            Element::Cold => self.cold,
            Element::Lightning => self.lightning,
        }
    }

    /// The choices the panel offers: all elements, and each the weapon has.
    pub fn elements(&self) -> impl Iterator<Item = Element> + '_ {
        let all = [
            Element::Any,
            Element::Fire,
            Element::Cold,
            Element::Lightning,
        ];
        all.into_iter()
            .filter(|element| *element == Element::Any || self.min(*element).is_some())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element {
    Any,
    Fire,
    Cold,
    Lightning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Any,
    Prefix,
    Suffix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotCounts {
    pub any: u32,
    pub prefix: u32,
    pub suffix: u32,
}

impl SlotCounts {
    pub fn get(&self, slot: Slot) -> u32 {
        match slot {
            Slot::Any => self.any,
            Slot::Prefix => self.prefix,
            Slot::Suffix => self.suffix,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StatView {
    /// The stat's ref, or the property's label.
    pub stat_ref: String,
    /// The line as the panel shows it, `#` for the value.
    pub text: String,
    pub tag: FilterTag,
    pub hidden: Option<HideReason>,
    pub roll: Option<FilterRoll>,
    /// The item's stats that make up the filter.
    pub sources: Vec<StatSource>,
    /// The oils of an anointment.
    pub oils: Option<[Emotion; 3]>,
}

impl StatView {
    /// A view of nothing but its text.
    pub fn new(stat_ref: impl Into<String>, text: impl Into<String>, tag: FilterTag) -> Self {
        Self {
            stat_ref: stat_ref.into(),
            text: text.into(),
            tag,
            hidden: None,
            roll: None,
            sources: Vec::new(),
            oils: None,
        }
    }
}

/// The item's roll, as the panel shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilterRoll {
    pub value: f64,
    /// The range the stat rolls in (uniques).
    pub bounds: Option<Range>,
    /// How many decimal places the value and its range are written with.
    pub dp: Decimals,
}

impl FilterRoll {
    /// A whole number that is no roll: a count.
    pub fn fixed(value: f64) -> Self {
        Self {
            value,
            bounds: None,
            dp: Decimals::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub min: f64,
    pub max: f64,
}

/// How the panel colours and groups a filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterTag {
    Pseudo,
    Explicit,
    Implicit,
    Crafted,
    Enchant,
    Veiled,
    Fractured,
    Rune,
    Sanctum,
    Desecrated,
    Skill,
    Property,
    /// Differs between copies of a unique.
    Variant,
    Mutated,
    /// A corruption enchant.
    Corrupted,
    /// Listings must not have it.
    Not,
}

impl From<ModifierType> for FilterTag {
    fn from(mod_type: ModifierType) -> Self {
        match mod_type {
            ModifierType::Pseudo => Self::Pseudo,
            ModifierType::Explicit => Self::Explicit,
            ModifierType::Implicit => Self::Implicit,
            ModifierType::Crafted => Self::Crafted,
            ModifierType::Enchant => Self::Enchant,
            ModifierType::Veiled => Self::Veiled,
            ModifierType::Fractured => Self::Fractured,
            ModifierType::Rune => Self::Rune,
            ModifierType::Sanctum => Self::Sanctum,
            ModifierType::Desecrated => Self::Desecrated,
            ModifierType::Skill => Self::Skill,
        }
    }
}

/// Why a filter is hidden; the panel words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HideReason {
    /// Every copy has the same roll.
    ConstRoll,
    /// Waystones search their properties only.
    ForMap,
    /// Few buyers care about a waystone's revives.
    Revives,
    /// The same stat as an explicit one, which is searched instead.
    ForCrafting,
    NotMaxLevel,
    EmptyModifier,
    Anointment,
    LowItemLevel,
    NotCannon,
    FlaskEnchant,
    TotalAllResistances,
    CraftedChaos,
    ElementalResistance,
    AttributeSameSecondAndThird,
    AttributeSmallestTotal,
    ElementalDps,
    PhysicalDps,
}

/// The emotions anointments are made of, in the order the data numbers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emotion {
    DilutedLiquidIre,
    DilutedLiquidGuilt,
    DilutedLiquidGreed,
    LiquidParanoia,
    LiquidEnvy,
    LiquidDisgust,
    LiquidDespair,
    ConcentratedLiquidFear,
    ConcentratedLiquidSuffering,
    ConcentratedLiquidIsolation,
    PotentLiquidMelancholy,
    PotentLiquidFerocity,
    PotentLiquidContempt,
}
