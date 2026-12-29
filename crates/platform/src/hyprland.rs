//! Hyprland/wlroots backend: Hyprland IPC, data-control clipboard and a layer-shell overlay surface.

mod clipboard;
mod ipc;
mod overlay;

pub use overlay::{DrawPanel, Overlay, OverlayWake, PanelId};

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
        let window: ActiveWindow = ipc::request_json("activewindow")?;
        if window.class != self.game_class {
            return Ok(None);
        }
        let monitors: Vec<Monitor> = ipc::request_json("monitors")?;
        let monitor = monitors
            .iter()
            .find(|monitor| monitor.id == window.monitor)
            .ok_or_else(|| PlatformError::Backend("the game's monitor is missing".into()))?;
        Ok(Some(Rect {
            x: window.at[0] - monitor.x,
            y: window.at[1] - monitor.y,
            width: window.size[0].max(0) as u32,
            height: window.size[1].max(0) as u32,
        }))
    }

    fn cursor_position(&self) -> Result<(i32, i32), PlatformError> {
        let cursor: CursorPosition = ipc::request_json("cursorpos")?;
        let monitors: Vec<Monitor> = ipc::request_json("monitors")?;
        let monitor = monitors
            .iter()
            .find(|monitor| monitor.focused)
            .ok_or_else(|| PlatformError::Backend("no focused monitor".into()))?;
        Ok((cursor.x - monitor.x, cursor.y - monitor.y))
    }

    fn copy_item_text(&self) -> Result<String, PlatformError> {
        clipboard::copy_item_text(|| ipc::send_copy_keys(&self.game_class))
    }

    fn watch_game_focus(&self, on_change: Box<dyn Fn(bool) + Send>) -> Result<(), PlatformError> {
        let game_class = self.game_class.clone();
        ipc::watch_events(move |line| {
            // While the panel holds keyboard focus, Hyprland reports a workspace switch but no window change.
            if line.starts_with("workspace>>") {
                on_change(false);
            // `activewindow>>CLASS,TITLE`; empty when a layer surface (our panel) takes focus.
            } else if let Some(class) = line
                .strip_prefix("activewindow>>")
                .and_then(|rest| rest.split(',').next())
                && !class.is_empty()
            {
                on_change(class == game_class);
            }
        })
    }

    fn watch_game_running(&self, on_change: Box<dyn Fn(bool) + Send>) -> Result<(), PlatformError> {
        let game_class = self.game_class.clone();
        let is_open = move || {
            let windows: Vec<Window> = ipc::request_json("clients")?;
            Ok::<_, PlatformError>(windows.iter().any(|window| window.class == game_class))
        };
        let was_open = std::cell::Cell::new(is_open()?);
        ipc::watch_events(move |line| {
            // `closewindow>>` names only an address, so look at what is left.
            if !line.starts_with("openwindow>>") && !line.starts_with("closewindow>>") {
                return;
            }
            match is_open() {
                Ok(open) => {
                    if was_open.replace(open) != open {
                        on_change(open);
                    }
                }
                Err(error) => tracing::warn!(%error, "cannot list the windows"),
            }
        })
    }

    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        if !url.starts_with("https://") {
            return Err(PlatformError::Backend(format!("not an https URL: {url}")));
        }
        let mut child = std::process::Command::new("xdg-open")
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| PlatformError::Backend(format!("xdg-open: {e}")))?;
        // Reaped on its own thread, so the daemon never waits for the browser.
        std::thread::spawn(move || child.wait());
        Ok(())
    }
}

/// The parts of `j/activewindow` we use; `{}` when no window is focused.
#[derive(serde::Deserialize)]
struct ActiveWindow {
    #[serde(default)]
    class: String,
    #[serde(default)]
    at: [i32; 2],
    #[serde(default)]
    size: [i32; 2],
    #[serde(default)]
    monitor: i64,
}

/// A window of `j/clients`.
#[derive(serde::Deserialize)]
struct Window {
    class: String,
}

#[derive(serde::Deserialize)]
struct Monitor {
    id: i64,
    x: i32,
    y: i32,
    focused: bool,
}

#[derive(serde::Deserialize)]
struct CursorPosition {
    x: i32,
    y: i32,
}
