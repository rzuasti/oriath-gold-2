//! Layer-shell overlay panels that host egui, on smithay-client-toolkit and egui-wgpu.

mod input;
mod render;

use std::io;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use smithay_client_toolkit::compositor::{
    CompositorHandler, CompositorState, FrameCallbackData, Region,
};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::client::backend::WaylandError;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::{
    wl_keyboard::WlKeyboard, wl_output::WlOutput, wl_pointer::WlPointer, wl_seat::WlSeat,
    wl_surface::WlSurface,
};
use smithay_client_toolkit::reexports::client::{Connection, EventQueue, QueueHandle};
use smithay_client_toolkit::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers};
use smithay_client_toolkit::seat::pointer::cursor_shape::CursorShapeManager;
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface as _;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};

use crate::PlatformError;
use input::Input;
use render::{Gpu, Renderer};

/// egui asks for a frame "later" with a delay of this or more when it wants none.
const NEVER: Duration = Duration::from_secs(3600);

/// The compositor sent events. Made on the Wayland reader thread; hand it to [`Overlay::dispatch`].
pub struct OverlayWake(());

/// One of the overlay's panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelId(usize);

/// Draws the panel it is asked for.
pub type DrawPanel<'a> = &'a mut dyn FnMut(PanelId, &mut egui::Ui);

/// How a panel takes part in input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Holds keyboard focus while shown.
    Focused,
    /// Takes no input: keys and clicks go to the window below.
    ClickThrough,
}

/// The panels on the overlay layer, over one connection to the compositor and one GPU device.
///
/// A panel's surface and the GPU device are made on the first show and kept: hiding unmaps the surface.
pub struct Overlay {
    queue: EventQueue<State>,
    state: State,
    /// Lets the reader thread wait for the next events once these are read.
    resume: mpsc::Sender<()>,
}

