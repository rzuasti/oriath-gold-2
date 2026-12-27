//! egui views for the overlay.
//!
//! Views draw the state they are given and return the user's actions. They do no I/O and know nothing about the
//! window they are drawn in, so the same views run on the layer-shell host and, later, the Windows host.

pub mod panel;
pub mod view;

pub use panel::{Action, Header, Panel, Results, Status};
pub use view::price_check;

/// What the user asked for in the prototype panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrototypeAction {
    Hide,
}

/// M0 prototype panel: the raw item text and a way to close it.
pub fn prototype_panel(ui: &mut egui::Ui, text: &str) -> Option<PrototypeAction> {
    let mut action = None;
    egui::CentralPanel::default().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.heading("Oriath Gold");
            if ui.button("Hide").clicked() {
                action = Some(PrototypeAction::Hide);
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.monospace(text);
        });
    });
    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        action = Some(PrototypeAction::Hide);
    }
    action
}
