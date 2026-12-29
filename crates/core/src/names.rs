//! Stat refs and item names of the game data that code in more than one module refers to. A test checks each
//! against the data.

/// Stat refs.
pub mod stats {
    /// A Mageblood's Legacies; each names a kind.
    pub const LEGACY: &str = "Legacy of #";
    pub const ALLOCATES: &str = "Allocates #";
    /// A tablet's uses.
    pub const USES_REMAINING: &str = "# uses remaining";
    pub const ADDS_FIRE: &str = "Adds # to # Fire Damage";
    pub const ADDS_COLD: &str = "Adds # to # Cold Damage";
    pub const ADDS_LIGHTNING: &str = "Adds # to # Lightning Damage";

    #[cfg(test)]
    pub const ALL: [&str; 6] = [
        LEGACY,
        ALLOCATES,
        USES_REMAINING,
        ADDS_FIRE,
        ADDS_COLD,
        ADDS_LIGHTNING,
    ];
}

/// Ref names of items.
pub mod items {
    pub const MAGEBLOOD: &str = "Mageblood";
    pub const TRARTHAN_CANNON: &str = "Trarthan Cannon";
    pub const DJINN_BARYA: &str = "Djinn Barya";
    pub const INSCRIBED_ULTIMATUM: &str = "Inscribed Ultimatum";
    pub const EXPEDITION_LOGBOOK: &str = "Expedition Logbook";
    pub const IDOL_OF_ESTAZUNTI: &str = "Idol of Estazunti";

    #[cfg(test)]
    pub const ALL: [&str; 6] = [
        MAGEBLOOD,
        TRARTHAN_CANNON,
        DJINN_BARYA,
        INSCRIBED_ULTIMATUM,
        EXPEDITION_LOGBOOK,
        IDOL_OF_ESTAZUNTI,
    ];
}
