//! Layer-shell overlay surface that hosts egui (M0 prototype, on wayapp).

use std::time::Instant;

use smithay_client_toolkit::seat::pointer::PointerEventKind;
use smithay_client_toolkit::shell::WaylandSurface as _;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerSurface,
};
use wayapp::{Application, DispatchToken, EguiSurfaceState, WaylandEvent};

/// Wayland has events to process. Created on the Wayland reader thread; hand it to [`Overlay::dispatch`].
pub struct OverlayWake(DispatchToken);

/// One panel on the overlay layer, holding keyboard focus while shown.
///
/// The panel and its GPU device are made on the first show and kept: hiding unmaps the surface, and showing maps it
/// again, which skips the device setup (50–100 ms).
pub struct Overlay {
    app: Application,
    panel: Option<EguiSurfaceState<LayerSurface>>,
    visible: bool,
    /// When `show` was called, until the panel draws (M0 timing).
    show_started: Option<Instant>,
    /// The configure Hyprland sends on unmap; the panel draws on it when shown again.
    pending_configure: Option<WaylandEvent>,
}

impl Overlay {
    /// Connects to the compositor. `wake` runs on the Wayland reader thread whenever events arrive.
    pub fn new(wake: impl Fn(OverlayWake) + Send + Sync + 'static) -> Self {
        let mut app = Application::new(move |token| wake(OverlayWake(token)));
        app.run_dispatcher();
        Self {
            app,
            panel: None,
            visible: false,
            show_started: None,
            pending_configure: None,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Shows the panel at `(left, top)` on the focused output, in logical pixels.
    pub fn show(&mut self, left: i32, top: i32, width: u32, height: u32) {
        if self.visible {
            return;
        }
        self.visible = true;
        self.show_started = Some(Instant::now());
        match &self.panel {
            // Drawing needs a configure: replay the one received while hidden, or wait for the next.
            Some(_) => {
                let panel = self.panel.as_mut().expect("checked above");
                panel.set_margin(top, 0, 0, left);
                panel.set_size(width, height);
                panel.commit();
                if self.pending_configure.is_some() {
                    // Wakes `dispatch`, which replays it.
                    panel.request_frame();
                }
                self.flush();
            }
            None => self.create_panel(left, top, width, height),
        }
    }

    pub fn hide(&mut self) {
        if !self.visible {
            return;
        }
        self.visible = false;
        if let Some(layer) = &self.panel {
            // A null buffer unmaps a layer surface without destroying it.
            layer.wl_surface().attach(None, 0, 0);
            layer.commit();
            self.flush();
        }
    }

    /// Sends queued requests now; the reader thread only flushes when it dispatches.
    fn flush(&self) {
        if let Err(error) = self.app.conn.flush() {
            tracing::warn!(%error, "Wayland flush failed");
        }
    }

    /// Processes pending Wayland events and redraws the panel with `ui` when needed.
    pub fn dispatch(&mut self, wake: OverlayWake, ui: &mut impl FnMut(&mut egui::Ui)) {
        let mut events = self.app.dispatch_pending(wake.0);
        log_input(&events);
        // Drawing while unmapped would attach a buffer before the next configure, a protocol error.
        if !self.visible {
            if let Some(configure) = events
                .into_iter()
                .rfind(|event| matches!(event, WaylandEvent::LayerShellConfigure(..)))
            {
                self.pending_configure = Some(configure);
            }
            return;
        }
        if let Some(configure) = self.pending_configure.take() {
            events.insert(0, configure);
        }
        if let Some(panel) = &mut self.panel {
            panel.handle_events(&mut self.app, &events, ui);
            if events.iter().any(|event| {
                matches!(
                    event,
                    WaylandEvent::LayerShellConfigure(..) | WaylandEvent::Frame(..)
                )
            }) && let Some(started) = self.show_started.take()
            {
                tracing::info!(since_show = ?started.elapsed(), "panel drawn");
            }
        }
    }

    fn create_panel(&mut self, left: i32, top: i32, width: u32, height: u32) {
        let started = Instant::now();
        let surface = self.app.compositor_state.create_surface(&self.app.qh);
        let layer = self.app.layer_shell.create_layer_surface(
            &self.app.qh,
            surface,
            Layer::Overlay,
            Some("oriath-gold"),
            None,
        );
        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
        layer.set_margin(top, 0, 0, left);
        layer.set_size(width, height);
        // The game holds a pointer constraint while focused; taking focus releases it (decision 25).
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.commit();
        self.panel = Some(EguiSurfaceState::new(&self.app, layer, width, height));
        tracing::info!(elapsed = ?started.elapsed(), "panel created");
    }
}

/// Logs focus changes and clicks on the panel (M0: checking what reaches it over the game).
fn log_input(events: &[WaylandEvent]) {
    for event in events {
        match event {
            WaylandEvent::PointerEvent((_, position, kind)) => match kind {
                PointerEventKind::Motion { .. } | PointerEventKind::Axis { .. } => {}
                _ => tracing::info!(?position, ?kind, "pointer"),
            },
            WaylandEvent::KeyboardEnter(..) => tracing::info!("keyboard focus gained"),
            WaylandEvent::KeyboardLeave(_) => tracing::info!("keyboard focus lost"),
            _ => {}
        }
    }
}
