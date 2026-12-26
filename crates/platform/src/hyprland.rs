//! Hyprland/wlroots backend: Hyprland IPC, data-control clipboard and a layer-shell overlay surface.

mod clipboard;
mod ipc;
mod overlay;

pub use overlay::{Overlay, OverlayWake};

use crate::{Platform, PlatformError, Rect};

/// The game under Proton.
pub const DEFAULT_GAME_CLASS: &str = "steam_app_2694490";

pub struct Hyprland {
    game_class: String,
}

impl Hyprland {
    pub fn new(game_class: &str) -> Self {
        Self {
            game_class: game_class.to_owned(),
        }
    }
}

impl Platform for Hyprland {
    fn focused_game_window(&self) -> Result<Option<Rect>, PlatformError> {
        Err(PlatformError::Unsupported("game window lookup (M0, next)"))
    }

    fn cursor_position(&self) -> Result<(i32, i32), PlatformError> {
        Err(PlatformError::Unsupported("cursor position (M0, next)"))
    }

    fn copy_item_text(&self) -> Result<String, PlatformError> {
        clipboard::copy_item_text(|| ipc::send_copy_keys(&self.game_class))
    }
}
