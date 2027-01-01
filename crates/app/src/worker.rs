//! The daemon's worker thread: price checks, searches, the stash job and the price file's refresh, off the UI thread.

use std::cell::Cell;
use std::future::Future;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use og_core::filters::{ItemFilters, StatFilter};
use og_core::prices::Rates;
use og_core::trade::transport::{HttpTransport, Transport};
use og_ui::StashMarks;
use tokio::sync::mpsc;
use tokio::task::{AbortHandle, LocalSet};
use tokio::time::Instant;

use crate::config::Config;
use crate::dirs::Dirs;
use crate::history::History;
use crate::pricer::{CheckError, Checked, Found, Mode, Pricer, load_prices};
use crate::prices::Loaded;
use crate::stash::Stash;

/// At most one download of the price file this often.
const PRICES_RETRY: Duration = Duration::from_secs(4 * 60);

pub enum Job {
    /// Parse copied item text; the check before it is over.
    Check { id: u64, text: String },
    /// Search the last checked item with these filters; replaces a running search.
    Search {
        generation: u64,
        item: Box<ItemFilters>,
        stats: Vec<StatFilter>,
        /// With the next page of listings.
        more: bool,
    },
    /// The panel closed: drop the running search.
    Cancel,
    /// The game got or lost focus.
    GameFocus(bool),
    /// The game's window opened or closed.
    GameRunning(bool),
    /// The user looks at the stash tab.
    Stash,
    /// The user signed in to the trade site.
    SignedIn,
}

pub enum Update {
    Checked {
        /// The check's id, as its job gave it.
        id: u64,
        checked: Result<Box<Checked>, String>,
        rates: Option<Rates>,
        league: String,
    },
    Found {
        /// The check the search belongs to.
        check: u64,
        generation: u64,
        found: Result<Box<Found>, CheckError>,
    },
    Stash(StashMarks),
}

/// Where the worker gets its pricer and its price file: the network in the daemon, fixtures in tests.
trait Source: 'static {
    type Transport: Transport + 'static;

    fn pricer(&self) -> impl Future<Output = Result<Pricer<Self::Transport>, CheckError>>;

    /// The league's price file, downloaded again when it is stale.
    fn prices(&self) -> impl Future<Output = Option<Loaded>>;
}

struct Live {
    config: Config,
    dirs: Dirs,
}

impl Source for Live {
    type Transport = HttpTransport;

    async fn pricer(&self) -> Result<Pricer<HttpTransport>, CheckError> {
        Pricer::from_config(&self.config, &self.dirs).await
    }

    async fn prices(&self) -> Option<Loaded> {
        load_prices(&self.config, &self.dirs).await.ok().flatten()
    }
}

/// Starts the worker; `send` gets its updates (and wakes the UI).
pub fn spawn(
    config: Config,
    dirs: Dirs,
    history: History,
    send: impl Fn(Update) + Send + 'static,
) -> mpsc::UnboundedSender<Job> {
    let (tx, rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                tracing::error!(%error, "no worker runtime");
                return;
            }
        };
        let state = dirs.state.clone();
        let source = Live {
            config: config.clone(),
            dirs,
        };
        let worker = Worker::new(config, state, history, source, send);
        LocalSet::new().block_on(&runtime, worker.run(rx));
    });
    tx
}

struct Worker<S: Source, U> {
    config: Config,
    /// Where the stash prices are kept.
    state: PathBuf,
    history: Rc<History>,
    source: Rc<S>,
    send: Rc<U>,
    /// Made by the first job that needs it.
    pricer: Option<Rc<Pricer<S::Transport>>>,
    /// The last check and its item text.
    check: u64,
    text: String,
    search: Option<AbortHandle>,
    /// When the price file was last asked for.
    prices_tried: Rc<Cell<Option<Instant>>>,
    stash: Option<Rc<Stash<S::Transport>>>,
    focused: bool,
}

