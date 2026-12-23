//! Which live activity the capsule shows. Temporary activities expire and always
//! give way again to the persistent ones beneath them.
use crate::widgets::WidgetId;

#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    /// Stable identity: posting the same key updates in place.
    pub key: String,
    pub widget: WidgetId,
    pub priority: i32,
    /// `None` persists until removed.
    pub expires_at: Option<u64>,
}

/// An automatic switch waits this long, so quick changes never make the capsule flicker.
pub const MIN_DWELL_MS: u64 = 900;
const MAX_ACTIVITIES: usize = 32;

#[derive(Default)]
pub struct ActivityManager {
    items: Vec<(Activity, u64)>,
    seq: u64,
    shown: Option<String>,
    shown_since: u64,
    pinned: Option<String>,
    prefer: Option<WidgetId>,
}

impl ActivityManager {
    pub fn post(&mut self, a: Activity, now: u64) {
        if let Some((old, _)) = self.items.iter_mut().find(|(i, _)| i.key == a.key) {
            *old = a;
        } else {
            self.seq += 1;
            self.items.push((a, self.seq));
            if self.items.len() > MAX_ACTIVITIES {
                // Bounded: drop the least important, oldest entry.
                if let Some(i) = (0..self.items.len()).min_by_key(|&i| (self.items[i].0.priority, self.items[i].1)) {
                    self.items.remove(i);
                }
            }
        }
        self.tick(now);
    }

    pub fn remove(&mut self, key: &str, now: u64) {
        self.items.retain(|(a, _)| a.key != key);
        self.tick(now);
    }

    pub fn remove_widget(&mut self, w: WidgetId, now: u64) {
        self.items.retain(|(a, _)| a.widget != w);
        self.tick(now);
    }

    /// This widget's activity goes before other lasting ones; short ones still show.
    pub fn prefer(&mut self, w: Option<WidgetId>, now: u64) {
        if self.prefer != w {
            self.prefer = w;
            self.pinned = None;
            self.tick(now);
        }
    }
    pub fn has(&self, w: WidgetId) -> bool {
        self.items.iter().any(|(a, _)| a.widget == w)
    }

    fn best(&self) -> Option<&Activity> {
        let rank = |a: &Activity| match self.prefer {
            Some(_) if a.expires_at.is_some() => 2,
            Some(p) if p == a.widget => 1,
            _ => 0,
        };
        self.items.iter().max_by_key(|(a, s)| (rank(a), a.priority, *s)).map(|(a, _)| a)
    }

    fn get(&self, key: &str) -> Option<&Activity> {
        self.items.iter().find(|(a, _)| a.key == key).map(|(a, _)| a)
    }

    /// Expires and re-evaluates. Returns whether the primary activity changed.
    pub fn tick(&mut self, now: u64) -> bool {
        self.items.retain(|(a, _)| a.expires_at.is_none_or(|t| t > now));
        if self.pinned.as_ref().is_some_and(|k| self.get(k).is_none()) {
            self.pinned = None;
        }
        let before = self.shown.clone();
        let current = self.shown.as_ref().and_then(|k| self.get(k)).map(|a| a.priority);
        let next = self.pinned.clone().or_else(|| self.best().map(|a| a.key.clone()));
        let locked = current.is_some() && self.pinned.is_none() && now.saturating_sub(self.shown_since) < MIN_DWELL_MS;
        if next != self.shown && !locked {
            self.shown = next;
            self.shown_since = now;
        }
        before != self.shown
    }

    pub fn primary(&self) -> Option<&Activity> {
        self.shown.as_ref().and_then(|k| self.get(k))
    }

