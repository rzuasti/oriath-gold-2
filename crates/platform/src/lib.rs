//! OS integration behind one trait. No pricing logic here.
//!
//! The trait is what the M0 prototype needed. The overlay host is a separate type per system, since it owns the
//! event loop.

#[cfg(target_os = "linux")]
pub mod hyprland;

/// Screen rectangle in logical pixels, relative to the output the game is on (where the overlay opens).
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

    /// Calls `on_change` from a background thread whenever the focused window or workspace changes: `true` when the
    /// game is focused, `false` otherwise.
    fn watch_game_focus(&self, on_change: Box<dyn Fn(bool) + Send>) -> Result<(), PlatformError>;

    /// Calls `on_change` from a background thread when the game's window opens (`true`) or closes (`false`).
    fn watch_game_running(&self, on_change: Box<dyn Fn(bool) + Send>) -> Result<(), PlatformError>;

    /// Opens an https URL in the user's browser.
    fn open_url(&self, url: &str) -> Result<(), PlatformError>;
}
