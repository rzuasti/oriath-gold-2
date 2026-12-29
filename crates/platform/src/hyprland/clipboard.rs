//! Item text from the game, through the data-control clipboard. The previous text is put back afterwards.

use std::io::Read as _;
use std::thread;
use std::time::{Duration, Instant};

use wl_clipboard_rs::{copy, paste};

use crate::PlatformError;

const POLL_INTERVAL: Duration = Duration::from_millis(16);
const POLL_LIMIT: Duration = Duration::from_millis(500);
/// Item text is a few KiB; the clipboard may hold anything.
const MAX_ITEM_BYTES: u64 = 64 * 1024;
/// The text that was there is put back whole up to this size; longer text is not kept.
const MAX_KEPT_BYTES: u64 = 16 * 1024 * 1024;
/// Written before the copy keys: lets a repeat copy of the same item be seen, and works around Proton 10+ not
/// updating a clipboard it believes it still owns (awakened-poe-trade#1846).
const MARKER: &str = "oriath-gold: waiting for item text";

/// Calls `press_copy_keys` and returns the item text the game copies.
pub fn copy_item_text(
    press_copy_keys: impl FnOnce() -> Result<(), PlatformError>,
) -> Result<String, PlatformError> {
    let before = read_text(MAX_KEPT_BYTES);
    write_text(MARKER)?;
    let pressed = press_copy_keys();
    let started = Instant::now();
    let result = pressed.and_then(|()| poll_item_text(started));
    restore(before);
    if let Ok(text) = &result {
        tracing::info!(
            after_keys = ?started.elapsed(),
            advanced = text.contains("(Tier: "),
            "item text read"
        );
    }
    result
}

fn poll_item_text(started: Instant) -> Result<String, PlatformError> {
    loop {
        thread::sleep(POLL_INTERVAL);
        if let Some(text) = read_text(MAX_ITEM_BYTES).filter(|text| is_item_text(text)) {
            return Ok(text);
        }
        if started.elapsed() >= POLL_LIMIT {
            // The marker still there: the game copied nothing.
            let marker_left = read_text(MAX_ITEM_BYTES).as_deref() == Some(MARKER);
            tracing::warn!(marker_left, "no item text reached the clipboard");
            return Err(PlatformError::ClipboardTimeout);
        }
    }
}

/// Puts back the text that was there before. Non-text content is not kept (M0).
fn restore(before: Option<String>) {
    let result = match before {
        Some(text) => write_text(&text),
        None => copy::clear(copy::ClipboardType::Regular, copy::Seat::All)
            .map_err(|error| PlatformError::Backend(format!("clipboard: {error}"))),
    };
    if let Err(error) = result {
        tracing::warn!(%error, "clipboard not restored");
    }
}

fn is_item_text(text: &str) -> bool {
    // Uncut gems start with the rarity line.
    text.starts_with("Item Class: ") || text.starts_with("Rarity: ")
}

/// The clipboard's text, or `None` when it is empty, not text, unreadable or over `limit` bytes.
fn read_text(limit: u64) -> Option<String> {
    let (pipe, _) = paste::get_contents(
        paste::ClipboardType::Regular,
        paste::Seat::Unspecified,
        paste::MimeType::Text,
    )
    .ok()?;
    let mut text = String::new();
    pipe.take(limit + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= limit).then_some(text)
}

fn write_text(text: &str) -> Result<(), PlatformError> {
    copy::Options::new()
        .copy(
            copy::Source::Bytes(text.as_bytes().into()),
            copy::MimeType::Text,
        )
        .map_err(|error| PlatformError::Backend(format!("clipboard: {error}")))
}
