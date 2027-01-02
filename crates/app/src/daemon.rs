//! The daemon: the overlay and the panel on the main thread, requests from the socket, item copies on short-lived
//! threads, price checks and searches on the worker thread.

use std::sync::{Arc, mpsc};
use std::time::{Instant, SystemTime};

use og_core::trade::client::TradeError;
use og_platform::hyprland::{DrawPanel, Hyprland, Overlay, OverlayWake, PanelId};
use og_platform::{Platform, PlatformError, Rect};
use og_ui::{Action, Header, Panel, Results, StashMarks, Status};

use crate::config::{Config, ConfigError};
use crate::dirs::Dirs;
use crate::history::History;
use crate::placement::{self, PANEL_WIDTH};
use crate::pricer::{CheckError, Found};
use crate::session::{SessionFile, SignInError};
use crate::socket::{self, Request, SocketError};
use crate::worker::{self, Job, Update};

enum Event {
    Overlay(OverlayWake),
    Request(Request, Instant),
    Copied(Result<ItemCopy, PlatformError>),
    GameFocus(bool),
    GameRunning(bool),
    Worker(Update),
    /// The login window closed.
    SignedIn(Result<(), SignInError>),
}

/// An item copied from the game, and where its panel goes.
enum ItemCopy {
    NotFocused,
    Item {
        game: Rect,
        cursor: (i32, i32),
        text: Result<String, PlatformError>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Socket(#[from] SocketError),
    #[error(transparent)]
    Platform(#[from] PlatformError),
}

/// What the panel shows.
enum View {
    Check(Box<Panel>),
    Message(String),
}

pub fn run() -> Result<(), DaemonError> {
    let config = Config::load()?;
    let dirs = Dirs::from_xdg()?;
    let in_folder = config.stash.as_ref().is_some_and(|stash| stash.folder);
    let history = History::new(dirs.state.clone());
    let session = SessionFile::new(&dirs.state);
    let (tx, rx) = mpsc::channel();
    let wake_tx = tx.clone();
    let mut overlay = Overlay::new(move |wake| {
        let _ = wake_tx.send(Event::Overlay(wake));
    })?;
    let panel = overlay.add_focused();
    let marks_panel = overlay.add_click_through();
    let request_tx = tx.clone();
    socket::listen(&socket::default_path()?, move |request| {
        let _ = request_tx.send(Event::Request(request, Instant::now()));
    })?;
    let platform = Arc::new(Hyprland::new(&config.game_class));
    let focus_tx = tx.clone();
    if let Err(error) = platform.watch_game_focus(Box::new(move |focused| {
        let _ = focus_tx.send(Event::GameFocus(focused));
    })) {
        tracing::warn!(%error, "not watching the game's focus");
    }
    let running_tx = tx.clone();
    if let Err(error) = platform.watch_game_running(Box::new(move |running| {
        let _ = running_tx.send(Event::GameRunning(running));
    })) {
        tracing::warn!(%error, "not watching the game's window");
    }
    let worker_tx = tx.clone();
    let jobs = worker::spawn(config, dirs, history, move |update| {
        let _ = worker_tx.send(Event::Worker(update));
    });
    if let Ok(Some(_)) = platform.focused_game_window() {
        let _ = jobs.send(Job::GameFocus(true));
    }
    tracing::info!("daemon ready");

    let mut daemon = Daemon {
        overlay: &mut overlay,
        panel,
        marks_panel,
        marks: StashMarks::default(),
        session,
        events: tx,
        signing_in: false,
        in_folder,
        platform: &platform,
        jobs: &jobs,
        view: None,
        place: None,
        copying: false,
        checks: 0,
        requested: None,
    };
    loop {
        // A countdown on the panel asks for a frame later; nothing else wakes the loop on a timer.
        let event = match daemon.overlay.repaint_after() {
            Some(after) => match rx.recv_timeout(after) {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    daemon.drawing(|overlay, ui| overlay.repaint_due(ui));
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
            None => match rx.recv() {
                Ok(event) => event,
                Err(_) => break,
            },
        };
        daemon.handle(event)?;
    }
    Ok(())
}

struct Daemon<'a> {
    overlay: &'a mut Overlay,
    /// The price check.
    panel: PanelId,
    /// The prices over the stash tab: only drawn, the game keeps every key and click.
    marks_panel: PanelId,
    marks: StashMarks,
    session: SessionFile,
    /// For the threads that copy an item or wait for the login.
    events: mpsc::Sender<Event>,
    /// The login window is open.
    signing_in: bool,
    /// The stash tab is in a folder.
    in_folder: bool,
    platform: &'a Arc<Hyprland>,
    jobs: &'a tokio::sync::mpsc::UnboundedSender<Job>,
    view: Option<View>,
    /// Where the next panel goes: the game window and the cursor at the copy.
    place: Option<(Rect, (i32, i32))>,
    copying: bool,
    /// Price checks sent to the worker; the last one's number is its id.
    checks: u64,
    /// When the key was pressed, for the log.
    requested: Option<Instant>,
}

impl Daemon<'_> {
    /// An error ends the daemon: the compositor is gone.
    fn handle(&mut self, event: Event) -> Result<(), DaemonError> {
        match event {
            Event::Request(Request::Check, received) => {
                if self.overlay.is_visible(self.panel) {
                    self.hide();
                } else if !self.copying {
                    self.copying = true;
                    self.requested = Some(received);
                    let platform = Arc::clone(self.platform);
                    let tx = self.events.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(Event::Copied(copy(&*platform)));
                    });
                }
            }
            Event::Request(Request::Hide, _) => {
                self.hide();
                self.overlay.hide(self.marks_panel);
            }
            Event::Request(Request::Stash, _) => self.toggle_marks(),
            Event::Copied(result) => {
                self.copying = false;
                match result {
                    Ok(ItemCopy::Item { game, cursor, text }) => {
                        self.place = Some((game, cursor));
                        match text {
                            Ok(text) => {
                                self.checks += 1;
                                self.send(Job::Check {
                                    id: self.checks,
                                    text,
                                });
                            }
                            Err(PlatformError::ClipboardTimeout) => self.show(View::Message(
                                "The game copied no item. Point at an item and press the key again."
                                    .to_owned(),
                            )),
                            Err(error) => {
                                self.show(View::Message(format!("No item text: {error}")))
                            }
                        }
                    }
                    Ok(ItemCopy::NotFocused) => tracing::info!("the game is not focused"),
                    Err(error) => tracing::warn!(%error, "copy failed"),
                }
            }
            Event::Worker(update) => self.update(update),
            Event::SignedIn(result) => {
                self.signing_in = false;
                match result {
                    Ok(()) => {
                        tracing::info!("signed in to the trade site");
                        self.send(Job::SignedIn);
                    }
                    Err(error) => tracing::warn!(%error, "not signed in"),
                }
            }
            Event::GameRunning(running) => {
                tracing::info!(running, "the game's window opened or closed");
                if !running {
                    // No focus change is reported when no other window takes the focus.
                    self.lost_focus();
                }
                self.send(Job::GameRunning(running));
            }
            Event::GameFocus(true) => self.send(Job::GameFocus(true)),
            Event::GameFocus(false) => self.lost_focus(),
            Event::Overlay(wake) => {
                self.drawing(|overlay, ui| overlay.dispatch(wake, ui))?;
                if self.view.is_some() && !self.overlay.is_visible(self.panel) {
                    // The compositor closed the panel.
                    self.hide();
                }
            }
        }
        Ok(())
    }

