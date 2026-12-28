//! A small circuit breaker with the semantics of Go's `sony/gobreaker`.
//!
//! * Closed: calls pass; the counters are cleared every `interval`. After a
//!   failure, `ready_to_trip` decides whether to open.
//! * Open: calls are rejected until `timeout` has elapsed.
//! * Half-open: at most `max_requests` calls are admitted. `max_requests`
//!   consecutive successes close the breaker; any failure reopens it.
//!
//! Every state change starts a new *generation*; a result arriving for an older
//! generation is ignored. A call whose future is dropped or panics counts as a
//! failure (gobreaker does so for panics, and in Go a cancelled request is an
//! error), so an abandoned call can never occupy a half-open slot for good.
//!
//! Time comes from [`tokio::time::Instant`], so tests can pause and advance it.

use std::future::Future;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub requests: u32,
    pub total_successes: u32,
    pub total_failures: u32,
    pub consecutive_successes: u32,
    pub consecutive_failures: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub max_requests: u32,
    pub interval: Duration,
    pub timeout: Duration,
    pub ready_to_trip: fn(&Counts) -> bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Closed,
    HalfOpen,
    Open,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BreakerError<E> {
    /// The breaker is open; the call was not made.
    Open,
    /// Half-open and all trial slots are taken; the call was not made.
    TooManyRequests,
    /// The call was made and failed.
    Inner(E),
}

struct Inner {
    state: State,
    generation: u64,
    counts: Counts,
    /// When the closed counters reset, or when an open breaker half-opens.
    expiry: Option<Instant>,
}

pub struct CircuitBreaker {
    settings: Settings,
    inner: Mutex<Inner>,
}

impl CircuitBreaker {
    pub fn new(settings: Settings) -> Self {
        let mut inner = Inner {
            state: State::Closed,
            generation: 0,
            counts: Counts::default(),
            expiry: None,
        };
        inner.new_generation(&settings, Instant::now());
        Self {
            settings,
            inner: Mutex::new(inner),
        }
    }

    pub fn state(&self) -> State {
        let mut inner = self.lock();
        inner.refresh(&self.settings, Instant::now());
        inner.state
    }

    pub fn counts(&self) -> Counts {
        self.lock().counts
    }

    /// Runs `call` if the breaker admits it. A rejected future is never polled.
    pub async fn call<T, E>(
        &self,
        call: impl Future<Output = Result<T, E>>,
    ) -> Result<T, BreakerError<E>> {
        let mut permit = self.admit()?;
        let result = call.await;
        permit.succeeded = result.is_ok();
        result.map_err(BreakerError::Inner)
    }

    fn admit<E>(&self) -> Result<Permit<'_>, BreakerError<E>> {
        let mut inner = self.lock();
        inner.refresh(&self.settings, Instant::now());

        match inner.state {
            State::Open => return Err(BreakerError::Open),
            State::HalfOpen if inner.counts.requests >= self.settings.max_requests => {
                return Err(BreakerError::TooManyRequests);
            }
            State::HalfOpen | State::Closed => {}
        }

        inner.counts.requests += 1;
        Ok(Permit {
            breaker: self,
            generation: inner.generation,
            succeeded: false,
        })
    }

    fn record(&self, generation: u64, succeeded: bool) {
        let now = Instant::now();
        let mut inner = self.lock();
        inner.refresh(&self.settings, now);
        if inner.generation != generation {
            return;
        }

        if succeeded {
            let counts = &mut inner.counts;
            counts.total_successes += 1;
            counts.consecutive_successes += 1;
            counts.consecutive_failures = 0;
            if inner.state == State::HalfOpen
                && inner.counts.consecutive_successes >= self.settings.max_requests
            {
                inner.transition(&self.settings, State::Closed, now);
            }
            return;
        }

        match inner.state {
            State::Closed => {
                let counts = &mut inner.counts;
                counts.total_failures += 1;
                counts.consecutive_failures += 1;
                counts.consecutive_successes = 0;
                if (self.settings.ready_to_trip)(&inner.counts) {
                    inner.transition(&self.settings, State::Open, now);
                }
            }
            State::HalfOpen => inner.transition(&self.settings, State::Open, now),
            State::Open => {}
        }
    }

    // No user code that can panic runs while the counters are half updated.
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Inner {
    /// Applies the transitions that are due because time has passed.
    fn refresh(&mut self, settings: &Settings, now: Instant) {
        let expired = self.expiry.is_some_and(|expiry| expiry < now);
        match self.state {
            State::Closed if expired => self.new_generation(settings, now),
            State::Open if expired => self.transition(settings, State::HalfOpen, now),
            _ => {}
        }
    }

    fn transition(&mut self, settings: &Settings, state: State, now: Instant) {
        tracing::debug!(from = ?self.state, to = ?state, "circuit breaker state change");
        self.state = state;
        self.new_generation(settings, now);
    }

    fn new_generation(&mut self, settings: &Settings, now: Instant) {
        self.generation += 1;
        self.counts = Counts::default();
        self.expiry = match self.state {
            State::Closed => Some(now + settings.interval),
            State::Open => Some(now + settings.timeout),
            State::HalfOpen => None,
        };
    }
}

