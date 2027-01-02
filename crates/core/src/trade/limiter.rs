//! Rate limiter driven by the trade site's `X-Rate-Limit-*` and `Retry-After` headers.
//!
//! Limits are kept per policy (`X-Rate-Limit-Policy`); each endpoint uses the policy its last response named. An
//! endpoint with no known policy sends one request at a time until headers arrive. Nothing is retried: a request that
//! would break a limit waits, or is refused when the caller does not want to wait.
//!
//! On top of the site's limits, an optional [`Budget`] of our own covers every endpoint together.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use super::transport::retry_after;

/// Added to every window: our clock and the site's do not start a window at the same moment.
const WINDOW_MARGIN: Duration = Duration::from_secs(2);
/// Bounds for a saved state and for what the site reports; anything outside is not trusted.
const MAX_WINDOW: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_SAVED_HITS: usize = 1000;
/// Our clock this far behind the system's means the machine slept; less is left alone, as tests on paused time need.
const SLEPT: Duration = Duration::from_secs(10);
/// How long sent requests are remembered at least: to log them with a refusal, and for [`Limiter::sent_within`].
pub const REMEMBERED: Duration = Duration::from_secs(10 * 60);

/// The trade site's endpoints, each limited by a policy the site names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Endpoint {
    Search,
    Fetch,
    Exchange,
    Leagues,
    Data,
}

impl Endpoint {
    /// Requests the budget must have room for; `None` when it does not hold the endpoint back.
    fn budgeted(self) -> Option<usize> {
        match self {
            // A search is of no use without its first page of listings.
            Self::Search => Some(2),
            Self::Fetch | Self::Exchange => Some(1),
            // A few per start, and nothing works without them.
            Self::Leagues | Self::Data => None,
        }
    }
}

/// The most requests we send to the whole site in any window of this length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub requests: u32,
    pub window: Duration,
}

/// The part of every limit, the site's and our own, a caller may fill, in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Share(u32);

impl Share {
    pub const ALL: Self = Self(100);

    /// `percent` is held to 1–100.
    pub fn percent(percent: u32) -> Self {
        Self(percent.clamp(1, 100))
    }

    /// The part of `max`, at least 1.
    fn of(self, max: usize) -> usize {
        (max * self.0 as usize / 100).max(1)
    }
}

/// When a request may be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Now,
    Until(SystemTime),
    /// The endpoint's policy is unknown and a request is in flight: wait for its response.
    ForResponse,
}

/// The limits the site reported, and the requests sent under them.
#[derive(Debug, Default)]
struct Limits {
    policies: HashMap<String, Policy>,
    endpoint_policy: HashMap<Endpoint, String>,
    in_flight: HashMap<Endpoint, u32>,
    /// A `Retry-After` that named no policy: it holds back every endpoint.
    restricted_until: Option<SystemTime>,
    budget: Option<Budget>,
    /// Send times of every request, oldest first.
    sent: VecDeque<SystemTime>,
}

#[derive(Debug, Default)]
struct Policy {
    rules: Vec<Rule>,
    restricted_until: Option<SystemTime>,
}

#[derive(Debug)]
struct Rule {
    name: String,
    max: u32,
    window: Duration,
    /// Send times, oldest first.
    hits: VecDeque<SystemTime>,
}

impl Rule {
    fn prune(&mut self, now: SystemTime) {
        while self
            .hits
            .front()
            .is_some_and(|hit| *hit + self.window + WINDOW_MARGIN <= now)
        {
            self.hits.pop_front();
        }
    }

    /// When the rule allows one more hit within `share` of its maximum.
    fn earliest(&mut self, share: Share, now: SystemTime) -> SystemTime {
        self.prune(now);
        let count = self.hits.len();
        let max = share.of(self.max as usize);
        if count < max {
            return now;
        }
        // The hit that must leave the window for the count to drop below the maximum.
        self.hits[count - max] + self.window + WINDOW_MARGIN
    }
}

impl Limits {
    fn wait(&mut self, endpoint: Endpoint, share: Share, now: SystemTime) -> Wait {
        let mut earliest = self.restricted_until.map_or(now, |until| until.max(now));
        earliest = earliest.max(self.within_budget(endpoint, share, now));
        if endpoint == Endpoint::Search {
            // A search is of no use without its first page of listings: it waits for their limits too.
            let listings = self.within_policy(Endpoint::Fetch, share, now);
            earliest = earliest.max(listings.unwrap_or(now));
        }
        let own = self.within_policy(endpoint, share, now);
        earliest = earliest.max(own.unwrap_or(now));
        if earliest > now {
            Wait::Until(earliest)
        } else if own.is_none() && self.in_flight.get(&endpoint).copied().unwrap_or(0) > 0 {
            Wait::ForResponse
        } else {
            Wait::Now
        }
    }

