//! Wayland pointer and keyboard events, translated into egui input.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2, pos2, vec2};
use smithay_client_toolkit::seat::keyboard::{self, KeyEvent, Keysym};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind};

/// Linux input codes of the mouse buttons (`BTN_LEFT` and on).
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;

/// egui input gathered between two frames.
#[derive(Default)]
pub struct Input {
    events: Vec<Event>,
    modifiers: Modifiers,
}

impl Input {
    pub fn pointer(&mut self, event: &PointerEvent) {
        let pos = pos2(event.position.0 as f32, event.position.1 as f32);
        match &event.kind {
            PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                self.events.push(Event::PointerMoved(pos));
            }
            PointerEventKind::Leave { .. } => {
                self.events.push(Event::PointerGone);
            }
            PointerEventKind::Press { button, .. } | PointerEventKind::Release { button, .. } => {
                if let Some(button) = pointer_button(*button) {
                    self.events.push(Event::PointerButton {
                        pos,
                        button,
                        pressed: matches!(event.kind, PointerEventKind::Press { .. }),
                        modifiers: self.modifiers,
                    });
                }
            }
            PointerEventKind::Axis {
                horizontal,
                vertical,
                ..
            } => self.events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                // Wayland reports how far the pointer scrolled; egui wants how far the content moves.
                delta: vec2(-horizontal.absolute as f32, -vertical.absolute as f32),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: self.modifiers,
            }),
        }
    }

    pub fn key(&mut self, event: &KeyEvent, pressed: bool, repeat: bool) {
        if let Some(key) = egui_key(event.keysym) {
            self.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat,
                modifiers: self.modifiers,
            });
        }
        let typing = !self.modifiers.ctrl && !self.modifiers.alt;
        if pressed
            && typing
            && let Some(text) = event
                .utf8
                .as_ref()
                .filter(|text| !text.chars().any(char::is_control))
        {
            self.events.push(Event::Text(text.clone()));
        }
    }

    pub fn modifiers(&mut self, modifiers: keyboard::Modifiers) {
        self.modifiers = Modifiers {
            alt: modifiers.alt,
            ctrl: modifiers.ctrl,
            shift: modifiers.shift,
            mac_cmd: false,
            command: modifiers.ctrl,
        };
        self.events.push(Event::ModifiersChanged(self.modifiers));
    }

    pub fn focus(&mut self, focused: bool) {
        self.events.push(Event::WindowFocused(focused));
    }

    /// Input for the next frame of a panel `size` logical pixels big, `time` seconds after its first.
    pub fn take(&mut self, size: Vec2, pixels_per_point: f32, time: f64) -> RawInput {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events: std::mem::take(&mut self.events),
            // Frames come with events, not at a steady rate: without it egui's clock would stand still.
            time: Some(time),
            ..RawInput::default()
        };
        if let Some(viewport) = input.viewports.get_mut(&input.viewport_id) {
            viewport.native_pixels_per_point = Some(pixels_per_point);
        }
        input
    }
}

fn pointer_button(button: u32) -> Option<PointerButton> {
    match button {
        BTN_LEFT => Some(PointerButton::Primary),
        BTN_RIGHT => Some(PointerButton::Secondary),
        BTN_MIDDLE => Some(PointerButton::Middle),
        _ => None,
    }
}

/// The keys the panel uses: editing, navigation and shortcut letters.
fn egui_key(keysym: Keysym) -> Option<Key> {
    let key = match keysym {
        Keysym::Escape => Key::Escape,
        Keysym::Return | Keysym::KP_Enter => Key::Enter,
        Keysym::Tab | Keysym::ISO_Left_Tab => Key::Tab,
        Keysym::BackSpace => Key::Backspace,
        Keysym::Delete => Key::Delete,
        Keysym::Left => Key::ArrowLeft,
        Keysym::Right => Key::ArrowRight,
        Keysym::Up => Key::ArrowUp,
        Keysym::Down => Key::ArrowDown,
        Keysym::Home => Key::Home,
        Keysym::End => Key::End,
        Keysym::Page_Up => Key::PageUp,
        Keysym::Page_Down => Key::PageDown,
        Keysym::space => Key::Space,
        other => {
            return other
                .key_char()
                .and_then(|c| Key::from_name(&c.to_ascii_uppercase().to_string()));
        }
    };
    Some(key)
}
