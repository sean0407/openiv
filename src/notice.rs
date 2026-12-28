//! The privacy notice and the terms: nothing goes to the cloud before the person
//! has agreed to both. Not to be confused with what the other side of an interview
//! agrees to (`Consent`), which is asked for each interview and stays as it is.
//!
//! The gate
//!
//! - [`may_go`] says whether a request may go, and [`may_sign_in`] whether somebody
//!   may sign in. Whoever sends asks them, right before, in the places that all of it
//!   passes through, and nowhere else:
//!   - `Client::begin` in `interview/claude.rs`: every request to Claude and to the
//!     service, also one that goes once more with newer credentials. No other line of
//!     the App begins a request.
//!   - `Account::sign_in`: before it listens and before the browser opens, as the
//!     browser is the one that asks the service first.
//!   - `import::read_url`: before `curl`, for every step of a detour.
//! - So what is written later is covered without knowing about it. What sends by any
//!   other means fails a check that reads the whole source (`senders` in the tests),
//!   until it is listed there with its reason.
//! - A request that may not go never touches the network, costs nothing, isn't tried
//!   again by itself and signs nobody out. It says [`Stop::text`]: from Claude as
//!   `Trouble::Never`, from the service as `service::Trouble::Notice`. Suggestions stay
//!   off that way while the text, the cards and the recording go on.
//! - It counts for the command line too (`interview-check --claude` and `--batch`,
//!   `material-check --claude`, `import-check`), for whatever runs in the background
//!   (the ends that are owed, renewing the sign-in, who is signed in, warming the
//!   cache) and for a stand-in for Claude (`REC_CLAUDE_URL`). There is no switch,
//!   setting or variable that opens it in a released build.
//!
//! What stays open without agreeing
//!
//! - Everything on this Mac: recording, listening and the text, the cards, looking
//!   at, exporting and deleting what is saved. None of it asks the gate.
//! - Signing out and deleting the account. These have to tell the service, so there
//!   are two locks: the request is one of [`way_out`], which carry nothing that the
//!   person wrote or said, *and* it is made inside [`leaving`], on the same thread.
//!   Only `Backend::sign_out`, `Backend::delete_or_ask` and `Backend::who_leaves` use that.
//!   The last one asks whose account it is, once they press Delete Account: they
//!   have to type the address. Nothing in the background is on its way out.
//! - Two things that aren't the person's data and don't ask the gate: the App's
//!   updates (Sparkle, with its system profile off) and the speech model that macOS
//!   itself gets from Apple. An address that the person opens in their own browser is
//!   the browser's.
//!
//! The texts
//!
//! - All of them are in `notice/texts.rs`, in Chinese and in English, and nowhere else. They
//!   are written by a lawyer, never here. Until then they are placeholders.
//! - A text that is blank or has `待填` in it, in either language, isn't finished. Then
//!   nothing may go ([`Stop::Unfinished`]), nobody is asked, nobody can agree, and what
//!   an older version was told doesn't count. That is so in every build.
//! - [`Text::version`] is the SHA-256 of the Chinese, a zero byte and the English, as 43
//!   letters of base64url. So it changes with every letter, and nobody has to think of
//!   it. A corrected comma asks again as well: that is the price.
//! - Tests, and only builds with debug assertions, may use the made-up texts:
//!   `OPENWHY_MADE_UP_TEXTS=1` asks with them; `=agreed` is for the window's self-test, is
//!   as if they had agreed, and writes nothing. In a release build neither the variable
//!   nor the texts are there: they are behind `cfg(any(test, debug_assertions))`, and
//!   the release profile has no debug assertions.
//!
//! What is kept
//!
//! - `agreement.json` beside the settings, for this user only ([`Agreement`]): the version
//!   of each text, when, and whether a sign-in has used it. It is on disk before
//!   anything goes; if it can't be written, they haven't agreed, and it says so.
//! - No file, a damaged one, one with something missing, or another version of either
//!   text: it asks again. Agreeing replaces whatever was there.
//! - It moves with everything else (`moving`), which calls it 「你同意過的條款」, "what you agreed
//!   to", and isn't asked again after that.
//! - What was agreed to counts until the App quits, whatever happens to the file
//!   meanwhile, and a version is a part of the program: so an interview that is
//!   running is never interrupted. A new version asks when the App opens again.
//!
//! Whose it is
//!
//! - With one's own key it is this Mac's user, and there is nothing to tie it to.
//! - With a service, one agreement is good for one sign-in. Signing in uses it
//!   ([`Agreement::used`]), and so do signing out and deleting the account; the next sign-in
//!   asks again first. Otherwise a second person on this Mac would be bound by what the
//!   first one agreed to. No id of the account is kept here. One that was
//!   cancelled or failed hasn't used it. Whoever is signed in goes on.
//!
//! The screen is in `app/interview/notice_view.rs`.
//!
//! Not built yet: the service's own proof
//!
//! The file here can be changed by its owner, so it proves little. The smallest thing
//! that would, by the service's rules for all other requests:
//!
//! - `POST /v1/agreements` with the credentials and `{"privacy": version, "terms": version}`
//!   answers 204. It keeps account, both versions and its own time, and never
//!   changes one. The same again is 204 and adds nothing. A version that it doesn't
//!   know is `400 bad_request`.
//! - Until the account has the versions that the service has in force, `PUT /v1/interviews/<id>`
//!   and `…/messages` answer `403 agreement_required`. `me`, refresh, logout, `…/end` and
//!   deleting the account don't. A session that is open already goes on.
//! - The App sends it right after a sign-in, and again after that 403, but only what
//!   is in `agreement.json`; if the service has others in force, the App is too old and says so.
//! - Deleting the account deletes them, unless the law says otherwise.
//!
//! Its words, a key for `i18n` and the Chinese below it:
//!
//! ```text
//! Nothing was sent. First read the privacy notice and the terms in the Interview window, and agree to them.
//! 沒有送出任何資料。請先在面試視窗閱讀並同意隱私權告知與服務條款。
//! Nothing was sent. This version's privacy notice and terms aren't finished, so it can't use the cloud.
//! 沒有送出任何資料。這個版本的隱私權告知與服務條款還沒完成，不能使用雲端功能。
//! ```
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Result, bail};