    /// When the endpoint's policy allows a request within `share`; `None` while the site has not named its policy.
    fn within_policy(
        &mut self,
        endpoint: Endpoint,
        share: Share,
        now: SystemTime,
    ) -> Option<SystemTime> {
        let name = self.endpoint_policy.get(&endpoint)?;
        let policy = self.policies.get_mut(name)?;
        let mut earliest = policy.restricted_until.map_or(now, |until| until.max(now));
        for rule in &mut policy.rules {
            earliest = earliest.max(rule.earliest(share, now));
        }
        Some(earliest)
    }

    /// When `share` of the budget allows `endpoint` a request.
    fn within_budget(&self, endpoint: Endpoint, share: Share, now: SystemTime) -> SystemTime {
        let (Some(budget), Some(needed)) = (self.budget, endpoint.budgeted()) else {
            return now;
        };
        let max = share.of(budget.requests as usize);
        let window = budget.window + WINDOW_MARGIN;
        let recent = self.sent.partition_point(|sent| *sent + window <= now);
        let count = self.sent.len() - recent;
        // How many must leave the window first.
        match (count + needed.min(max)).saturating_sub(max) {
            0 => now,
            leaving => self.sent[recent + leaving - 1] + window,
        }
    }

    fn send(&mut self, endpoint: Endpoint, now: SystemTime) {
        let kept = self
            .budget
            .map_or(REMEMBERED, |b| REMEMBERED.max(b.window + WINDOW_MARGIN));
        self.sent.retain(|sent| *sent + kept > now);
        self.sent.push_back(now);
        *self.in_flight.entry(endpoint).or_default() += 1;
        if let Some(policy) = self
            .endpoint_policy
            .get(&endpoint)
            .and_then(|name| self.policies.get_mut(name))
        {
            for rule in &mut policy.rules {
                rule.hits.push_back(now);
            }
        }
    }

    fn release(&mut self, endpoint: Endpoint) {
        if let Some(count) = self.in_flight.get_mut(&endpoint) {
            *count = count.saturating_sub(1);
        }
    }

    /// Reads a response's headers. Returns the time the site restricts the policy until, if it does.
    fn update(
        &mut self,
        endpoint: Endpoint,
        headers: &Headers,
        now: SystemTime,
    ) -> Option<SystemTime> {
        let retry_after = retry_after(headers.get("retry-after"));
        let Some(name) = headers.get("x-rate-limit-policy").map(str::trim) else {
            // No policy named: the answer is not from the trade API's own limits, so it holds for the whole site.
            return restrict(&mut self.restricted_until, retry_after, now);
        };
        if !valid_name(name) {
            tracing::warn!(policy = name, "unreadable rate-limit policy name");
            return None;
        }
        self.endpoint_policy.insert(endpoint, name.to_owned());
        let policy = self.policies.entry(name.to_owned()).or_default();

        let (reported, all_readable) = reported_rules(headers);
        let mut restriction = retry_after;
        for rule in &reported {
            policy.count(rule, now);
            if rule.restricted > 0 {
                let seconds = Duration::from_secs(rule.restricted.into()).min(MAX_WINDOW);
                restriction = Some(restriction.map_or(seconds, |r| r.max(seconds)));
            }
        }
        // A rule the site no longer reports is gone, unless part of the answer did not read.
        if all_readable {
            let reported = |rule: &Rule| reported.iter().any(|r| r.is(rule));
            policy.rules.retain(reported);
        }
        restrict(&mut policy.restricted_until, restriction, now)
    }
}

impl Policy {
    /// Takes in what the site says of one rule: its maximum, and the hits it counts.
    fn count(&mut self, reported: &Reported, now: SystemTime) {
        let rule = match self.rules.iter().position(|rule| reported.is(rule)) {
            Some(index) => &mut self.rules[index],
            None => {
                self.rules.push(Rule {
                    name: reported.name.clone(),
                    max: reported.max,
                    window: reported.window,
                    hits: VecDeque::new(),
                });
                self.rules.last_mut().expect("just pushed")
            }
        };
        rule.max = reported.max;
        rule.prune(now);
        // The site counts hits we did not see (another client, a restart): count them as now.
        for _ in rule.hits.len()..(reported.hits as usize).min(MAX_SAVED_HITS) {
            rule.hits.push_back(now);
        }
    }
}

/// One window of a rule as a response reports it: `X-Rate-Limit-<rule>` with its `-State`.
struct Reported {
    name: String,
    max: u32,
    window: Duration,
    hits: u32,
    /// Seconds the site restricts the rule for.
    restricted: u32,
}

