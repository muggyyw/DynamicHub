//! Locale-aware numbers, dates and durations.
use crate::{datetime::{Date, DateTime}, i18n::{Lang, tr}};

pub fn decimal(v: f64, digits: usize, l: Lang) -> String {
    let s = format!("{v:.digits$}");
    if l == Lang::Tr { s.replace('.', ",") } else { s }
}

pub fn percent(v: f32, l: Lang) -> String {
    let n = (v * 100.0).round() as i32;
    if l == Lang::Tr { format!("%{n}") } else { format!("{n}%") }
}

pub fn bytes(n: u64, l: Lang) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (n as f64, 0);
    while v >= 999.5 && i < 4 {
        v /= 1024.0;
        i += 1;
    }
    let digits = if i == 0 || v >= 100.0 { 0 } else { 1 };
    format!("{} {}", decimal(v, digits, l), U[i])
}

pub fn rate(n: f64, l: Lang) -> String {
    format!("{}/{}", bytes(n.max(0.0) as u64, l), if l == Lang::Tr { "sn" } else { "s" })
}

/// `4:05` or `1:04:05`.
pub fn clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// Counting down shows the second that is still running.
pub fn countdown(ms: u64) -> String {
    clock(ms.div_ceil(1000))
}

/// Rough duration in words: `2 h 5 min`.
pub fn duration(secs: u64, l: Lang) -> String {
    let (d, h, m) = (secs / 86400, secs / 3600 % 24, secs / 60 % 60);
    let (ud, uh, um, us) = if l == Lang::Tr { ("g", "sa", "dk", "sn") } else { ("d", "h", "min", "s") };
    if d > 0 {
        format!("{d} {ud} {h} {uh}")
    } else if h > 0 {
        format!("{h} {uh} {m} {um}")
    } else if m > 0 {
        format!("{m} {um}")
    } else {
        format!("{secs} {us}")
    }
}

pub fn time(h: u32, m: u32, h24: bool) -> String {
    if h24 {
        format!("{h:02}:{m:02}")
    } else {
        format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" })
    }
}

pub fn month(m: u32, l: Lang) -> &'static str {
    tr(l, MONTHS[(m.clamp(1, 12) - 1) as usize])
}
const MONTHS: [&str; 12] = [
    "month.1", "month.2", "month.3", "month.4", "month.5", "month.6",
    "month.7", "month.8", "month.9", "month.10", "month.11", "month.12",
];

pub fn weekday(i: usize, l: Lang) -> &'static str {
    const D: [&str; 7] = ["day.0", "day.1", "day.2", "day.3", "day.4", "day.5", "day.6"];
    tr(l, D[i % 7])
}

pub fn weekday_short(i: usize, l: Lang) -> &'static str {
    const D: [&str; 7] = ["day.s0", "day.s1", "day.s2", "day.s3", "day.s4", "day.s5", "day.s6"];
    tr(l, D[i % 7])
}

pub fn date_long(d: Date, l: Lang) -> String {
    let (w, m) = (weekday(d.weekday(), l), month(d.m, l));
    if l == Lang::Tr { format!("{} {m} {w}", d.d) } else { format!("{w}, {m} {}", d.d) }
}

pub fn date_short(d: Date, l: Lang) -> String {
    let m: String = month(d.m, l).chars().take(3).collect();
    if l == Lang::Tr { format!("{} {m}", d.d) } else { format!("{m} {}", d.d) }
}

pub fn when(t: DateTime, today: Date, h24: bool, l: Lang) -> String {
    let c = time(t.h, t.min, h24);
    match t.date.days() - today.days() {
        0 => format!("{} {c}", tr(l, "today")),
        1 => format!("{} {c}", tr(l, "tomorrow")),
        _ => format!("{} {c}", date_short(t.date, l)),
    }
}

/// Parses `HH:MM`, `9.30` or `9`; `None` when it is not a time of day.
pub fn parse_time(s: &str) -> Option<(u32, u32)> {
    let mut p = s.trim().splitn(2, [':', '.']);
    let h = p.next()?.trim().parse().ok()?;
    let m = p.next().map_or(Some(0), |m| m.trim().parse().ok())?;
    (h < 24 && m < 60).then_some((h, m))
}

/// Parses minutes (`25`, `2.5`, `2,5`) or `h:mm:ss` / `m:ss` to milliseconds.
pub fn parse_duration(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.contains(':') {
        let p: Option<Vec<u64>> = s.split(':').map(|x| x.trim().parse().ok().filter(|v| *v < 10_000)).collect();
        let p = p?;
        return (p.len() <= 3).then(|| p.iter().fold(0, |a, x| a * 60 + x) * 1000).filter(|v| *v > 0);
    }
    let m: f64 = s.replace(',', ".").parse().ok()?;
    (m > 0.0 && m <= 6000.0).then_some((m * 60_000.0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Lang::{En, Tr};

    #[test]
    fn localised_numbers() {
        assert_eq!(bytes(1536, En), "1.5 KB");
        assert_eq!(bytes(1536, Tr), "1,5 KB");
        assert_eq!(bytes(1023, En), "1.0 KB");
        assert_eq!(bytes(0, En), "0 B");
        assert_eq!((percent(0.42, En), percent(0.42, Tr)), ("42%".into(), "%42".into()));
    }

    #[test]
    fn localised_dates() {
        let d = Date::new(2026, 12, 22);
        assert_eq!(date_long(d, En), "Tuesday, December 22");
        assert_eq!(date_long(d, Tr), "22 Aralık Salı");
        assert_eq!(time(0, 5, false), "12:05 AM");
        assert_eq!(time(13, 5, true), "13:05");
    }

    #[test]
    fn durations() {
        assert_eq!((clock(65), clock(3665)), ("1:05".into(), "1:01:05".into()));
        assert_eq!(countdown(59_001), "1:00");
        assert_eq!(duration(93_600, Tr), "1 g 2 sa");
        assert_eq!(parse_duration("2,5"), Some(150_000));
        assert_eq!(parse_duration("1:30"), Some(90_000));
        assert_eq!(parse_duration("1:00:00"), Some(3_600_000));
        for bad in ["", "0", "-3", "abc", "1:2:3:4", "1e99", "NaN"] {
            assert_eq!(parse_duration(bad), None, "{bad}");
        }
        assert_eq!(parse_time("9.30"), Some((9, 30)));
        assert_eq!(parse_time("24:00"), None);
    }
}