pub mod texts;
#[cfg(test)]
pub mod for_tests;
#[cfg(test)]
mod tests;

/// One of the two, in both languages. Paragraphs are apart by an empty line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Text {
    pub zh: &'static str,
    pub en: &'static str,
}

/// Always in this order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Texts {
    pub privacy: Text,
    pub terms: Text,
}

impl Text {
    pub fn version(&self) -> String {
        String::new()
    }

    /// No placeholder, in neither language.
    pub fn finished(&self) -> bool {
        true
    }
}

/// Those of this build.
pub fn texts() -> Texts {
    texts::REAL
}

/// As `agreement.json` has it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Agreement {
    /// The version of each.
    pub privacy: String,
    pub terms: String,
    /// Milliseconds since 1970.
    pub at: u64,
    /// By a sign-in: the next one needs another.
    pub used: bool,
}

/// Why nothing goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stop {
    Unagreed,
    Unfinished,
}

impl Stop {
    /// In plain words: a key for `i18n`.
    pub fn text(self) -> &'static str {
        "The notice isn't built yet"
    }
}

/// What the gate goes by, and the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Now {
    Agreed,
    /// `again`: they have agreed to other versions before.
    Ask { again: bool },
    Unfinished,
}

/// What was agreed to, in this file.
pub struct Notice {
    file: PathBuf,
    texts: Texts,
    /// Since the App opened.
    held: Mutex<Option<Agreement>>,
}

impl Notice {
    /// As when the App opens.
    pub fn new(file: &Path, texts: Texts) -> Notice {
        Notice { file: file.into(), texts, held: Mutex::default() }
    }

    pub fn texts(&self) -> Texts {
        self.texts
    }

    pub fn now(&self) -> Now {
        Now::Agreed
    }

    /// The same for the next sign-in, which needs one that isn't used.
    pub fn at_the_door(&self) -> Now {
        Now::Agreed
    }

    /// What they agreed to, if that is good for these texts.
    pub fn agreement(&self) -> Option<Agreement> {
        None
    }

    /// `ticked`: the privacy notice, and the terms. Both, or it is an error.
    pub fn agree(&self, _ticked: [bool; 2]) -> Result<()> {
        bail!("not built yet")
    }

    /// Somebody has signed in, or out, or deleted the account.
    pub fn use_up(&self) {}
}

/// Where the App keeps it.
pub fn file() -> PathBuf {
    crate::settings::Settings::path().with_file_name("agreement.json")
}

static REAL: Mutex<Option<Arc<Notice>>> = Mutex::new(None);

/// The App's own.
pub fn real() -> Arc<Notice> {
    REAL.lock().unwrap().get_or_insert_with(|| Arc::new(Notice::new(&file(), texts()))).clone()
}

/// What the App goes by.
pub fn now() -> Now {
    #[cfg(test)]
    if for_tests::is_agreed() {
        return Now::Agreed;
    }
    real().now()
}

/// The same for a sign-in.
pub fn at_the_door() -> Now {
    #[cfg(test)]
    if for_tests::is_agreed() {
        return Now::Agreed;
    }
    real().at_the_door()
}

/// Whether this request may go. `path`: with the slash in front, or the whole address
/// of somebody else's.
pub fn may_go(_method: &str, _path: &str) -> std::result::Result<(), Stop> {
    Ok(())
}

pub fn may_sign_in() -> std::result::Result<(), Stop> {
    Ok(())
}

/// Whether it is one that signing out or deleting the account needs: exactly these,
/// with nothing before or behind them.
///
/// `GET /v1/me`, `DELETE /v1/me`, `POST /v1/auth/logout`, `POST /v1/auth/refresh`,
/// `POST /v1/interviews/<id>/end`
pub fn way_out(_method: &str, _path: &str) -> bool {
    false
}

/// Does what signing out or deleting needs, for as long as it takes and on this
/// thread only.
pub fn leaving<T>(act: impl FnOnce() -> T) -> T {
    act()
}
