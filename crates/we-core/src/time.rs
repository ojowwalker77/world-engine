//! Fixed-step time. The sim only ever advances in whole ticks; wall-clock time is the driver's
//! business and never enters the world.

use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Index of a simulation step. Tick 0 is the state right after the world is built.
#[derive(
    Resource,
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
)]
pub struct Tick(pub u64);

impl Tick {
    pub fn next(self) -> Tick {
        Tick(self.0 + 1)
    }
}

/// Turns real elapsed time into a whole number of ticks to run. Used by drivers (the Godot view,
/// a headless runner in real time); never read by systems.
#[derive(Clone, Debug)]
pub struct FixedClock {
    step: Duration,
    accumulated: Duration,
    /// Ticks per real step, e.g. 1 = normal, 4 = fast. 0 = paused.
    pub speed: u32,
    /// Upper bound on ticks per `advance`, so a slow frame cannot snowball (spiral of death).
    pub max_ticks_per_advance: u32,
}

impl FixedClock {
    pub fn new(ticks_per_second: u32) -> Self {
        assert!(ticks_per_second > 0);
        Self {
            step: Duration::from_nanos(1_000_000_000 / ticks_per_second as u64),
            accumulated: Duration::ZERO,
            speed: 1,
            max_ticks_per_advance: 8,
        }
    }

    pub fn step(&self) -> Duration {
        self.step
    }

    /// Add real elapsed time, get how many ticks to run now.
    pub fn advance(&mut self, real: Duration) -> u32 {
        if self.speed == 0 {
            return 0;
        }
        self.accumulated += real * self.speed;
        let mut ticks = 0;
        while self.accumulated >= self.step && ticks < self.max_ticks_per_advance {
            self.accumulated -= self.step;
            ticks += 1;
        }
        if ticks == self.max_ticks_per_advance {
            // Drop the backlog instead of trying to catch up forever.
            self.accumulated = Duration::ZERO;
        }
        ticks
    }

    /// Fraction of the next tick already elapsed, for interpolating the view.
    pub fn alpha(&self) -> f32 {
        self.accumulated.as_secs_f32() / self.step.as_secs_f32()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_counts_whole_ticks() {
        let mut c = FixedClock::new(20); // 50 ms per tick
        assert_eq!(c.advance(Duration::from_millis(49)), 0);
        assert_eq!(c.advance(Duration::from_millis(1)), 1);
        assert_eq!(c.advance(Duration::from_millis(120)), 2);
        c.speed = 0;
        assert_eq!(c.advance(Duration::from_secs(1)), 0);
    }

    #[test]
    fn clock_drops_backlog() {
        let mut c = FixedClock::new(20);
        assert_eq!(c.advance(Duration::from_secs(10)), 8);
        assert_eq!(c.advance(Duration::ZERO), 0);
    }
}
