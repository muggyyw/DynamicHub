//! File copy and move jobs with progress, cancellation and collision handling.
//!
//! Every file is written to `<name>.hubpart` and renamed when complete, so an
//! interrupted job never leaves a half-written file under its real name, and a
//! source is only deleted after its copy has been verified.
use serde::{Deserialize, Serialize};
use std::{fs, io, path::{Path, PathBuf}};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Copy,
    Move,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Collision {
    /// Only ever set after the user confirmed.
    Overwrite,
    Skip,
    KeepBoth,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub id: u32,
    pub op: Op,
    pub sources: Vec<PathBuf>,
    pub dest: PathBuf,
}

#[derive(Debug, Default, Clone)]
pub struct Plan {
    dirs: Vec<PathBuf>,
    files: Vec<(PathBuf, PathBuf, u64)>,
    pub total: u64,
    pub collisions: Vec<PathBuf>,
    pub errors: Vec<String>,
}

impl Plan {
    pub fn count(&self) -> usize {
        self.files.len()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub files_done: usize,
    pub files: usize,
    pub current: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub cancelled: bool,
    pub copied: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

/// Copies one file and reports the bytes of it done so far; returning `false` from
/// the callback stops the copy, and the function then returns `Ok(false)`.
pub type CopyFn = dyn Fn(&Path, &Path, &mut dyn FnMut(u64) -> bool) -> io::Result<bool>;

pub fn copy_std(from: &Path, to: &Path, cb: &mut dyn FnMut(u64) -> bool) -> io::Result<bool> {
    use io::{Read, Write};
    let (mut r, mut w) = (fs::File::open(from)?, fs::File::create(to)?);
    let mut buf = vec![0; 1 << 20];
    let mut n = 0;
    loop {
        let k = r.read(&mut buf)?;
        if k == 0 {
            break;
        }
        w.write_all(&buf[..k])?;
        n += k as u64;
        if !cb(n) {
            return Ok(false);
        }
    }
    w.set_modified(r.metadata()?.modified()?)?;
    w.sync_all()?;
    Ok(true)
}

fn err(p: &Path, e: impl std::fmt::Display) -> String {
    format!("{}: {e}", p.display())
}

/// Same size and modification time: finished by an earlier run of the same job.
fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(a), Ok(b)) = (fs::metadata(a), fs::metadata(b)) else { return false };
    let close = |x: std::time::SystemTime, y: std::time::SystemTime| {
        x.duration_since(y).or_else(|_| y.duration_since(x)).is_ok_and(|d| d.as_secs() < 2)
    };
    a.len() == b.len() && matches!((a.modified(), b.modified()), (Ok(x), Ok(y)) if close(x, y))
}

/// Lists the work without changing anything.
pub fn plan(job: &Job) -> Plan {
    let mut p = Plan::default();
    if !job.dest.is_dir() {
        p.errors.push(err(&job.dest, "not a folder"));
        return p;
    }
    let dest = fs::canonicalize(&job.dest).unwrap_or_else(|_| job.dest.clone());
    for s in &job.sources {
        let Some(name) = s.file_name() else {
            p.errors.push(err(s, "a drive cannot be transferred"));
            continue;
        };
        if fs::canonicalize(s).is_ok_and(|c| c.is_dir() && dest.starts_with(c)) {
            p.errors.push(err(s, "a folder cannot be placed inside itself"));
            continue;
        }
        walk(s, &job.dest.join(name), &mut p);
    }
    p
}

fn walk(from: &Path, to: &Path, p: &mut Plan) {
    match fs::symlink_metadata(from) {
        Err(e) => p.errors.push(err(from, e)),
        // Following links could leave the chosen folder or never end.
        Ok(m) if m.file_type().is_symlink() => p.errors.push(err(from, "link not followed")),
        Ok(m) if m.is_dir() => {
            p.dirs.push(to.to_owned());
            match fs::read_dir(from) {
                Ok(rd) => rd.flatten().for_each(|e| walk(&e.path(), &to.join(e.file_name()), p)),
                Err(e) => p.errors.push(err(from, e)),
            }
        }
        Ok(m) => {
            if to.exists() {
                p.collisions.push(to.to_owned());
            }
            p.total += m.len();
            p.files.push((from.to_owned(), to.to_owned(), m.len()));
        }
    }
}

pub fn unique(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|i| path.with_file_name(format!("{stem} ({i}){ext}"))).find(|p| !p.exists()).expect("finite folder")
}

