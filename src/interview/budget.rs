//! What Claude may cost a month, and what it has cost. The worst case of a
//! call is written down before it is sent and corrected after, so neither a
//! crash nor a second OpenWhy can go over the limit. Only OpenWhy's own calls
//! are known here: the limit for the whole account is set in Claude Console.

use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Model {
    #[default]
    Sonnet,
    Haiku,
}

/// Tokens of a call, as the API counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub input: u64,
    pub cache_write: u64,
    pub cache_read: u64,
    pub output: u64,
}

impl Model {
    pub fn id(self) -> &'static str {
        match self {
            Model::Sonnet => "claude-sonnet-5-6",
            Model::Haiku => "claude-haiku-5-5",
        }
    }

    /// In US dollars. Prices of 2026-12-26, platform.claude.com's pricing page.
    pub fn cost(self, u: Usage) -> f64 {
        // A million tokens of input, 5-minute cache write, cache read, output.
        let [i, w, r, o] = match self {
            Model::Sonnet => [2.0, 2.5, 0.1, 10.0],
            Model::Haiku if u.input + u.cache_write + u.cache_read >= 100_000 => [0.5, 0.625, 0.05, 2.5],
            Model::Haiku => [0.1, 0.125, 0.01, 0.5],
        };
        (u.input as f64 * i + u.cache_write as f64 * w + u.cache_read as f64 * r + u.output as f64 * o) / 1e6
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub model: Model,
    /// Dollars a month: no call that could go over it is made.
    pub limit: f64,
    /// Dollars a month: from here on it says so.
    pub warn: f64,
    /// "2026-12", in UTC, and what was spent in it.
    month: String,
    spent: f64,
}

impl Default for Book {
    fn default() -> Book {
        Book { model: Model::default(), limit: 200.0, warn: 150.0, month: String::new(), spent: 0.0 }
    }
}

/// A call that is under way.
#[derive(Debug)]
pub struct Reserved {
    month: String,
    dollars: f64,
}

impl Book {
    pub fn path() -> PathBuf {
        crate::settings::Settings::path().with_file_name("claude.json")
    }

    /// A file that can't be read is an error, not an empty book.
    pub fn load(path: &Path) -> Result<Book> {
        let book: Book = match std::fs::read_to_string(path) {
            Ok(t) => serde_json::from_str(&t).with_context(|| path.display().to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Book::default(),
            Err(e) => return Err(e).with_context(|| path.display().to_string()),
        };
        anyhow::ensure!(
            [book.limit, book.warn, book.spent].iter().all(|v| v.is_finite() && *v >= 0.0),
            "{}: not amounts of money",
            path.display()
        );
        Ok(book)
    }

    /// Change the file, one OpenWhy at a time.
    pub fn update<T>(path: &Path, change: impl FnOnce(&mut Book) -> T) -> Result<(Book, T)> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let lock = std::fs::OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).open(path.with_extension("lock"))?;
        // SAFETY: a plain call on an open file; closing it unlocks.
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(std::io::Error::last_os_error()).context("claude.lock");
        }
        let mut book = Book::load(path)?;
        let r = change(&mut book);
        write_private(path, serde_json::to_string_pretty(&book)?.as_bytes())?;
        Ok((book, r))
    }

    pub fn spent(&self) -> f64 {
        self.spent_in(&month())
    }

    fn spent_in(&self, month: &str) -> f64 {
        if self.month == month { self.spent } else { 0.0 }
    }

    fn reserve(&mut self, dollars: f64, month: String) -> Option<Reserved> {
        let spent = self.spent_in(&month);
        if spent + dollars > self.limit {
            return None;
        }
        (self.month, self.spent) = (month.clone(), spent + dollars);
        Some(Reserved { month, dollars })
    }

    fn reserve_extra(&mut self, dollars: f64, after: f64, month: String) -> Option<Reserved> {
        if self.spent_in(&month) + dollars + after > self.limit { None } else { self.reserve(dollars, month) }
    }

    fn settle(&mut self, r: Reserved, dollars: f64) {
        // A new month began meanwhile: it isn't the old one's file any more.
        if self.month == r.month {
            self.spent = (self.spent - r.dollars + dollars).max(0.0);
        }
    }
}

/// Room for a call that costs at most `dollars`; None if the limit is in the way.
pub fn reserve(path: &Path, dollars: f64) -> Result<Option<Reserved>> {
    Ok(Book::update(path, |b| b.reserve(dollars, month()))?.1)
}