/// An admitted call. Dropping it records the outcome, so every admission is
/// accounted for even if the call is cancelled.
struct Permit<'a> {
    breaker: &'a CircuitBreaker,
    generation: u64,
    succeeded: bool,
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        self.breaker.record(self.generation, self.succeeded);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::advance;

    const TICK: Duration = Duration::from_millis(1);

    fn breaker() -> CircuitBreaker {
        CircuitBreaker::new(Settings {
            max_requests: 3,
            interval: Duration::from_secs(10),
            timeout: Duration::from_secs(5),
            ready_to_trip: |c| {
                c.requests >= 5 && f64::from(c.total_failures) / f64::from(c.requests) >= 0.5
            },
        })
    }

    async fn ok(cb: &CircuitBreaker) -> Result<(), BreakerError<()>> {
        cb.call(async { Ok(()) }).await
    }

    async fn fail(cb: &CircuitBreaker) -> Result<(), BreakerError<()>> {
        cb.call(async { Err(()) }).await
    }

    async fn trip(cb: &CircuitBreaker) {
        for _ in 0..5 {
            let _ = fail(cb).await;
        }
        assert_eq!(cb.state(), State::Open);
    }

    async fn half_open(cb: &CircuitBreaker) {
        trip(cb).await;
        advance(Duration::from_secs(5) + TICK).await;
        assert_eq!(cb.state(), State::HalfOpen);
    }

    /// Starts a call that never completes and returns it still in flight.
    async fn pending(cb: &CircuitBreaker) -> impl Future<Output = Result<(), BreakerError<()>>> {
        let mut call = Box::pin(cb.call(std::future::pending::<Result<(), ()>>()));
        assert!(
            tokio::time::timeout(TICK, call.as_mut()).await.is_err(),
            "call should still be pending"
        );
        call
    }

    #[tokio::test(start_paused = true)]
    async fn trips_at_five_requests_with_half_failing() {
        let cb = breaker();
        for _ in 0..4 {
            assert_eq!(fail(&cb).await, Err(BreakerError::Inner(())));
        }
        assert_eq!(cb.state(), State::Closed);
        let _ = fail(&cb).await;
        assert_eq!(cb.state(), State::Open);
        assert_eq!(ok(&cb).await, Err(BreakerError::Open));
    }

    #[tokio::test(start_paused = true)]
    async fn stays_closed_below_the_ratio() {
        let cb = breaker();
        for _ in 0..6 {
            ok(&cb).await.unwrap();
        }
        for _ in 0..5 {
            let _ = fail(&cb).await;
        }
        assert_eq!(cb.state(), State::Closed);
        let _ = fail(&cb).await; // 6 of 12
        assert_eq!(cb.state(), State::Open);
    }

    #[tokio::test(start_paused = true)]
    async fn only_a_failure_can_trip() {
        let cb = breaker();
        for _ in 0..4 {
            let _ = fail(&cb).await;
        }
        ok(&cb).await.unwrap();
        assert_eq!(cb.state(), State::Closed);
    }

    #[tokio::test(start_paused = true)]
    async fn closed_counts_reset_every_interval() {
        let cb = breaker();
        for _ in 0..4 {
            let _ = fail(&cb).await;
        }
        advance(Duration::from_secs(10) + TICK).await;
        let _ = fail(&cb).await;
        assert_eq!(cb.state(), State::Closed);
        assert_eq!(cb.counts().requests, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn stays_open_for_the_whole_timeout() {
        let cb = breaker();
        trip(&cb).await;
        advance(Duration::from_secs(5)).await;
        assert_eq!(ok(&cb).await, Err(BreakerError::Open));
        advance(TICK).await;
        ok(&cb).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn closes_after_three_successes() {
        let cb = breaker();
        half_open(&cb).await;
        ok(&cb).await.unwrap();
        ok(&cb).await.unwrap();
        assert_eq!(cb.state(), State::HalfOpen);
        ok(&cb).await.unwrap();
        assert_eq!(cb.state(), State::Closed);
    }

    #[tokio::test(start_paused = true)]
    async fn reopens_on_any_half_open_failure() {
        let cb = breaker();
        half_open(&cb).await;
        ok(&cb).await.unwrap();
        let _ = fail(&cb).await;
        assert_eq!(cb.state(), State::Open);
    }

    #[tokio::test(start_paused = true)]
    async fn half_open_admits_three_calls() {
        let cb = breaker();
        half_open(&cb).await;
        let _a = pending(&cb).await;
        let _b = pending(&cb).await;
        let _c = pending(&cb).await;
        assert_eq!(ok(&cb).await, Err(BreakerError::TooManyRequests));
    }

    #[tokio::test(start_paused = true)]
    async fn a_cancelled_call_does_not_leak_a_half_open_slot() {
        let cb = breaker();
        half_open(&cb).await;
        let a = pending(&cb).await;
        let b = pending(&cb).await;
        let c = pending(&cb).await;
        drop((a, b, c));

        assert_eq!(cb.state(), State::Open);
        advance(Duration::from_secs(5) + TICK).await;
        for _ in 0..3 {
            ok(&cb).await.unwrap();
        }
        assert_eq!(cb.state(), State::Closed);
    }

    #[tokio::test(start_paused = true)]
    async fn ignores_results_from_an_older_generation() {
        let cb = breaker();
        let stale = cb.admit::<()>().unwrap();
        half_open(&cb).await;
        drop(stale); // a failure from the closed generation
        assert_eq!(cb.state(), State::HalfOpen);
        assert_eq!(cb.counts(), Counts::default());
    }
}
