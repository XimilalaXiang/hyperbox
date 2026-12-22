//! One account's IMAP budget: every connection of the account shares it.
//!
//! Each command first passes the account's [`Gate`] and takes one unit of the command limiter
//! and the byte debt of the byte limiter; the bytes of each answer line are counted when they
//! arrive ([`Limiter::spend`]), because their size is known only then. A provider with no
//! published limit gets a budget that never makes a request wait.
//!
//! `[THROTTLED]` (a tagged NO or an untagged BYE) holds the gate: the first runner to see it
//! since its pass halves both rates and holds every lane of the account for the throttle time;
//! a runner whose throttled command went out before that repair only reports the error. So
//! the sync, the reader, an action and IDLE all wait, and the rates halve once per throttle,
//! not once per connection.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hyperbox_net::{Budget, Gate, Lane, Limiter, Pass};
use hyperbox_providers::{ImapLimits, Rate};
use tokio::time::Instant;

/// How long a `[THROTTLED]` answer holds the account. IMAP names no time; a minute is one
/// sixth of Microsoft's five-minute window.
pub(crate) const THROTTLE_SECS: u64 = 60;

/// A budget that no account reaches: units per second and burst.
const UNLIMITED: f64 = 1e12;

pub(crate) struct Limits {
    gate: Gate,
    commands: Limiter,
    bytes: Limiter,
    /// The server refused this password as SASL PLAIN and took it with LOGIN: the next
    /// connections start with LOGIN, so a server never counts a refused sign-in for each one.
    login_only: AtomicBool,
}

impl Limits {
    pub(crate) fn new(limits: ImapLimits) -> Self {
        Self {
            gate: Gate::default(),
            commands: Limiter::new(budget(limits.commands)),
            bytes: Limiter::new(budget(limits.bytes)),
            login_only: AtomicBool::new(false),
        }
    }

    pub(crate) fn unlimited() -> Self {
        Self::new(ImapLimits {
            bytes: None,
            commands: None,
        })
    }

    pub(crate) fn login_only(&self) -> bool {
        self.login_only.load(Ordering::Relaxed)
    }

    pub(crate) fn set_login_only(&self) {
        self.login_only.store(true, Ordering::Relaxed);
    }

    /// Before a command: waits while a throttle holds the account, then for one command unit
    /// and for the bytes already read beyond the rate.
    pub(crate) async fn admit(&self, lane: Lane) -> Pass {
        let pass = self.gate.pass().await;
        self.commands.take(1, lane).await;
        self.bytes.take(0, lane).await;
        pass
    }

    /// The bytes of one answer line, with its literals.
    pub(crate) async fn received(&self, bytes: usize) {
        self.bytes
            .spend(u32::try_from(bytes).unwrap_or(u32::MAX))
            .await;
    }

    /// The server throttled the command sent with `pass`.
    pub(crate) async fn throttled(&self, pass: Pass) {
        let Some(_hold) = self.gate.hold(pass).await else {
            return;
        };
        let until = Instant::now() + Duration::from_secs(THROTTLE_SECS);
        for limiter in [&self.commands, &self.bytes] {
            limiter.slow_down().await;
            limiter.throttle(until).await;
        }
    }
}

/// A provider's rate, slowed down to an eighth at most after throttles.
fn budget(rate: Option<Rate>) -> Budget {
    match rate {
        Some(rate) => {
            let per_second = f64::from(rate.per_second.max(1));
            Budget {
                rate: per_second,
                min_rate: per_second / 8.0,
                burst: f64::from(rate.burst.max(1)),
            }
        }
        None => Budget {
            rate: UNLIMITED,
            min_rate: UNLIMITED,
            burst: UNLIMITED,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn microsoft() -> Limits {
        Limits::new(hyperbox_providers::OUTLOOK.imap_limits)
    }

    #[tokio::test(start_paused = true)]
    async fn an_unlimited_account_never_waits() {
        let limits = Limits::unlimited();
        let start = Instant::now();
        for _ in 0..10_000 {
            limits.admit(Lane::Background).await;
            limits.received(1 << 20).await;
        }
        assert_eq!(start.elapsed(), Duration::ZERO);
    }

    /// 150 MB read at once on Microsoft: the next command waits until the bytes over the
    /// 30 MB burst are paid at 400 kB/s.
    #[tokio::test(start_paused = true)]
    async fn bytes_over_the_burst_hold_the_next_command() {
        let limits = microsoft();
        let start = Instant::now();
        limits.admit(Lane::Sync).await;
        limits.received(150_000_000).await;
        limits.admit(Lane::Now).await;
        assert_eq!(start.elapsed(), Duration::from_secs(300));
    }

    /// Two connections throttled by one server event halve the rate once, and every lane of
    /// the account waits the throttle time.
    #[tokio::test(start_paused = true)]
    async fn a_throttle_seen_twice_repairs_once_and_holds_every_lane() {
        let limits = microsoft();
        let start = Instant::now();
        let (a, b) = tokio::join!(limits.admit(Lane::Sync), limits.admit(Lane::Now));
        limits.throttled(a).await;
        limits.throttled(b).await;
        // (`hyperbox-net` tests that the Background lane waits too.)
        for lane in [Lane::Sync, Lane::Now] {
            limits.admit(lane).await;
            let held = start.elapsed();
            assert!(
                held >= Duration::from_secs(THROTTLE_SECS),
                "{lane:?}: {held:?}"
            );
        }
        assert_eq!(after_a_read(&limits).await, after_one_throttle().await);
    }

    /// How long 60 MB read after the hold keeps the next command waiting.
    async fn after_a_read(limits: &Limits) -> Duration {
        limits.received(60_000_000).await;
        let read = Instant::now();
        limits.admit(Lane::Now).await;
        read.elapsed()
    }

    async fn after_one_throttle() -> Duration {
        let limits = microsoft();
        let pass = limits.admit(Lane::Sync).await;
        limits.throttled(pass).await;
        limits.admit(Lane::Now).await;
        let once = after_a_read(&limits).await;
        // A second throttle halves again: the same read waits longer.
        let pass = limits.admit(Lane::Sync).await;
        limits.throttled(pass).await;
        limits.admit(Lane::Now).await;
        assert!(after_a_read(&limits).await > once);
        once
    }
}
