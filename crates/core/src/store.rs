//! Crash-safe JSON files: write to a temporary file, flush, keep one backup, rename.
use serde::{de::DeserializeOwned, Serialize};
use std::{fs, io::{self, Write}, path::{Path, PathBuf}};

fn sibling(p: &Path, ext: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(ext);
    s.into()
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d)?;
    }
    let tmp = sibling(path, ".tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    if path.exists() {
        let _ = fs::copy(path, sibling(path, ".bak"));
    }
    fs::rename(&tmp, path)
}

pub fn save<T: Serialize>(path: &Path, v: &T) -> io::Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(v)?)
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Loaded {
    Ok,
    Missing,
    /// The main file was damaged and the backup was used.
    Recovered,
    /// Both were unusable; the damaged file was kept as `.corrupt`.
    Reset,
}

/// Never fails: damaged data is set aside and the previous version or defaults are used.
pub fn load_with<T: Default>(path: &Path, parse: impl Fn(&[u8]) -> Option<T>) -> (T, Loaded) {
    let read = |p: &Path| fs::read(p).ok().and_then(|b| parse(&b));
    if let Some(v) = read(path) {
        return (v, Loaded::Ok);
    }
    let damaged = path.exists();
    if damaged {
        let _ = fs::rename(path, sibling(path, ".corrupt"));
    }
    match read(&sibling(path, ".bak")) {
        Some(v) => (v, Loaded::Recovered),
        None => (T::default(), if damaged { Loaded::Reset } else { Loaded::Missing }),
    }
}

pub fn load<T: DeserializeOwned + Default>(path: &Path) -> (T, Loaded) {
    load_with(path, |b| serde_json::from_slice(b).ok())
}

/// Removes a file together with its backup, so cleared data is really gone.
pub fn remove(path: &Path) {
    for p in [path.to_owned(), sibling(path, ".bak"), sibling(path, ".tmp"), sibling(path, ".corrupt")] {
        let _ = fs::remove_file(p);
    }
}

#[cfg(test)]
pub fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hub-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovers_from_backup_then_from_defaults() {
        let d = temp_dir("store");
        let p = d.join("a.json");
        assert_eq!(load::<Vec<i32>>(&p), (vec![], Loaded::Missing));
        save(&p, &vec![1]).unwrap();
        save(&p, &vec![1, 2]).unwrap();
        assert_eq!(load::<Vec<i32>>(&p), (vec![1, 2], Loaded::Ok));
        fs::write(&p, b"[1, 2").unwrap();
        assert_eq!(load::<Vec<i32>>(&p), (vec![1], Loaded::Recovered));
        fs::write(&p, b"\0\0").unwrap();
        fs::write(sibling(&p, ".bak"), b"").unwrap();
        assert_eq!(load::<Vec<i32>>(&p), (vec![], Loaded::Reset));
        assert!(sibling(&p, ".corrupt").exists());
        remove(&p);
        assert_eq!(fs::read_dir(&d).unwrap().count(), 0);
        fs::remove_dir_all(d).unwrap();
    }
}