impl Overlay {
    /// Connects to the compositor. `wake` runs on the Wayland reader thread whenever events arrive.
    pub fn new(wake: impl Fn(OverlayWake) + Send + 'static) -> Result<Self, PlatformError> {
        let wayland = |error: String| PlatformError::Backend(format!("Wayland: {error}"));
        let conn = Connection::connect_to_env().map_err(|e| wayland(e.to_string()))?;
        let (globals, mut queue) =
            registry_queue_init(&conn).map_err(|e| wayland(e.to_string()))?;
        let qh = queue.handle();
        let mut state = State {
            panels: Vec::new(),
            gpu: None,
            registry: RegistryState::new(&globals),
            seat: SeatState::new(&globals, &qh),
            output: OutputState::new(&globals, &qh),
            compositor: CompositorState::bind(&globals, &qh).map_err(|e| wayland(e.to_string()))?,
            layer_shell: LayerShell::bind(&globals, &qh)
                .map_err(|_| PlatformError::Unsupported("the compositor has no layer shell"))?,
            cursor_shapes: CursorShapeManager::bind(&globals, &qh).ok(),
            cursor: None,
            keyboard: None,
            pointer: None,
            conn: conn.clone(),
            qh,
        };
        queue
            .roundtrip(&mut state)
            .map_err(|e| wayland(e.to_string()))?;

        let (resume, resumed) = mpsc::channel();
        std::thread::spawn(move || {
            use rustix::event::{PollFd, PollFlags, poll};
            loop {
                let backend = conn.backend();
                let fd = backend.poll_fd();
                let mut fds = [PollFd::new(&fd, PollFlags::IN)];
                if poll(&mut fds, None).is_err() {
                    return;
                }
                // A closed connection wakes the loop once more, which then reads the error.
                let closed = fds[0].revents().intersects(PollFlags::HUP | PollFlags::ERR);
                wake(OverlayWake(()));
                if closed || resumed.recv().is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            queue,
            state,
            resume,
        })
    }

    /// Adds a panel that holds keyboard focus while shown.
    pub fn add_focused(&mut self) -> PanelId {
        self.add(Mode::Focused)
    }

    /// Adds a panel that takes no key and no click, placed from the output's edges (over any bar).
    pub fn add_click_through(&mut self) -> PanelId {
        self.add(Mode::ClickThrough)
    }

    fn add(&mut self, mode: Mode) -> PanelId {
        self.state.panels.push(Slot { mode, panel: None });
        PanelId(self.state.panels.len() - 1)
    }

    pub fn is_visible(&self, id: PanelId) -> bool {
        self.state.panel(id).is_some_and(|panel| panel.visible)
    }

    /// Shows a panel at `(left, top)` on the focused output, in logical pixels, drawn by `ui`.
    pub fn show(
        &mut self,
        id: PanelId,
        left: i32,
        top: i32,
        width: u32,
        height: u32,
        ui: DrawPanel,
    ) -> Result<(), PlatformError> {
        if self.is_visible(id) {
            return Ok(());
        }
        match self.state.panel_mut(id) {
            Some(panel) => {
                panel.layer.set_margin(top, 0, 0, left);
                panel.layer.set_size(width, height);
                panel.layer.commit();
                panel.visible = true;
                panel.redraw = true;
                panel.show_started = Some(Instant::now());
            }
            None => {
                let panel = self.state.create_panel(id, left, top, width, height)?;
                self.state.panels[id.0].panel = Some(panel);
            }
        }
        self.state.draw(ui);
        self.flush();
        Ok(())
    }

    pub fn hide(&mut self, id: PanelId) {
        if let Some(panel) = self.state.panel_mut(id)
            && panel.visible
        {
            panel.visible = false;
            // A null buffer unmaps a layer surface; it must be configured again before the next buffer.
            panel.configured = false;
            panel.layer.wl_surface().attach(None, 0, 0);
            panel.layer.commit();
            self.flush();
        }
    }

    /// Redraws a panel with `ui`, for a change that came from elsewhere than the compositor (a search's results).
    pub fn redraw(&mut self, id: PanelId, ui: DrawPanel) {
        if let Some(panel) = self.state.panel_mut(id) {
            panel.redraw = true;
        }
        self.state.draw(ui);
        self.flush();
    }

    /// Changes a panel's size while it is shown; the compositor's configure redraws it.
    pub fn resize(&mut self, id: PanelId, width: u32, height: u32) {
        if let Some(panel) = self.state.panel_mut(id)
            && panel.visible
            && panel.size != (width, height)
        {
            panel.layer.set_size(width, height);
            panel.layer.commit();
            self.flush();
        }
    }

    /// How long until egui wants another frame of a shown panel, when it asked for one later than now.
    pub fn repaint_after(&self) -> Option<Duration> {
        let slots = self.state.panels.iter();
        let at = slots
            .filter_map(|slot| slot.panel.as_ref())
            .filter(|panel| panel.visible)
            .filter_map(|panel| panel.repaint_at)
            .min()?;
        Some(at.saturating_duration_since(Instant::now()))
    }

    /// Redraws the panels that asked for a frame at a time that has come.
    pub fn repaint_due(&mut self, ui: DrawPanel) {
        let now = Instant::now();
        for panel in self
            .state
            .panels
            .iter_mut()
            .filter_map(|s| s.panel.as_mut())
        {
            if panel.repaint_at.is_some_and(|at| at <= now) {
                // Asked for again by the frame, if it is drawn.
                panel.repaint_at = None;
                panel.redraw = true;
            }
        }
        self.state.draw(ui);
        self.flush();
    }

    /// Reads and handles the compositor's events, and redraws the panels with `ui` when needed. An error means the
    /// connection to the compositor is lost.
    pub fn dispatch(&mut self, _wake: OverlayWake, ui: DrawPanel) -> Result<(), PlatformError> {
        let lost =
            |error: String| PlatformError::Backend(format!("Wayland connection lost: {error}"));
        if let Some(guard) = self.queue.prepare_read() {
            match guard.read() {
                Ok(_) => {}
                // Nothing to read after all.
                Err(WaylandError::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(lost(error.to_string())),
            }
        }
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|error| lost(error.to_string()))?;
        self.state.draw(ui);
        self.flush();
        let _ = self.resume.send(());
        Ok(())
    }

    fn flush(&self) {
        if let Err(error) = self.state.conn.flush() {
            tracing::warn!(%error, "Wayland flush failed");
        }
    }
}

struct State {
    // First, so the panels are dropped before what made them.
    panels: Vec<Slot>,
    /// Made with the first panel.
    gpu: Option<Gpu>,
    registry: RegistryState,
    seat: SeatState,
    output: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    cursor_shapes: Option<CursorShapeManager>,
    cursor: Option<WpCursorShapeDeviceV1>,
    keyboard: Option<WlKeyboard>,
    pointer: Option<WlPointer>,
    conn: Connection,
    qh: QueueHandle<State>,
}

/// A panel's place in the overlay; the panel itself is made on its first show.
struct Slot {
    mode: Mode,
    panel: Option<Panel>,
}

struct Panel {
    // Dropped before `layer`: the GPU surface points into it.
    renderer: Renderer,
    layer: LayerSurface,
    ctx: egui::Context,
    input: Input,
    /// Logical size from the last configure.
    size: (u32, u32),
    scale: i32,
    visible: bool,
    /// A configure arrived since the surface was last unmapped, so a buffer may be attached.
    configured: bool,
    redraw: bool,
    show_started: Option<Instant>,
    /// egui's clock starts here.
    created: Instant,
    /// egui asked for a frame at this time (a countdown); the owner of the event loop wakes the panel then.
    repaint_at: Option<Instant>,
}

impl State {
    fn panel(&self, id: PanelId) -> Option<&Panel> {
        self.panels.get(id.0)?.panel.as_ref()
    }

