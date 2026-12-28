//! The app was called OpenIV, and OpenREC before that. What the person saved
//! under the old name is copied to where OpenWhy keeps it. This file, its checks
//! and the README's sections about it and about the licence are the only places
//! where the old names may still be. (The list of everything that is saved is at
//! the top of `moving/tests.rs`.)
//!
//! # Copied, never moved
//!
//! - The old folder, `Application Support/OpenIV`, stays byte for byte as it is:
//!   no file more, less or changed, no other permissions, dates or marks. No lock
//!   file is made in it either. The old version goes on working with it.
//! - From then on the two are apart. Nothing is carried again, in no direction:
//!   what the person deletes in OpenWhy stays deleted.
//! - `OpenREC/settings.json` counts if OpenIV has no settings of its own, as it
//!   did for OpenIV: only that one file. After this, `settings.rs` looks for no
//!   older name any more (its `first_file` and the check of it go).
//! - What comes along is every plain file of the old folder, also ones that this
//!   version doesn't know. Not: locks (`*.lock`), what a crash left half
//!   written (`*.new`), `.DS_Store`. Links, pipes and the like are neither
//!   followed nor copied nor made anew ([`Brought::left`]).
//! - A file whose *content* is damaged comes along as it is, and is named
//!   ([`Brought::damaged`]): OpenIV couldn't read it either, and one bad file
//!   must not cost the person the rest. A file that can't be *read* stops it.
//!
//! # When
//!
//! [`at_start`], before anything reads or saves a setting (`App::new` does), and
//! only for the windows, not for the command line:
//!
//! - There are no new data (no folder, or nothing in it) and there are old ones:
//!   it copies them, and what came is said once ([`Start::Say`], until
//!   [`seen`], also if the app was quit or died before the person saw it).
//! - It didn't work: [`Start::Stuck`]. The person can try again ([`carry`]) or
//!   begin empty ([`begin_empty`]). Until they answer, nothing else of the app
//!   runs: it would save settings, and those would count as new data.
//! - Whoever began empty, or has new data for another reason, isn't asked at each
//!   start; [`State::Later`] lets the settings window offer it.
//! - With `$REC_SETTINGS` (self-tests) there is nothing to do.
//!
//! # Whole or not at all
//!
//! - It is written under another name in `Application Support`, compared with
//!   the old files, brought onto the disk (`sync_all`) and then gets its name with
//!   *one* rename, together with the note that it is done. So the folder `OpenWhy`
//!   is either not there or complete, whenever the power goes.
//! - What an earlier try left there goes with the next one that works, with
//!   [`begin_empty`], and at once if the try failed without a crash. Nothing else
//!   in `Application Support` is touched.
//! - If the old files change while they are read, what is copied would be half old
//!   and half new: it begins again, a few times at most, then
//!   [`Trouble::Changing`]. If the old version is open: [`Trouble::Running`],
//!   before anything is written.
//!
//! # New data win
//!
//! If there are new data already ([`State::Later`]), only what isn't there yet is
//! added, each file whole. A file that is there stays, and is named
//! ([`Brought::kept`]), unless it is the same, or says that there is nothing: no
//! card, an empty job, no fact. If it is interrupted, the next [`carry`] adds the
//! rest. Another program that makes the folder in between doesn't lose anything
//! either (`RENAME_EXCL`).
//!
//! # Private
//!
//! - Nobody gets more rights to a copy than to the original. The folder is for
//!   this user only (0700) from its first moment, also under its other name.
//! - What isn't in Time Machine (`interviews`, `facts`, `material.json`) isn't as a
//!   copy either, already before something is in it. What is, stays so.
//! - If the old folder itself, or something called `OpenWhy`, is a link:
//!   [`Trouble::Link`]. Not once it is done: then a link is the person's own doing.
//! - No word of a file in a message, in the log or in `Debug` of a type here.
//!
//! # What isn't carried
//!
//! - The key for Claude is in the keychain, and to read the old one macOS would ask
//!   for the password. It is neither read nor looked for: [`key_words`] says so
//!   where the person needs a key and has none. `claude::KEY` has a new name, so
//!   that the new version never asks for the old one's.
//! - macOS's permissions (screen, microphone, camera, notifications) belong to
//!   [`BUNDLE_ID`]: macOS asks again, and the message says it will.
//! - Of the old app's user defaults only the person's two choices about updates
//!   ([`choices`]), never an address, a version or how the app was reopened. They
//!   are read with `persistentDomainForName`, which changes nothing.
//! - The app is no login item, and nothing is made one.
//!
//! # Side by side
//!
//! Both may be installed and open. A shortcut that is taken is no reason to stop
//! (`hotkey::register` gives an error, and the window works without). The file with
//! the recording's process has another name, so that `openwhy stop` doesn't stop
//! the other one. The new version reads its own list of updates only.
//!
//! # How it gets into the app
//!
//! Until the person has answered, nothing may be saved: it would count as new
//! data, and the old ones would never be offered again. Two things see to it, so
//! that nobody has to remember:
//!
//! - [`folder`] is the only way to the new folder. `Settings::path()` is
//!   `folder().join("settings.json")` (after `$REC_SETTINGS`), and everything else
//!   that is saved lies next to it. Until there is an answer it leads to where
//!   nothing can be made or written, for every part of the program and for the
//!   command line, too.
//! - `App::new` takes a [`Ready`], and only [`ready`] gives one, after the answer.
//!   So the app can't read empty settings before, and save them afterwards.
//!
//! As soon as `settings.rs` no longer names the old folder, a check in
//! `moving/gate.rs` fails until both are so.
//!
//! In `app::run`, before `App::new`:
//!
//! 1. `Places::real()`. None: [`ready`] gives a [`Ready`] at once.
//! 2. [`at_start`]. [`Start::Go`]: go on with [`ready`]. [`Start::Say`]: go on, too,
//!    [`show`] it in the main window, and [`seen`] when they answer.
//! 3. [`Start::Stuck`]: a window with nothing but [`show`]. No menu bar item, no
//!    shortcut, no updater, no other window. [`Answer::Again`]: `at_start` once
//!    more. [`Answer::Empty`]: [`begin_empty`]; if that fails, its trouble is the new
//!    `Stuck`. Closing the window quits, and the next start asks again.
//! 4. If something came: [`choices`] of [`old_defaults`], each only if the new app
//!    has no choice of its own yet.
//!
//! In the settings window, with [`State::Later`]: [`carry`]. Only while nothing is
//! recorded and no interview is on, and *the app has to be opened anew right
//! after*: it still has its own empty cards in memory, and would save them over
//! what came.
//!
//! Copying takes as long as the disk needs. It asks for no window and no main
//! thread.