/// `report` returns `false` to cancel.
pub fn run(job: &Job, plan: &Plan, on: Collision, copy: &CopyFn, report: &mut dyn FnMut(&Progress) -> bool) -> Outcome {
    let mut out = Outcome { errors: plan.errors.clone(), ..Default::default() };
    let mut pr = Progress { total: plan.total, files: plan.files.len(), ..Default::default() };
    for d in &plan.dirs {
        if let Err(e) = fs::create_dir_all(d) {
            out.errors.push(err(d, e));
        }
    }
    let mut base = 0;
    for (from, to, len) in &plan.files {
        pr.current = from.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if !report(&pr) {
            out.cancelled = true;
            break;
        }
        match one(job.op, from, to, on, copy, &mut |n| {
            pr.done = base + n;
            report(&pr)
        }) {
            Ok(Step::Done) => out.copied += 1,
            Ok(Step::Skipped) => out.skipped += 1,
            Ok(Step::Cancelled) => {
                out.cancelled = true;
                break;
            }
            Err(e) => out.errors.push(err(from, e)),
        }
        base += len;
        pr.done = base;
        pr.files_done += 1;
    }
    if job.op == Op::Move && !out.cancelled {
        for s in &job.sources {
            remove_empty(s);
        }
    }
    if !out.cancelled {
        report(&pr);
    }
    out
}

enum Step {
    Done,
    Skipped,
    Cancelled,
}

fn one(op: Op, from: &Path, to: &Path, on: Collision, copy: &CopyFn, cb: &mut dyn FnMut(u64) -> bool) -> io::Result<Step> {
    let mut to = to.to_owned();
    if to.exists() {
        let itself = matches!((fs::canonicalize(from), fs::canonicalize(&to)), (Ok(a), Ok(b)) if a == b);
        match on {
            _ if itself && op == Op::Move => return Ok(Step::Skipped),
            _ if itself => to = unique(&to),
            Collision::Skip => {
                // Resuming a move: the copy is complete, only the clean-up was missed.
                if op == Op::Move && same_file(from, &to) {
                    fs::remove_file(from)?;
                    return Ok(Step::Done);
                }
                return Ok(Step::Skipped);
            }
            Collision::KeepBoth => to = unique(&to),
            Collision::Overwrite => {}
        }
    }
    if op == Op::Move && !to.exists() && fs::rename(from, &to).is_ok() {
        return Ok(Step::Done);
    }
    let mut part = to.clone().into_os_string();
    part.push(".hubpart");
    let part = PathBuf::from(part);
    let r = copy(from, &part, cb);
    if !matches!(r, Ok(true)) {
        let _ = fs::remove_file(&part);
        return r.map(|_| Step::Cancelled);
    }
    if fs::metadata(&part)?.len() != fs::metadata(from)?.len() {
        let _ = fs::remove_file(&part);
        return Err(io::Error::other("the source changed while it was being copied"));
    }
    if let Err(e) = fs::rename(&part, &to) {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    if op == Op::Move {
        fs::remove_file(from)?;
    }
    Ok(Step::Done)
}

/// Removes directories left empty by a move; `remove_dir` refuses non-empty ones.
fn remove_empty(p: &Path) {
    if fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) {
        if let Ok(rd) = fs::read_dir(p) {
            rd.flatten().for_each(|e| remove_empty(&e.path()));
        }
        let _ = fs::remove_dir(p);
    }
}

/// Smoothed speed for a steady remaining-time estimate.
#[derive(Default, Debug)]
pub struct Rate {
    last: Option<(u64, u64)>,
    pub bytes_per_sec: f64,
}

