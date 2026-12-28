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
//! # Not done yet
//!
//! What does the work returns [`Trouble::NotYet`] or nothing. `Places`, its guard
//! and [`label`] are done.

// Until it is built and used.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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
        Some(Places::at(crate::settings::Settings::path().parent()?.parent()?))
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
        Watch { running: &|| old_is_open(&[]), step: &|_| Ok(()) }
    }
}

/// Whether the old version is among the apps with these bundle ids.
pub fn old_is_open(_bundle_ids: &[String]) -> bool {
    false
}

pub fn state(_at: &Places) -> State {
    State::Nothing
}

/// Copy the old data, whatever [`state`] says. If there is nothing to do, nothing
/// is changed and [`Brought`] is empty.
pub fn carry(_at: &Places, _watch: &Watch) -> Result<Brought, Trouble> {
    Err(Trouble::NotYet)
}

/// Without the old data. They can still come later.
pub fn begin_empty(_at: &Places) -> Result<(), Trouble> {
    Err(Trouble::NotYet)
}

/// What came along, until the person has [`seen`] it.
pub fn to_say(_at: &Places) -> Option<Brought> {
    None
}

pub fn seen(_at: &Places) {}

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

pub fn at_start(_at: &Places, _watch: &Watch) -> Start {
    Start::Stuck(Trouble::NotYet)
}

/// What came along, where the old data are, and that they are the person's to
/// delete. `zh`: in Chinese, else in English.
pub fn words(_brought: &Brought, _zh: bool) -> String {
    String::new()
}

/// What went wrong, that nothing is lost, and what they can do.
pub fn trouble_words(_trouble: Trouble, _zh: bool) -> String {
    String::new()
}

/// Where a key of one's own is needed: that it has to be saved once more. None if
/// there is one (`saved`), or if nothing came from the old version.
pub fn key_words(_at: &Places, _saved: bool, _zh: bool) -> Option<String> {
    None
}

/// Of the old app's user defaults, what the new one begins with.
pub fn choices(_old: &BTreeMap<String, serde_json::Value>) -> Vec<(String, bool)> {
    vec![]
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

/// The message with its buttons, in the main window. Only shows and asks: what
/// follows from the answer is up to who calls it.
pub fn show(_ui: &mut egui::Ui, _start: &Start, _zh: bool) -> Option<Answer> {
    None
}

#[cfg(test)]
mod tests;
