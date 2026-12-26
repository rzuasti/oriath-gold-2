//! OS integration behind one trait. No pricing logic here.
//!
//! The trait is a first sketch; milestone 0 settles its final shape.

use std::fmt;

#[cfg(target_os = "linux")]
pub mod hyprland;

/// Screen rectangle in compositor coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug)]
pub enum PlatformError {
    /// The backend cannot do this on the current system.
    Unsupported(&'static str),
    /// The copied item text did not arrive in time.
    ClipboardTimeout,
    Backend(String),
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "not supported here: {what}"),
            Self::ClipboardTimeout => write!(f, "no item text reached the clipboard"),
            Self::Backend(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for PlatformError {}

/// What the app needs from the OS to run one price check.
pub trait Platform {
    /// Bounds of the game window, or `None` when the game is not focused.
    fn focused_game_window(&self) -> Result<Option<Rect>, PlatformError>;

    /// Cursor position in the same coordinates as [`Rect`].
    fn cursor_position(&self) -> Result<(i32, i32), PlatformError>;

    /// Sends the copy shortcut to the game and returns the item text it puts on the clipboard.
    fn copy_item_text(&self) -> Result<String, PlatformError>;
}
