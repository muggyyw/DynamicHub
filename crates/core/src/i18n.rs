//! Localisation. All user-visible text lives in `strings.txt`: `key = English | Türkçe`.
use std::{collections::HashMap, sync::OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Tr,
}

static SOURCE: &str = include_str!("strings.txt");

fn table() -> &'static HashMap<&'static str, (&'static str, &'static str)> {
    static T: OnceLock<HashMap<&str, (&str, &str)>> = OnceLock::new();
    T.get_or_init(|| {
        SOURCE
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let (k, v) = l.split_once(" = ")?;
                let (en, tr) = v.split_once(" | ")?;
                Some((k.trim(), (en.trim(), tr.trim())))
            })
            .collect()
    })
}

/// Falls back to English, then to an empty text (used for optional descriptions).
pub fn tr(l: Lang, key: &str) -> &'static str {
    match table().get(key) {
        Some((en, tr)) if l == Lang::Tr => if tr.is_empty() { en } else { tr },
        Some((en, _)) => en,
        None => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::WIDGETS;

    #[test]
    fn every_line_is_complete_and_unique() {
        let lines: Vec<_> = SOURCE.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
        assert_eq!(lines.len(), table().len(), "malformed or duplicate line");
        for (k, (en, tr)) in table() {
            assert!(!en.is_empty() && !tr.is_empty(), "{k}");
            assert_eq!(en.matches("{}").count(), tr.matches("{}").count(), "{k}");
        }
    }

    #[test]
    fn widgets_are_described() {
        for w in &WIDGETS {
            for k in [format!("widget.{}", w.key), format!("widget.{}.desc", w.key)] {
                assert!(table().contains_key(k.as_str()), "{k}");
            }
        }
    }

    /// Every key the interface mentions must exist.
    #[test]
    fn interface_uses_only_known_keys() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src");
        let mut missing = Vec::new();
        for f in ["app.rs", "discord.rs", "panels.rs", "settings.rs"] {
            let s = std::fs::read_to_string(format!("{dir}/{f}")).unwrap();
            for part in s.split('"').skip(1).step_by(2) {
                let known = part.split('.').next().is_some_and(|p| {
                    ["set", "pr", "adv", "ab", "dc", "in", "nt", "tr", "dl", "clip", "shelf", "timer", "media", "sys", "cal", "app", "key", "tray",
                     "battery", "audio", "mic", "task", "launch", "click", "fs", "mon", "align", "idle", "theme", "unit", "w", "lang", "time"].contains(&p)
                });
                let looks = part.contains('.') && !part.contains(['{', ' ', '/']) && !part.ends_with(".rs") && !part.ends_with(".json");
                let ids = part.starts_with("w.") && !["w.hide", "w.show", "w.priority"].contains(&part);
                if known && looks && !ids && !table().contains_key(part) {
                    missing.push(part.to_owned());
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
    }
}
