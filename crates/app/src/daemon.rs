//! The daemon: overlay on the main thread, requests from the socket. M0 prototype.

use std::sync::mpsc;
use std::time::Instant;

use og_platform::hyprland::{Overlay, OverlayWake};

use crate::socket::{self, Request, SocketError};

const PLACEHOLDER_TEXT: &str = "M0 prototype: the copied item text will appear here.";

enum Event {
    Overlay(OverlayWake),
    Request(Request, Instant),
}

pub fn run() -> Result<(), SocketError> {
    let (tx, rx) = mpsc::channel();
    let wake_tx = tx.clone();
    let mut overlay = Overlay::new(move |wake| {
        let _ = wake_tx.send(Event::Overlay(wake));
    });
    socket::listen(&socket::default_path()?, move |request| {
        let _ = tx.send(Event::Request(request, Instant::now()));
    })?;
    tracing::info!("daemon ready");

    for event in rx {
        match event {
            Event::Request(Request::Check, received) => {
                if overlay.is_visible() {
                    overlay.hide();
                } else {
                    overlay.show(40, 40, 480, 320);
                    tracing::info!(since_request = ?received.elapsed(), "shown");
                }
            }
            Event::Request(Request::Hide, _) => overlay.hide(),
            Event::Overlay(wake) => {
                let mut action = None;
                overlay.dispatch(wake, &mut |ui| {
                    action = action.or(og_ui::prototype_panel(ui, PLACEHOLDER_TEXT));
                });
                if action.is_some() {
                    overlay.hide();
                }
            }
        }
    }
    Ok(())
}