// Until the app uses it.
#![allow(dead_code)]

mod gate;
mod say;

use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::fs::{DirBuilder, File, Metadata, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[allow(unused_imports)] // As above.
pub use gate::{Ready, folder, ready};
#[allow(unused_imports)]
pub use say::{key_words, show, trouble_words, words};

/// The app's name, everywhere.
pub const NAME: &str = "OpenWhy";
/// Until the app has a domain and a certificate of its own. Info.plist and the
/// scripts have the same one.
pub const BUNDLE_ID: &str = "io.github.sean0407.openwhy";

/// What the app was called, the latest first.
pub const OLD: &str = "OpenIV";
pub const OLDEST: &str = "OpenREC";
pub const OLD_BUNDLE_ID: &str = "io.github.sean0407.openiv";

/// Where the folders are.
#[derive(Clone, Debug, PartialEq)]
pub struct Places {
    support: PathBuf,
}

impl Places {
    /// In this `Application Support`.
    pub fn at(support: &Path) -> Places {
        only_made_up(support);
        Places { support: support.into() }
    }

    /// The person's own; None if the settings are somewhere else for a test.
    pub fn real() -> Option<Places> {
        if std::env::var_os("REC_SETTINGS").is_some() {
            return None;
        }
        Some(Places::at(&gate::support()))
    }

    pub fn new(&self) -> PathBuf {
        self.support.join(NAME)
    }

    pub fn old(&self) -> PathBuf {
        self.support.join(OLD)
    }

    pub fn oldest(&self) -> PathBuf {
        self.support.join(OLDEST)
    }
}

/// Every way to a folder begins here. A test works in the temporary folder;
/// anywhere else the tests end at once, also on another thread, where a panic
/// would go unseen.
fn only_made_up(_support: &Path) {
    #[cfg(test)]
    if !_support.starts_with(std::env::temp_dir()) || _support.components().any(|c| c.as_os_str() == "..") {
        eprintln!("a test went to a folder that isn't made up");
        std::process::exit(101);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// No old data, or they were carried.
    Nothing,
    /// Old data, and no new ones: they come along by themselves.
    First,
    /// Old data that weren't carried, and new ones, or the person began empty.
    Later,
}

/// What came along: files by their path in the folder, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brought {
    /// Are now in the new folder, as they are in the old one.
    pub files: Vec<String>,
    /// Weren't taken: the new folder has its own.
    pub kept: Vec<String>,
    /// Weren't taken: links and the like.
    pub left: Vec<String>,
    /// Of `files`, those that say `.json` and aren't.
    pub damaged: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// This isn't built yet.
    NotYet,
    /// The old version is open.
    Running,
    /// The old files didn't stay the same for long enough.
    Changing,
    /// The disk is full.
    Full,
    /// Something may not be read or written.
    Denied,
    /// A link where the old or the new folder should be.
    Link,
    /// A copy isn't what the old file is.
    Differs,
    /// Anything else, with macOS's number for it.
    Disk(i32),
}

/// Just before each of these, [`Watch::step`] is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step<'a> {
    /// Copy this file.
    File(&'a str),
    /// Compare the copies with the old files.
    Check,
    /// Give something its final name: once the first time, once for each file if
    /// there are new data.
    Place,
    /// All is in place; clearing up is left. An error here doesn't count.
    Placed,
}

/// What [`carry`] asks around it. The checks let the disk fail with it.
pub struct Watch<'a> {
    /// Whether the old version is open.
    pub running: &'a dyn Fn() -> bool,
    /// An error is as if the step itself had failed with it.
    pub step: &'a dyn Fn(Step<'_>) -> std::io::Result<()>,
}

