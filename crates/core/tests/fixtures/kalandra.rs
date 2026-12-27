// Ported from Kalandra renderer/specs/Parser/items.ts @ 32381f70 (AGPL-3.0).
//! Item texts Kalandra's filter tests use that EE2's fixtures lack.

#![allow(dead_code)]

pub const HYPNOTIC_KNUCKLE: &str = r#"Item Class: Gloves
Rarity: Rare
Hypnotic Knuckle
Cultist Gauntlets
--------
Armour: 98
Evasion Rating: 90
--------
Requires: Level 75, 52 Str, 52 Dex
--------
Sockets: S
--------
Item Level: 81
--------
+18% to Fire Resistance (rune)
--------
{ Prefix Modifier "Flaring" (Tier: 1) — Damage, Physical, Attack }
Adds 17(12-19) to 26(22-32) Physical Damage to Attacks
{ Suffix Modifier "of the Lightning" (Tier: 2) — Elemental, Lightning, Resistance }
+40(36-40)% to Lightning Resistance
{ Suffix Modifier "of Consumption" (Tier: 4) — Mana }
Gain 15(15-20) Mana per enemy killed
{ Suffix Modifier "of Ferocity" (Tier: 1) — Damage, Critical }
31(30-34)% increased Critical Damage Bonus
"#;

pub const MAGIC_EMERALD: &str = r#"Item Class: Jewels
Rarity: Magic
Archer's Emerald of Alacrity
--------
Item Level: 79
--------
{ Prefix Modifier "Archer's" (Tier: 1) — Damage }
10(8-12)% increased Projectile Damage
{ Suffix Modifier "of Alacrity" (Tier: 1) — Attack, Speed }
4(2-4)% increased Attack Speed
--------
Place into an allocated Jewel Socket on the Passive Skill Tree. Right click to remove from the Socket.
"#;

pub const MAGIC_GOLD_RING: &str = r#"Item Class: Rings
Rarity: Magic
Razor-sharp Gold Ring of Haast
--------
Requires: Level 65
--------
Item Level: 82
--------
{ Implicit Modifier }
6(6-15)% increased Rarity of Items found
--------
{ Prefix Modifier "Razor-sharp" (Tier: 3) — Damage, Physical, Attack }
Adds 9(7-11) to 15(14-20) Physical Damage to Attacks
{ Suffix Modifier "of Haast" (Tier: 1) — Elemental, Cold, Resistance }
+43(41-45)% to Cold Resistance
"#;

pub const MAGIC_JEWEL: &str = r#"Item Class: Jewels
Rarity: Magic
Vaporous Ruby of the Wrestler
--------
Item Level: 79
--------
{ Prefix Modifier "Vaporous" (Tier: 3) — Defences }
+143(124-151) to Evasion Rating
{ Suffix Modifier "of the Wrestler" (Tier: 7) — Attribute }
+12(9-12) to Strength
"#;

pub const MAGIC_WARLORD_CUIRASS: &str = r#"Item Class: Body Armours
Rarity: Magic
Jagged Warlord Cuirass of Thermokryptance
--------
Armour: 496
--------
Requires: Level 80, 121 (unmet) Str
--------
Item Level: 81
--------
{ Implicit Modifier — Armour, Elemental }
+23(15-25)% of Armour also applies to Elemental Damage
--------
{ Prefix Modifier "Jagged" (Tier: 1) — Damage, Physical }
144(101-151) to 185(152-220) Physical Thorns damage
{ Suffix Modifier "of Thermokryptance" (Tier: 1) — Armour, Elemental }
+45(44-50)% of Armour also applies to Elemental Damage
"#;

pub const MAP_8_MOD_DROP_CHANCE: &str = r#"Item Class: Waystones
Rarity: Rare
Destiny Determination
Waystone (Tier 15)
--------
Monster Level: 79
Revives Available: 0 (augmented)
Pack Size: +26% (augmented)
Monster Rarity: +43% (augmented)
Monster Effectiveness: +39% (augmented)
Waystone Drop Chance: +125% (augmented)
--------
Item Level: 81
--------
{ Prefix Modifier "Puncturing" (Tier: 1) }
Monsters have 20(15-20)% chance to inflict Bleeding on Hit
{ Prefix Modifier "Painful" (Tier: 1) }
18(15-19)% increased Monster Damage
{ Prefix Modifier "Destructive" (Tier: 1) }
Monsters have 212(200-240)% increased Critical Hit Chance
Monsters have +21(21-25)% Critical Damage Bonus
{ Prefix Modifier "Impacting" (Tier: 1) }
Monsters have 92(90-100)% increased Stun Buildup
{ Suffix Modifier "of the Unwavering" (Tier: 1) }
Monsters have 72(70-79)% increased Ailment Threshold
Monsters have 68(60-69)% increased Stun Threshold
{ Suffix Modifier "of Enduring" (Tier: 1) }
Monsters are Armoured
{ Suffix Modifier "of Exposure" (Tier: 1) }
-6(-8--6)% maximum Player Resistances
{ Suffix Modifier "of Shocking" (Tier: 1) }
Area has patches of Shocked Ground — Unscalable Value
--------
Can be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.
--------
Corrupted
"#;