impl Reported {
    fn is(&self, rule: &Rule) -> bool {
        self.name == rule.name && self.window == rule.window
    }
}

/// The rules a response reports, and whether every one of them read.
fn reported_rules(headers: &Headers) -> (Vec<Reported>, bool) {
    let mut all_readable = true;
    let mut reported = Vec::new();
    let names = headers.get("x-rate-limit-rules").unwrap_or_default();
    for name in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        let entries = valid_name(name)
            .then(|| {
                let lower = name.to_ascii_lowercase();
                let limits = parse_entries(headers.get(&format!("x-rate-limit-{lower}"))?)?;
                let states = parse_entries(headers.get(&format!("x-rate-limit-{lower}-state"))?)?;
                (limits.len() == states.len()).then_some((limits, states))
            })
            .flatten();
        let Some((limits, states)) = entries else {
            tracing::warn!(rule = name, "unreadable rate-limit rule");
            all_readable = false;
            continue;
        };
        for ([max, window, _], [hits, _, restricted]) in limits.into_iter().zip(states) {
            if max == 0 || window == 0 {
                all_readable = false;
                continue;
            }
            reported.push(Reported {
                name: name.to_owned(),
                max,
                window: Duration::from_secs(window.into()),
                hits,
                restricted,
            });
        }
    }
    (reported, all_readable)
}

/// Restricts a policy or the site for `duration` from now, never shortening a restriction already in place.
fn restrict(
    restricted_until: &mut Option<SystemTime>,
    duration: Option<Duration>,
    now: SystemTime,
) -> Option<SystemTime> {
    if let Some(duration) = duration {
        let until = now + duration;
        *restricted_until = Some(restricted_until.map_or(until, |t| t.max(until)));
    }
    restricted_until.filter(|until| *until > now)
}

