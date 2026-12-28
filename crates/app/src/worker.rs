//! The daemon's worker thread: runs price checks and searches with the `Pricer`, off the UI thread.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use og_core::filters::{ItemFilters, StatFilter};
use og_core::prices::Rates;
use og_core::trade::client::TradeError;
use og_core::trade::transport::HttpTransport;
use og_ui::StashMarks;
use tokio::sync::mpsc;
use tokio::task::{AbortHandle, LocalSet};

use crate::config::{self, Config};
use crate::history::History;
use crate::pricer::{CheckError, Checked, Dirs, Found, Pricer, is_private, load_prices};
use crate::stash::Stash;

/// The price file is downloaded again when this old (Kalandra).
const PRICES_MAX_AGE: Duration = Duration::from_secs(31 * 60);
/// At most one download of the price file this often.
const PRICES_RETRY: Duration = Duration::from_secs(4 * 60);

pub enum Job {
    /// Parse copied item text.
    Check { text: String },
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
}

pub enum Update {
    Checked {
        checked: Result<Box<Checked>, String>,
        rates: Option<Rates>,
        league: String,
    },
    Found {
        generation: u64,
        found: Result<Box<Found>, CheckError>,
    },
    Stash(StashMarks),
}

/// Starts the worker; `send` gets its updates (and wakes the UI).
pub fn spawn(
    config: Config,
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
        LocalSet::new().block_on(&runtime, run(config, Rc::new(history), rx, Rc::new(send)));
    });
    tx
}

async fn run(
    config: Config,
    history: Rc<History>,
    mut jobs: mpsc::UnboundedReceiver<Job>,
    send: Rc<impl Fn(Update) + 'static>,
) {
    let mut pricer: Option<Rc<Pricer<HttpTransport>>> = None;
    let mut text = String::new();
    let mut search: Option<AbortHandle> = None;
    let prices_tried: Rc<Cell<Option<Instant>>> = Rc::default();
    let mut stash: Option<Rc<Stash<HttpTransport>>> = None;
    let mut focused = false;
    while let Some(job) = jobs.recv().await {
        match job {
            Job::Check { text: copied } => {
                text = copied;
                if let Some(stash) = &stash {
                    stash.set_paused(true);
                }
                if pricer.is_none() {
                    match start(&config).await {
                        Ok(started) => pricer = Some(Rc::new(started)),
                        Err(error) => {
                            let error = error.to_string();
                            history.checked(&text, &config.league, None, Err(&error));
                            send(Update::Checked {
                                checked: Err(error),
                                rates: None,
                                league: config.league.clone(),
                            });
                            continue;
                        }
                    }
                }
                let pricer = pricer.as_ref().expect("started above");
                refresh_prices(&config, pricer, &prices_tried);
                let checked = pricer.check(&text).map(Box::new).map_err(|e| e.to_string());
                let rates = pricer.orb_rates();
                let logged = checked.as_deref().map_err(String::as_str);
                history.checked(&text, pricer.league(), rates, logged);
                send(Update::Checked {
                    checked,
                    rates,
                    league: pricer.league().to_owned(),
                });
            }
            Job::Search {
                generation,
                item,
                stats,
                more,
            } => {
                if let Some(running) = search.take() {
                    running.abort();
                }
                let Some(pricer) = pricer.clone() else {
                    continue;
                };
                let send = Rc::clone(&send);
                let history = Rc::clone(&history);
                let text = text.clone();
                let task = tokio::task::spawn_local(async move {
                    let found = if more {
                        pricer.more(&text, &item, &stats).await
                    } else {
                        pricer.search(&text, &item, &stats).await
                    };
                    history.searched(&item, &stats, found.as_ref());
                    send(Update::Found {
                        generation,
                        found: found.map(Box::new),
                    });
                });
                search = Some(task.abort_handle());
            }
            Job::GameFocus(now) => {
                focused = now;
                match &stash {
                    Some(stash) => stash.set_focused(focused),
                    None if focused => {
                        stash = start_stash(&config, &mut pricer, &prices_tried, &send).await;
                    }
                    None => {}
                }
            }
            Job::GameRunning(running) => {
                if stash.is_none() && !running && config.stash.is_some() {
                    stash = start_stash(&config, &mut pricer, &prices_tried, &send).await;
                }
                if let Some(stash) = &stash {
                    stash.set_focused(focused);
                    stash.set_running(running);
                }
            }
            Job::Stash => {
                if stash.is_none() {
                    stash = start_stash(&config, &mut pricer, &prices_tried, &send).await;
                }
                if let Some(stash) = &stash {
                    stash.set_focused(focused);
                    stash.ask();
                }
            }
            Job::Cancel => {
                if let Some(stash) = &stash {
                    stash.set_paused(false);
                }
                if let Some(running) = search.take()
                    && !running.is_finished()
                {
                    running.abort();
                    // Its requests still count.
                    if let Some(pricer) = &pricer {
                        pricer.save_limits();
                    }
                }
            }
        }
    }
}

