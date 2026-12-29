//! Item parsing, trade search and price estimation.
//!
//! No platform or UI code: everything here runs headless and is tested from fixtures.

pub mod data;
pub mod estimate;
pub mod files;
pub mod filters;
pub mod item;
mod names;
pub mod parser;
pub mod prices;
mod rounding;
pub mod stash;
#[cfg(test)]
pub(crate) mod test_support;
pub mod trade;

/// The item fixtures the unit tests share.
#[cfg(test)]
#[path = "../tests/fixtures/items.rs"]
mod fixture_items;

/// Items copied from the game, for unit tests.
#[cfg(test)]
#[path = "../tests/fixtures/game.rs"]
mod fixture_game;

/// Items built by hand, for unit tests.
#[cfg(test)]
#[path = "../tests/fixtures/built.rs"]
mod fixture_built;

/// The modifier fixtures, for unit tests.
#[cfg(test)]
#[path = "../tests/fixtures/mods.rs"]
mod fixture_mods;

/// Item texts from Kalandra's filter tests.
#[cfg(test)]
#[path = "../tests/fixtures/kalandra.rs"]
mod fixture_kalandra;
