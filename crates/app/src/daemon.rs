//! The daemon: the overlay and the panel on the main thread, requests from the socket, item copies on short-lived
//! threads, price checks and searches on the worker thread.

use std::sync::{Arc, mpsc};
use std::time::{Instant, SystemTime};

use og_core::trade::client::TradeError;
use og_platform::hyprland::{Hyprland, Overlay, OverlayWake};
use og_platform::{Platform, PlatformError, Rect};
use og_ui::{Action, Header, Panel, Results, StashMarks, Status};

use crate::config::{self, Config, ConfigError};
use crate::history::History;
use crate::placement::{self, PANEL_WIDTH};
use crate::pricer::{CheckError, Found};
use crate::socket::{self, Request, SocketError};
use crate::worker::{self, Job, Update};

enum Event {
    Overlay(OverlayWake),
    Marks(OverlayWake),
    Request(Request, Instant),
    Copied(Result<ItemCopy, PlatformError>),
    GameFocus(bool),
    GameRunning(bool),
    Worker(Update),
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
    if let Some(stash) = &config.stash {
        stash.trash_below()?;
    }
    let in_folder = config.stash.as_ref().is_some_and(|stash| stash.folder);
    let history = History::new(config::state_dir()?);
    let (tx, rx) = mpsc::channel();
    let wake_tx = tx.clone();
    let mut overlay = Overlay::new(move |wake| {
        let _ = wake_tx.send(Event::Overlay(wake));
    })?;
    let marks_tx = tx.clone();
    let mut marks_overlay = Overlay::click_through(move |wake| {
        let _ = marks_tx.send(Event::Marks(wake));
    })?;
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
    let jobs = worker::spawn(config, history, move |update| {
        let _ = worker_tx.send(Event::Worker(update));
    });
    if let Ok(Some(_)) = platform.focused_game_window() {
        let _ = jobs.send(Job::GameFocus(true));
    }
    tracing::info!("daemon ready");

    let mut daemon = Daemon {
        overlay: &mut overlay,
        marks_overlay: &mut marks_overlay,
        marks: StashMarks::default(),
        in_folder,
        platform: &platform,
        jobs: &jobs,
        view: None,
        place: None,
        copying: false,
        requested: None,
    };
    loop {
        // A countdown on the panel asks for a frame later; nothing else wakes the loop on a timer.
        let event = match daemon.overlay.repaint_after() {
            Some(after) => match rx.recv_timeout(after) {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    daemon.redraw();
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
            None => match rx.recv() {
                Ok(event) => event,
                Err(_) => break,
            },
        };
        daemon.handle(event, &tx);
    }
    Ok(())
}

struct Daemon<'a> {
    overlay: &'a mut Overlay,
    /// The prices over the stash tab: only drawn, the game keeps every key and click.
    marks_overlay: &'a mut Overlay,
    marks: StashMarks,
    /// The stash tab is in a folder.
    in_folder: bool,
    platform: &'a Arc<Hyprland>,
    jobs: &'a tokio::sync::mpsc::UnboundedSender<Job>,
    view: Option<View>,
    /// Where the next panel goes: the game window and the cursor at the copy.
    place: Option<(Rect, (i32, i32))>,
    copying: bool,
    /// When the key was pressed, for the log.
    requested: Option<Instant>,
}

