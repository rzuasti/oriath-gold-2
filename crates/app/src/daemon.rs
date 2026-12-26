//! The daemon: overlay on the main thread, requests from the socket, item copies on a worker thread. M0 prototype.

use std::sync::{Arc, mpsc};
use std::time::Instant;

use og_platform::hyprland::{DEFAULT_GAME_CLASS, Hyprland, Overlay, OverlayWake};
use og_platform::{Platform, PlatformError};

use crate::socket::{self, Request, SocketError};

enum Event {
    Overlay(OverlayWake),
    Request(Request, Instant),
    Copied(Result<String, PlatformError>, Instant),
}

pub fn run() -> Result<(), SocketError> {
    let (tx, rx) = mpsc::channel();
    let wake_tx = tx.clone();
    let mut overlay = Overlay::new(move |wake| {
        let _ = wake_tx.send(Event::Overlay(wake));
    });
    let request_tx = tx.clone();
    socket::listen(&socket::default_path()?, move |request| {
        let _ = request_tx.send(Event::Request(request, Instant::now()));
    })?;
    let platform = Arc::new(Hyprland::new(DEFAULT_GAME_CLASS));
    tracing::info!("daemon ready");

    let mut text = String::new();
    let mut copying = false;
    for event in rx {
        match event {
            Event::Request(Request::Check, received) => {
                if overlay.is_visible() {
                    overlay.hide();
                } else if !copying {
                    copying = true;
                    let platform = Arc::clone(&platform);
                    let tx = tx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(Event::Copied(platform.copy_item_text(), received));
                    });
                }
            }
            Event::Request(Request::Hide, _) => overlay.hide(),
            Event::Copied(result, received) => {
                copying = false;
                let copied = Instant::now();
                text = match result {
                    Ok(item_text) => item_text,
                    Err(error) => {
                        tracing::warn!(%error, "no item text");
                        format!("No item text: {error}")
                    }
                };
                overlay.show(40, 40, 480, 320);
                tracing::info!(
                    since_request = ?received.elapsed(),
                    since_clipboard = ?copied.elapsed(),
                    "shown"
                );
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