    fn lost_focus(&mut self) {
        self.send(Job::GameFocus(false));
        self.overlay.hide(self.marks_panel);
        if self.overlay.is_visible(self.panel) {
            tracing::info!("the game lost focus");
            self.hide();
        }
    }

    fn update(&mut self, update: Update) {
        match update {
            // A check the user has already replaced.
            Update::Checked { id, .. } | Update::Found { check: id, .. } if id != self.checks => {}
            Update::Checked {
                id,
                checked,
                rates,
                league,
            } => match checked {
                Ok(checked) => {
                    let header = Header {
                        name: checked.item.name,
                        base: checked.item.ref_name,
                        rarity: checked.item.rarity,
                        stack: checked.item.stack,
                        reference: checked.reference.as_ref().map(|r| r.divines),
                    };
                    let mut panel = Panel::new(id, header, checked.presets, rates, league);
                    let search = checked.search_now.then(|| panel.search());
                    self.show(View::Check(Box::new(panel)));
                    self.act(search.into_iter().collect());
                }
                Err(error) => self.show(View::Message(error)),
            },
            Update::Found {
                generation, found, ..
            } => {
                let Some(View::Check(panel)) = &mut self.view else {
                    return;
                };
                if panel.finish(generation, status(found)) {
                    let id = self.panel;
                    self.drawing(|overlay, ui| overlay.redraw(id, ui));
                }
            }
            Update::Stash(marks) => {
                self.marks = marks;
                let id = self.marks_panel;
                if self.overlay.is_visible(id) {
                    self.drawing(|overlay, ui| overlay.redraw(id, ui));
                }
            }
        }
    }

