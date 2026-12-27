// Ported from Exiled Exchange 2 renderer/src/parser/ParsedItem.ts, meta.ts and modifiers.ts @ a025aebe (MIT).
//! Parsed item model shared by the parser, filters and UI.

use std::borrow::Cow;

use serde::de::IntoDeserializer;
use serde::de::value::{Error, StrDeserializer};
use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize, Serializer};

use crate::data::{BaseType, Stat, StatMatcher};

/// What the parser reads from an item's text.
#[derive(Debug, Clone, Serialize)]
pub struct Item<'d> {
    /// The data record: the base type, or the unique or gem itself. Owned when it comes from the trade site's lists.
    pub base: Cow<'d, BaseType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity: Option<Rarity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<ItemCategory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires: Option<Requirements>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<u32>,
    /// The modifiers a catalyst raised (rings, amulets, jewels).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality_type: Option<QualityType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armour: Option<ArmourProps>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<WeaponProps>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gem_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_size: Option<StackSize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waystone: Option<WaystoneProps>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rune_sockets: Option<RuneSockets>,
    /// Area level of trial items and logbooks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trials: Option<Trials>,
    /// The modifiers of each area of an Expedition Logbook.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub logbook_areas: Vec<Vec<Modifier<'d>>>,
    pub unidentified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unidentified_tier: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrupted: Option<Corruption>,
    pub unmodifiable: bool,
    pub mirrored: bool,
    pub sanctified: bool,
    pub foil: bool,
    /// Has a fractured modifier.
    pub fractured: bool,
    /// Has a desecrated modifier not yet revealed.
    pub unrevealed: bool,
    /// The price note the owner set, as the game shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub modifiers: Vec<Modifier<'d>>,
    /// Each stat summed over the modifiers of its type.
    pub stats: Vec<StatSum<'d>>,
    /// Modifier lines that match no stat.
    pub unknown_modifiers: Vec<UnknownModifier>,
}

impl<'d> Item<'d> {
    /// Currency can still change it: a craftable base, not corrupted, mirrored or sanctified.
    pub fn is_modifiable(&self) -> bool {
        self.base.craftable.is_some()
            && self.corrupted.is_none()
            && !self.mirrored
            && !self.sanctified
    }

    /// The modifier a stat source points at.
    pub fn source_modifier(&self, source: &StatSource) -> Option<&Modifier<'d>> {
        self.modifiers.get(source.modifier)
    }

    /// The stat line a stat source points at.
    pub fn source_stat(&self, source: &StatSource) -> Option<&ParsedStat<'d>> {
        self.source_modifier(source)?.stats.get(source.stat)
    }

    /// Rune sockets the item has without corruption: by unique, else by category.
    pub fn max_rune_sockets(&self) -> u32 {
        match self.base.ref_name.as_str() {
            "Atziri's Splendour" => return 6,
            "Runeseeker's Call" => return 5,
            "Greymake" | "Morior Invictus" | "The Bringer of Rain" => return 4,
            "Serle's Grit" => return 3,
            "Darkness Enthroned" | "Mahuxotl's Machination" => return 2,
            "Grasping Ring" | "Corona Amulet" | "Stalking Belt" => return 1,
            _ => {}
        }
        use ItemCategory::*;
        match self.category {
            Some(
                BodyArmour | TwoHandAxe | TwoHandMace | TwoHandSword | Crossbow | Bow | Warstaff
                | Staff | Talisman | Trap,
            ) => 2,
            Some(
                Helmet | Gloves | Boots | OneHandAxe | OneHandMace | OneHandSword | Dagger | Focus
                | Spear | Flail | Wand | Buckler | Sceptre | TowerShield | Targe | CrestShield,
            ) => 1,
            _ => 0,
        }
    }

    /// The matcher text for a stat with this total roll, and whether it reads as the negative of the stat.
    pub fn translate_stat(&self, stat: &Stat, roll: Option<&StatRoll>) -> (String, bool) {
        let matchers = &stat.matchers;
        let constant = || matchers.iter().find(|m| m.value.is_none());
        let found = match roll {
            None => constant().or(matchers.first()),
            Some(roll) => {
                // 0 counts as no option (upstream's truthiness test).
                let wanted = roll.option.filter(|o| *o != 0.0).unwrap_or(roll.value);
                matchers
                    .iter()
                    .find(|m| m.value == Some(wanted))
                    .or_else(|| {
                        let same_sign = sign(roll.min) == sign(roll.max);
                        matchers.iter().find(|m| {
                            m.value.is_none()
                                && if same_sign {
                                    m.negate == (roll.value < 0.0)
                                } else {
                                    !m.negate
                                }
                        })
                    })
                    .or_else(constant)
            }
        };
        match found {
            Some(matcher) => (matcher.string.clone(), matcher.negate),
            None => {
                tracing::debug!(stat = stat.stat_ref, "no matcher for the roll");
                (stat.stat_ref.clone(), false)
            }
        }
    }
}