impl<S: Source, U: Fn(Update) + 'static> Worker<S, U> {
    fn new(config: Config, state: PathBuf, history: History, source: S, send: U) -> Self {
        Self {
            config,
            state,
            history: Rc::new(history),
            source: Rc::new(source),
            send: Rc::new(send),
            pricer: None,
            check: 0,
            text: String::new(),
            search: None,
            prices_tried: Rc::default(),
            stash: None,
            focused: false,
        }
    }

    async fn run(mut self, mut jobs: mpsc::UnboundedReceiver<Job>) {
        while let Some(job) = jobs.recv().await {
            self.handle(job).await;
        }
    }

    async fn handle(&mut self, job: Job) {
        match job {
            Job::Check { id, text } => self.check(id, text).await,
            Job::Search {
                generation,
                item,
                stats,
                more,
            } => self.search(generation, item, stats, more),
            Job::Cancel => {
                if let Some(stash) = &self.stash {
                    stash.set_paused(false);
                }
                self.drop_search();
            }
            Job::GameFocus(focused) => {
                self.focused = focused;
                match &self.stash {
                    Some(stash) => stash.set_focused(focused),
                    None if focused && self.config.stash.is_some() => {
                        self.ensure_stash().await;
                    }
                    None => {}
                }
            }
            Job::GameRunning(running) => {
                // The tab is read once more after the game closes, even if it was never focused.
                let wanted = !running && self.config.stash.is_some();
                if (self.stash.is_some() || wanted)
                    && let Some(stash) = self.ensure_stash().await
                {
                    stash.set_running(running);
                }
            }
            Job::Stash => {
                if let Some(stash) = self.ensure_stash().await {
                    stash.ask();
                }
            }
            Job::SignedIn => {
                if let Some(stash) = self.ensure_stash().await {
                    stash.signed_in();
                }
            }
        }
    }

    async fn check(&mut self, id: u64, text: String) {
        // The search of the check before would only waste requests, and its text is gone.
        self.drop_search();
        self.check = id;
        self.text = text;
        if let Some(stash) = &self.stash {
            stash.set_paused(true);
        }
        let pricer = match self.ensure_pricer().await {
            Ok(pricer) => pricer,
            Err(error) => {
                let error = error.to_string();
                let league = self.config.league.clone();
                self.history.checked(&self.text, &league, None, Err(&error));
                (self.send)(Update::Checked {
                    id,
                    checked: Err(error),
                    rates: None,
                    league,
                });
                return;
            }
        };
        refresh_prices(&self.source, &pricer, &self.prices_tried);
        let checked = pricer
            .check(&self.text)
            .map(Box::new)
            .map_err(|e| e.to_string());
        let rates = pricer.orb_rates();
        let logged = checked.as_deref().map_err(String::as_str);
        self.history
            .checked(&self.text, pricer.league(), rates, logged);
        (self.send)(Update::Checked {
            id,
            checked,
            rates,
            league: pricer.league().to_owned(),
        });
    }

    fn search(
        &mut self,
        generation: u64,
        item: Box<ItemFilters>,
        stats: Vec<StatFilter>,
        more: bool,
    ) {
        self.drop_search();
        let Some(pricer) = self.pricer.clone() else {
            return;
        };
        let send = Rc::clone(&self.send);
        let history = Rc::clone(&self.history);
        let (check, text) = (self.check, self.text.clone());
        let task = tokio::task::spawn_local(async move {
            let mode = if more { Mode::More } else { Mode::Now };
            let found = pricer.search(&text, &item, &stats, mode).await;
            history.searched(&item, &stats, found.as_ref());
            send(Update::Found {
                check,
                generation,
                found: found.map(Box::new),
            });
        });
        self.search = Some(task.abort_handle());
    }

    /// Stops the running search, if any. Its requests still count.
    fn drop_search(&mut self) {
        if let Some(running) = self.search.take()
            && !running.is_finished()
        {
            running.abort();
            if let Some(pricer) = &self.pricer {
                pricer.save_limits();
            }
        }
    }

    async fn ensure_pricer(&mut self) -> Result<Rc<Pricer<S::Transport>>, CheckError> {
        if let Some(pricer) = &self.pricer {
            return Ok(Rc::clone(pricer));
        }
        let pricer = Rc::new(self.source.pricer().await?);
        // The price file came with it.
        self.prices_tried.set(Some(Instant::now()));
        self.pricer = Some(Rc::clone(&pricer));
        Ok(pricer)
    }

    /// The job that prices the configured stash tab, started when there is none yet; the marks say why not.
    async fn ensure_stash(&mut self) -> Option<Rc<Stash<S::Transport>>> {
        if let Some(stash) = &self.stash {
            stash.set_focused(self.focused);
            return Some(Rc::clone(stash));
        }
        let say = |status: String| {
            (self.send)(Update::Stash(StashMarks {
                status,
                ..StashMarks::default()
            }));
        };
        let Some(settings) = self.config.stash.clone() else {
            say("No [stash] in the config".to_owned());
            return None;
        };
        let pricer = match self.ensure_pricer().await {
            Ok(pricer) => pricer,
            Err(error) => {
                tracing::warn!(%error, "cannot price the stash");
                (self.send)(Update::Stash(StashMarks {
                    status: error.to_string(),
                    ..StashMarks::default()
                }));
                return None;
            }
        };
        let stash = Rc::new(Stash::new(Rc::clone(&pricer), settings, self.state.clone()));
        stash.set_focused(self.focused);
        let task = Rc::clone(&stash);
        let send = Rc::clone(&self.send);
        let source = Rc::clone(&self.source);
        let prices_tried = Rc::clone(&self.prices_tried);
        tokio::task::spawn_local(async move {
            task.run(|marks| {
                refresh_prices(&source, &pricer, &prices_tried);
                send(Update::Stash(marks));
            })
            .await;
        });
        self.stash = Some(Rc::clone(&stash));
        Some(stash)
    }
}