    fn panel_mut(&mut self, id: PanelId) -> Option<&mut Panel> {
        self.panels.get_mut(id.0)?.panel.as_mut()
    }

    fn create_panel(
        &mut self,
        id: PanelId,
        left: i32,
        top: i32,
        width: u32,
        height: u32,
    ) -> Result<Panel, PlatformError> {
        let started = Instant::now();
        let surface = self.compositor.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            surface,
            Layer::Overlay,
            Some("oriath-gold"),
            None,
        );
        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
        layer.set_margin(top, 0, 0, left);
        layer.set_size(width, height);
        match self.panels[id.0].mode {
            // The game holds a pointer constraint while focused; taking focus releases it (decision 25).
            Mode::Focused => layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive),
            Mode::ClickThrough => {
                layer.set_keyboard_interactivity(KeyboardInteractivity::None);
                layer.set_exclusive_zone(-1);
                let nowhere = Region::new(&self.compositor)
                    .map_err(|e| PlatformError::Backend(format!("Wayland region: {e}")))?;
                layer
                    .wl_surface()
                    .set_input_region(Some(nowhere.wl_region()));
            }
        }
        layer.commit();
        let renderer = Renderer::new(&mut self.gpu, &self.conn, layer.wl_surface())?;
        tracing::info!(elapsed = ?started.elapsed(), "panel created");
        Ok(Panel {
            renderer,
            layer,
            ctx: egui::Context::default(),
            input: Input::default(),
            size: (width, height),
            scale: 1,
            visible: true,
            configured: false,
            redraw: true,
            show_started: Some(started),
            created: started,
            repaint_at: None,
        })
    }

    /// Draws a frame of every panel that is due one and whose surface may take a buffer.
    fn draw(&mut self, ui: DrawPanel) {
        for (index, slot) in self.panels.iter_mut().enumerate() {
            let Some(panel) = &mut slot.panel else {
                continue;
            };
            if !(panel.visible && panel.configured && panel.redraw) {
                continue;
            }
            panel.redraw = false;
            let pixels_per_point = panel.scale as f32;
            let size = egui::vec2(panel.size.0 as f32, panel.size.1 as f32);
            let time = panel.created.elapsed().as_secs_f64();
            let input = panel.input.take(size, pixels_per_point, time);
            panel.ctx.set_pixels_per_point(pixels_per_point);
            let output = panel
                .ctx
                .run_ui(input, |egui_ui| ui(PanelId(index), egui_ui));
            let delay = output
                .viewport_output
                .values()
                .map(|viewport| viewport.repaint_delay)
                .min()
                .unwrap_or(Duration::MAX);
            let repaint = delay.is_zero();
            panel.repaint_at = (!repaint && delay < NEVER).then(|| Instant::now() + delay);
            let surface = panel.layer.wl_surface();
            surface.set_buffer_scale(panel.scale);
            if repaint {
                surface.frame(&self.qh, FrameCallbackData(surface.clone()));
            }
            let physical = [
                panel.size.0 * panel.scale as u32,
                panel.size.1 * panel.scale as u32,
            ];
            panel.renderer.render(&panel.ctx, output, physical);
            if let Some(started) = panel.show_started.take() {
                tracing::info!(since_show = ?started.elapsed(), "panel drawn");
            }
        }
    }

    fn panel_for(&mut self, surface: &WlSurface) -> Option<&mut Panel> {
        self.panels
            .iter_mut()
            .filter_map(|slot| slot.panel.as_mut())
            .find(|panel| panel.layer.wl_surface() == surface)
    }

    /// The shown panel that holds the keyboard.
    fn focused_panel(&mut self) -> Option<&mut Panel> {
        self.panels
            .iter_mut()
            .filter(|slot| slot.mode == Mode::Focused)
            .filter_map(|slot| slot.panel.as_mut())
            .find(|panel| panel.visible)
    }
}

