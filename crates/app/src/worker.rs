//! The daemon's worker thread: runs price checks and searches with the `Pricer`, off the UI thread.

use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use og_core::filters::{ItemFilters, StatFilter};
use og_core::prices::Rates;
use og_core::trade::client::TradeError;
use og_core::trade::transport::HttpTransport;
use tokio::sync::mpsc;
use tokio::task::{AbortHandle, LocalSet};

use crate::config::{self, Config};
use crate::history::History;
use crate::pricer::{CheckError, Checked, Dirs, Found, Pricer, is_private, load_prices};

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
    /// Drop the running search.
    Cancel,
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
    let mut prices_tried: Option<Instant> = None;
    while let Some(job) = jobs.recv().await {
        match job {
            Job::Check { text: copied } => {
                text = copied;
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
                if prices_tried.is_none() {
                    // Loaded at the start.
                    prices_tried = Some(Instant::now());
                }
                refresh_prices(&config, pricer, &mut prices_tried);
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
            Job::Cancel => {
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

async fn start(config: &Config) -> Result<Pricer<HttpTransport>, CheckError> {
    let transport = HttpTransport::new().map_err(TradeError::from)?;
    let prices = load_prices(config).await?;
    Pricer::new(transport, config, prices, &Dirs::from_xdg()?).await
}

/// Downloads the price file in the background when it is 31 minutes old, at most once every 4 minutes.
fn refresh_prices(
    config: &Config,
    pricer: &Rc<Pricer<HttpTransport>>,
    tried: &mut Option<Instant>,
) {
    let now = SystemTime::now();
    let stale = pricer
        .price_age(now)
        .is_none_or(|age| age >= PRICES_MAX_AGE);
    let waited = tried.is_none_or(|at| at.elapsed() >= PRICES_RETRY);
    let Ok(Some(service)) = config.price_service() else {
        return;
    };
    if !stale || !waited || is_private(&config.league) {
        return;
    }
    *tried = Some(Instant::now());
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