/// `max:window:penalty` (or `hits:window:restricted`) entries, comma separated; `None` if any entry is unreadable.
fn parse_entries(value: &str) -> Option<Vec<[u32; 3]>> {
    value
        .split(',')
        .map(|entry| {
            let mut parts = entry.trim().split(':').map(|n| n.parse::<u32>().ok());
            let entry = [parts.next()??, parts.next()??, parts.next()??];
            parts.next().is_none().then_some(entry)
        })
        .collect()
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Response headers, names lower-cased.
pub struct Headers(Vec<(String, String)>);

impl Headers {
    pub fn new<'a>(headers: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        Self(
            headers
                .into_iter()
                .map(|(name, value)| (name.to_ascii_lowercase(), value.to_owned()))
                .collect(),
        )
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// A request would wait past what the caller accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("rate limited for {} s", seconds_left(.until))]
pub struct RateLimited {
    pub until: SystemTime,
}

/// Seconds from now, rounded up, for the error texts.
pub(super) fn seconds_left(until: &SystemTime) -> u64 {
    let left = until.duration_since(SystemTime::now()).unwrap_or_default();
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}

/// The rate limiter shared by every request to the trade site.
pub struct Limiter {
    limits: Mutex<Limits>,
    changed: Notify,
    clock: Clock,
}

impl Default for Limiter {
    fn default() -> Self {
        Self::new()
    }
}

impl Limiter {
    pub fn new() -> Self {
        Self {
            limits: Mutex::default(),
            changed: Notify::new(),
            clock: Clock::new(),
        }
    }

    /// Adds our own budget; one of no requests is no budget.
    pub fn with_budget(self, budget: Budget) -> Self {
        self.lock().budget = Some(budget).filter(|b| b.requests > 0);
        self
    }

    /// Requests sent to the site in the last `window`, at most [`REMEMBERED`] back.
    pub fn sent_within(&self, window: Duration) -> usize {
        debug_assert!(window <= REMEMBERED, "older requests are forgotten");
        let now = self.clock.now();
        let limits = self.lock();
        limits.sent.iter().filter(|s| **s + window > now).count()
    }

    /// Waits until `endpoint` may send. A wait longer than `refuse_after` is refused instead.
    #[cfg(test)]
    async fn acquire(
        &self,
        endpoint: Endpoint,
        refuse_after: Option<Duration>,
    ) -> Result<Permit<'_>, RateLimited> {
        self.acquire_within(Share::ALL, endpoint, refuse_after)
            .await
    }

    /// Waits until `endpoint` may send within `share` of the limits, which leaves the rest to other callers. A wait
    /// longer than `refuse_after` is refused instead.
    pub async fn acquire_within(
        &self,
        share: Share,
        endpoint: Endpoint,
        refuse_after: Option<Duration>,
    ) -> Result<Permit<'_>, RateLimited> {
        loop {
            let changed = self.changed.notified();
            let now = self.clock.now();
            let wait = {
                let mut limits = self.lock();
                let wait = limits.wait(endpoint, share, now);
                if wait == Wait::Now {
                    limits.send(endpoint, now);
                }
                wait
            };
            match wait {
                Wait::Now => {
                    return Ok(Permit {
                        limiter: self,
                        endpoint,
                        done: false,
                    });
                }
                Wait::Until(until) => {
                    let delay = until.duration_since(now).unwrap_or_default();
                    if refuse_after.is_some_and(|limit| delay >= limit) {
                        return Err(RateLimited { until });
                    }
                    // Wake at the time, or earlier when a response changes the limits.
                    let _ = tokio::time::timeout(delay, changed).await;
                }
                Wait::ForResponse => changed.await,
            }
        }
    }

    /// The state to save across restarts.
    pub fn state(&self) -> LimiterState {
        let limits = self.lock();
        LimiterState {
            restricted_until: limits.restricted_until.map(millis),
            sent: limits.sent.iter().copied().map(millis).collect(),
            policies: limits
                .policies
                .iter()
                .map(|(name, policy)| PolicyState {
                    name: name.clone(),
                    restricted_until: policy.restricted_until.map(millis),
                    rules: policy
                        .rules
                        .iter()
                        .map(|rule| RuleState {
                            name: rule.name.clone(),
                            max: rule.max,
                            window: rule.window.as_secs(),
                            hits: rule.hits.iter().copied().map(millis).collect(),
                        })
                        .collect(),
                })
                .collect(),
            endpoints: limits
                .endpoint_policy
                .iter()
                .map(|(endpoint, policy)| (*endpoint, policy.clone()))
                .collect(),
        }
    }

    /// Restores a saved state. It is untrusted input: parts that are not plausible are left out.
    pub fn restore(&self, state: LimiterState) {
        let now = self.clock.now();
        let restored = |until: Option<u64>| {
            until
                .map(time)
                .filter(|until| *until > now && *until <= now + MAX_WINDOW)
        };
        let mut limits = self.lock();
        limits.restricted_until = restored(state.restricted_until);
        if state.sent.len() <= MAX_SAVED_HITS {
            limits.sent = times(state.sent, now).into();
        }
        for saved in state.policies {
            if !valid_name(&saved.name) {
                tracing::warn!("saved rate-limit policy with an unreadable name");
                continue;
            }
            let rules: Option<Vec<Rule>> = saved
                .rules
                .into_iter()
                .map(|rule| rule.into_rule(now))
                .collect();
            let Some(rules) = rules else {
                tracing::warn!(policy = saved.name, "saved rate-limit rules left out");
                continue;
            };
            let restricted_until = restored(saved.restricted_until);
            limits.policies.insert(
                saved.name,
                Policy {
                    rules,
                    restricted_until,
                },
            );
        }
        for (endpoint, policy) in state.endpoints {
            if limits.policies.contains_key(&policy) {
                limits.endpoint_policy.insert(endpoint, policy);
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, Limits> {
        // The state stays consistent even if a holder panicked: every update is a few plain assignments.
        self.limits.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Leave to send one request. Hand it the response's headers with [`Permit::finish`]; dropped unfinished (no
/// response), it only frees the endpoint.
pub struct Permit<'l> {
    limiter: &'l Limiter,
    endpoint: Endpoint,
    done: bool,
}

impl Permit<'_> {
    /// Reads the response's rate-limit headers. Returns the time the site restricts requests until, if it does.
    pub fn finish(mut self, headers: &Headers) -> Option<SystemTime> {
        self.done = true;
        let now = self.limiter.clock.now();
        let restricted = {
            let mut limits = self.limiter.lock();
            limits.release(self.endpoint);
            limits.update(self.endpoint, headers, now)
        };
        self.limiter.changed.notify_waiters();
        restricted
    }
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        if !self.done {
            self.limiter.lock().release(self.endpoint);
            self.limiter.changed.notify_waiters();
        }
    }
}

/// Wall-clock time that follows tokio's clock, so tests run on paused time.
struct Clock {
    /// A wall-clock time and tokio's time at that moment.
    anchor: Mutex<(SystemTime, tokio::time::Instant)>,
}

impl Clock {
    fn new() -> Self {
        Self::from(SystemTime::now())
    }

    fn from(start: SystemTime) -> Self {
        Self {
            anchor: Mutex::new((start, tokio::time::Instant::now())),
        }
    }

    fn now(&self) -> SystemTime {
        let mut anchor = self.anchor.lock().unwrap_or_else(PoisonError::into_inner);
        let (start, started) = *anchor;
        let now = start + started.elapsed();
        // tokio's clock stands still while the machine sleeps: the saved state would be dated too early.
        let wall = SystemTime::now();
        if wall.duration_since(now).is_ok_and(|behind| behind > SLEPT) {
            *anchor = (wall, tokio::time::Instant::now());
            return wall;
        }
        now
    }
}

/// The limiter's state as saved to disk. Times are milliseconds since the Unix epoch.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LimiterState {
    /// The whole site's restriction.
    #[serde(default)]
    pub restricted_until: Option<u64>,
    /// Every request, for the budget.
    #[serde(default)]
    pub sent: Vec<u64>,
    pub policies: Vec<PolicyState>,
    pub endpoints: Vec<(Endpoint, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyState {
    pub name: String,
    pub restricted_until: Option<u64>,
    pub rules: Vec<RuleState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleState {
    pub name: String,
    pub max: u32,
    /// Seconds.
    pub window: u64,
    pub hits: Vec<u64>,
}

impl RuleState {
    /// The rule with the hits still in its window; `None` when it is not plausible.
    fn into_rule(self, now: SystemTime) -> Option<Rule> {
        let window = Duration::from_secs(self.window);
        let plausible = valid_name(&self.name)
            && self.max > 0
            && !window.is_zero()
            && window <= MAX_WINDOW
            && self.hits.len() <= MAX_SAVED_HITS;
        plausible.then(|| {
            let mut rule = Rule {
                name: self.name,
                max: self.max,
                window,
                hits: times(self.hits, now).into(),
            };
            rule.prune(now);
            rule
        })
    }
}

/// Saved times, oldest first. The clock may have been set back: a later time counts as now.
fn times(millis: Vec<u64>, now: SystemTime) -> Vec<SystemTime> {
    let mut times: Vec<SystemTime> = millis.into_iter().map(|t| time(t).min(now)).collect();
    times.sort();
    times
}

fn millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn time(millis: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn headers(pairs: &[(&str, &str)]) -> Headers {
        Headers::new(pairs.iter().copied())
    }

    /// One `Ip` rule of `max` hits per `window` seconds, with the site's count of hits.
    fn ip_rule(max: u32, window: u32, hits: u32) -> Headers {
        let limit = format!("{max}:{window}:60");
        let state = format!("{hits}:{window}:0");
        headers(&[
            ("X-Rate-Limit-Policy", "trade-search-request-limit"),
            ("X-Rate-Limit-Rules", "Ip"),
            ("X-Rate-Limit-Ip", &limit),
            ("X-Rate-Limit-Ip-State", &state),
        ])
    }

    #[test]
    fn entries_parse_strictly() {
        assert_eq!(
            parse_entries("8:10:60,15:60:300"),
            Some(vec![[8, 10, 60], [15, 60, 300]])
        );
        for bad in ["", "8:10", "8:10:60:1", "8:x:60", "-1:10:60", "8:10:60,"] {
            assert_eq!(parse_entries(bad), None, "{bad}");
        }
        assert!(valid_name("trade-search-request-limit"));
        assert!(!valid_name("a b") && !valid_name("") && !valid_name("x/y"));
    }

    #[tokio::test(start_paused = true)]
    async fn one_request_at_a_time_before_headers() {
        let limiter = Limiter::new();
        let first = limiter.acquire(Endpoint::Search, None).await.unwrap();
        let second = tokio::time::timeout(60 * SECOND, limiter.acquire(Endpoint::Search, None));
        assert!(second.await.is_err(), "waits for the first response");
        // Another endpoint is not held up.
        drop(limiter.acquire(Endpoint::Fetch, None).await.unwrap());
        first.finish(&headers(&[]));
        drop(limiter.acquire(Endpoint::Search, None).await.unwrap());
    }

    #[tokio::test(start_paused = true)]
    async fn a_full_rule_waits_or_refuses() {
        let limiter = Limiter::new();
        let refuse = Some(Duration::from_millis(1500));
        let permit = limiter.acquire(Endpoint::Search, refuse).await.unwrap();
        permit.finish(&ip_rule(2, 10, 1));
        let start = limiter.clock.now();
        limiter
            .acquire(Endpoint::Search, refuse)
            .await
            .unwrap()
            .finish(&ip_rule(2, 10, 2));
        // Two hits in the window: the next is refused, until the first leaves it (10 s + margin).
        let refused = limiter
            .acquire(Endpoint::Search, refuse)
            .await
            .err()
            .unwrap();
        assert_eq!(refused.until, start + 10 * SECOND + WINDOW_MARGIN);
        // Without a limit it waits that long.
        limiter.acquire(Endpoint::Search, None).await.unwrap();
        assert!(limiter.clock.now() >= refused.until);
    }

    #[tokio::test(start_paused = true)]
    async fn a_share_leaves_the_rest_of_every_limit_free() {
        let share = Share::percent(70);
        let refuse = Some(SECOND);
        // The site's rule: 3 of 5.
        let limiter = Limiter::new();
        let permit = limiter.acquire(Endpoint::Search, refuse).await.unwrap();
        permit.finish(&ip_rule(5, 10, 3));
        assert!(
            limiter
                .acquire_within(share, Endpoint::Search, refuse)
                .await
                .is_err()
        );
        drop(limiter.acquire(Endpoint::Search, refuse).await.unwrap());

        // Our budget: 14 of 20, with room for a search's first page.
        let limiter = Limiter::new().with_budget(Budget {
            requests: 20,
            window: 180 * SECOND,
        });
        let mut sent = 0;
        while let Ok(permit) = limiter.acquire_within(share, Endpoint::Fetch, refuse).await {
            drop(permit);
            sent += 1;
        }
        assert_eq!(sent, 14);
        drop(limiter.acquire(Endpoint::Search, refuse).await.unwrap());
    }

    #[tokio::test(start_paused = true)]
    async fn retry_after_and_restrictions_hold_requests_back() {
        let limiter = Limiter::new();
        let permit = limiter.acquire(Endpoint::Search, None).await.unwrap();
        let now = limiter.clock.now();
        let mut too_many = vec![("Retry-After", "30")];
        let rule = ip_rule(8, 10, 9);
        too_many.extend(rule.0.iter().map(|(n, v)| (n.as_str(), v.as_str())));
        let until = permit.finish(&headers(&too_many)).unwrap();
        assert_eq!(until, now + 30 * SECOND);
        let refused = limiter
            .acquire(Endpoint::Search, Some(SECOND))
            .await
            .err()
            .unwrap();
        assert_eq!(refused.until, until);

        // A restriction in the state header counts too, and is never shortened.
        let restricted = headers(&[
            ("X-Rate-Limit-Policy", "trade-search-request-limit"),
            ("X-Rate-Limit-Rules", "Ip"),
            ("X-Rate-Limit-Ip", "8:10:60"),
            ("X-Rate-Limit-Ip-State", "9:10:60"),
        ]);
        let mut limits = limiter.lock();
        assert_eq!(
            limits.update(Endpoint::Search, &restricted, now),
            Some(now + 60 * SECOND)
        );
        assert_eq!(
            limits.update(Endpoint::Search, &ip_rule(8, 10, 1), now),
            Some(now + 60 * SECOND)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_restriction_without_a_policy_holds_the_whole_site() {
        let limiter = Limiter::new();
        let search = limiter.acquire(Endpoint::Search, None).await.unwrap();
        search.finish(&ip_rule(8, 10, 1));
        let fetch = limiter.acquire(Endpoint::Fetch, None).await.unwrap();
        let until = fetch.finish(&headers(&[("Retry-After", "600")])).unwrap();

        let restarted = Limiter::new();
        restarted.restore(limiter.state());
        // Endpoints with a policy, without one, and never used; also after a restart.
        for limiter in [&limiter, &restarted] {
            for endpoint in [Endpoint::Search, Endpoint::Fetch, Endpoint::Exchange] {
                let refused = limiter.acquire(endpoint, Some(SECOND)).await.err().unwrap();
                assert_eq!(millis(refused.until), millis(until), "{endpoint:?}");
            }
        }
        tokio::time::sleep(601 * SECOND).await;
        drop(
            limiter
                .acquire(Endpoint::Exchange, Some(SECOND))
                .await
                .unwrap(),
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_budget_covers_every_endpoint_and_a_restart() {
        let budget = Budget {
            requests: 4,
            window: 180 * SECOND,
        };
        let limiter = Limiter::new().with_budget(budget);
        let start = limiter.clock.now();
        for endpoint in [Endpoint::Leagues, Endpoint::Search, Endpoint::Fetch] {
            drop(limiter.acquire(endpoint, Some(SECOND)).await.unwrap());
            tokio::time::sleep(10 * SECOND).await;
        }
        assert_eq!(limiter.sent_within(25 * SECOND), 2);

        let restarted = Limiter::new().with_budget(budget);
        restarted.restore(limiter.state());
        for limiter in [&limiter, &restarted] {
            // One request left: too few for a search and its listings, enough for more listings.
            let refused = limiter.acquire(Endpoint::Search, Some(SECOND)).await;
            let until = start + 180 * SECOND + WINDOW_MARGIN;
            assert_eq!(millis(refused.err().unwrap().until), millis(until));
            drop(
                limiter
                    .acquire(Endpoint::Fetch, Some(SECOND))
                    .await
                    .unwrap(),
            );
            assert!(
                limiter
                    .acquire(Endpoint::Fetch, Some(SECOND))
                    .await
                    .is_err()
            );
            // Counted, never held back.
            drop(limiter.acquire(Endpoint::Data, Some(SECOND)).await.unwrap());
        }
        tokio::time::sleep(300 * SECOND).await;
        drop(
            limiter
                .acquire(Endpoint::Search, Some(SECOND))
                .await
                .unwrap(),
        );

        // No requests: no budget.
        let off = Limiter::new().with_budget(Budget {
            requests: 0,
            ..budget
        });
        for _ in 0..30 {
            drop(off.acquire(Endpoint::Search, Some(SECOND)).await.unwrap());
        }
    }

    #[test]
    fn site_hits_we_did_not_send_count() {
        let mut limits = Limits::default();
        let now = SystemTime::now();
        limits.update(Endpoint::Search, &ip_rule(3, 10, 3), now);
        assert_eq!(
            limits.wait(Endpoint::Search, Share::ALL, now),
            Wait::Until(now + 10 * SECOND + WINDOW_MARGIN)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_clock_catches_up_after_the_machine_slept() {
        let wall = SystemTime::now();
        let slept = Clock::from(wall - 3600 * SECOND);
        assert!(slept.now() >= wall);
        // A little behind, or ahead on paused time: tokio's clock is followed.
        let behind = Clock::from(wall - SECOND);
        assert_eq!(behind.now(), wall - SECOND);
        tokio::time::advance(3600 * SECOND).await;
        assert_eq!(behind.now(), wall + 3599 * SECOND);
    }

    #[test]
    fn every_rule_and_every_window_holds() {
        let mut limits = Limits::default();
        let now = SystemTime::now();
        let site = headers(&[
            ("X-Rate-Limit-Policy", "trade-search-request-limit"),
            ("X-Rate-Limit-Rules", "Account,Ip"),
            ("X-Rate-Limit-Account", "3:5:60"),
            ("X-Rate-Limit-Account-State", "1:5:0"),
            ("X-Rate-Limit-Ip", "5:10:60,15:60:300,30:300:1800"),
            ("X-Rate-Limit-Ip-State", "1:10:0,15:60:0,2:300:0"),
        ]);
        assert_eq!(limits.update(Endpoint::Search, &site, now), None);
        assert_eq!(limits.policies["trade-search-request-limit"].rules.len(), 4);
        // The one full window decides.
        assert_eq!(
            limits.wait(Endpoint::Search, Share::ALL, now),
            Wait::Until(now + 60 * SECOND + WINDOW_MARGIN)
        );
    }

    #[test]
    fn a_search_waits_for_room_to_fetch_its_listings() {
        let mut limits = Limits::default();
        let now = SystemTime::now();
        limits.update(Endpoint::Search, &ip_rule(5, 10, 0), now);
        let full = headers(&[
            ("X-Rate-Limit-Policy", "trade-fetch-request-limit"),
            ("X-Rate-Limit-Rules", "Ip"),
            ("X-Rate-Limit-Ip", "2:10:60"),
            ("X-Rate-Limit-Ip-State", "2:10:0"),
        ]);
        limits.update(Endpoint::Fetch, &full, now);
        let after_the_window = Wait::Until(now + 10 * SECOND + WINDOW_MARGIN);
        assert_eq!(
            limits.wait(Endpoint::Fetch, Share::ALL, now),
            after_the_window
        );
        assert_eq!(
            limits.wait(Endpoint::Search, Share::ALL, now),
            after_the_window
        );
        // The exchange fetches nothing.
        assert_eq!(limits.wait(Endpoint::Exchange, Share::ALL, now), Wait::Now);
    }

    #[test]
    fn numbers_from_the_site_are_bounded() {
        let mut limits = Limits::default();
        let now = SystemTime::now();
        let forever = headers(&[("Retry-After", "18446744073709551615")]);
        assert_eq!(
            limits.update(Endpoint::Search, &forever, now),
            Some(now + MAX_WINDOW)
        );
        limits.update(Endpoint::Search, &ip_rule(5, 10, u32::MAX), now);
        let rule = &limits.policies["trade-search-request-limit"].rules[0];
        assert_eq!(rule.hits.len(), MAX_SAVED_HITS);
    }

    #[tokio::test(start_paused = true)]
    async fn saved_hits_dated_in_the_future_count_as_now() {
        let limiter = Limiter::new();
        let now = limiter.clock.now();
        limiter.restore(LimiterState {
            policies: vec![PolicyState {
                name: "policy".into(),
                restricted_until: None,
                rules: vec![RuleState {
                    name: "Ip".into(),
                    max: 1,
                    window: 10,
                    hits: vec![millis(now + 3600 * SECOND)],
                }],
            }],
            endpoints: vec![(Endpoint::Search, "policy".into())],
            ..LimiterState::default()
        });
        let refused = limiter.acquire(Endpoint::Search, Some(SECOND)).await;
        assert!(refused.err().unwrap().until <= now + 10 * SECOND + WINDOW_MARGIN);
    }

    #[test]
    fn an_unreadable_rule_keeps_the_known_ones() {
        let mut limits = Limits::default();
        let now = SystemTime::now();
        limits.update(Endpoint::Search, &ip_rule(3, 10, 0), now);
        let broken = headers(&[
            ("X-Rate-Limit-Policy", "trade-search-request-limit"),
            ("X-Rate-Limit-Rules", "Ip"),
            ("X-Rate-Limit-Ip", "3:10"),
            ("X-Rate-Limit-Ip-State", "1:10:0"),
        ]);
        limits.update(Endpoint::Search, &broken, now);
        assert_eq!(limits.policies["trade-search-request-limit"].rules.len(), 1);
        // A readable answer without the rule removes it.
        let none = headers(&[
            ("X-Rate-Limit-Policy", "trade-search-request-limit"),
            ("X-Rate-Limit-Rules", ""),
        ]);
        limits.update(Endpoint::Search, &none, now);
        assert!(
            limits.policies["trade-search-request-limit"]
                .rules
                .is_empty()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn state_survives_a_restart() {
        let limiter = Limiter::new();
        let permit = limiter.acquire(Endpoint::Search, None).await.unwrap();
        permit.finish(&ip_rule(1, 60, 1));
        let saved = serde_json::to_string(&limiter.state()).unwrap();

        let restarted = Limiter::new();
        restarted.restore(serde_json::from_str(&saved).unwrap());
        let refused = restarted
            .acquire(Endpoint::Search, Some(SECOND))
            .await
            .err();
        assert!(refused.is_some(), "the hit before the restart still counts");
    }

    #[tokio::test(start_paused = true)]
    async fn implausible_saved_state_is_left_out() {
        let limiter = Limiter::new();
        let rule = |max, window, hits: usize| RuleState {
            name: "Ip".into(),
            max,
            window,
            hits: vec![millis(limiter.clock.now()); hits],
        };
        let policy = |name: &str, rules| PolicyState {
            name: name.into(),
            restricted_until: None,
            rules,
        };
        limiter.restore(LimiterState {
            restricted_until: Some(millis(limiter.clock.now() + 2 * MAX_WINDOW)),
            sent: vec![millis(limiter.clock.now() + 60 * SECOND)],
            policies: vec![
                policy("zero-max", vec![rule(0, 10, 0)]),
                policy("huge-window", vec![rule(5, 10_000_000, 0)]),
                policy("too-many-hits", vec![rule(5, 10, 5000)]),
                policy("bad name", vec![rule(5, 10, 0)]),
                policy("good", vec![rule(5, 10, 1)]),
            ],
            endpoints: vec![
                (Endpoint::Search, "good".into()),
                (Endpoint::Fetch, "missing".into()),
            ],
        });
        let limits = limiter.lock();
        assert_eq!(limits.policies.keys().collect::<Vec<_>>(), ["good"]);
        assert_eq!(limits.endpoint_policy.len(), 1);
        assert_eq!(limits.restricted_until, None);
        assert!(limits.sent.len() == 1 && limits.sent[0] <= limiter.clock.now());
    }

    /// The site's side of a rule: counts requests in its window and answers 429 past the maximum.
    struct FakeSite {
        max: u32,
        window: Duration,
        hits: Vec<SystemTime>,
    }

    impl FakeSite {
        fn answer(&mut self, now: SystemTime) -> (bool, Headers) {
            self.hits.retain(|hit| *hit + self.window > now);
            self.hits.push(now);
            let over = self.hits.len() > self.max as usize;
            let window = self.window.as_secs() as u32;
            (over, ip_rule(self.max, window, self.hits.len() as u32))
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_burst_of_checks_draws_no_penalty() {
        let limiter = Limiter::new();
        let mut site = FakeSite {
            max: 5,
            window: 10 * SECOND,
            hits: Vec::new(),
        };
        for _ in 0..40 {
            let permit = limiter.acquire(Endpoint::Search, None).await.unwrap();
            let (over, headers) = site.answer(limiter.clock.now());
            assert!(!over, "the site would have answered 429");
            permit.finish(&headers);
        }
    }
}