impl CompositorHandler for State {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &WlSurface,
        factor: i32,
    ) {
        if let Some(panel) = self.panel_for(surface) {
            panel.scale = factor.max(1);
            panel.redraw = true;
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: smithay_client_toolkit::reexports::client::protocol::wl_output::Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, _: u32) {
        if let Some(panel) = self.panel_for(surface) {
            panel.redraw = true;
        }
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        let closed = |slot: &&mut Slot| slot.panel.as_ref().is_some_and(|p| &p.layer == layer);
        if let Some(slot) = self.panels.iter_mut().find(closed) {
            tracing::warn!("the compositor closed the panel");
            slot.panel = None;
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(panel) = self.panel_for(layer.wl_surface()) {
            if configure.new_size.0 > 0 && configure.new_size.1 > 0 {
                panel.size = configure.new_size;
            }
            panel.configured = true;
            panel.redraw = true;
        }
    }
}

impl PointerHandler for State {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            if let PointerEventKind::Enter { serial } = event.kind
                && let Some(cursor) = &self.cursor
            {
                cursor.set_shape(serial, Shape::Default);
            }
            if let Some(panel) = self.panel_for(&event.surface) {
                panel.input.pointer(event);
                panel.redraw = true;
            }
        }
    }
}

impl KeyboardHandler for State {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        surface: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        if let Some(panel) = self.panel_for(surface) {
            panel.input.focus(true);
            panel.redraw = true;
        }
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        surface: &WlSurface,
        _: u32,
    ) {
        if let Some(panel) = self.panel_for(surface) {
            panel.input.focus(false);
            panel.redraw = true;
        }
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(&event, true, false);
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(&event, true, true);
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(&event, false, false);
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        if let Some(panel) = self.focused_panel() {
            panel.input.modifiers(modifiers);
        }
    }
}

impl State {
    /// Keyboard events go to the panel while it holds focus, which it does whenever it is shown.
    fn key(&mut self, event: &KeyEvent, pressed: bool, repeat: bool) {
        if let Some(panel) = self.focused_panel() {
            panel.input.key(event, pressed, repeat);
            panel.redraw = true;
        }
    }
}

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard if self.keyboard.is_none() => {
                self.keyboard = self.seat.get_keyboard(qh, &seat, None).ok();
            }
            Capability::Pointer if self.pointer.is_none() => {
                self.pointer = self.seat.get_pointer(qh, &seat).ok();
                if let (Some(pointer), Some(shapes)) = (&self.pointer, &self.cursor_shapes) {
                    self.cursor = Some(shapes.get_shape_device(pointer, qh));
                }
            }
            _ => {}
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard => {
                if let Some(keyboard) = self.keyboard.take() {
                    keyboard.release();
                }
            }
            Capability::Pointer => {
                self.cursor = None;
                if let Some(pointer) = self.pointer.take() {
                    pointer.release();
                }
            }
            _ => {}
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState, SeatState];
}

delegate_registry!(State);
delegate_dispatch2!(State);