/// -1, 0 or 1 (`f64::signum` gives 1 for 0).
fn sign(x: f64) -> i8 {
    if x > 0.0 {
        1
    } else if x < 0.0 {
        -1
    } else {
        0
    }
}

/// The total of a stat's sources: one source as it is, several summed (a source without a roll counts 1).
pub fn stat_sources_total(sources: &[StatSource]) -> Option<StatRoll> {
    if let [only] = sources {
        return only.contributes;
    }
    let mut sum = StatRoll {
        value: 0.0,
        min: 0.0,
        max: 0.0,
        option: None,
    };
    for source in sources {
        let roll = source.contributes.unwrap_or(StatRoll {
            value: 1.0,
            min: 1.0,
            max: 1.0,
            option: None,
        });
        sum.value += roll.value;
        sum.min += roll.min;
        sum.max += roll.max;
        sum.option = roll.option;
    }
    Some(sum)
}

impl<'d> Item<'d> {
    /// An item with nothing read yet.
    pub fn new(base: &'d BaseType) -> Self {
        Self {
            base: Cow::Borrowed(base),
            rarity: None,
            category: None,
            item_level: None,
            requires: None,
            quality: None,
            quality_type: None,
            armour: None,
            weapon: None,
            gem_level: None,
            stack_size: None,
            waystone: None,
            rune_sockets: None,
            area_level: None,
            trials: None,
            logbook_areas: Vec::new(),
            unidentified: false,
            unidentified_tier: None,
            corrupted: None,
            unmodifiable: false,
            mirrored: false,
            sanctified: false,
            foil: false,
            fractured: false,
            unrevealed: false,
            note: None,
            modifiers: Vec::new(),
            stats: Vec::new(),
            unknown_modifiers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
}

impl Rarity {
    /// As the rarity line writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Magic => "Magic",
            Self::Rare => "Rare",
            Self::Unique => "Unique",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Requirements {
    pub level: u32,
    pub str: u32,
    pub dex: u32,
    pub int: u32,
}

/// Defences as the item shows them, quality and modifiers included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct ArmourProps {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evasion: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy_shield: Option<u32>,
    /// Block chance, percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward: Option<u32>,
}

/// Weapon properties as the item shows them. Damage is the average of a hit.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct WeaponProps {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub physical: Option<f64>,
    /// Fire, cold and lightning together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elemental: Option<f64>,
    /// Fire, cold and lightning added by modifiers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fire: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cold: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lightning: Option<f64>,
    /// Critical hit chance, percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crit: Option<f64>,
    /// Attacks per second.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aps: Option<f64>,
    /// Reload time, seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reload: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spirit: Option<u32>,
}

/// The modifiers a catalyst's quality raises, named as the data tags catalysts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityType {
    #[serde(rename = "attribute_catalyst")]
    Attribute,
    #[serde(rename = "defences_catalyst")]
    Defences,
    #[serde(rename = "chaos_catalyst")]
    Chaos,
    #[serde(rename = "lightning_catalyst")]
    Lightning,
    #[serde(rename = "life_catalyst")]
    Life,
    #[serde(rename = "minion_catalyst")]
    Minion,
    #[serde(rename = "mana_catalyst")]
    Mana,
    #[serde(rename = "attack_catalyst")]
    Attack,
    #[serde(rename = "caster_catalyst")]
    Caster,
    #[serde(rename = "speed_catalyst")]
    Speed,
    #[serde(rename = "cold_catalyst")]
    Cold,
    #[serde(rename = "physical_catalyst")]
    Physical,
    #[serde(rename = "fire_catalyst")]
    Fire,
}

/// A waystone's tier and the properties its modifiers sum to (percentages, except revives).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct WaystoneProps {
    pub tier: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revives: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack_size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub magic_monsters: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rare_monsters: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_chance: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_rarity: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monster_rarity: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effectiveness: Option<u32>,
}

/// Rune sockets: how many the item has, can have, and the runes found in them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuneSockets {
    /// Sockets without a rune.
    pub empty: u32,
    /// Sockets the item has.
    pub current: u32,
    /// Sockets whose rune can be replaced: empty, or not bound to the socket.
    pub available: u32,
    /// Sockets the item's kind has without corruption.
    pub normal: u32,
    /// One entry per socket; `None` is empty.
    pub runes: Vec<Option<SocketedRune>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SocketedRune {
    pub ref_name: String,
    /// Cannot be removed without destroying it.
    pub socket_bound: bool,
}

