//! The daemon: overlay on the main thread, requests from the socket, item copies on a worker thread. M0 prototype.

use std::sync::{Arc, mpsc};
use std::time::Instant;

use og_platform::hyprland::{DEFAULT_GAME_CLASS, Hyprland, Overlay, OverlayWake};
use og_platform::{Platform, PlatformError};

use crate::placement::{self, PANEL_HEIGHT, PANEL_WIDTH};
use crate::socket::{self, Request, SocketError};

enum Event {
    Overlay(OverlayWake),
    Request(Request, Instant),
    Checked(Result<Check, PlatformError>, Instant),
    GameFocus(bool),
}

/// The outcome of a check on the worker thread.
enum Check {
    NotFocused,
    Item {
        origin: (i32, i32),
        text: Result<String, PlatformError>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error(transparent)]
    Socket(#[from] SocketError),
    #[error(transparent)]
    Platform(#[from] PlatformError),
}

pub fn run() -> Result<(), DaemonError> {
    let (tx, rx) = mpsc::channel();
    let wake_tx = tx.clone();
    let mut overlay = Overlay::new(move |wake| {
        let _ = wake_tx.send(Event::Overlay(wake));
    })?;
    let request_tx = tx.clone();
    socket::listen(&socket::default_path()?, move |request| {
        let _ = request_tx.send(Event::Request(request, Instant::now()));
    })?;
    // M0: lets another window stand in for the game when testing away from it; M4 moves this to the config file.
    let game_class =
        std::env::var("OG_GAME_CLASS").unwrap_or_else(|_| DEFAULT_GAME_CLASS.to_owned());
    let platform = Arc::new(Hyprland::new(&game_class));
    let focus_tx = tx.clone();
    if let Err(error) = platform.watch_game_focus(Box::new(move |focused| {
        let _ = focus_tx.send(Event::GameFocus(focused));
    })) {
        tracing::warn!(%error, "not watching the game's focus");
    }
    tracing::info!("daemon ready");

    let mut text = String::new();
    let mut checking = false;
    for event in rx {
        match event {
            Event::Request(Request::Check, received) => {
                if overlay.is_visible() {
                    overlay.hide();
                } else if !checking {
                    checking = true;
                    let platform = Arc::clone(&platform);
                    let tx = tx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(Event::Checked(check(&*platform), received));
                    });
                }
            }
            Event::Request(Request::Hide, _) => overlay.hide(),
            Event::Checked(result, received) => {
                checking = false;
                match result {
                    Ok(Check::Item { origin, text: item }) => {
                        text = item.unwrap_or_else(|error| {
                            tracing::warn!(%error, "no item text");
                            format!("No item text: {error}")
                        });
                        let shown = overlay.show(
                            origin.0,
                            origin.1,
                            PANEL_WIDTH,
                            PANEL_HEIGHT,
                            &mut |ui| {
                                og_ui::prototype_panel(ui, &text);
                            },
                        );
                        match shown {
                            Ok(()) => tracing::info!(since_request = ?received.elapsed(), "shown"),
                            Err(error) => tracing::warn!(%error, "panel not shown"),
                        }
                    }
                    Ok(Check::NotFocused) => tracing::info!("the game is not focused"),
                    Err(error) => tracing::warn!(%error, "check failed"),
                }
            }
            Event::GameFocus(focused) => {
                if !focused && overlay.is_visible() {
                    tracing::info!("the game lost focus");
                    overlay.hide();
                }
            }
            Event::Overlay(wake) => {
                let mut action = None;
                overlay.dispatch(wake, &mut |ui| {
                    action = action.or(og_ui::prototype_panel(ui, &text));
                });
                if action.is_some() {
                    overlay.hide();
                }
            }
        }
    }
    Ok(())
}

/// Finds the game window and the panel's place, then copies the item under the cursor.
fn check(platform: &impl Platform) -> Result<Check, PlatformError> {
    let Some(game) = platform.focused_game_window()? else {
        return Ok(Check::NotFocused);
    };
    let origin = placement::panel_origin(game, platform.cursor_position()?, PANEL_WIDTH);
    Ok(Check::Item {
        origin,
        text: platform.copy_item_text(),
    })
}