    /// Shows or hides the marks over the stash. Nothing is sent to the game or read from it but its window's place.
    /// Hiding them opens the login when they ask for one.
    fn toggle_marks(&mut self) {
        let id = self.marks_panel;
        if self.overlay.is_visible(id) {
            self.overlay.hide(id);
            if self.marks.sign_in {
                self.sign_in();
            }
            return;
        }
        let game = match self.platform.focused_game_window() {
            Ok(Some(game)) => game,
            Ok(None) => {
                tracing::info!("the game is not focused");
                return;
            }
            Err(error) => {
                tracing::warn!(%error, "no game window");
                return;
            }
        };
        self.send(Job::Stash);
        let place = placement::stash_marks(game, self.in_folder);
        let shown = self.drawing(|overlay, ui| {
            overlay.show(id, place.x, place.y, place.width, place.height, ui)
        });
        if let Err(error) = shown {
            tracing::warn!(%error, "stash prices not shown");
        }
    }

    /// Opens the login window, unless it is open.
    fn sign_in(&mut self) {
        if self.signing_in {
            return;
        }
        self.signing_in = true;
        let (session, tx) = (self.session.clone(), self.events.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Event::SignedIn(session.sign_in()));
        });
    }

    fn act(&mut self, actions: Vec<Action>) {
        for action in actions {
            match action {
                Action::Search {
                    generation,
                    item,
                    stats,
                    more,
                } => self.send(Job::Search {
                    generation,
                    item,
                    stats,
                    more,
                }),
                Action::Open(url) => {
                    if let Err(error) = self.platform.open_url(&url) {
                        tracing::warn!(%error, "cannot open the trade site");
                    }
                    self.hide();
                }
                Action::SignIn => {
                    // The panel holds the keyboard, which the login needs.
                    self.hide();
                    self.sign_in();
                }
                Action::Close => self.hide(),
            }
        }
    }

    fn show(&mut self, view: View) {
        let message = matches!(view, View::Message(_));
        self.view = Some(view);
        let Some((game, cursor)) = self.place else {
            return;
        };
        let (left, top) = placement::panel_origin(game, cursor, PANEL_WIDTH);
        let height = if message {
            placement::MESSAGE_HEIGHT
        } else {
            placement::panel_height(game)
        };
        let id = self.panel;
        let shown = self.drawing(|overlay, ui| {
            if overlay.is_visible(id) {
                overlay.resize(id, PANEL_WIDTH, height);
                overlay.redraw(id, ui);
                Ok(())
            } else {
                overlay.show(id, left, top, PANEL_WIDTH, height, ui)
            }
        });
        match shown {
            Ok(()) => {
                if let Some(requested) = self.requested.take() {
                    tracing::info!(since_request = ?requested.elapsed(), "shown");
                }
            }
            Err(error) => {
                tracing::warn!(%error, "panel not shown");
                self.hide();
            }
        }
    }

    /// Runs `run` with what draws the panels, then does what the user asked for in the price check.
    fn drawing<R>(&mut self, run: impl FnOnce(&mut Overlay, DrawPanel) -> R) -> R {
        let mut actions = Vec::new();
        let (view, marks, panel) = (&mut self.view, &self.marks, self.panel);
        let now = SystemTime::now();
        let result = run(self.overlay, &mut |id, ui| {
            if id == panel {
                actions.extend(draw(ui, view, now));
            } else {
                og_ui::stash_marks(ui, marks);
            }
        });
        self.act(actions);
        result
    }

    fn hide(&mut self) {
        self.overlay.hide(self.panel);
        self.view = None;
        self.send(Job::Cancel);
    }

    fn send(&self, job: Job) {
        if self.jobs.send(job).is_err() {
            tracing::error!("the worker stopped");
        }
    }
}

fn draw(ui: &mut og_ui::egui::Ui, view: &mut Option<View>, now: SystemTime) -> Vec<Action> {
    match view {
        Some(View::Check(panel)) => og_ui::price_check(ui, panel, now),
        Some(View::Message(text)) => og_ui::message(ui, text),
        None => Vec::new(),
    }
}

/// The panel's status for a search's outcome.
fn status(found: Result<Box<Found>, CheckError>) -> Status {
    match found {
        Ok(found) => Status::Done(match *found {
            Found::Search {
                outcome, estimate, ..
            } => Results::Listings {
                query_id: outcome.query_id,
                total: outcome.total,
                left: outcome.rest.len(),
                rows: outcome.rows,
                estimate,
            },
            Found::Exchange { outcome, .. } => Results::Offers(outcome),
        }),
        Err(CheckError::Trade(TradeError::RateLimited { until, .. })) => {
            Status::RateLimited { until }
        }
        Err(CheckError::Trade(TradeError::SignInNeeded)) => Status::SignIn,
        Err(error) => Status::Failed(error.to_string()),
    }
}

/// Finds the game window and the cursor, then copies the item under the cursor.
fn copy(platform: &impl Platform) -> Result<ItemCopy, PlatformError> {
    let Some(game) = platform.focused_game_window()? else {
        return Ok(ItemCopy::NotFocused);
    };
    Ok(ItemCopy::Item {
        game,
        cursor: platform.cursor_position()?,
        text: platform.copy_item_text(),
    })
}