/// Djinn Barya and Inscribed Ultimatum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Trials {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number_of_trials: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ultimatum_hint: Option<UltimatumHint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum UltimatumHint {
    Victorious,
    Cowardly,
    Deadly,
}

impl UltimatumHint {
    /// The trade site's option id.
    pub fn trade_id(self) -> &'static str {
        match self {
            Self::Victorious => "Victorious",
            Self::Cowardly => "Cowardly",
            Self::Deadly => "Deadly",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StackSize {
    pub value: u32,
    pub max: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Corruption {
    pub twice: bool,
}

/// A modifier: its info line, when the text has one, and the stats it grants.
#[derive(Debug, Clone, Serialize)]
pub struct Modifier<'d> {
    pub info: ModifierInfo,
    pub stats: Vec<ParsedStat<'d>>,
}

/// What an advanced description's `{ … }` line says about a modifier.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModifierInfo {
    #[serde(rename = "type")]
    pub mod_type: ModifierType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation: Option<Generation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<u32>,
    pub tags: Vec<String>,
    /// Percent by which quality or the like raised the rolls ("20% Increased").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roll_incr: Option<f64>,
}

impl ModifierInfo {
    pub fn new(mod_type: ModifierType) -> Self {
        Self {
            mod_type,
            generation: None,
            name: None,
            tier: None,
            rank: None,
            tags: Vec::new(),
            roll_incr: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Generation {
    Prefix,
    Suffix,
    Corrupted,
    Mutated,
}

/// A stat line matched to its stat.
#[derive(Debug, Clone)]
pub struct ParsedStat<'d> {
    /// Owned when it comes from the trade site's lists or merges a group's trade ids.
    pub stat: Cow<'d, Stat>,
    /// Index of the matcher in `stat.matchers`.
    pub matcher: usize,
    pub roll: Option<Roll>,
}

impl ParsedStat<'_> {
    pub fn matcher(&self) -> &StatMatcher {
        &self.stat.matchers[self.matcher]
    }
}

impl Serialize for ParsedStat<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut stat = serializer.serialize_struct("ParsedStat", 3)?;
        stat.serialize_field("stat", &self.stat)?;
        stat.serialize_field("matcher", &self.matcher().string)?;
        stat.serialize_field("roll", &self.roll)?;
        stat.end()
    }
}

/// The values of a stat line: the roll and its range. Lines with several numbers average them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Roll {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    /// The value of a matcher that stands for one (no number in the text).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option: Option<f64>,
    /// Has decimals.
    pub dp: bool,
    /// Quality and the like do not raise it.
    pub unscalable: bool,
    /// Outside the range the modifier rolls today.
    pub legacy: bool,
}

/// A stat summed over the modifiers of one type.
#[derive(Debug, Clone, Serialize)]
pub struct StatSum<'d> {
    pub stat: Cow<'d, Stat>,
    #[serde(rename = "type")]
    pub mod_type: ModifierType,
    pub sources: Vec<StatSource>,
}

/// One stat of one modifier in a [`StatSum`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct StatSource {
    /// Index into [`Item::modifiers`].
    pub modifier: usize,
    /// Index into that modifier's `stats`.
    pub stat: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contributes: Option<StatRoll>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct StatRoll {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnknownModifier {
    pub text: String,
    #[serde(rename = "type")]
    pub mod_type: ModifierType,
}

/// Item category, named by the strings in the game data (the trade query keys on them).
///
/// PoE 1 categories are left out. Anything else in the data reads as `Unknown`; a data test fails on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemCategory {
    #[serde(rename = "Active Skill Gem")]
    ActiveSkillGem,
    Amulet,
    AssassinCoin,
    Belt,
    #[serde(rename = "Body Armour")]
    BodyArmour,
    Boots,
    Bow,
    Breachstone,
    #[serde(rename = "BrequelFruit")]
    Wombgift,
    Buckler,
    Charm,
    CrestShield,
    Crossbow,
    Currency,
    Dagger,
    ExpeditionLogbook,
    Flail,
    Flask,
    Focus,
    Gloves,
    Helmet,
    Incubator,
    Jewel,
    Map,
    MapFragment,
    MetaSkillGem,
    MiscMapItem,
    Omen,
    #[serde(rename = "One Hand Axe")]
    OneHandAxe,
    #[serde(rename = "One Hand Mace")]
    OneHandMace,
    #[serde(rename = "One Hand Sword")]
    OneHandSword,
    PinnacleKey,
    QuestItem,
    Quiver,
    Relic,
    Ring,
    Sceptre,
    /// Tower shields; the data calls them "Shield".
    #[serde(rename = "Shield")]
    TowerShield,
    SoulCore,
    Spear,
    Staff,
    #[serde(rename = "Support Skill Gem")]
    SupportSkillGem,
    Talisman,
    Targe,
    #[serde(rename = "TowerAugment")]
    Tablet,
    #[serde(rename = "TrapTool")]
    Trap,
    #[serde(rename = "Two Hand Axe")]
    TwoHandAxe,
    #[serde(rename = "Two Hand Mace")]
    TwoHandMace,
    #[serde(rename = "Two Hand Sword")]
    TwoHandSword,
    #[serde(rename = "UncutSkillGem")]
    UncutGem,
    VaultKey,
    Wand,
    Warstaff,
    /// Skill gems; set from the rarity line, not from the data.
    Gem,
    #[serde(other)]
    Unknown,
}

