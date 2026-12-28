//! Interviews whose text is saved on this Mac: only if they agreed to it, or
//! for practice when the person says so. One file each, for this user only,
//! and left out of Time Machine so that deleting one is the end of it.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::Line;
use super::budget::write_private;
use super::review::Review;
use super::score::Score;

/// Longer than this and it's time to think about deleting it.
const OLD_DAYS: i64 = 30;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Past {
    /// When it began: seconds since 1970.
    pub at: i64,
    pub secs: u64,
    /// The job's first line.
    pub title: String,
    pub practice: bool,
    pub lines: Vec<Line>,
    pub review: Option<Review>,
    /// Of a practice.
    pub score: Option<Score>,
}

impl Past {
    pub fn is_old(&self) -> bool {
        now() - self.at > OLD_DAYS * 24 * 3600
    }

    pub fn date(&self) -> String {
        date(self.at)
    }
}

/// As 2026-12-26 14:05, where the Mac is.
pub fn date(at: i64) -> String {
    // SAFETY: plain C calls; localtime_r fills `tm`.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&at, &mut tm);
        format!("{:04}-{:02}-{:02} {:02}:{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min)
    }
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn title(job: &str) -> String {
    job.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().chars().take(60).collect()
}

pub fn dir() -> PathBuf {
    crate::settings::Settings::path().with_file_name("interviews")
}

/// A name for a new one.
pub fn new_path(dir: &Path) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    dir.join(format!("{}-{}-{}.json", now(), std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)))
}

/// Not in Time Machine.
pub(super) fn exclude(dir: &Path) {
    use objc2_foundation::{NSNumber, NSString, NSURL, NSURLIsExcludedFromBackupKey};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&dir.to_string_lossy()));
    // SAFETY: that key takes a boolean number.
    if let Err(e) = unsafe { url.setResourceValue_forKey_error(Some(&NSNumber::new_bool(true)), NSURLIsExcludedFromBackupKey) } {
        eprintln!("rec: interview: {}", e.localizedDescription());
    }
}

/// Some made-up ones, for the window's self-test.
pub fn samples() -> Vec<Past> {
    use super::Who;
    let words = |who, text: &str, start: f64| Line { who, text: text.into(), start, end: start + 5.0 };
    [(1, "資深 AI 架構師，負責企業知識庫與代理人平台的規劃與導入（台北，混合辦公）"), (45, "護理師"), (3, "")]
        .map(|(days, title)| Past {
            at: now() - days * 24 * 3600,
            secs: 3725,
            title: title.into(),
            practice: days == 3,
            lines: vec![words(Who::Them, "請介紹一個你負責過的專案，遇到什麼困難，最後結果怎麼樣？", 1.0), words(Who::Me, "我負責 RAG 客服系統，一開始錯誤率有 12%，後來加上重新排序和離線評估，降到 3%。", 8.0)],
            review: None,
            score: None,
        })
        .into()
}

pub fn save(path: &Path, p: &Past) -> Result<()> {
    let dir = path.parent().context("no folder")?;
    if !dir.exists() {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        // Backups would keep what is deleted here.
        exclude(dir);
    }
    write_private(path, &serde_json::to_vec(p)?)
}

/// Its review; nothing if it was deleted since.
pub fn reviewed(path: &Path, r: &Review) -> Result<()> {
    add(path, |p| p.review = Some(r.clone()))
}

/// Its score, likewise.
pub fn scored(path: &Path, s: &Score) -> Result<()> {
    add(path, |p| p.score = Some(s.clone()))
}

fn add(path: &Path, change: impl FnOnce(&mut Past)) -> Result<()> {
    let Ok(b) = std::fs::read(path) else { return Ok(()) };
    let mut p: Past = serde_json::from_slice(&b)?;
    change(&mut p);
    save(path, &p)
}

fn files(dir: &Path) -> Vec<PathBuf> {
    // Only names from `new_path`.
    let ours = |p: &PathBuf| {
        let name = p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".json").or(n.strip_suffix(".json.new")));
        name.is_some_and(|n| n.split('-').count() == 3 && n.split('-').all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit())))
    };
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).filter(ours).collect()
}

/// The last one first, and how many can't be read.
pub fn list(dir: &Path) -> (Vec<(PathBuf, Past)>, usize) {
    let (mut all, mut bad) = (vec![], 0);
    for f in files(dir) {
        match std::fs::read(&f).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            Some(p) if f.extension().is_some_and(|e| e == "json") => all.push((f, p)),
            _ => bad += 1,
        }
    }
    all.sort_by_key(|(f, p): &(PathBuf, Past)| (std::cmp::Reverse(p.at), f.clone()));
    (all, bad)
}

/// For good: not in the Trash.
pub fn remove(path: &Path) -> Result<()> {
    for f in [path.with_extension("json.new"), path.to_path_buf()] {
        match std::fs::remove_file(&f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

/// All of them, the ones that can't be read too.
pub fn remove_all(dir: &Path) -> Result<()> {
    files(dir).iter().try_for_each(|f| remove(f))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("openwhy-past-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn saved_ones_are_private_and_gone_when_deleted() {
        let d = folder("all");
        assert_eq!(list(&d), (vec![], 0));
        let p = |at| Past { at, title: "護理師".into(), lines: vec![Line { text: "請自我介紹".into(), ..Line::default() }], ..Past::default() };
        let (a, b) = (new_path(&d), new_path(&d));
        assert_ne!(a, b);
        save(&a, &p(1)).unwrap();
        save(&b, &p(2)).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&a), mode(&d)), (0o600, 0o700));
        let marks = std::process::Command::new("/usr/bin/xattr").arg(&d).output().unwrap().stdout;
        assert!(String::from_utf8_lossy(&marks).contains("backup_excludeItem"));
        assert_eq!(list(&d).0.iter().map(|x| x.1.at).collect::<Vec<_>>(), [2, 1]);

        reviewed(&a, &Review { next: vec!["先說結果".into()], ..Review::default() }).unwrap();
        assert_eq!(list(&d).0[1].1.review.as_ref().unwrap().next, ["先說結果"]);
        remove(&a).unwrap();
        remove(&a).unwrap();
        reviewed(&a, &Review::default()).unwrap();
        assert!(!a.exists(), "a review doesn't bring it back");

        std::fs::write(d.join("1-2-3.json"), "{}").unwrap();
        std::fs::write(d.join("1-2-4.json.new"), "{").unwrap();
        std::fs::write(d.join("not ours.json"), "x").unwrap();
        assert_eq!((list(&d).0.len(), list(&d).1), (1, 2));
        remove_all(&d).unwrap();
        assert_eq!(std::fs::read_dir(&d).unwrap().map(|f| f.unwrap().file_name()).collect::<Vec<_>>(), ["not ours.json"]);
    }

    #[test]
    fn old_ones_are_told_apart() {
        let p = |days: i64| Past { at: now() - days * 24 * 3600, ..Past::default() };
        assert!(p(31).is_old() && !p(29).is_old());
        assert_eq!(p(0).date().len(), 16);
        assert_eq!(title("\n  AI 架構師 \n負責"), "AI 架構師");
    }
}
