//! egui views for the overlay.
//!
//! Views draw the state they are given and return the user's actions. They do no I/O and know nothing about the
//! window they are drawn in, so the same views run on the layer-shell host and, later, the Windows host.

pub use egui;

pub mod panel;
pub mod stash;
pub mod view;

pub use panel::{Action, Header, Panel, Results, Status};
pub use stash::{Mark, MarkKind, StashMarks, stash_marks};
pub use view::{message, price_check};
