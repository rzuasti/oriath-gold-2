//! Item texts built by hand, for kinds no copy from the game exists of yet.

/// From the data's faction and stat strings; no logbook was copied from the game yet (#9).
pub const LOGBOOK: &str = "Item Class: Expedition Logbooks\nRarity: Magic\nExpedition Logbook\n--------\n\
Area Level: 79\n--------\nItem Level: 79\n--------\nKolorhak's Hold\n\
Knights of the Sun\n25% increased Expedition Explosive Radius\n--------\n\
Volcanic Island\nOrder of the Chalice\n20% increased Expedition Explosive Radius\n";

/// A magic Inscribed Ultimatum, from the trade-site listing in EE2's `specs/docs/fetchResponses.json` @ a025aebe
/// (MIT).
pub const INSCRIBED_ULTIMATUM: &str = r#"Item Class: Inscribed Ultimatum
Rarity: Magic
Vaal Inscribed Ultimatum of Hexing
--------
Area Level: 80
Number of Trials: 10
Cowardly
--------
Item Level: 82
--------
Sacrifice up to 10 Vaal Orbs to receive double on Trial completion
Players are Cursed with Enfeeble
Players are Cursed with Temporal Chains
Players are Cursed with Elemental Weakness
--------
Take this item to The Temple of Chaos to participate in a Trial of Chaos.
--------
Corrupted
"#;
