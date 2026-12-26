//! Whether a connected agent is still there.

use std::time::Duration;

use tokio::time::Instant;

/// How often the Zentrale pings a connected agent.
const PING_EVERY: Duration = Duration::from_secs(30);
/// Nothing at all from the agent for this long, not even a pong: the link is gone.
pub(super) const SILENCE_LIMIT: Duration = Duration::from_secs(90);

/// When the agent was last heard of, and the timer for the next ping.
pub(super) struct Heartbeat {
    ping: tokio::time::Interval,
    last_heard: Instant,
}

impl Heartbeat {
    pub(super) fn new() -> Self {
        let mut ping = tokio::time::interval_at(Instant::now() + PING_EVERY, PING_EVERY);
        ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        Self {
            ping,
            last_heard: Instant::now(),
        }
    }

    pub(super) fn heard(&mut self) {
        self.last_heard = Instant::now();
    }

    /// Completes when the next ping is due; `false` when the agent has been silent for too long.
    pub(super) async fn ping_due(&mut self) -> bool {
        self.ping.tick().await;
        !gone_silent(self.last_heard.elapsed())
    }
}

fn gone_silent(since_heard: Duration) -> bool {
    since_heard >= SILENCE_LIMIT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_misses_two_pings_before_it_counts_as_gone() {
        assert!(!gone_silent(PING_EVERY));
        assert!(!gone_silent(PING_EVERY * 2));
        assert!(!gone_silent(SILENCE_LIMIT - Duration::from_secs(1)));
        assert!(gone_silent(SILENCE_LIMIT));
    }
}
