//! Temporary file shelf. Holds paths only: clearing it can never touch a file.
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MAX_ITEMS: usize = 200;

pub fn file_name(p: &str) -> String {
    let t = p.trim_end_matches(['\\', '/']);
    t.rsplit(['\\', '/']).next().filter(|s| !s.is_empty()).unwrap_or(p).into()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub path: String,
    #[serde(skip)]
    pub info: Info,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Info {
    #[default]
    Missing,
    Folder,
    File(u64),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub items: Vec<Item>,
}

/// Looks at the disk, which can take seconds for a network folder that is gone.
pub fn probe(p: &str) -> Info {
    match std::fs::metadata(Path::new(p)) {
        Ok(m) if m.is_dir() => Info::Folder,
        Ok(m) => Info::File(m.len()),
        Err(_) => Info::Missing,
    }
}

impl Shelf {
    /// Returns how many were new.
    pub fn add(&mut self, paths: impl IntoIterator<Item = String>) -> usize {
        let before = self.items.len();
        for path in paths {
            if self.items.len() < MAX_ITEMS && !self.items.iter().any(|i| i.path.eq_ignore_ascii_case(&path)) {
                self.items.push(Item { info: probe(&path), path });
            }
        }
        self.items.len() - before
    }
    /// Takes over what `probe` found for a path.
    pub fn learn(&mut self, path: &str, info: Info) {
        self.items.iter_mut().filter(|i| i.path == path).for_each(|i| i.info = info);
    }
    /// Notices files that were moved, deleted or restored meanwhile.
    pub fn refresh(&mut self) {
        for i in &mut self.items {
            i.info = probe(&i.path);
        }
    }
    pub fn remove(&mut self, path: &str) {
        self.items.retain(|i| i.path != path);
    }
    pub fn clear(&mut self) {
        self.items.clear();
    }
    pub fn present(&self) -> Vec<String> {
        self.items.iter().filter(|i| i.info != Info::Missing).map(|i| i.path.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::temp_dir;

    #[test]
    fn clearing_never_deletes_and_missing_files_are_noticed() {
        let d = temp_dir("shelf");
        let f = d.join("a.txt");
        std::fs::write(&f, "12345").unwrap();
        let (f, d2) = (f.to_string_lossy().into_owned(), d.to_string_lossy().into_owned());
        let mut s = Shelf::default();
        assert_eq!(s.add([f.clone(), f.clone(), d2, "/nope".into()]), 3);
        assert_eq!(s.items.iter().map(|i| i.info).collect::<Vec<_>>(), [Info::File(5), Info::Folder, Info::Missing]);
        assert_eq!(s.present().len(), 2);
        s.clear();
        assert!(Path::new(&f).exists());
        s.add([f.clone()]);
        std::fs::remove_file(&f).unwrap();
        s.refresh();
        assert_eq!(s.items[0].info, Info::Missing);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn names_and_bounds() {
        assert_eq!(file_name(r"C:\İş\rapor.docx"), "rapor.docx");
        assert_eq!(file_name(r"C:\Users\"), "Users");
        assert_eq!(file_name(r"C:\"), "C:");
        let mut s = Shelf::default();
        s.add((0..500).map(|i| format!("/n/{i}")));
        assert_eq!(s.items.len(), MAX_ITEMS);
    }
}
