//! Local calendar events and reminders. Times are local minutes since the epoch.
use crate::datetime::{Date, DateTime};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminder {
    pub id: u32,
    pub title: String,
    pub at: i64,
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reminders {
    pub items: Vec<Reminder>,
    next_id: u32,
}

pub const MAX: usize = 500;

impl Reminders {
    pub fn add(&mut self, title: &str, at: DateTime) -> bool {
        let title: String = title.trim().chars().take(200).collect();
        if title.is_empty() || self.items.len() >= MAX {
            return false;
        }
        self.next_id += 1;
        self.items.push(Reminder { id: self.next_id, title, at: at.minutes(), done: false });
        self.items.sort_by_key(|r| r.at);
        true
    }
    pub fn remove(&mut self, id: u32) {
        self.items.retain(|r| r.id != id);
    }
    pub fn on_day(&self, d: Date) -> impl Iterator<Item = &Reminder> {
        let start = d.days() * 1440;
        self.items.iter().filter(move |r| (start..start + 1440).contains(&r.at))
    }
    pub fn upcoming(&self, now: i64) -> impl Iterator<Item = &Reminder> {
        self.items.iter().filter(move |r| r.at >= now)
    }
    /// Marks and returns everything due, including what was missed during sleep.
    pub fn take_due(&mut self, now: i64) -> Vec<Reminder> {
        self.items
            .iter_mut()
            .filter(|r| !r.done && r.at <= now)
            .map(|r| {
                r.done = true;
                r.clone()
            })
            .collect()
    }
    pub fn next_deadline(&self) -> Option<i64> {
        self.items.iter().filter(|r| !r.done).map(|r| r.at).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_once_and_in_order() {
        let day = Date::new(2026, 12, 22);
        let at = |h| DateTime { date: day, h, min: 0 };
        let mut r = Reminders::default();
        assert!(!r.add("  ", at(9)));
        r.add("late", at(18));
        r.add("early", at(9));
        assert_eq!(r.next_deadline(), Some(at(9).minutes()));
        assert_eq!(r.take_due(at(12).minutes())[0].title, "early");
        assert!(r.take_due(at(12).minutes()).is_empty());
        assert_eq!(r.on_day(day).count(), 2);
        assert_eq!(r.upcoming(at(12).minutes()).count(), 1);
        assert_eq!(r.on_day(day.add_days(1)).count(), 0);
    }
}