/// Downloads the price file in the background when it is stale, at most once every 4 minutes.
fn refresh_prices<S: Source>(
    source: &Rc<S>,
    pricer: &Rc<Pricer<S::Transport>>,
    tried: &Cell<Option<Instant>>,
) {
    let waited = tried.get().is_none_or(|at| at.elapsed() >= PRICES_RETRY);
    if !waited || !pricer.prices_stale(SystemTime::now()) {
        return;
    }
    tried.set(Some(Instant::now()));
    let (source, pricer) = (Rc::clone(source), Rc::clone(pricer));
    tokio::task::spawn_local(async move {
        if let Some(loaded) = source.prices().await {
            pricer.set_prices(loaded);
        }
    });
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::Arc;

    use og_core::trade::client::TradeError;
    use og_core::trade::transport::{Request, Response, TransportError};

    use super::*;
    use crate::test_support::{Recorded, TempDirs, config, dirs, game};

    /// The recorded trade site, answering after a moment.
    struct Slow(Recorded);

    impl Transport for Slow {
        async fn send(&self, request: Request, limit: usize) -> Result<Response, TransportError> {
            tokio::time::sleep(Duration::from_secs(1)).await;
            self.0.send(request, limit).await
        }
    }

    struct Fixtures {
        site: Arc<Slow>,
        dirs: TempDirs,
        /// The pricer cannot start.
        broken: bool,
    }

    impl Source for Fixtures {
        type Transport = Arc<Slow>;

        async fn pricer(&self) -> Result<Pricer<Arc<Slow>>, CheckError> {
            if self.broken {
                return Err(TradeError::LeagueNotListed("Gone".into()).into());
            }
            Pricer::new(Arc::clone(&self.site), &config(true), None, &self.dirs).await
        }

        async fn prices(&self) -> Option<Loaded> {
            None
        }
    }

    type Updates = Rc<RefCell<Vec<Update>>>;

    fn worker(broken: bool) -> (Worker<Fixtures, impl Fn(Update)>, Arc<Slow>, Updates) {
        let site = Arc::new(Slow(Recorded::new(&[
            ("data/leagues", &["leagues"]),
            ("/search/", &["search-rare-helmet-filters"]),
            ("/fetch/", &["fetch-rare-helmet-1"]),
        ])));
        let dirs = dirs();
        let state = dirs.state.clone();
        let history = History::new(state.join("log"));
        let source = Fixtures {
            site: Arc::clone(&site),
            dirs,
            broken,
        };
        let updates = Updates::default();
        let sent = Rc::clone(&updates);
        let send = move |update| sent.borrow_mut().push(update);
        let worker = Worker::new(config(true), state, history, source, send);
        (worker, site, updates)
    }

    /// The search the panel would send for the last check.
    fn search_of(updates: &Updates) -> Job {
        let updates = updates.borrow();
        let checked = updates.iter().rev().find_map(|update| match update {
            Update::Checked { checked, .. } => checked.as_ref().ok(),
            _ => None,
        });
        let preset = checked.expect("an item checked").presets.active();
        Job::Search {
            generation: 1,
            item: Box::new(preset.item.clone()),
            stats: preset.stats.clone(),
            more: false,
        }
    }

    fn found(updates: &Updates) -> Vec<u64> {
        let updates = updates.borrow();
        let checks = updates.iter().filter_map(|update| match update {
            Update::Found { check, found, .. } => Some((*check, found.is_ok())),
            _ => None,
        });
        checks
            .map(|(check, ok)| if ok { check } else { 0 })
            .collect()
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_check_ends_the_search_of_the_one_before() {
        let run = async {
            let (mut worker, site, updates) = worker(false);
            let check = |id, name| Job::Check {
                id,
                text: game(name),
            };
            worker.handle(check(1, "unique")).await;
            worker.handle(search_of(&updates)).await;
            // The search is on its way when the next item is checked.
            tokio::time::sleep(Duration::from_millis(500)).await;
            worker.handle(check(2, "rare")).await;
            tokio::time::sleep(Duration::from_secs(60)).await;
            assert!(found(&updates).is_empty());
            assert_eq!(site.0.count("/search/"), 0);
            let checked = updates.borrow().iter().fold(Vec::new(), |mut ids, update| {
                if let Update::Checked { id, .. } = update {
                    ids.push(*id);
                }
                ids
            });
            assert_eq!(checked, [1, 2]);

            // A search belongs to the last check.
            worker.handle(search_of(&updates)).await;
            tokio::time::sleep(Duration::from_secs(60)).await;
            assert_eq!(found(&updates), [2]);
            // The panel closed: nothing more comes of a search under way.
            worker.handle(search_of(&updates)).await;
            worker.handle(Job::Cancel).await;
            tokio::time::sleep(Duration::from_secs(60)).await;
            assert_eq!(found(&updates), [2]);
        };
        LocalSet::new().run_until(run).await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_pricer_that_cannot_start_is_the_checks_answer() {
        let run = async {
            let (mut worker, _, updates) = worker(true);
            let text = game("rare");
            worker.handle(Job::Check { id: 7, text }).await;
            let updates = updates.borrow();
            let [
                Update::Checked {
                    id: 7,
                    checked: Err(error),
                    ..
                },
            ] = &updates[..]
            else {
                panic!("not one failed check");
            };
            assert!(error.contains("Gone"), "{error}");
        };
        LocalSet::new().run_until(run).await;
    }

    #[tokio::test(start_paused = true)]
    async fn without_a_stash_tab_only_the_key_says_so() {
        let run = async {
            let (mut worker, site, updates) = worker(false);
            for job in [Job::GameFocus(true), Job::GameRunning(false)] {
                worker.handle(job).await;
            }
            assert!(updates.borrow().is_empty());
            worker.handle(Job::Stash).await;
            let updates = updates.borrow();
            let [Update::Stash(marks)] = &updates[..] else {
                panic!("no stash update");
            };
            assert_eq!(marks.status, "No [stash] in the config");
            assert!(site.0.sent.lock().unwrap().is_empty());
        };
        LocalSet::new().run_until(run).await;
    }
}