/// The same for a call that nobody would miss: only if there is still room for
/// one of `after` dollars then.
pub fn reserve_extra(path: &Path, dollars: f64, after: f64) -> Result<Option<Reserved>> {
    Ok(Book::update(path, |b| b.reserve_extra(dollars, after, month()))?.1)
}

/// The call is over and cost `dollars`. Returns what the month has cost.
pub fn settle(path: &Path, r: Reserved, dollars: f64) -> Result<f64> {
    Ok(Book::update(path, |b| b.settle(r, dollars))?.0.spent())
}

/// What several interviews together may cost, whatever the month's limit is.
#[derive(Debug)]
pub struct Purse {
    most: f64,
    now: std::sync::Mutex<(f64, Option<f64>)>,
}

impl Purse {
    pub fn new(most: f64) -> Purse {
        Purse { most, now: Default::default() }
    }

    /// Room for a call that costs at most `dollars`. After one that has none
    /// there is none for any other.
    pub fn reserve(&self, dollars: f64) -> bool {
        let mut n = self.now.lock().unwrap();
        if n.1.is_none() && n.0 + dollars > self.most {
            n.1 = Some(dollars);
        }
        if n.1.is_none() {
            n.0 += dollars;
        }
        n.1.is_none()
    }

    /// The same for a call that nobody would miss: only if there is still room
    /// for one of `after` dollars then. If not, nothing was refused.
    pub fn reserve_extra(&self, dollars: f64, after: f64) -> bool {
        let mut n = self.now.lock().unwrap();
        let room = n.1.is_none() && n.0 + dollars + after <= self.most;
        if room {
            n.0 += dollars;
        }
        room
    }

    /// A call that had room for `reserved` is over and cost `dollars`.
    pub fn settle(&self, reserved: f64, dollars: f64) {
        self.now.lock().unwrap().0 += dollars - reserved;
    }

    /// With what is reserved.
    pub fn spent(&self) -> f64 {
        self.now.lock().unwrap().0
    }

    /// What the call would have cost at most that there was no room for.
    pub fn refused(&self) -> Option<f64> {
        self.now.lock().unwrap().1
    }
}

fn month() -> String {
    // SAFETY: `tm` is plain data that gmtime_r fills in.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::gmtime_r(&now, &mut tm);
        format!("{:04}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1)
    }
}

/// A file only this user can read, there whole or not at all.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let new = path.with_extension("json.new");
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    std::fs::rename(&new, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_costs_what_the_price_list_says() {
        let m = 1_000_000;
        let u = Usage { input: m, cache_write: m, cache_read: m, output: m };
        assert!((Model::Sonnet.cost(u) - 14.6).abs() < 1e-9);
        assert!((Model::Haiku.cost(u) - 3.675).abs() < 1e-9);
        let small = Usage { input: 1000, output: 1000, ..Default::default() };
        assert!((Model::Haiku.cost(small) - 0.0006).abs() < 1e-9);
    }

    #[test]
    fn it_stops_at_the_limit_and_starts_anew_each_month() {
        let mut b = Book { limit: 1.0, ..Default::default() };
        let first = b.reserve(0.6, "2026-12".into()).unwrap();
        assert!(b.reserve(0.6, "2026-12".into()).is_none(), "one under way counts in full");
        b.settle(first, 0.1);
        assert!((b.spent_in("2026-12") - 0.1).abs() < 1e-9);
        let late = b.reserve(0.6, "2026-12".into()).unwrap();
        assert!(b.reserve(0.9, "2027-01".into()).is_some());
        b.settle(late, 0.5);
        assert!((b.spent_in("2027-01") - 0.9).abs() < 1e-9, "December's doesn't change January's");
    }

    #[test]
    fn a_broken_book_allows_nothing() {
        let dir = std::env::temp_dir().join(format!("openwhy-book-{}", std::process::id()));
        let path = dir.join("claude.json");
        assert!(reserve(&path, 0.5).unwrap().is_some());
        assert!((Book::load(&path).unwrap().spent() - 0.5).abs() < 1e-9, "written down before the call");
        for bad in ["{", r#"{"limit":-1}"#] {
            std::fs::write(&path, bad).unwrap();
            assert!(reserve(&path, 0.0).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), bad, "left as it is");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