    /// Everything else, most important first, one entry per widget (grouping).
    pub fn secondary(&self) -> Vec<&Activity> {
        let p = self.primary();
        let mut v: Vec<_> = self.items.iter().filter(|(a, _)| p.is_none_or(|p| p.widget != a.widget)).collect();
        v.sort_by_key(|(a, s)| std::cmp::Reverse((a.priority, *s)));
        let mut out: Vec<&Activity> = Vec::new();
        for (a, _) in v {
            if !out.iter().any(|o| o.widget == a.widget) {
                out.push(a);
            }
        }
        out
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// User-driven switch: immediate, and sticks until that activity ends.
    pub fn cycle(&mut self, now: u64) {
        let mut order: Vec<_> = self.items.iter().map(|(a, s)| (a.widget, *s, a.key.clone())).collect();
        order.sort_by_key(|(_, s, _)| *s);
        let mut seen = Vec::new();
        order.retain(|(w, _, k)| {
            let keep = self.shown.as_deref() == Some(k) || !seen.contains(w);
            seen.push(*w);
            keep
        });
        if order.len() < 2 {
            return;
        }
        let i = order.iter().position(|(_, _, k)| Some(k) == self.shown.as_ref()).unwrap_or(0);
        self.pinned = Some(order[(i + 1) % order.len()].2.clone());
        self.shown = self.pinned.clone();
        self.shown_since = now;
    }

    /// When `tick` must next run; `None` means nothing is pending and no timer is needed.
    pub fn next_deadline(&self, now: u64) -> Option<u64> {
        let expiry = self.items.iter().filter_map(|(a, _)| a.expires_at).min();
        let waiting = self.pinned.is_none() && self.best().map(|a| &a.key) != self.shown.as_ref();
        let dwell = waiting.then(|| (self.shown_since + MIN_DWELL_MS).max(now + 1));
        [expiry, dwell].into_iter().flatten().min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(key: &str, w: WidgetId, priority: i32, expires_at: Option<u64>) -> Activity {
        Activity { key: key.into(), widget: w, priority, expires_at }
    }

    #[test]
    fn temporary_activity_yields_back_to_persistent_one() {
        let mut m = ActivityManager::default();
        m.post(act("media", WidgetId::Media, 50, None), 0);
        m.post(act("power", WidgetId::Battery, 80, Some(4000)), 1000);
        assert_eq!(m.primary().unwrap().key, "power");
        assert_eq!(m.next_deadline(1000), Some(4000));
        assert!(m.tick(4000));
        assert_eq!(m.primary().unwrap().key, "media");
        assert_eq!(m.next_deadline(4000), None, "no timer while nothing is pending");
    }

    #[test]
    fn preferred_widget_leads_but_short_activities_still_show() {
        let mut m = ActivityManager::default();
        m.post(act("media", WidgetId::Media, 50, None), 0);
        m.post(act("t", WidgetId::Timers, 40, None), 0);
        m.prefer(Some(WidgetId::Timers), 5000);
        assert_eq!(m.primary().unwrap().key, "t");
        m.post(act("volume", WidgetId::Audio, 30, Some(9000)), 7000);
        assert_eq!(m.primary().unwrap().key, "volume");
        m.tick(9000);
        assert_eq!(m.primary().unwrap().key, "t");
    }

    #[test]
    fn rapid_changes_do_not_flicker() {
        let mut m = ActivityManager::default();
        m.post(act("a", WidgetId::Media, 10, None), 0);
        m.post(act("b", WidgetId::Timers, 20, None), 100);
        assert_eq!(m.primary().unwrap().key, "a", "held for the dwell time");
        assert_eq!(m.next_deadline(100), Some(MIN_DWELL_MS));
        m.tick(MIN_DWELL_MS);
        assert_eq!(m.primary().unwrap().key, "b");
        m.remove("b", 950);
        assert_eq!(m.primary().unwrap().key, "a", "a finished activity leaves at once");
    }

    #[test]
    fn simultaneous_activities_are_grouped_and_ordered() {
        let mut m = ActivityManager::default();
        m.post(act("media", WidgetId::Media, 50, None), 0);
        m.post(act("t1", WidgetId::Timers, 40, None), 0);
        m.post(act("t2", WidgetId::Timers, 41, None), 0);
        m.post(act("dl", WidgetId::Transfers, 45, None), 0);
        let s: Vec<_> = m.secondary().iter().map(|a| a.key.clone()).collect();
        assert_eq!(s, ["dl", "t2"]);
    }

    #[test]
    fn user_choice_sticks_until_it_ends() {
        let mut m = ActivityManager::default();
        m.post(act("media", WidgetId::Media, 50, None), 0);
        m.post(act("t", WidgetId::Timers, 40, None), 0);
        m.cycle(10);
        assert_eq!(m.primary().unwrap().key, "t");
        m.tick(100_000);
        assert_eq!(m.primary().unwrap().key, "t");
        m.remove("t", 100_001);
        assert_eq!(m.primary().unwrap().key, "media");
    }

    #[test]
    fn updating_keeps_a_single_entry_and_the_store_is_bounded() {
        let mut m = ActivityManager::default();
        for i in 0..200 {
            m.post(act("same", WidgetId::Media, i, None), 0);
        }
        assert_eq!(m.len(), 1);
        for i in 0..200 {
            m.post(act(&format!("k{i}"), WidgetId::Media, i, None), 0);
        }
        assert_eq!(m.len(), MAX_ACTIVITIES);
    }
}