pub const RARE_EMERALD: &str = r#"Item Class: Jewels
Rarity: Rare
Plague Bloom
Emerald
--------
Item Level: 80
--------
{ Prefix Modifier "Perforating" (Tier: 1) — Damage, Attack }
10(9-12)% increased Damage with Bows
{ Suffix Modifier "of Alacrity" (Tier: 1) — Attack, Speed }
3(2-4)% increased Attack Speed
{ Suffix Modifier "of the Woodland" (Tier: 1) — Charm }
11(8-12)% increased Charm Effect Duration
--------
Place into an allocated Jewel Socket on the Passive Skill Tree. Right click to remove from the Socket.
"#;

pub const RARE_GOLD_AMULET: &str = r#"Item Class: Amulets
Rarity: Rare
Agony Medallion
Gold Amulet
--------
Requires: Level 44
--------
Item Level: 81
--------
{ Implicit Modifier }
12(12-20)% increased Rarity of Items found
--------
{ Prefix Modifier "Collector's" (Tier: 2) }
15(12-15)% increased Rarity of Items found
{ Prefix Modifier "Countess'" (Tier: 1) }
+49(47-50) to Spirit
{ Suffix Modifier "of Euphoria" (Tier: 2) — Mana }
59(50-59)% increased Mana Regeneration Rate
{ Suffix Modifier "of the Comet" (Tier: 6) — Attribute }
+11(11-13) to all Attributes
"#;

pub const RARE_GOLD_RING: &str = r#"Item Class: Rings
Rarity: Rare
Fate Circle
Gold Ring
--------
Requires: Level 59
--------
Item Level: 80
--------
{ Implicit Modifier }
14(6-15)% increased Rarity of Items found
--------
{ Prefix Modifier "Alpine" (Tier: 4) — Damage, Elemental, Cold }
21(19-23)% increased Cold Damage
{ Prefix Modifier "Rotund" (Tier: 2) — Life }
+114(100-119) to maximum Life
{ Suffix Modifier "of Magma" (Tier: 2) — Elemental, Fire, Resistance }
+40(36-40)% to Fire Resistance
{ Suffix Modifier "of the Phantom" (Tier: 1) — Attribute }
+31(31-33) to Dexterity
"#;

pub const RARE_JEWEL: &str = r#"Item Class: Jewels
Rarity: Rare
Rune Loop
Ruby
--------
Item Level: 79
--------
{ Prefix Modifier "Vaporous" (Tier: 3) — Defences }
+143(124-151) to Evasion Rating
{ Suffix Modifier "of the Wrestler" (Tier: 7) — Attribute }
+12(9-12) to Strength
{ Suffix Modifier "of Warmth" (Tier: 3) — Mana }
8(8-12)% increased Mana Regeneration Rate
5% increased Light Radius
{ Suffix Modifier "of the Penguin" (Tier: 7) — Elemental, Cold, Resistance }
+15(11-15)% to Cold Resistance
"#;

pub const RARE_MAP: &str = r#"Item Class: Waystones
Rarity: Rare
Desolate Route
Waystone (Tier 14)
--------
Revives Available: 2 (augmented)
Pack Size: +34% (augmented)
Rare Monsters: +28% (augmented)
Waystone Drop Chance: +75% (augmented)
--------
Item Level: 80
--------
{ Prefix Modifier "Shocking" (Tier: 1) }
Area has patches of Shocked Ground — Unscalable Value
{ Prefix Modifier "Painful" (Tier: 1) }
28(26-30)% increased Monster Damage
{ Suffix Modifier "of Splitting" (Tier: 2) }
Monsters fire 2 additional Projectiles
{ Suffix Modifier "of Destruction" (Tier: 1) }
Monsters have 293(260-300)% increased Critical Hit Chance
+26(26-30)% to Monster Critical Damage Bonus
--------
Can be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.
"#;

pub const RARE_RUBY_RING: &str = r#"Item Class: Rings
Rarity: Rare
Morbid Knot
Ruby Ring
--------
Requires: Level 43
--------
Item Level: 83
--------
{ Implicit Modifier — Elemental, Fire, Resistance }
+26(20-30)% to Fire Resistance
--------
{ Prefix Modifier "Darkened" (Tier: 3) — Damage, Chaos }
28(24-28)% increased Chaos Damage
{ Prefix Modifier "Virile" (Tier: 1) — Life }
+131(120-139) to maximum Life
{ Prefix Modifier "Annealed" (Tier: 4) — Damage, Physical, Attack }
Adds 8(6-10) to 15(12-17) Physical Damage to Attacks
{ Suffix Modifier "of Archaeology" (Tier: 1) }
16(15-18)% increased Rarity of Items found
{ Suffix Modifier "of the Furnace" (Tier: 4) — Elemental, Fire, Resistance }
+30(26-30)% to Fire Resistance
"#;

pub const RARE_WAND: &str = r#"Item Class: Wands
Rarity: Rare
Maelström Call
Dueling Wand
--------
Requires: Level 63, 108 Int
--------
Sockets: S
--------
Item Level: 81
--------
Grants Skill: Level 18 Spellslinger
--------
{ Prefix Modifier "Mazarine" (Tier: 2) — Mana }
+148(125-149) to maximum Mana
{ Prefix Modifier "Electrifying" (Tier: 2) — Damage, Elemental, Lightning }
Gain 25(25-27)% of Damage as Extra Lightning Damage
{ Suffix Modifier "of Hording" (Tier: 1) — Elemental }
+2 to maximum number of Elemental Infusions
{ Suffix Modifier "of Rot" (Tier: 2) }
33(31-37)% increased Decay inflicted
{ Suffix Modifier "of the Arctic" (Tier: 1) — Elemental, Cold, Ailment }
74(71-80)% increased Freeze Buildup
"#;
