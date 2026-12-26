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

/// One panel on the overlay layer. Shown and hidden on request; it holds keyboard focus while shown.
pub struct Overlay {
    app: Application,
    panel: Option<EguiSurfaceState<LayerSurface>>,
}

impl Overlay {
    /// Connects to the compositor. `wake` runs on the Wayland reader thread whenever events arrive.
    pub fn new(wake: impl Fn(OverlayWake) + Send + Sync + 'static) -> Self {
        let mut app = Application::new(move |token| wake(OverlayWake(token)));
        app.run_dispatcher();
        Self { app, panel: None }
    }

    pub fn is_visible(&self) -> bool {
        self.panel.is_some()
    }

    /// Shows the panel at `(left, top)` on the focused output, in logical pixels.
    pub fn show(&mut self, left: i32, top: i32, width: u32, height: u32) {
        if self.panel.is_some() {
            return;
        }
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

    pub fn hide(&mut self) {
        self.panel = None;
    }

    /// Processes pending Wayland events and redraws the panel with `ui` when needed.
    pub fn dispatch(&mut self, wake: OverlayWake, ui: &mut impl FnMut(&mut egui::Ui)) {
        let events = self.app.dispatch_pending(wake.0);
        log_input(&events);
        if let Some(panel) = &mut self.panel {
            panel.handle_events(&mut self.app, &events, ui);
        }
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
