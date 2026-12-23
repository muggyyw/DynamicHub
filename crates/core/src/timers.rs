//! Timers, stopwatch and focus sessions. State is stored as wall-clock deadlines, so
//! nothing has to run while they count and sleep or restarts do not matter.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Countdown,
    Focus,
    Break,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Run {
    /// Unix milliseconds.
    Until(u64),
    Paused { left: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timer {
    pub id: u32,
    pub kind: Kind,
    pub label: String,
    pub total: u64,
    run: Run,
}

impl Timer {
    pub fn left(&self, now: u64) -> u64 {
        match self.run {
            Run::Until(t) => t.saturating_sub(now),
            Run::Paused { left } => left,
        }
    }
    pub fn running(&self) -> bool {
        matches!(self.run, Run::Until(_))
    }
    pub fn progress(&self, now: u64) -> f32 {
        1.0 - self.left(now) as f32 / self.total.max(1) as f32
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stopwatch {
    started: Option<u64>,
    banked: u64,
    pub laps: Vec<u64>,
}

impl Stopwatch {
    pub fn elapsed(&self, now: u64) -> u64 {
        self.banked + self.started.map_or(0, |s| now.saturating_sub(s))
    }
    pub fn running(&self) -> bool {
        self.started.is_some()
    }
    pub fn toggle(&mut self, now: u64) {
        match self.started.take() {
            Some(s) => self.banked += now.saturating_sub(s),
            None => self.started = Some(now),
        }
    }
    pub fn lap(&mut self, now: u64) {
        if self.running() && self.laps.len() < 99 {
            self.laps.push(self.elapsed(now));
        }
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

pub const MAX_TIMERS: usize = 20;
pub const MAX_MS: u64 = 99 * 3_600_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timers {
    pub list: Vec<Timer>,
    pub stopwatch: Stopwatch,
    /// Finished focus sessions in the current cycle; every fourth break is long.
    pub rounds: u32,
    next_id: u32,
}

impl Timers {
    pub fn start(&mut self, kind: Kind, ms: u64, label: &str, now: u64) -> Option<u32> {
        if self.list.len() >= MAX_TIMERS || ms == 0 || ms > MAX_MS {
            return None;
        }
        self.next_id += 1;
        self.list.push(Timer { id: self.next_id, kind, label: label.into(), total: ms, run: Run::Until(now + ms) });
        Some(self.next_id)
    }

    fn get(&mut self, id: u32) -> Option<&mut Timer> {
        self.list.iter_mut().find(|t| t.id == id)
    }

    pub fn toggle(&mut self, id: u32, now: u64) {
        if let Some(t) = self.get(id) {
            t.run = match t.run {
                Run::Until(_) => Run::Paused { left: t.left(now) },
                Run::Paused { left } => Run::Until(now + left),
            };
        }
    }

    /// Back to the full duration, keeping it running or paused.
    pub fn reset(&mut self, id: u32, now: u64) {
        if let Some(t) = self.get(id) {
            t.run = if t.running() { Run::Until(now + t.total) } else { Run::Paused { left: t.total } };
        }
    }

    pub fn remove(&mut self, id: u32) {
        self.list.retain(|t| t.id != id);
    }

    /// Removes and returns everything that has finished, earliest first.
    pub fn take_finished(&mut self, now: u64) -> Vec<Timer> {
        let (mut done, rest): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.list).into_iter().partition(|t| t.running() && t.left(now) == 0);
        self.list = rest;
        done.sort_by_key(|t| if let Run::Until(u) = t.run { u } else { 0 });
        self.rounds += done.iter().filter(|t| t.kind == Kind::Focus).count() as u32;
        done
    }

    /// The one moment that needs a wake-up.
    pub fn next_deadline(&self) -> Option<u64> {
        self.list.iter().filter_map(|t| if let Run::Until(u) = t.run { Some(u) } else { None }).min()
    }

    /// The timer worth showing: the running one that ends first, else a paused one.
    pub fn featured(&self, now: u64) -> Option<&Timer> {
        self.list.iter().min_by_key(|t| (!t.running(), t.left(now)))
    }

    pub fn break_minutes(&self, short: u32) -> u32 {
        if self.rounds > 0 && self.rounds % 4 == 0 { short * 3 } else { short }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_accurate_across_sleep() {
        let mut t = Timers::default();
        t.start(Kind::Countdown, 60_000, "", 1_000).unwrap();
        assert_eq!(t.next_deadline(), Some(61_000));
        // The machine sleeps for 40 seconds; nothing ticked in between.
        assert_eq!(t.list[0].left(41_000), 20_000);
        assert!(t.take_finished(60_999).is_empty());
        // It sleeps through the end.
        assert_eq!(t.take_finished(500_000).len(), 1);
        assert_eq!(t.next_deadline(), None);
    }

    #[test]
    fn pause_resume_reset() {
        let mut t = Timers::default();
        let id = t.start(Kind::Countdown, 10_000, "", 0).unwrap();
        t.toggle(id, 4_000);
        assert_eq!((t.list[0].left(99_000), t.next_deadline()), (6_000, None));
        t.toggle(id, 100_000);
        assert_eq!(t.next_deadline(), Some(106_000));
        t.reset(id, 101_000);
        assert_eq!(t.list[0].left(101_000), 10_000);
    }

    #[test]
    fn survives_restart() {
        let mut t = Timers::default();
        t.start(Kind::Focus, 5_000, "çay", 0);
        t.stopwatch.toggle(0);
        let mut back: Timers = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(back, t);
        assert_eq!(back.stopwatch.elapsed(3_000), 3_000);
        assert_eq!(back.take_finished(9_000)[0].label, "çay");
        assert_eq!(back.rounds, 1);
    }

    #[test]
    fn stopwatch_accumulates() {
        let mut s = Stopwatch::default();
        s.toggle(0);
        s.lap(500);
        s.toggle(1_000);
        s.toggle(5_000);
        assert_eq!(s.elapsed(6_000), 2_000);
        assert_eq!(s.laps, [500]);
        s.reset();
        assert_eq!(s.elapsed(9_000), 0);
    }

    #[test]
    fn limits_and_long_break() {
        let mut t = Timers::default();
        assert!(t.start(Kind::Countdown, 0, "", 0).is_none());
        assert!(t.start(Kind::Countdown, MAX_MS + 1, "", 0).is_none());
        for _ in 0..50 {
            t.start(Kind::Countdown, 1, "", 0);
        }
        assert_eq!(t.list.len(), MAX_TIMERS);
        t.rounds = 4;
        assert_eq!(t.break_minutes(5), 15);
    }
}