/// Starts pricing the configured stash tab, with a pricer if there is none yet.
async fn start_stash(
    config: &Config,
    pricer: &mut Option<Rc<Pricer<HttpTransport>>>,
    prices_tried: &Rc<Cell<Option<Instant>>>,
    send: &Rc<impl Fn(Update) + 'static>,
) -> Option<Rc<Stash<HttpTransport>>> {
    let say = |status: String| {
        send(Update::Stash(StashMarks {
            status,
            ..StashMarks::default()
        }));
    };
    let Some(settings) = config.stash.clone() else {
        say("No [stash] in the config".to_owned());
        return None;
    };
    if pricer.is_none() {
        match start(config).await {
            Ok(started) => *pricer = Some(Rc::new(started)),
            Err(error) => {
                tracing::warn!(%error, "cannot price the stash");
                say(error.to_string());
                return None;
            }
        }
    }
    let pricer = Rc::clone(pricer.as_ref()?);
    let stash = config::state_dir().and_then(|dir| Stash::new(Rc::clone(&pricer), settings, dir));
    let stash = match stash {
        Ok(stash) => Rc::new(stash),
        Err(error) => {
            say(error.to_string());
            return None;
        }
    };
    stash.set_focused(true);
    let task = Rc::clone(&stash);
    let send = Rc::clone(send);
    let config = config.clone();
    let prices_tried = Rc::clone(prices_tried);
    tokio::task::spawn_local(async move {
        task.run(|marks| {
            refresh_prices(&config, &pricer, &prices_tried);
            send(Update::Stash(marks));
        })
        .await;
    });
    Some(stash)
}

async fn start(config: &Config) -> Result<Pricer<HttpTransport>, CheckError> {
    let transport = HttpTransport::new().map_err(TradeError::from)?;
    let prices = load_prices(config).await?;
    Pricer::new(transport, config, prices, &Dirs::from_xdg()?).await
}

/// Downloads the price file in the background when it is 31 minutes old, at most once every 4 minutes.
fn refresh_prices(
    config: &Config,
    pricer: &Rc<Pricer<HttpTransport>>,
    tried: &Cell<Option<Instant>>,
) {
    if tried.get().is_none() {
        // Loaded at the start.
        tried.set(Some(Instant::now()));
    }
    let now = SystemTime::now();
    let stale = pricer
        .price_age(now)
        .is_none_or(|age| age >= PRICES_MAX_AGE);
    let waited = tried.get().is_none_or(|at| at.elapsed() >= PRICES_RETRY);
    let Ok(Some(service)) = config.price_service() else {
        return;
    };
    if !stale || !waited || is_private(&config.league) {
        return;
    }
    tried.set(Some(Instant::now()));
    let pricer = Rc::clone(pricer);
    let league = config.league.clone();
    tokio::task::spawn_local(async move {
        let Ok(transport) = HttpTransport::new() else {
            return;
        };
        let Ok(dir) = config::cache_dir() else {
            return;
        };
        let dir = dir.join("prices");
        if let Some(loaded) =
            crate::prices::load(&transport, &service, &league, &dir, SystemTime::now()).await
        {
            pricer.set_prices(loaded);
        }
    });
}
