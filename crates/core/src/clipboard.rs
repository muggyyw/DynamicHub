//! Clipboard history model. Encryption and image files are handled by the caller;
//! this module decides what is kept.
use serde::{Deserialize, Serialize};

pub const MAX_TEXT_BYTES: usize = 256 * 1024;
pub const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;
/// Upper bound for everything stored together.
pub const MAX_TOTAL_BYTES: usize = 96 * 1024 * 1024;

/// Applications set these to ask clipboard tools not to record an item.
pub const SENSITIVE_FORMATS: [&str; 3] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "Clipboard Viewer Ignore",
    "CanIncludeInClipboardHistory",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Content {
    Text(String),
    Files(Vec<String>),
    /// The pixels live in an encrypted file named after the entry id.
    Image { w: u32, h: u32, bytes: usize, hash: u64 },
}

impl Content {
    fn size(&self) -> usize {
        match self {
            Self::Text(t) => t.len(),
            Self::Files(f) => f.iter().map(|s| s.len()).sum(),
            Self::Image { bytes, .. } => *bytes,
        }
    }
    pub fn preview(&self) -> String {
        match self {
            Self::Text(t) => {
                // Enough for one line; texts can be hundreds of kilobytes long.
                let t = t.trim_start();
                let t = t.char_indices().nth(2000).map_or(t, |(i, _)| &t[..i]);
                let mut s: String = t.split_whitespace().take(40).collect::<Vec<_>>().join(" ");
                if let Some((i, _)) = s.char_indices().nth(160) {
                    s.truncate(i);
                }
                s
            }
            Self::Files(f) => f.iter().map(|p| crate::shelf::file_name(p)).collect::<Vec<_>>().join(", "),
            Self::Image { w, h, .. } => format!("{w} × {h}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub content: Content,
    pub at: u64,
    pub pinned: bool,
    /// Executable name of the source, when Windows reports one.
    pub app: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    /// Newest first.
    pub items: Vec<Entry>,
    next_id: u64,
    /// Grows with every change, so results derived from the entries can be kept.
    #[serde(skip)]
    rev: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub count: usize,
    pub max_age_ms: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Added {
    New(u64),
    /// Already known; moved to the top.
    Existing(u64),
    Rejected,
}

impl History {
    /// The caller must delete image files of the ids returned by `prune`.
    pub fn add(&mut self, content: Content, app: Option<String>, now: u64) -> Added {
        let ok = match &content {
            Content::Text(t) => !t.trim().is_empty() && t.len() <= MAX_TEXT_BYTES,
            Content::Files(f) => !f.is_empty() && f.len() <= 1000,
            Content::Image { bytes, .. } => *bytes <= MAX_IMAGE_BYTES,
        };
        if !ok {
            return Added::Rejected;
        }
        self.rev += 1;
        if let Some(i) = self.items.iter().position(|e| e.content == content) {
            let mut e = self.items.remove(i);
            e.at = now;
            let id = e.id;
            self.items.insert(0, e);
            return Added::Existing(id);
        }
        self.next_id += 1;
        self.items.insert(0, Entry { id: self.next_id, content, at: now, pinned: false, app });
        Added::New(self.next_id)
    }

    /// Applies age, count and size limits; pinned entries are exempt from age and count.
    pub fn prune(&mut self, l: Limits, now: u64) -> Vec<u64> {
        let (mut n, mut total, mut gone) = (0, 0, Vec::new());
        total += self.items.iter().filter(|e| e.pinned).map(|e| e.content.size()).sum::<usize>();
        self.items.retain(|e| {
            let keep = e.pinned || {
                n += 1;
                total += e.content.size();
                n <= l.count && now.saturating_sub(e.at) <= l.max_age_ms && total <= MAX_TOTAL_BYTES
            };
            if !keep {
                gone.push(e.id);
            }
            keep
        });
        self.rev += !gone.is_empty() as u64;
        gone
    }

    pub fn remove(&mut self, id: u64) {
        self.items.retain(|e| e.id != id);
        self.rev += 1;
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn toggle_pin(&mut self, id: u64) {
        if let Some(e) = self.items.iter_mut().find(|e| e.id == id) {
            e.pinned = !e.pinned;
            self.rev += 1;
        }
    }

    /// Pinned first, then newest. Matching ignores case, including Turkish letters.
    pub fn search(&self, q: &str) -> Vec<&Entry> {
        let q = fold(q.trim());
        let mut v: Vec<_> = self
            .items
            .iter()
            .filter(|e| {
                q.is_empty()
                    || match &e.content {
                        Content::Text(t) => fold(t).contains(&q),
                        _ => fold(&e.content.preview()).contains(&q),
                    }
            })
            .collect();
        v.sort_by_key(|e| !e.pinned);
        v
    }
}

/// Case folding in which I, İ, ı and i are the same letter.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(|c| if matches!(c, 'İ' | 'ı') { 'i'.to_lowercase() } else { c.to_lowercase() })
        .collect()
}

pub fn is_excluded(app: Option<&str>, list: &[String]) -> bool {
    app.is_some_and(|a| {
        let base = |s: &str| fold(s).trim_end_matches(".exe").to_owned();
        list.iter().any(|x| base(x) == base(a))
    })
}

/// FNV-1a, used for duplicate detection only.
pub fn hash(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf29ce484222325, |h, &x| (h ^ x as u64).wrapping_mul(0x100000001b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: Limits = Limits { count: 3, max_age_ms: 1000 };
    fn t(s: &str) -> Content {
        Content::Text(s.into())
    }

    #[test]
    fn duplicates_move_to_top() {
        let mut h = History::default();
        h.add(t("a"), None, 0);
        h.add(t("b"), None, 1);
        assert_eq!(h.add(t("a"), None, 2), Added::Existing(1));
        assert_eq!(h.items.len(), 2);
        assert_eq!(h.items[0].content, t("a"));
    }

    #[test]
    fn limits_apply_but_spare_pinned() {
        let mut h = History::default();
        h.add(t("keep"), None, 0);
        h.toggle_pin(1);
        for i in 0..6 {
            h.add(t(&format!("n{i}")), None, 100 + i);
        }
        assert_eq!(h.prune(L, 200).len(), 3);
        assert_eq!(h.items.len(), 4);
        assert_eq!(h.prune(L, 5000).len(), 3, "too old");
        assert_eq!(h.items[0].content, t("keep"));
    }

    #[test]
    fn storage_is_bounded_by_size() {
        let mut h = History::default();
        for i in 0..10 {
            h.add(Content::Image { w: 1, h: 1, bytes: MAX_IMAGE_BYTES, hash: i }, None, i);
        }
        h.prune(Limits { count: 500, max_age_ms: u64::MAX }, 10);
        assert_eq!(h.items.len(), 3);
        assert_eq!(h.add(t(&"x".repeat(MAX_TEXT_BYTES + 1)), None, 0), Added::Rejected);
        assert_eq!(h.add(t("  \n"), None, 0), Added::Rejected);
    }

    #[test]
    fn search_handles_turkish_letters() {
        let mut h = History::default();
        h.add(t("İSTANBUL ışık"), None, 0);
        for q in ["istanbul", "IŞIK", "ışık", "İstanbul"] {
            assert_eq!(h.search(q).len(), 1, "{q}");
        }
        assert!(h.search("ankara").is_empty());
    }

    #[test]
    fn exclusion_ignores_case_and_extension() {
        let l = ["KeePass".to_string(), "1Password.exe".into()];
        assert!(is_excluded(Some("keepass.exe"), &l));
        assert!(is_excluded(Some("1password.exe"), &l));
        assert!(!is_excluded(Some("notepad.exe"), &l));
        assert!(!is_excluded(None, &l));
    }
}