impl ItemCategory {
    /// The category with this data name; `None` for names no category has.
    pub fn from_name(name: &str) -> Option<Self> {
        from_name(name).filter(|category| *category != Self::Unknown)
    }

    pub fn is_weapon(self) -> bool {
        use ItemCategory::*;
        matches!(
            self,
            Staff
                | Sceptre
                | Wand
                | OneHandAxe
                | OneHandMace
                | OneHandSword
                | Dagger
                | Spear
                | Flail
                | Bow
                | Crossbow
                | Trap
                | TwoHandAxe
                | TwoHandMace
                | TwoHandSword
                | Warstaff
                | Talisman
        )
    }

    /// The trade site's category id, for searching by category instead of base type.
    pub fn trade_id(self) -> Option<&'static str> {
        use ItemCategory::*;
        Some(match self {
            Map => "map.waystone",
            Amulet => "accessory.amulet",
            Belt => "accessory.belt",
            Ring => "accessory.ring",
            BodyArmour => "armour.chest",
            Boots => "armour.boots",
            Gloves => "armour.gloves",
            Helmet => "armour.helmet",
            Quiver => "armour.quiver",
            TowerShield => "armour.towershield",
            Targe => "armour.targe",
            CrestShield => "armour.crestshield",
            Focus => "armour.focus",
            Buckler => "armour.buckler",
            Bow => "weapon.bow",
            Dagger => "weapon.dagger",
            OneHandAxe => "weapon.oneaxe",
            OneHandMace => "weapon.onemace",
            OneHandSword => "weapon.onesword",
            Sceptre => "weapon.sceptre",
            Staff => "weapon.staff",
            Trap => "weapon.trap",
            TwoHandAxe => "weapon.twoaxe",
            TwoHandMace => "weapon.twomace",
            TwoHandSword => "weapon.twosword",
            Wand => "weapon.wand",
            Warstaff => "weapon.warstaff",
            Crossbow => "weapon.crossbow",
            Spear => "weapon.spear",
            Flail => "weapon.flail",
            Talisman => "weapon.talisman",
            Flask => "flask",
            Charm => "flask.charm",
            Jewel => "jewel",
            ActiveSkillGem => "gem.activegem",
            SupportSkillGem => "gem.supportgem",
            MetaSkillGem => "gem.metagem",
            Tablet => "map.tablet",
            MapFragment => "map.fragment",
            AssassinCoin | Breachstone | Wombgift | Currency | ExpeditionLogbook | Incubator
            | MiscMapItem | Omen | PinnacleKey | QuestItem | Relic | SoulCore | UncutGem
            | VaultKey | Gem | Unknown => return None,
        })
    }

    pub fn is_armour(self) -> bool {
        use ItemCategory::*;
        matches!(
            self,
            BodyArmour
                | Boots
                | Gloves
                | Helmet
                | Focus
                | Buckler
                | TowerShield
                | Targe
                | CrestShield
        )
    }
}

/// Where a modifier comes from; also the groups of a stat's trade ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModifierType {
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
}

impl ModifierType {
    /// The type with this name, as the data and the trade site write it ("explicit").
    pub fn from_name(name: &str) -> Option<Self> {
        from_name(name)
    }

    /// Modifiers that sum with explicit ones.
    pub fn is_explicit(self) -> bool {
        use ModifierType::*;
        matches!(
            self,
            Explicit | Fractured | Veiled | Desecrated | Crafted | Sanctum
        )
    }
}

/// A unit variant by its serde name.
fn from_name<'a, T: Deserialize<'a>>(name: &'a str) -> Option<T> {
    let name: StrDeserializer<Error> = name.into_deserializer();
    T::deserialize(name).ok()
}
