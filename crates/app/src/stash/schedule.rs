//! When the stash tab is read: on the key, while the game is focused, and once more after it closes.

use std::cell::Cell;
use std::time::Duration;

use tokio::time::Instant;

/// The tab is read again this often while the game is focused.
pub const READ_EVERY: Duration = Duration::from_secs(30 * 60);
/// The key reads it again when the last read is this old.
pub const READ_ON_KEY: Duration = Duration::from_secs(5 * 60);
/// The tab is read a last time this long after the game closes: the trade site may list the last items late.
pub const READ_AFTER_CLOSE: Duration = Duration::from_secs(2 * 60);
/// Every listing is fetched again this often, to find the items that moved.
const READ_ALL_EVERY: Duration = Duration::from_secs(2 * 60 * 60);

/// What asks for a read, and when the tab was last read.
#[derive(Debug, Default)]
pub struct Schedule {
    focused: Cell<bool>,
    asked: Cell<bool>,
    /// When the game closed, until the last read after it.
    closed_at: Cell<Option<Instant>>,
    read_at: Cell<Option<Instant>>,
    read_all_at: Cell<Option<Instant>>,
}

/// A read under way, as it started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Read {
    /// The read after the game closed.
    last: bool,
    /// Fetches every listing, not only the new ones.
    pub all: bool,
}

impl Schedule {
    /// A schedule that knows how long ago every listing was fetched, before this start.
    pub fn new(since_read_all: Option<Duration>) -> Self {
        let schedule = Self::default();
        let read_all_at = since_read_all.and_then(|since| Instant::now().checked_sub(since));
        schedule.read_all_at.set(read_all_at);
        schedule
    }

    pub fn set_focused(&self, focused: bool) {
        self.focused.set(focused);
    }

    /// The game closed: read the tab a last time, unless it opens again before.
    pub fn set_running(&self, running: bool) {
        self.closed_at.set((!running).then(Instant::now));
    }

    /// The user looks at the tab: read it again unless that just happened.
    pub fn ask(&self) {
        self.asked.set(true);
    }

    pub fn never_read(&self) -> bool {
        self.read_at.get().is_none()
    }

    /// How long until the next read; `Duration::MAX` when nothing asks for one.
    pub fn until_due(&self) -> Duration {
        let since = |at: Option<Instant>, every: Duration| {
            at.map_or(Duration::ZERO, |at| every.saturating_sub(at.elapsed()))
        };
        let on_key = self
            .asked
            .get()
            .then(|| since(self.read_at.get(), READ_ON_KEY));
        let in_game = self
            .focused
            .get()
            .then(|| since(self.read_at.get(), READ_EVERY));
        [on_key, in_game, self.until_last_read()]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(Duration::MAX)
    }

    pub fn due(&self) -> bool {
        self.until_due().is_zero()
    }

    /// The time left until the read after the game closed, when there is one to come.
    fn until_last_read(&self) -> Option<Duration> {
        let closed_at = self.closed_at.get()?;
        Some(READ_AFTER_CLOSE.saturating_sub(closed_at.elapsed()))
    }

    /// A read starts now.
    pub fn begin(&self) -> Read {
        let since_all = self.read_all_at.get().map(|at| at.elapsed());
        Read {
            // A read under way when the game closes is not the last one.
            last: self.until_last_read().is_some_and(|left| left.is_zero()),
            all: since_all.is_none_or(|since| since >= READ_ALL_EVERY),
        }
    }

    /// The read is over, and what asked for it is answered.
    pub fn finish(&self, read: Read) {
        let now = Instant::now();
        self.read_at.set(Some(now));
        self.asked.set(false);
        if read.last {
            self.closed_at.set(None);
        }
        if read.all {
            self.read_all_at.set(Some(now));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    async fn read(schedule: &Schedule) -> Read {
        let read = schedule.begin();
        schedule.finish(read);
        read
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_read_until_something_asks() {
        let schedule = Schedule::default();
        assert_eq!(schedule.until_due(), Duration::MAX);
        assert!(schedule.never_read());
        schedule.set_focused(true);
        assert!(schedule.due());
        read(&schedule).await;
        assert!(!schedule.never_read());
        assert_eq!(schedule.until_due(), READ_EVERY);
        schedule.set_focused(false);
        assert_eq!(schedule.until_due(), Duration::MAX);
    }

    #[tokio::test(start_paused = true)]
    async fn the_key_reads_again_only_when_the_last_read_is_old() {
        let schedule = Schedule::default();
        schedule.set_focused(true);
        read(&schedule).await;
        schedule.ask();
        assert_eq!(schedule.until_due(), READ_ON_KEY);
        tokio::time::advance(READ_ON_KEY).await;
        assert!(schedule.due());
        read(&schedule).await;
        // Answered: the key no longer asks.
        assert_eq!(schedule.until_due(), READ_EVERY);
    }

    #[tokio::test(start_paused = true)]
    async fn the_tab_is_read_once_after_the_game_closes() {
        let schedule = Schedule::default();
        schedule.set_running(false);
        assert_eq!(schedule.until_due(), READ_AFTER_CLOSE);
        // A read before its time is not the last one.
        read(&schedule).await;
        assert_eq!(schedule.until_due(), READ_AFTER_CLOSE);
        tokio::time::advance(READ_AFTER_CLOSE).await;
        assert!(schedule.due());
        read(&schedule).await;
        assert_eq!(schedule.until_due(), Duration::MAX);
        // The game opens again before: no last read.
        schedule.set_running(false);
        schedule.set_running(true);
        assert_eq!(schedule.until_due(), Duration::MAX);
    }

    #[tokio::test(start_paused = true)]
    async fn every_listing_is_fetched_again_now_and_then() {
        let schedule = Schedule::default();
        assert!(read(&schedule).await.all);
        tokio::time::advance(READ_ALL_EVERY - MINUTE).await;
        assert!(!read(&schedule).await.all);
        tokio::time::advance(MINUTE).await;
        assert!(read(&schedule).await.all);

        // A start soon after the last one goes on from it.
        tokio::time::advance(READ_ALL_EVERY).await;
        let restarted = Schedule::new(Some(READ_ALL_EVERY - MINUTE));
        assert!(!read(&restarted).await.all);
        tokio::time::advance(MINUTE).await;
        assert!(read(&restarted).await.all);
        assert!(read(&Schedule::new(None)).await.all);
    }
}
