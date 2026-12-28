// Ported from Kalandra app/renderer/src/web/stash-prices/item-text.ts @ 584d817 (AGPL-3.0).
//! Turns a listing's item, as the trade site sends it, into the text the game copies.

use serde_json::Value;

use super::mod_text::{explicit_lines, implicit_lines, list, plain, stat_lines, text};
use crate::parser::labels;

/// Fields whose lines are not written: an item with one is not read, rather than read without them.
const UNWRITTEN: [&str; 2] = ["logbookMods", "mutatedMods"];
const GEM_FRAME: u64 = 4;

// The site's property types.
const MAP_TIER: u64 = 1;

/// The game's label of each property the parser reads, by the site's property type; others keep the site's name.
fn property_label(property_type: u64) -> Option<&'static str> {
    Some(match property_type {
        3 => labels::WAYSTONE_RARITY,
        4 => labels::WAYSTONE_PACK_SIZE,
        5 => labels::GEM_LEVEL,
        6 => labels::QUALITY,
        9 => labels::PHYSICAL_DAMAGE,
        10 => labels::ELEMENTAL_DAMAGE,
        12 => labels::CRIT_CHANCE,
        13 => labels::ATTACK_SPEED,
        15 => labels::BLOCK_CHANCE,
        16 => labels::ARMOUR,
        17 => labels::EVASION,
        18 => labels::ENERGY_SHIELD,
        25 => labels::BASE_SPIRIT,
        32 => labels::STACK_SIZE,
        34 => labels::AREA_LEVEL,
        66 => labels::WAYSTONE_DROP_CHANCE,
        97 => labels::RELOAD_SPEED,
        98 => labels::WAYSTONE_REVIVES,
        102 => labels::WAYSTONE_MAGIC_MONSTERS,
        103 => labels::WAYSTONE_RARE_MONSTERS,
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("cannot read the listing of {0:?}")]
pub struct Unreadable(pub String);

struct Property {
    name: String,
    values: Vec<String>,
    display: u64,
    kind: Option<u64>,
}

fn properties(value: &Value) -> Vec<Property> {
    list(value)
        .iter()
        .map(|line| Property {
            name: plain(text(&line["name"])),
            values: list(&line["values"])
                .iter()
                .map(|value| plain(text(&value[0])))
                .collect(),
            display: line["displayMode"].as_u64().unwrap_or(0),
            kind: line["type"].as_u64(),
        })
        .collect()
}

fn property_line(line: &Property) -> Option<String> {
    let values = line.values.join(", ");
    match line.display {
        0 => Some(match line.kind.and_then(property_label) {
            Some(label) => format!("{label}{values}"),
            None if line.name.is_empty() || values.is_empty() => line.name.clone() + &values,
            None => format!("{}: {values}", line.name),
        }),
        3 => {
            let mut written = line.name.clone();
            for (index, value) in line.values.iter().enumerate() {
                written = written.replace(&format!("{{{index}}}"), value);
            }
            Some(written)
        }
        // A progress bar, or a layout the copied text does not show.
        _ => None,
    }
}

fn rarity(item: &Value) -> Option<(&'static str, bool)> {
    let named = [
        labels::RARITY_NORMAL,
        labels::RARITY_MAGIC,
        labels::RARITY_RARE,
        labels::RARITY_UNIQUE,
    ];
    if let Some(name) = named.into_iter().find(|name| item["rarity"] == **name) {
        return Some((name, true));
    }
    let by_frame = match item["frameType"].as_u64()? {
        GEM_FRAME => labels::RARITY_GEM,
        5 => labels::RARITY_CURRENCY,
        7 => labels::RARITY_QUEST,
        _ => return None,
    };
    Some((by_frame, false))
}

fn requirements(item: &Value) -> Vec<String> {
    let parts: Vec<String> = properties(&item["requirements"])
        .iter()
        .map(|line| {
            let values = line.values.join(", ");
            if line.display == 1 {
                format!("{values} {}", line.name)
            } else {
                format!("{} {values}", line.name)
            }
        })
        .collect();
    if parts.is_empty() {
        Vec::new()
    } else {
        vec![format!("{}{}", labels::REQUIRES, parts.join(", "))]
    }
}

fn sockets(item: &Value, is_gem: bool) -> Vec<String> {
    // A copied item writes each rune socket as S; a gem's are its support gem sockets.
    let sockets: Vec<&str> = if is_gem {
        list(&item["gemSockets"]).iter().map(text).collect()
    } else {
        list(&item["sockets"]).iter().map(|_| "S").collect()
    };
    if sockets.is_empty() {
        Vec::new()
    } else {
        vec![format!("{}{}", labels::SOCKETS, sockets.join(" "))]
    }
}

fn states(item: &Value) -> Vec<Vec<String>> {
    let mut sections = Vec::new();
    if item["identified"] == false {
        sections.push(vec![match item["unidentifiedTier"].as_u64() {
            Some(tier) if tier > 0 => format!("Unidentified (Tier {tier})"),
            _ => "Unidentified".to_owned(),
        }]);
    }
    let flags = [
        (&item["doubleCorrupted"], labels::DOUBLE_CORRUPTED),
        (&item["corrupted"], labels::CORRUPTED),
        (&item["duplicated"], labels::MIRRORED),
        (&item["sanctified"], labels::SANCTIFIED),
    ];
    for (index, (flag, label)) in flags.into_iter().enumerate() {
        let said_twice = index == 1 && item["doubleCorrupted"] == true;
        if *flag == true && !said_twice {
            sections.push(vec![label.to_owned()]);
        }
    }
    sections
}

/// Lines given as text or as objects with a description, with `suffix` after each.
fn suffixed(value: &Value, suffix: &str) -> Vec<String> {
    list(value)
        .iter()
        .flat_map(|line| stat_lines(line.as_str().unwrap_or_else(|| text(&line["description"]))))
        .map(|line| line + suffix)
        .collect()
}

/// The text the game copies for a fetch result's `item`.
pub fn item_text(item: &Value) -> Result<String, Unreadable> {
    let type_line = text(&item["typeLine"]);
    let unreadable = || Unreadable(type_line.to_owned());
    if type_line.is_empty() || UNWRITTEN.iter().any(|field| !list(&item[field]).is_empty()) {
        return Err(unreadable());
    }
    let (rarity, named) = rarity(item).ok_or_else(unreadable)?;
    let is_gem = item["frameType"].as_u64() == Some(GEM_FRAME);
    let all = properties(&item["properties"]);
    // The first property without a value names the item class, or a gem's tags.
    let class = all.iter().find(|line| line.values.is_empty());
    let class = class.filter(|_| !is_gem).map_or("", |line| &line.name);

    let mut name = vec![
        format!("{}{class}", labels::ITEM_CLASS),
        format!("{}{rarity}", labels::RARITY),
    ];
    name.extend([text(&item["name"]), type_line].map(str::to_owned));
    let mut sections = vec![
        name,
        all.iter()
            .filter(|line| (is_gem || !line.values.is_empty()) && line.kind != Some(MAP_TIER))
            .filter_map(property_line)
            .collect(),
        requirements(item),
        sockets(item, is_gem),
        item["ilvl"]
            .as_u64()
            .filter(|level| *level > 0)
            .map(|level| format!("{}{level}", labels::ITEM_LEVEL))
            .into_iter()
            .collect(),
        suffixed(&item["enchantMods"], " (enchant)"),
        suffixed(&item["runeMods"], " (rune)"),
        implicit_lines(item),
        properties(&item["grantedSkills"])
            .iter()
            .map(|line| format!("{}{}", labels::GRANTS_SKILL, line.values.join(", ")))
            .collect(),
        // An item without a rarity, such as a rune, writes its modifiers without headers.
        explicit_lines(item, named.then_some(rarity)),
    ];
    sections.extend(states(item));
    Ok(sections
        .into_iter()
        .map(|mut section| {
            section.retain(|line| !line.is_empty());
            section
        })
        .filter(|section| !section.is_empty())
        .map(|section| section.join("\n"))
        .collect::<Vec<_>>()
        .join("\n--------\n"))
}

#[cfg(test)]
mod tests {
    // Ported from Kalandra app/renderer/specs/web/stash-prices/item-text.test.ts @ 584d817 (AGPL-3.0).
    use serde_json::json;

    use super::*;
    use crate::filters::test_support::{DATA, parse};
    use crate::item::{Generation, Item, ItemCategory, ModifierType, Rarity, UltimatumHint};

    fn saved() -> Vec<Value> {
        [
            include_str!("../../tests/fixtures/trade/fetch.json"),
            include_str!("../../tests/fixtures/trade/fetch-newer.json"),
        ]
        .iter()
        .flat_map(|body| {
            let body: Value = serde_json::from_str(body).unwrap();
            body["result"].as_array().unwrap().clone()
        })
        .collect()
    }

    fn saved_item(id: &str) -> Value {
        saved()
            .into_iter()
            .find(|result| text(&result["id"]).starts_with(id))
            .unwrap()["item"]
            .take()
    }

    fn parsed(item: &Value) -> Item<'static> {
        parse(&item_text(item).unwrap())
    }

    type Header<'i> = (
        ModifierType,
        Option<Generation>,
        Option<&'i str>,
        Option<u32>,
    );

    fn headers<'i>(item: &'i Item) -> Vec<Header<'i>> {
        item.modifiers
            .iter()
            .map(|m| {
                (
                    m.info.mod_type,
                    m.info.generation,
                    m.info.name.as_deref(),
                    m.info.tier,
                )
            })
            .collect()
    }

    fn roll(item: &Item, stat_ref: &str) -> (f64, f64, f64) {
        let sum = item
            .stats
            .iter()
            .find(|s| s.stat.stat_ref == stat_ref && s.mod_type == ModifierType::Explicit)
            .unwrap_or_else(|| panic!("no stat {stat_ref}"));
        let roll = item
            .source_stat(&sum.sources[0])
            .and_then(|stat| stat.roll.as_ref())
            .unwrap();
        (roll.value, roll.min, roll.max)
    }

    #[test]
    fn writes_a_magic_helmet_as_the_game_copies_it() {
        let item = saved_item("65c7c4e8e6");
        assert_eq!(
            item_text(&item).unwrap(),
            "Item Class: Helmet
Rarity: Magic
Collector's Corsair Cap of Curvation
--------
Evasion Rating: 158
--------
Requires: Level 45, 64 Dex
--------
Item Level: 50
--------
{ Prefix Modifier \"Collector's\" (Tier: 2) }
14(12-15)% increased Rarity of Items found
{ Suffix Modifier \"of Curvation\" (Tier: 3) }
Gain Deflection Rating equal to 17(15-17)% of Evasion Rating"
        );
        let helmet = parsed(&item);
        assert_eq!(helmet.rarity, Some(Rarity::Magic));
        assert_eq!(helmet.category, Some(ItemCategory::Helmet));
        assert_eq!(helmet.item_level, Some(50));
        assert_eq!(helmet.armour.as_ref().unwrap().evasion, Some(158));
        assert_eq!(helmet.base.ref_name, "Corsair Cap");
        assert!(helmet.unknown_modifiers.is_empty());
        assert_eq!(
            roll(&helmet, "#% increased Rarity of Items found"),
            (14.0, 12.0, 15.0)
        );
    }

    #[test]
    fn writes_every_modifier_kind_of_the_newer_format() {
        let item = saved_item("fba00b0c27");
        assert_eq!(
            item_text(&item).unwrap(),
            "Item Class: Crossbow
Rarity: Rare
Vengeance Core
Trarthan Cannon
--------
Quality: +20%
Physical Damage: 95-219
Elemental Damage: 111-169, 56-88
Critical Hit Chance: 5.00%
Attacks per Second: 1.40
--------
Requires: Level 65, 74 Str, 40 Dex
--------
Sockets: S S
--------
Item Level: 82
--------
+6% to Critical Damage Bonus (enchant)
--------
36% increased Physical Damage (rune)
Bonded: 40% increased effect of Fully Broken Armour (rune)
--------
{ Implicit Modifier }
Cannot load or fire Ammunition
--------
{ Fractured Prefix Modifier \"Cremating\" (Tier: 2) }
Adds 111(102-130) to 169(155-198) Fire Damage
{ Prefix Modifier \"Glaciated\" (Tier: 4) }
Adds 56(46-57) to 88(70-88) Cold Damage
{ Desecrated Prefix Modifier \"Amanamu's\" (Tier: 1) }
Grenade Skills have +1 Cooldown Use
{ Suffix Modifier \"of Radiance\" (Tier: 1) }
+47(41-60) to Accuracy Rating
15% increased Light Radius
{ Suffix Modifier \"of the Proficient\" (Tier: 1) }
35% reduced Attribute Requirements
{ Crafted Suffix Modifier \"of the Essence\" }
+3 to Level of all Attack Skills
--------
Corrupted"
        );
        let crossbow = parsed(&item);
        assert_eq!(crossbow.quality, Some(20));
        assert!(crossbow.corrupted.is_some() && crossbow.fractured);
        assert_eq!(crossbow.weapon.as_ref().unwrap().aps, Some(1.4));
        assert_eq!(crossbow.rune_sockets.as_ref().unwrap().current, 2);
        use Generation::{Prefix, Suffix};
        let kinds: Vec<_> = headers(&crossbow).iter().map(|h| (h.0, h.1)).collect();
        assert_eq!(
            kinds,
            [
                (ModifierType::Enchant, None),
                (ModifierType::Rune, None),
                (ModifierType::Implicit, None),
                (ModifierType::Fractured, Some(Prefix)),
                (ModifierType::Explicit, Some(Prefix)),
                (ModifierType::Desecrated, Some(Prefix)),
                (ModifierType::Explicit, Some(Suffix)),
                (ModifierType::Explicit, Some(Suffix)),
                (ModifierType::Crafted, Some(Suffix)),
            ]
        );
    }

    #[test]
    fn reads_the_tiers_of_the_older_format() {
        let maul = parsed(&saved_item("00d17082eb"));
        let weapon = maul.weapon.as_ref().unwrap();
        assert_eq!(
            (weapon.physical, weapon.elemental, weapon.crit, weapon.aps),
            (Some(68.5), Some(37.5), Some(8.0), Some(1.1))
        );
        use Generation::{Prefix, Suffix};
        let explicit = ModifierType::Explicit;
        assert_eq!(
            headers(&maul),
            [
                (ModifierType::Implicit, None, None, None),
                (explicit, Some(Prefix), Some("Freezing"), Some(6)),
                (explicit, Some(Suffix), Some("of Dazing"), Some(5)),
                (explicit, Some(Suffix), Some("of the Parched"), Some(4)),
                (explicit, Some(Suffix), Some("of the Bear"), Some(6)),
            ]
        );
        assert_eq!(
            roll(&maul, "Leeches #% of Physical Damage as Mana"),
            (5.01, 5.0, 5.9)
        );
    }

    #[test]
    fn a_line_two_modifiers_make_has_the_sum_of_their_ranges() {
        let staff = parsed(&saved_item("2fa2f1ee71"));
        let explicit: Vec<_> = headers(&staff)
            .into_iter()
            .filter(|h| h.0 == ModifierType::Explicit)
            .map(|h| (h.2.unwrap(), h.3.unwrap()))
            .collect();
        assert_eq!(
            explicit,
            [
                ("Honed", 6),
                ("Tyrannical", 2),
                ("Mercenary's", 5),
                ("of Vanquishing", 4),
                ("of the Boxer", 4),
                ("of Stunning", 4),
            ]
        );
        assert_eq!(
            roll(&staff, "#% increased Physical Damage"),
            (199.0, 190.0, 213.0)
        );
    }

    #[test]
    fn unrevealed_modifiers_go_in_their_slot() {
        let mut item = saved_item("95bcbe83f9");
        let coat = parsed(&item);
        assert!(coat.unrevealed);
        assert_eq!(
            roll(&coat, "#% increased Duration of Bleeding on You"),
            (-54.0, -55.0, -51.0)
        );
        item["veiledMods"] = json!(["Suffix02"]);
        assert!(
            item_text(&item)
                .unwrap()
                .contains("{ Suffix Modifier }\nDesecrated Suffix")
        );
    }

    #[test]
    fn reads_the_other_kinds() {
        let amulet = parsed(&saved_item("4ac2e3ccfc"));
        assert_eq!(amulet.rarity, Some(Rarity::Unique));
        assert_eq!(amulet.base.ref_name, "Revered Resin");
        assert_eq!(roll(&amulet, "# to maximum Life"), (53.0, 40.0, 60.0));

        let relic = parsed(&saved_item("42a9dd4276"));
        let tiers: Vec<_> = headers(&relic).iter().map(|h| (h.0, h.3)).collect();
        assert_eq!(
            tiers,
            [
                (ModifierType::Sanctum, Some(2)),
                (ModifierType::Sanctum, Some(4))
            ]
        );

        let waystone = parsed(&saved_item("0c8eb03c18"));
        let props = waystone.waystone.as_ref().unwrap();
        assert_eq!(
            (
                props.tier,
                props.revives,
                props.pack_size,
                props.rare_monsters,
                props.item_rarity,
                props.drop_chance
            ),
            (16, Some(0), Some(19), Some(22), Some(53), Some(95))
        );

        // A rune socketed in a saved listing is what a currency listing looks like.
        let rune = saved_item("2fa2f1ee71")["socketedItems"][0].take();
        assert!(!item_text(&rune).unwrap().contains('{'));
        let rune = parsed(&rune);
        assert_eq!(rune.base.ref_name, "Greater Iron Rune");
        let stack = rune.stack_size.unwrap();
        assert_eq!((stack.value, stack.max), (1, 10));

        let barya = parsed(&saved_item("11de0eee2f")).trials.unwrap();
        assert_eq!(barya.number_of_trials, Some(4));
        let ultimatum = parsed(&saved_item("91c9f13dae")).trials.unwrap();
        assert_eq!(ultimatum.number_of_trials, Some(10));
        assert_eq!(ultimatum.ultimatum_hint, Some(UltimatumHint::Cowardly));
    }

    #[test]
    fn reads_every_other_listing_as_the_base_and_level_it_lists() {
        // "Precursor Tablet" is only in the trade site's list.
        let trade = crate::data::TradeData::from_api(
            include_str!("../../tests/fixtures/trade/items.json"),
            include_str!("../../tests/fixtures/trade/stats.json"),
        )
        .unwrap();
        for saved in saved() {
            let (id, item) = (text(&saved["id"]), &saved["item"]);
            if id.starts_with("ae5ce7896b") {
                continue; // The logbook.
            }
            let text_of = item_text(item).unwrap();
            let read = crate::parser::parse(&text_of, &DATA, Some(&trade)).unwrap();
            let name = if item["rarity"] == "Unique" {
                &item["name"]
            } else {
                &item["baseType"]
            };
            assert_eq!(read.base.ref_name, text(name), "{id}");
            assert_eq!(
                read.item_level.map(u64::from),
                item["ilvl"].as_u64().filter(|l| *l > 0),
                "{id}"
            );
        }
    }

    #[test]
    fn reads_an_unidentified_item_with_its_tier() {
        let mut item = saved_item("00d17082eb");
        let fields = item.as_object_mut().unwrap();
        fields.insert("name".into(), json!(""));
        fields.insert("identified".into(), json!(false));
        fields.insert("unidentifiedTier".into(), json!(3));
        fields.remove("implicitMods");
        fields.remove("explicitMods");
        let maul = parsed(&item);
        assert!(maul.unidentified);
        assert_eq!(maul.unidentified_tier, Some(3));
        assert_eq!(maul.base.ref_name, "Crumbling Maul");
    }

    #[test]
    fn what_cannot_be_written_is_unreadable() {
        let mut no_rarity = saved_item("65c7c4e8e6");
        no_rarity.as_object_mut().unwrap().remove("rarity");
        no_rarity["frameType"] = json!(99);
        for item in [
            saved_item("ae5ce7896b"),
            no_rarity,
            Value::Null,
            json!({ "typeLine": "" }),
            json!([1]),
        ] {
            assert!(item_text(&item).is_err(), "{item}");
        }
        let mut unknown = saved_item("65c7c4e8e6");
        unknown["typeLine"] = json!("Corsair Hat");
        let text = item_text(&unknown).unwrap();
        assert!(crate::parser::parse(&text, &DATA, None).is_err());
    }
}