impl Watch<'_> {
    /// `running`: [`old_is_open`] with the apps that are open
    /// (`NSWorkspace::runningApplications`).
    pub fn real() -> Watch<'static> {
        Watch { running: &|| old_is_open(&open_apps()), step: &|_| Ok(()) }
    }
}

/// The bundle ids of the apps that are open.
fn open_apps() -> Vec<String> {
    let all = objc2_app_kit::NSWorkspace::sharedWorkspace().runningApplications();
    all.iter().filter(|a| !a.isTerminated()).filter_map(|a| Some(a.bundleIdentifier()?.to_string())).collect()
}

/// Whether the old version is among the apps with these bundle ids.
pub fn old_is_open(bundle_ids: &[String]) -> bool {
    bundle_ids.iter().any(|id| id == OLD_BUNDLE_ID)
}

impl From<io::Error> for Trouble {
    fn from(e: io::Error) -> Trouble {
        match e.raw_os_error() {
            Some(libc::ENOSPC | libc::EDQUOT) => Trouble::Full,
            Some(libc::EACCES | libc::EPERM | libc::EROFS) => Trouble::Denied,
            n => Trouble::Disk(n.unwrap_or(0)),
        }
    }
}

// ---- The old files

/// Of a file: if this is the same, nobody wrote to it.
#[derive(Clone, Copy, PartialEq)]
struct Stamp {
    file: (u64, u64),
    size: u64,
    changed: (i64, i64),
    status: (i64, i64),
}

fn stamp(m: &Metadata) -> Stamp {
    Stamp { file: (m.dev(), m.ino()), size: m.size(), changed: (m.mtime(), m.mtime_nsec()), status: (m.ctime(), m.ctime_nsec()) }
}

/// What there is to copy. No `Debug`: it has the names of the files.
#[derive(PartialEq)]
struct Found {
    /// By their path in the folder.
    files: BTreeMap<String, Stamp>,
    /// The folders in it, with their permissions.
    dirs: BTreeMap<String, u32>,
    left: Vec<String>,
    /// `settings.json` is the one of [`Places::oldest`].
    oldest: bool,
}

const SETTINGS_FILE: &str = "settings.json";