impl Rate {
    pub fn update(&mut self, now_ms: u64, done: u64) {
        match self.last {
            None => self.last = Some((now_ms, done)),
            Some((t, d)) if now_ms >= t + 250 => {
                let v = done.saturating_sub(d) as f64 * 1000.0 / (now_ms - t) as f64;
                self.bytes_per_sec = if self.bytes_per_sec == 0.0 { v } else { self.bytes_per_sec * 0.7 + v * 0.3 };
                self.last = Some((now_ms, done));
            }
            _ => {}
        }
    }
    pub fn eta_secs(&self, left: u64) -> Option<u64> {
        (self.bytes_per_sec > 1.0).then(|| (left as f64 / self.bytes_per_sec).ceil() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::temp_dir;

    fn setup(name: &str) -> (PathBuf, Job) {
        let d = temp_dir(name);
        fs::create_dir_all(d.join("src/sub")).unwrap();
        fs::create_dir_all(d.join("dst")).unwrap();
        fs::write(d.join("src/a.bin"), vec![7u8; 3 << 20]).unwrap();
        fs::write(d.join("src/sub/b.txt"), "ğüş").unwrap();
        let job = Job { id: 1, op: Op::Copy, sources: vec![d.join("src")], dest: d.join("dst") };
        (d, job)
    }

    #[test]
    fn copies_a_tree_with_monotonic_progress() {
        let (d, job) = setup("copy");
        let p = plan(&job);
        assert_eq!((p.count(), p.collisions.len()), (2, 0));
        let mut last = 0;
        let o = run(&job, &p, Collision::Skip, &copy_std, &mut |x| {
            assert!(x.done >= last);
            last = x.done;
            true
        });
        assert_eq!((o.copied, o.errors.len(), last), (2, 0, p.total));
        assert_eq!(fs::read_to_string(d.join("dst/src/sub/b.txt")).unwrap(), "ğüş");
        assert!(d.join("src/a.bin").exists());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn cancelling_leaves_no_partial_file_and_keeps_sources() {
        let (d, mut job) = setup("cancel");
        job.op = Op::Move;
        // A rename would finish at once, so block it by pre-creating the target.
        fs::create_dir_all(d.join("dst/src")).unwrap();
        fs::write(d.join("dst/src/a.bin"), "old").unwrap();
        job.sources = vec![d.join("src/a.bin")];
        job.dest = d.join("dst/src");
        let p = plan(&job);
        let o = run(&job, &p, Collision::Overwrite, &copy_std, &mut |x| x.done < 1 << 20);
        assert!(o.cancelled);
        assert_eq!(fs::metadata(d.join("src/a.bin")).unwrap().len(), 3 << 20);
        assert_eq!(fs::read_to_string(d.join("dst/src/a.bin")).unwrap(), "old", "target untouched");
        assert_eq!(fs::read_dir(d.join("dst/src")).unwrap().count(), 1);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn collisions_follow_the_chosen_policy() {
        let (d, mut job) = setup("collide");
        job.sources = vec![d.join("src/sub/b.txt")];
        fs::write(d.join("dst/b.txt"), "old").unwrap();
        let p = plan(&job);
        assert_eq!(p.collisions, [d.join("dst/b.txt")]);
        let read = |n: &str| fs::read_to_string(d.join("dst").join(n)).unwrap();
        assert_eq!(run(&job, &p, Collision::Skip, &copy_std, &mut |_| true).skipped, 1);
        assert_eq!(read("b.txt"), "old");
        run(&job, &p, Collision::KeepBoth, &copy_std, &mut |_| true);
        assert_eq!((read("b.txt"), read("b (2).txt")), ("old".into(), "ğüş".into()));
        run(&job, &p, Collision::Overwrite, &copy_std, &mut |_| true);
        assert_eq!(read("b.txt"), "ğüş");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn moves_and_cleans_up_empty_folders() {
        let (d, mut job) = setup("move");
        job.op = Op::Move;
        let o = run(&job, &plan(&job), Collision::Skip, &copy_std, &mut |_| true);
        assert_eq!(o.copied, 2);
        assert!(!d.join("src").exists() && d.join("dst/src/a.bin").exists());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn refuses_a_folder_into_itself_and_reports_missing_sources() {
        let (d, mut job) = setup("self");
        job.dest = d.join("src/sub");
        assert_eq!(plan(&job).errors.len(), 1);
        job.dest = d.join("dst");
        job.sources = vec![d.join("nope")];
        let o = run(&job, &plan(&job), Collision::Skip, &copy_std, &mut |_| true);
        assert_eq!((o.copied, o.errors.len()), (0, 1));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn copying_onto_itself_makes_a_duplicate_even_with_overwrite() {
        let (d, mut job) = setup("same");
        job.sources = vec![d.join("src/sub/b.txt")];
        job.dest = d.join("src/sub");
        run(&job, &plan(&job), Collision::Overwrite, &copy_std, &mut |_| true);
        assert!(d.join("src/sub/b.txt").exists() && d.join("src/sub/b (2).txt").exists());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn rerunning_an_interrupted_job_only_does_the_rest() {
        let (d, job) = setup("resume");
        let mut n = 0;
        let o = run(&job, &plan(&job), Collision::Skip, &copy_std, &mut |x| {
            n = x.files_done;
            n < 1
        });
        assert!(o.cancelled);
        let o = run(&job, &plan(&job), Collision::Skip, &copy_std, &mut |_| true);
        assert_eq!((o.copied, o.skipped), (1, 1));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn rate_is_smoothed() {
        let mut r = Rate::default();
        r.update(0, 0);
        r.update(100, 999);
        assert_eq!(r.eta_secs(1), None);
        r.update(1000, 1000);
        assert_eq!(r.bytes_per_sec, 1000.0);
        assert_eq!(r.eta_secs(5000), Some(5));
    }
}
