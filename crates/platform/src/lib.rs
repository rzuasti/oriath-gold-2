//! OS integration behind one trait. No pricing logic here.
//!
//! The trait is a first sketch; milestone 0 settles its final shape.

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

#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    /// The backend cannot do this on the current system.
    #[error("not supported here: {0}")]
    Unsupported(&'static str),
    /// The copied item text did not arrive in time.
    #[error("no item text reached the clipboard")]
    ClipboardTimeout,
    #[error("{0}")]
    Backend(String),
}

/// What the app needs from the OS to run one price check.
pub trait Platform {
    /// Bounds of the game window, or `None` when the game is not focused.
    fn focused_game_window(&self) -> Result<Option<Rect>, PlatformError>;

    /// Cursor position in the same coordinates as [`Rect`].
    fn cursor_position(&self) -> Result<(i32, i32), PlatformError>;

    /// Sends the copy shortcut to the game and returns the item text it puts on the clipboard.
    fn copy_item_text(&self) -> Result<String, PlatformError>;
}
