//! Minimal civil-date arithmetic (proleptic Gregorian), enough for a calendar.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct DateTime {
    pub date: Date,
    pub h: u32,
    pub min: u32,
}

impl Date {
    pub fn new(y: i32, m: u32, d: u32) -> Self {
        Self { y, m, d }
    }
    /// Days since 1970-01-01.
    pub fn days(self) -> i64 {
        let y = self.y as i64 - (self.m <= 2) as i64;
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * ((self.m as i64 + 9) % 12) + 2) / 5 + self.d as i64 - 1;
        era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
    }
    pub fn from_days(z: i64) -> Self {
        let z = z + 719468;
        let era = z.div_euclid(146097);
        let doe = z.rem_euclid(146097);
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        Self { y: (yoe + era * 400 + (m <= 2) as i64) as i32, m, d: (doy - (153 * mp + 2) / 5 + 1) as u32 }
    }
    /// Monday is 0.
    pub fn weekday(self) -> usize {
        (self.days() + 3).rem_euclid(7) as usize
    }
    pub fn days_in_month(self) -> u32 {
        (self.add_months(1).first().days() - self.first().days()) as u32
    }
    pub fn first(self) -> Self {
        Self { d: 1, ..self }
    }
    /// First day of the month `n` months away.
    pub fn add_months(self, n: i32) -> Self {
        let t = self.y * 12 + self.m as i32 - 1 + n;
        Self { y: t.div_euclid(12), m: t.rem_euclid(12) as u32 + 1, d: 1 }
    }
    pub fn add_days(self, n: i64) -> Self {
        Self::from_days(self.days() + n)
    }
}

impl DateTime {
    /// Minutes since the epoch in local time.
    pub fn minutes(self) -> i64 {
        self.date.days() * 1440 + self.h as i64 * 60 + self.min as i64
    }
    pub fn from_minutes(t: i64) -> Self {
        let r = t.rem_euclid(1440) as u32;
        Self { date: Date::from_days(t.div_euclid(1440)), h: r / 60, min: r % 60 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates() {
        assert_eq!(Date::new(1970, 1, 1).days(), 0);
        assert_eq!(Date::new(1970, 1, 1).weekday(), 3);
        assert_eq!(Date::new(2026, 12, 22).weekday(), 1);
        assert_eq!(Date::new(2028, 2, 5).days_in_month(), 29);
        assert_eq!(Date::new(2100, 2, 5).days_in_month(), 28);
        assert_eq!(Date::new(2026, 12, 31).add_days(1), Date::new(2027, 1, 1));
        assert_eq!(Date::new(2026, 1, 31).add_months(-1), Date::new(2025, 12, 1));
    }

    #[test]
    fn round_trips_over_centuries() {
        for z in (-200_000..200_000).step_by(37) {
            assert_eq!(Date::from_days(z).days(), z);
        }
        let t = DateTime { date: Date::new(2026, 12, 22), h: 23, min: 59 };
        assert_eq!(DateTime::from_minutes(t.minutes()), t);
    }
}