impl Daemon<'_> {
    fn handle(&mut self, event: Event, tx: &mpsc::Sender<Event>) {
        match event {
            Event::Request(Request::Check, received) => {
                if self.overlay.is_visible() {
                    self.hide();
                } else if !self.copying {
                    self.copying = true;
                    self.requested = Some(received);
                    let platform = Arc::clone(self.platform);
                    let tx = tx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(Event::Copied(copy(&*platform)));
                    });
                }
            }
            Event::Request(Request::Hide, _) => {
                self.hide();
                self.marks_overlay.hide();
            }
            Event::Request(Request::Stash, _) => self.toggle_marks(),
            Event::Copied(result) => {
                self.copying = false;
                match result {
                    Ok(ItemCopy::Item { game, cursor, text }) => {
                        self.place = Some((game, cursor));
                        match text {
                            Ok(text) => self.send(Job::Check { text }),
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
            Event::GameRunning(running) => {
                tracing::info!(running, "the game's window opened or closed");
                if !running {
                    // No focus change is reported when no other window takes the focus.
                    self.handle(Event::GameFocus(false), tx);
                }
                self.send(Job::GameRunning(running));
            }
            Event::GameFocus(focused) => {
                self.send(Job::GameFocus(focused));
                if !focused {
                    self.marks_overlay.hide();
                }
                if !focused && self.overlay.is_visible() {
                    tracing::info!("the game lost focus");
                    self.hide();
                }
            }
            Event::Marks(wake) => {
                let marks = &self.marks;
                self.marks_overlay
                    .dispatch(wake, &mut |ui| og_ui::stash_marks(ui, marks));
            }
            Event::Overlay(wake) => {
                let mut actions = Vec::new();
                let view = &mut self.view;
                let now = SystemTime::now();
                self.overlay
                    .dispatch(wake, &mut |ui| actions.extend(draw(ui, view, now)));
                self.act(actions);
            }
        }
    }

    fn update(&mut self, update: Update) {
        match update {
            Update::Checked {
                checked,
                rates,
                league,
            } => match checked {
                Ok(checked) => {
                    let header = Header {
                        name: checked.item.name.clone(),
                        base: checked.item.ref_name.clone(),
                        rarity: checked.item.rarity,
                        stack: checked.item.stack,
                        reference: checked.reference.as_ref().map(|r| r.divines),
                    };
                    let mut panel = Panel::new(header, checked.presets, rates, league);
                    let search = checked.search_now.then(|| panel.search());
                    self.show(View::Check(Box::new(panel)));
                    self.act(search.into_iter().collect());
                }
                Err(error) => self.show(View::Message(error)),
            },
            Update::Found { generation, found } => {
                let Some(View::Check(panel)) = &mut self.view else {
                    return;
                };
                if panel.finish(generation, status(found)) {
                    self.redraw();
                }
            }
            Update::Stash(marks) => {
                self.marks = marks;
                if self.marks_overlay.is_visible() {
                    let marks = &self.marks;
                    self.marks_overlay
                        .redraw(&mut |ui| og_ui::stash_marks(ui, marks));
                }
            }
        }
    }

    /// Shows or hides the marks over the stash. Nothing is sent to the game or read from it but its window's place.
    fn toggle_marks(&mut self) {
        if self.marks_overlay.is_visible() {
            self.marks_overlay.hide();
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
        let marks = &self.marks;
        let shown =
            self.marks_overlay
                .show(place.x, place.y, place.width, place.height, &mut |ui| {
                    og_ui::stash_marks(ui, marks)
                });
        if let Err(error) = shown {
            tracing::warn!(%error, "stash prices not shown");
        }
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
        let mut actions = Vec::new();
        let view = &mut self.view;
        let now = SystemTime::now();
        let shown = if self.overlay.is_visible() {
            self.overlay.resize(PANEL_WIDTH, height);
            self.overlay
                .redraw(&mut |ui| actions.extend(draw(ui, view, now)));
            Ok(())
        } else {
            self.overlay
                .show(left, top, PANEL_WIDTH, height, &mut |ui| {
                    actions.extend(draw(ui, view, now))
                })
        };
        match shown {
            Ok(()) => {
                if let Some(requested) = self.requested.take() {
                    tracing::info!(since_request = ?requested.elapsed(), "shown");
                }
            }
            Err(error) => tracing::warn!(%error, "panel not shown"),
        }
        self.act(actions);
    }

    fn redraw(&mut self) {
        let mut actions = Vec::new();
        let view = &mut self.view;
        let now = SystemTime::now();
        self.overlay
            .redraw(&mut |ui| actions.extend(draw(ui, view, now)));
        self.act(actions);
    }

    fn hide(&mut self) {
        self.overlay.hide();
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
