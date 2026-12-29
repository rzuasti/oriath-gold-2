// Ported from Kalandra renderer/src/web/background/Prices.ts (the refresh rule) @ 32381f70 (AGPL-3.0).
//! The league's price file: kept on disk, downloaded again from the price service when 31 minutes old.

use std::path::Path;
use std::time::{Duration, SystemTime};

use og_core::prices::{self, PriceFile};
use og_core::trade::transport::Transport;
use url::Url;

/// The service writes hourly: at most one stale half hour.
const MAX_AGE: Duration = Duration::from_secs(31 * 60);

/// A price file and when it was downloaded.
pub struct Loaded {
    pub file: PriceFile,
    pub downloaded: SystemTime,
}

impl Loaded {
    pub fn age(&self, now: SystemTime) -> Duration {
        now.duration_since(self.downloaded).unwrap_or_default()
    }

    /// Whether to download it again. A file dated in the future (a clock set back) counts as stale.
    pub fn is_stale(&self, now: SystemTime) -> bool {
        !now.duration_since(self.downloaded)
            .is_ok_and(|age| age < MAX_AGE)
    }
}

/// The price file of `league` from the cache in `dir`, downloaded from `service` when missing or 31 minutes old.
/// A failed download keeps the cached copy, whatever its age; a bad file never replaces it. `None` without either.
pub async fn load<T: Transport>(
    transport: &T,
    service: &Url,
    league: &str,
    dir: &Path,
    now: SystemTime,
) -> Option<Loaded> {
    let name = match prices::league_file_name(league) {
        Ok(name) => name,
        Err(error) => {
            tracing::warn!(%error, "no price file");
            return None;
        }
    };
    let path = dir.join(name);
    let cached = cached(&path);
    if cached.as_ref().is_some_and(|loaded| !loaded.is_stale(now)) {
        return cached;
    }
    let downloaded = prices::download(transport, service, league)
        .await
        .and_then(|body| Ok((PriceFile::parse(&body)?, body)));
    match downloaded {
        Ok((file, body)) => {
            if let Err(error) = og_core::files::write_atomic(&path, &body) {
                tracing::warn!(%error, "cannot cache the price file");
            }
            Some(Loaded {
                file,
                downloaded: now,
            })
        }
        Err(error) => {
            tracing::warn!(%error, league, "price file download failed");
            cached
        }
    }
}

fn cached(path: &Path) -> Option<Loaded> {
    let body = std::fs::read(path).ok()?;
    let downloaded = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    match PriceFile::parse(&body) {
        Ok(file) => Some(Loaded { file, downloaded }),
        Err(error) => {
            tracing::warn!(%error, "cached price file unreadable");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use og_core::trade::transport::{Request, Response, TransportError};

    use super::*;

    const PRICE_FILE: &str = include_str!("../../prices/tests/fixtures/price_file.json");

    /// Answers every request with one response and counts them.
    struct Fixed {
        status: u16,
        body: &'static str,
        sent: Mutex<u32>,
    }

    impl Fixed {
        fn new(status: u16, body: &'static str) -> Self {
            Self {
                status,
                body,
                sent: Mutex::new(0),
            }
        }

        fn sent(&self) -> u32 {
            *self.sent.lock().unwrap()
        }
    }

    impl Transport for Fixed {
        async fn send(&self, _: Request, _: usize) -> Result<Response, TransportError> {
            *self.sent.lock().unwrap() += 1;
            Ok(Response {
                status: self.status,
                headers: Vec::new(),
                body: self.body.as_bytes().to_vec(),
            })
        }
    }

    fn service() -> Url {
        Url::parse("https://prices.example/prices/").unwrap()
    }

    fn exalted(loaded: &Loaded) -> Option<f64> {
        loaded.file.rate("exalted")
    }

    #[tokio::test]
    async fn downloads_and_caches_the_file_then_reads_the_cache_while_fresh() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let now = SystemTime::now();
        let transport = Fixed::new(200, PRICE_FILE);
        let loaded = load(&transport, &service(), "Standard", dir, now)
            .await
            .unwrap();
        assert_eq!(exalted(&loaded), Some(541.6));
        assert!(dir.join("standard.json").exists());
        let later = SystemTime::now() + Duration::from_secs(60);
        let again = load(&transport, &service(), "Standard", dir, later)
            .await
            .unwrap();
        assert_eq!(exalted(&again), Some(541.6));
        assert_eq!(transport.sent(), 1);
    }

    #[tokio::test]
    async fn a_stale_file_is_downloaded_again_and_kept_when_that_fails() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("standard.json"), PRICE_FILE).unwrap();
        let later = SystemTime::now() + Duration::from_secs(2 * 3600);
        let failing = Fixed::new(503, "");
        let loaded = load(&failing, &service(), "Standard", dir, later)
            .await
            .unwrap();
        assert_eq!(failing.sent(), 1);
        assert_eq!(exalted(&loaded), Some(541.6));
        assert!(loaded.age(later) >= Duration::from_secs(3600));
    }

    #[tokio::test]
    async fn a_bad_file_does_not_replace_the_cached_one() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("standard.json"), PRICE_FILE).unwrap();
        let later = SystemTime::now() + Duration::from_secs(2 * 3600);
        let bad = Fixed::new(200, "{\"core\":1}");
        let loaded = load(&bad, &service(), "Standard", dir, later)
            .await
            .unwrap();
        assert_eq!(exalted(&loaded), Some(541.6));
        assert_eq!(
            std::fs::read_to_string(dir.join("standard.json")).unwrap(),
            PRICE_FILE
        );
    }

    #[tokio::test]
    async fn a_cached_file_serves_its_own_league_only() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("standard.json"), PRICE_FILE).unwrap();
        let failing = Fixed::new(404, "");
        let other = load(&failing, &service(), "Hardcore", dir, SystemTime::now()).await;
        assert!(other.is_none());
    }

    #[tokio::test]
    async fn a_file_dated_in_the_future_is_downloaded_again() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("standard.json"), PRICE_FILE).unwrap();
        let earlier = SystemTime::now() - Duration::from_secs(3600);
        let transport = Fixed::new(200, PRICE_FILE);
        load(&transport, &service(), "Standard", dir, earlier)
            .await
            .unwrap();
        assert_eq!(transport.sent(), 1);
    }

    #[tokio::test]
    async fn no_file_and_no_service_answer_gives_none() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let failing = Fixed::new(404, "");
        assert!(
            load(&failing, &service(), "Standard", dir, SystemTime::now())
                .await
                .is_none()
        );
    }
}
