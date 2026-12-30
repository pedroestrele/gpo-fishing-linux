use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::events::{Lifetime, Stats};

#[derive(Debug)]
pub struct Session {
    pub fish: u32,
    pub failed: u32,
    pub fruits: u32,
    pub bait_purchased: u32,
    pub restarts: u32,
    pub last_fruit: Option<String>,
    pub last_spawn: Option<String>,
    pub since_progress_webhook: u32,
    pub since_purchase: u32,
    pub last_spawn_alert: Option<Instant>,
    outcomes: VecDeque<bool>,
    started: Instant,
    paused_at: Option<Instant>,
    paused_total: Duration,
    base: Lifetime,
}

impl Session {
    pub fn new() -> Self {
        Self::with_base(Lifetime::default())
    }

    pub fn with_base(base: Lifetime) -> Self {
        Self {
            fish: 0,
            failed: 0,
            fruits: 0,
            bait_purchased: 0,
            restarts: 0,
            last_fruit: None,
            last_spawn: None,
            since_progress_webhook: 0,
            since_purchase: 0,
            last_spawn_alert: None,
            outcomes: VecDeque::with_capacity(10),
            started: Instant::now(),
            paused_at: None,
            paused_total: Duration::ZERO,
            base,
        }
    }

    pub fn lifetime(&self) -> Lifetime {
        Lifetime {
            fish: self.base.fish + self.fish,
            failed: self.base.failed + self.failed,
            fruits: self.base.fruits + self.fruits,
            bait_purchased: self.base.bait_purchased + self.bait_purchased,
            runtime_s: self.base.runtime_s + self.runtime().as_secs(),
            sessions: self.base.sessions,
            last_fruit: self.last_fruit.clone().or_else(|| self.base.last_fruit.clone()),
            last_spawn: self.last_spawn.clone().or_else(|| self.base.last_spawn.clone()),
        }
    }

    pub fn next_session(&self) -> Session {
        let mut base = self.lifetime();
        base.sessions += 1;
        Session::with_base(base)
    }

    pub fn record(&mut self, caught: bool) {
        if self.outcomes.len() == 10 {
            self.outcomes.pop_front();
        }
        self.outcomes.push_back(caught);
        if caught {
            self.fish += 1;
            self.since_progress_webhook += 1;
            self.since_purchase += 1;
        }
    }

    pub fn record_failed(&mut self) {
        self.record(false);
        self.failed += 1;
    }

    pub fn success_rate(&self) -> f32 {
        if self.outcomes.is_empty() {
            return 0.8;
        }
        self.outcomes.iter().filter(|&&c| c).count() as f32 / self.outcomes.len() as f32
    }

    /// How long to wait for a bite. Never shortened after failures: a wait shorter than the
    /// game's bite time pulls every cast in too early, and each of those counts as a failure.
    pub fn bite_timeout(base: f32) -> f32 {
        base * 1.3
    }

    /// Casts in a row that ended without a catch.
    pub fn misses_in_a_row(&self) -> usize {
        self.outcomes.iter().rev().take_while(|&&c| !c).count()
    }

    pub fn pause(&mut self) {
        if self.paused_at.is_none() {
            self.paused_at = Some(Instant::now());
        }
    }

    pub fn resume(&mut self) {
        if let Some(p) = self.paused_at.take() {
            self.paused_total += p.elapsed();
        }
    }

    pub fn runtime(&self) -> Duration {
        let end = self.paused_at.unwrap_or_else(Instant::now);
        end.duration_since(self.started).saturating_sub(self.paused_total)
    }

    pub fn stats(&self) -> Stats {
        Stats {
            fish: self.fish,
            failed: self.failed,
            fruits: self.fruits,
            bait_purchased: self.bait_purchased,
            success_rate: self.success_rate(),
            runtime_s: self.runtime().as_secs(),
            restarts: self.restarts,
            last_fruit: self.last_fruit.clone(),
            last_spawn: self.last_spawn.clone(),
            total: self.lifetime(),
        }
    }
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn misses_in_a_row_reset_on_a_catch() {
        let mut s = Session::new();
        assert_eq!(s.misses_in_a_row(), 0);
        s.record(true);
        s.record(false);
        s.record(false);
        assert_eq!(s.misses_in_a_row(), 2);
        s.record(true);
        assert_eq!(s.misses_in_a_row(), 0);
    }
}