/// What is at `p` itself; None if nothing is.
fn there(p: &Path) -> io::Result<Option<Metadata>> {
    match std::fs::symlink_metadata(p) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Look through the old folder. Nothing is opened but folders.
fn look(at: &Places) -> Result<Found, Trouble> {
    fn go(dir: &Path, rel: &str, disk: u64, found: &mut Found) -> Result<(), Trouble> {
        for e in std::fs::read_dir(dir).map_err(gone)? {
            let e = e?;
            let Ok(name) = e.file_name().into_string() else {
                found.left.push(format!("{rel}{}", e.file_name().to_string_lossy()));
                continue;
            };
            let path = format!("{rel}{name}");
            // It was there a moment ago.
            let m = there(&e.path())?.ok_or(Trouble::Changing)?;
            if m.is_dir() && m.dev() == disk {
                found.dirs.insert(path.clone(), m.mode() & 0o777);
                go(&e.path(), &format!("{path}/"), disk, found)?;
            } else if name.ends_with(".lock") || name.ends_with(".new") || name == ".DS_Store" {
                continue;
            } else if m.is_file() && !path.eq_ignore_ascii_case(NOTE) {
                found.files.insert(path, stamp(&m));
            } else {
                found.left.push(path);
            }
        }
        Ok(())
    }
    let mut found = Found { files: BTreeMap::new(), dirs: BTreeMap::new(), left: vec![], oldest: false };
    match there(&at.old())? {
        Some(m) if m.is_symlink() => return Err(Trouble::Link),
        Some(m) if m.is_dir() => go(&at.old(), "", m.dev(), &mut found)?,
        _ => {}
    }
    if !found.files.contains_key(SETTINGS_FILE) && !found.left.iter().any(|l| l == SETTINGS_FILE) {
        let link = there(&at.oldest())?.is_some_and(|m| m.is_symlink());
        match there(&at.oldest().join(SETTINGS_FILE))? {
            Some(m) if m.is_file() && !link => {
                found.files.insert(SETTINGS_FILE.into(), stamp(&m));
                found.oldest = true;
            }
            Some(_) => found.left.push(format!("{OLDEST}/{SETTINGS_FILE}")),
            None => {}
        }
    }
    found.left.sort();
    Ok(found)
}

/// Opens the old files, to read only.
struct Reader<'a> {
    found: &'a Found,
    old: Option<File>,
    oldest: Option<File>,
}

impl Reader<'_> {
    fn new<'a>(at: &Places, found: &'a Found) -> Result<Reader<'a>, Trouble> {
        let dir = |p: PathBuf| OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW).open(p).map_err(gone);
        let old = if found.files.len() > found.oldest as usize { Some(dir(at.old())?) } else { None };
        let oldest = if found.oldest { Some(dir(at.oldest())?) } else { None };
        Ok(Reader { found, old, oldest })
    }

    /// Only if it is still the file that was found, in the folder itself: no
    /// link anywhere on the way there.
    fn open(&self, rel: &str) -> Result<File, Trouble> {
        let from = if rel == SETTINGS_FILE && self.found.oldest { &self.oldest } else { &self.old };
        let dir = from.as_ref().ok_or(Trouble::Changing)?;
        let flags = libc::O_RDONLY | libc::O_NOFOLLOW_ANY | libc::O_NONBLOCK | libc::O_CLOEXEC;
        // SAFETY: a plain call with a string that lives long enough; what it
        // gives back is nobody else's.
        let f = unsafe {
            let fd = libc::openat(dir.as_raw_fd(), c(Path::new(rel))?.as_ptr(), flags);
            if fd < 0 {
                return Err(gone(io::Error::last_os_error()));
            }
            File::from_raw_fd(fd)
        };
        if self.found.files.get(rel) != Some(&stamp(&f.metadata()?)) {
            return Err(Trouble::Changing);
        }
        Ok(f)
    }
}

/// An old file or folder that isn't any more what it just was.
fn gone(e: io::Error) -> Trouble {
    match e.raw_os_error() {
        Some(libc::ENOENT | libc::ELOOP | libc::ENOTDIR) => Trouble::Changing,
        _ => e.into(),
    }
}

// ---- The note

/// In the new folder: that the person was asked, and what came.
const NOTE: &str = "from-openiv.json";

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Note {
    /// The old data are here. If not, the person began empty.
    done: bool,
    seen: bool,
    files: Vec<String>,
    kept: Vec<String>,
    left: Vec<String>,
    damaged: Vec<String>,
}

impl Note {
    fn of(b: &Brought) -> Note {
        let Brought { files, kept, left, damaged } = b.clone();
        Note { done: true, seen: false, files, kept, left, damaged }
    }

