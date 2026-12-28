//! Item parsing, trade search and price estimation.
//!
//! No platform or UI code: everything here runs headless and is tested from fixtures.

// Lets the shared test fixtures name this crate the same way inside and outside it.
extern crate self as og_core;

pub mod data;
pub mod estimate;
pub mod filters;
pub mod item;
pub mod parser;
pub mod prices;
pub mod stash;
pub mod trade;

/// The item fixtures of the integration tests, for unit tests too.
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