    fn read(at: &Places) -> Option<Note> {
        serde_json::from_slice(&std::fs::read(at.new().join(NOTE)).ok()?).ok()
    }

    fn write(&self, dir: &Path) -> io::Result<()> {
        let (to, new) = (dir.join(NOTE), dir.join(format!("{NOTE}.new")));
        let mut f = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(&new)?;
        f.write_all(&serde_json::to_vec_pretty(self)?)?;
        flush(&f, true)?;
        std::fs::rename(&new, &to)?;
        flush(&File::open(dir)?, true)
    }
}

// ---- The disk

fn c(p: &Path) -> io::Result<CString> {
    Ok(CString::new(p.as_os_str().as_bytes())?)
}

/// Out of memory, and if `whole` also out of the disk's own: then everything
/// flushed before is there, too.
fn flush(f: &File, whole: bool) -> io::Result<()> {
    if whole {
        match f.sync_all() {
            // A disk that knows no such thing.
            Err(e) if matches!(e.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL | libc::ENOTTY)) => {}
            r => return r,
        }
    }
    // SAFETY: a plain call.
    if unsafe { libc::fsync(f.as_raw_fd()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

const MARK: &CStr = c"com.apple.metadata:com_apple_backup_excludeItem";

/// If `from` isn't in Time Machine, `to` isn't either. Reads only at `from`.
fn take_mark(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (c(from)?, c(to)?);
    let mut b = [0u8; 1024];
    // SAFETY: plain calls; the strings live long enough, and the buffer is as
    // long as it says.
    unsafe {
        let n = libc::getxattr(from.as_ptr(), MARK.as_ptr(), b.as_mut_ptr().cast(), b.len(), 0, libc::XATTR_NOFOLLOW);
        if n < 0 {
            let e = io::Error::last_os_error();
            return if matches!(e.raw_os_error(), Some(libc::ENOATTR | libc::ENOTSUP)) { Ok(()) } else { Err(e) };
        }
        if libc::setxattr(to.as_ptr(), MARK.as_ptr(), b.as_ptr().cast(), n as usize, 0, libc::XATTR_NOFOLLOW) != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Give it another name. With `RENAME_EXCL` only if nothing has that name, with
/// `RENAME_SWAP` the two change places.
fn rename(from: &Path, to: &Path, how: libc::c_uint) -> io::Result<()> {
    // SAFETY: a plain call with strings that live long enough.
    if unsafe { libc::renamex_np(c(from)?.as_ptr(), c(to)?.as_ptr(), how) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Whether two files say the same.
fn same(a: &File, b: &File) -> io::Result<bool> {
    let (mut x, mut y) = (vec![], vec![]);
    loop {
        (x.clear(), y.clear());
        a.take(1 << 20).read_to_end(&mut x)?;
        b.take(1 << 20).read_to_end(&mut y)?;
        if x != y {
            return Ok(false);
        }
        if x.is_empty() {
            return Ok(true);
        }
    }
}

/// The folders on the way to a file.
fn parents(rel: &str) -> impl Iterator<Item = &str> {
    rel.match_indices('/').map(|(i, _)| &rel[..i])
}

/// Make the folders on the way to `rel` in `to`, for this user only at first; see
/// [`rights`]. They have the old ones' mark before anything is in them.
fn folders(rel: &str, old: &Path, to: &Path, made: &mut Vec<String>) -> io::Result<()> {
    for d in parents(rel) {
        if there(&to.join(d))?.is_none() {
            DirBuilder::new().mode(0o700).create(to.join(d))?;
            made.push(d.into());
        }
        take_mark(&old.join(d), &to.join(d))?;
    }
    Ok(())
}

/// The folders that were made get the old ones' permissions, once all is in them.
fn rights(made: &[String], to: &Path, found: &Found) -> io::Result<()> {
    for d in made.iter().rev() {
        let f = File::open(to.join(d))?;
        flush(&f, false)?;
        f.set_permissions(Permissions::from_mode(found.dirs.get(d).copied().unwrap_or(0o700)))?;
    }
    Ok(())
}

/// How a try is called while it isn't done, with the process's number after it.
const TRY: &str = ".OpenWhy.partial-";

/// What tries left: folders with exactly such a name, of this user.
fn leftovers(at: &Places) -> Vec<PathBuf> {
    // SAFETY: a plain call.
    let me = unsafe { libc::getuid() };
    let ours = |e: &std::fs::DirEntry| {
        let number = e.file_name().to_str().and_then(|n| n.strip_prefix(TRY)).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        number && std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir() && m.uid() == me)
    };
    std::fs::read_dir(&at.support).into_iter().flatten().flatten().filter(ours).map(|e| e.path()).collect()
}

/// Needs the [`lock`]: another process may be at it.
fn clear(at: &Places) {
    /// A folder that may not be written to can't be emptied.
    fn open_up(dir: &Path) {
        let _ = std::fs::set_permissions(dir, Permissions::from_mode(0o700));
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                open_up(&e.path());
            }
        }
    }
    for p in leftovers(at) {
        open_up(&p);
        // Doesn't follow links.
        let _ = std::fs::remove_dir_all(p);
    }
}

/// Only one at a time, also of two processes. It is on `Application Support`
/// itself, so that no file has to be made; it ends with the process.
fn lock(at: &Places) -> Result<File, Trouble> {
    let f = File::open(&at.support)?;
    let begun = Instant::now();
    // SAFETY: a plain call.
    while unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let e = io::Error::last_os_error();
        let wait = matches!(e.raw_os_error(), Some(libc::EWOULDBLOCK | libc::EINTR));
        if !wait || begun.elapsed() > Duration::from_secs(20) {
            return Err(e.into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(f)
}

// ---- What there is

/// Whether there are new data. An error: nobody knows.
fn has_new(at: &Places) -> Result<bool, Trouble> {
    match there(&at.new())? {
        None => Ok(false),
        Some(m) if m.is_symlink() => Err(Trouble::Link),
        Some(m) if m.is_dir() => Ok(std::fs::read_dir(at.new())?.next().is_some()),
        Some(_) => Ok(true),
    }
}

/// If it can't be told, it is [`State::First`]: then [`carry`] says why.
pub fn state(at: &Places) -> State {
    let note = Note::read(at);
    if note.as_ref().is_some_and(|n| n.done) || look(at).is_ok_and(|f| f.files.is_empty()) {
        return State::Nothing;
    }
    if note.is_some() || has_new(at) == Ok(true) { State::Later } else { State::First }
}

// ---- Copying

/// How often it begins again if the old files change.
const TRIES: usize = 4;

/// Copy the old data, whatever [`state`] says. If there is nothing to do, nothing
/// is changed and [`Brought`] is empty.
pub fn carry(at: &Places, watch: &Watch) -> Result<Brought, Trouble> {
    if state(at) == State::Nothing {
        return Ok(Brought::default());
    }
    has_new(at)?;
    if (watch.running)() {
        return Err(Trouble::Running);
    }
    let _lock = lock(at)?;
    // Another one was faster.
    if state(at) == State::Nothing {
        return Ok(Brought::default());
    }
    clear(at);
    let stage = at.support.join(format!("{TRY}{}", std::process::id()));
    let mut r = Err(Trouble::Changing);
    for n in 0..TRIES {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        r = attempt(at, watch, &stage);
        clear(at);
        if r != Err(Trouble::Changing) {
            break;
        }
    }
    r
}

fn attempt(at: &Places, watch: &Watch, stage: &Path) -> Result<Brought, Trouble> {
    let found = look(at)?;
    let old = Reader::new(at, &found)?;
    let mut b = Brought { left: found.left.clone(), ..Brought::default() };
    DirBuilder::new().mode(0o700).create(stage)?;
    if old.old.is_some() {
        take_mark(&at.old(), stage)?;
    }

    let mut made = vec![];
    for rel in found.files.keys() {
        (watch.step)(Step::File(rel))?;
        folders(rel, &at.old(), stage, &mut made)?;
        let (mut from, to) = (old.open(rel)?, stage.join(rel));
        let mut copy = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&to)?;
        let dir = if rel == SETTINGS_FILE && found.oldest { at.oldest() } else { at.old() };
        take_mark(&dir.join(rel), &to).map_err(gone)?;
        io::copy(&mut from, &mut copy)?;
        copy.set_permissions(Permissions::from_mode(from.metadata()?.mode() & 0o777))?;
        flush(&copy, false)?;
    }

    (watch.step)(Step::Check)?;
    for rel in found.files.keys() {
        let (from, copy) = (old.open(rel)?, OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(stage.join(rel))?);
        let rights = |f: &File| io::Result::Ok(f.metadata()?.mode() & 0o777);
        if !same(&from, &copy)? || rights(&from)? != rights(&copy)? {
            // Is it the old one that is different now?
            old.open(rel)?;
            return Err(Trouble::Differs);
        }
        if rel.ends_with(".json") && serde_json::from_slice::<serde_json::Value>(&std::fs::read(stage.join(rel))?).is_err() {
            b.damaged.push(rel.clone());
        }
    }

    if !has_new(at)? {
        b.files = found.files.keys().cloned().collect();
        rights(&made, stage, &found)?;
        Note::of(&b).write(stage)?;
        (watch.step)(Step::Place)?;
        if look(at)? != found {
            return Err(Trouble::Changing);
        }
        if place(stage, &at.new())? {
            // All is there. What fails now doesn't change that.
            let _ = File::open(&at.support).and_then(|d| flush(&d, true));
            let _ = (watch.step)(Step::Placed);
            return Ok(b);
        }
        // Someone made it in between.
        has_new(at)?;
        b.files.clear();
    }
    add(at, watch, stage, &found, b)
}

/// Give a finished folder its name; false if there is something of that name.
fn place(stage: &Path, new: &Path) -> io::Result<bool> {
    let taken = |e: &io::Error| matches!(e.raw_os_error(), Some(libc::EEXIST | libc::ENOTEMPTY | libc::ENOTDIR));
    match rename(stage, new, libc::RENAME_EXCL) {
        Err(e) if taken(&e) => {}
        r => return r.map(|()| true),
    }
    // Takes the place of an empty folder, and of nothing else.
    match std::fs::rename(stage, new) {
        Err(e) if taken(&e) => Ok(false),
        r => r.map(|()| true),
    }
}

/// What the new folder has of a file.
enum Own {
    Free,
    Same,
    /// It says that there is nothing.
    Nothing,
    Kept,
}

fn own(new: &Path, rel: &str, copy: &Path) -> io::Result<Own> {
    for d in parents(rel) {
        match there(&new.join(d))? {
            Some(m) if m.is_dir() => {}
            // A link would lead out of the folder.
            Some(_) => return Ok(Own::Kept),
            None => return Ok(Own::Free),
        }
    }
    match there(&new.join(rel))? {
        None => return Ok(Own::Free),
        Some(m) if m.is_file() => {}
        Some(_) => return Ok(Own::Kept),
    }
    Ok(match File::open(new.join(rel)) {
        Ok(f) if same(&f, &File::open(copy)?)? => Own::Same,
        Ok(_) if says_nothing(rel, &new.join(rel)) => Own::Nothing,
        _ => Own::Kept,
    })
}

/// What the app writes when there is no card, no job and no fact.
fn says_nothing(rel: &str, file: &Path) -> bool {
    if !["cards.json", "job.json", "facts/facts.json"].contains(&rel) {
        return false;
    }
    let Some(v) = std::fs::read(file).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { return false };
    match rel {
        "cards.json" => v.as_array().is_some_and(|a| a.is_empty()),
        "job.json" => v.as_str().is_some_and(|s| s.trim().is_empty()),
        _ => v["facts"].as_array().is_some_and(|a| a.is_empty()),
    }
}

/// There are new data: only what isn't there comes, each file whole.
fn add(at: &Places, watch: &Watch, stage: &Path, found: &Found, mut b: Brought) -> Result<Brought, Trouble> {
    if look(at)? != *found {
        return Err(Trouble::Changing);
    }
    let (new, mut made) = (at.new(), vec![]);
    for rel in found.files.keys() {
        let (copy, to) = (stage.join(rel), new.join(rel));
        let came = match own(&new, rel, &copy)? {
            Own::Same => true,
            Own::Kept => false,
            Own::Free => {
                (watch.step)(Step::Place)?;
                folders(rel, &at.old(), &new, &mut made)?;
                match rename(&copy, &to, libc::RENAME_EXCL) {
                    Err(e) if e.raw_os_error() == Some(libc::EEXIST) => false,
                    r => r.map(|()| true)?,
                }
            }
            Own::Nothing => {
                (watch.step)(Step::Place)?;
                folders(rel, &at.old(), &new, &mut made)?;
                rename(&copy, &to, libc::RENAME_SWAP)?;
                // Did someone write something in it just before?
                let nothing = says_nothing(rel, &copy);
                if !nothing {
                    rename(&copy, &to, libc::RENAME_SWAP)?;
                }
                nothing
            }
        };
        if came { b.files.push(rel.clone()) } else { b.kept.push(rel.clone()) }
    }
    b.damaged.retain(|d| b.files.contains(d));
    rights(&made, &new, found)?;
    clear(at);
    Note::of(&b).write(&new)?;
    let _ = (watch.step)(Step::Placed);
    Ok(b)
}

/// Without the old data. They can still come later.
pub fn begin_empty(at: &Places) -> Result<(), Trouble> {
    let _lock = lock(at)?;
    clear(at);
    if state(at) != State::First {
        return Ok(());
    }
    // It must not be there without its note, or the person is asked again.
    has_new(at)?;
    let stage = at.support.join(format!("{TRY}{}", std::process::id()));
    let r = DirBuilder::new().mode(0o700).create(&stage).and_then(|()| Note::default().write(&stage)).and_then(|()| place(&stage, &at.new()));
    clear(at);
    // Someone made it in between: then there are new data.
    r?;
    let _ = File::open(&at.support).and_then(|d| flush(&d, true));
    Ok(())
}

/// What came along, until the person has [`seen`] it.
pub fn to_say(at: &Places) -> Option<Brought> {
    let Note { files, kept, left, damaged, .. } = Note::read(at).filter(|n| n.done && !n.seen)?;
    Some(Brought { files, kept, left, damaged })
}

pub fn seen(at: &Places) {
    if let Some(n) = Note::read(at).filter(|n| !n.seen) {
        // If it can't be written, it is said once more.
        let _ = Note { seen: true, ..n }.write(&at.new());
    }
}

/// What the app begins with.
#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    /// Nothing to say.
    Go,
    /// Say this once, and go on.
    Say(Brought),
    /// Ask before anything else.
    Stuck(Trouble),
}

pub fn at_start(at: &Places, watch: &Watch) -> Start {
    if state(at) == State::First {
        return match carry(at, watch) {
            Ok(b) if b == Brought::default() => to_say(at).map_or(Start::Go, Start::Say),
            Ok(b) => Start::Say(b),
            Err(e) => Start::Stuck(e),
        };
    }
    // Copies that a crash left when the person asked for them later.
    if !leftovers(at).is_empty() && let Ok(_lock) = lock(at) {
        clear(at);
    }
    to_say(at).map_or(Start::Go, Start::Say)
}

/// Of the old app's user defaults, what the new one begins with.
pub fn choices(old: &BTreeMap<String, serde_json::Value>) -> Vec<(String, bool)> {
    CHOICES.iter().filter_map(|k| Some((k.to_string(), old.get(*k)?.as_bool()?))).collect()
}

const CHOICES: [&str; 2] = ["SUEnableAutomaticChecks", "SUAutomaticallyUpdate"];

/// Those user defaults of the old app that [`choices`] looks at. Changes nothing.
pub fn old_defaults() -> BTreeMap<String, serde_json::Value> {
    use objc2_foundation::{NSNumber, NSString, NSUserDefaults};
    // A test doesn't read the person's own.
    if cfg!(test) {
        return BTreeMap::new();
    }
    let Some(all) = NSUserDefaults::standardUserDefaults().persistentDomainForName(&NSString::from_str(OLD_BUNDLE_ID)) else { return BTreeMap::new() };
    let one = |k: &&str| Some((k.to_string(), all.objectForKey(&NSString::from_str(k))?.downcast::<NSNumber>().ok()?.as_bool().into()));
    CHOICES.iter().filter_map(one).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Read it.
    Seen,
    /// Try again.
    Again,
    /// Begin empty.
    Empty,
}

/// The buttons.
pub fn label(a: Answer, zh: bool) -> &'static str {
    match (a, zh) {
        (Answer::Seen, true) => "知道了",
        (Answer::Again, true) => "再試一次",
        (Answer::Empty, true) => "先用空的開始",
        (Answer::Seen, false) => "OK",
        (Answer::Again, false) => "Try Again",
        (Answer::Empty, false) => "Start Empty",
    }
}

#[cfg(test)]
mod tests;
