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
//! - `.github/workflows/release.yml` publishes nothing while the texts aren't finished, as that
//!   would take the cloud from everybody who has it. Before the other tests, and before any
//!   secret, it runs two that nobody else does: `the_real_texts_are_finished` and
//!   `a_released_app_has_no_made_up_texts`.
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
//!   first one agreed to. No id of the account is kept here. Whoever is signed in goes on.
//! - Agreeing while somebody is signed in, as to a new version, is theirs: it is used from
//!   the first moment. The service may sign them out later, and somebody else come.
//! - A sign-in marks it as used on disk before the credentials are in the store
//!   ([`Notice::use_up`]). If the App crashes in between, it asks once too often. If it can neither
//!   be marked nor removed, the credentials aren't kept, nobody is signed in, and it is
//!   `service::Trouble::Unmarked`.
//! - So whoever signs out had used theirs long before, and there is nothing left to write.
//!   What may still be unused then came some other way, as with a move from another Mac. If that
//!   can neither be marked nor removed, signing out and deleting go on all the same, but
//!   [`Notice::left_behind`] is true, and the account's card says [`LEFT_BEHIND`] until it worked: at
//!   the next [`Notice::use_up`], which tries again, or when somebody agrees.
//! - It isn't used by a sign-in that got no credentials: cancelled, too late, refused,
//!   without a connection, or the service was busy. After any 200 from `/v1/auth/token` it is
//!   used, also if that can't be read, or the keychain doesn't take it.
//! - [`Notice::at_the_door`] says `again` only if the texts are others than those agreed
//!   to, just as [`Notice::now`] does: a used one alone doesn't mean that anything has changed.
//!
//! Known limits
//!
//! - Two of the App's processes at once (the window and a command, or two copies): each goes by
//!   what it read when it opened. So one may still sign somebody in with an agreement that
//!   the other has used, or go on with what the other has replaced, or tell the service what
//!   was agreed to here once somebody else has signed in there.
//! - The file belongs to the person, who can write or change it by hand. It is no proof
//!   against them; that takes the service (below).
//! - What a file from this Mac names elsewhere: see `interview/import.rs`.
//!
//! The screen is in `app/interview/notice_view.rs`.
//!
//! Telling the service
//!
//! The file here can be changed by its owner, so it proves little. So a build for a service
//! tells it: `POST /v1/agreements` with the credentials and `{"privacy": version, "terms": version}`,
//! nothing else, answers 204. The service keeps the account, both versions and its own time.
//! With one's own key there is no such request.
//!
//! - What goes is exactly what [`Notice::agreement`] has: never the versions of this build's texts by
//!   themselves. Without an agreement that is good for these texts, or without somebody who
//!   is signed in, nothing goes. It is no way out, so the gate is as shut for it as for
//!   any other. `agreement.json` is neither written nor touched for it.
//! - By the way ([`Backend::tell_agreed`](crate::interview::service::Backend::tell_agreed)): the
//!   window has it done right after a sign-in, and when somebody who is signed in agrees. Not when
//!   the App opens. It goes once, and nobody waits for it, not even signing out. Whatever comes of it
//!   is neither shown nor said, and signs nobody out: a 401 for it is left at that.
//! - When a session is refused: `PUT /v1/interviews/<id>` says `403 agreement_required` until the account
//!   has told it the versions that are in force there. Then what is held goes, and after a 204 the same
//!   PUT, with the same id, once more. Whatever that says is the end of it, also a 5xx, until there is
//!   another question. Only a 409 is what it is without agreements: a new id for one that is
//!   used up, and room made by ending what nobody uses (`interview/service.rs`), or the interview
//!   would lose its suggestions for having been told.
//! - It is told once at most for each session that is opened, whatever comes in between: after that
//!   `agreement_required` isn't told again.
//! - All of that, the 409s too, is within what a session may take anyway, which is three tries that nobody
//!   answers, a little over 31 seconds. What isn't there by then is `NoConnection`. Pressing stop ends it at once.
//! - Without the 204 the PUT doesn't go again, and it is what the trouble is elsewhere: `SignedOut` for 401,
//!   renewed once before that; `TooFast` for 429; `Unavailable` for the 5xx, and for 404, as a service
//!   without the path is one that isn't ready; `NoConnection`. All of these keep the id for the next try.
//! - A 400 for the versions, or another `agreement_required` after the 204, is `service::Trouble::TooOld`: the service wants
//!   texts that this build doesn't have. It is for good, for this interview, and the id is given up.
//! - If nothing is held, as in a self-test that is `=agreed`, nothing goes and it is
//!   `service::Trouble::Notice` with [`Stop::Unagreed`]. Any other 403 is `Other`, as ever.
//! - It is all for the sign-in that it began with. If they sign out or delete the account
//!   meanwhile, nothing more goes, also if somebody else has signed in by then: `SignedOut`.
//! - A session that is open goes on whatever is in force: only a PUT is asked for this.
//!
//! Its words, a key for `i18n` and the Chinese below it:
//!
//! ```text
//! Nothing was sent. First read the privacy notice and the terms in the Interview window, and agree to them.
//! 沒有送出任何資料。請先在面試視窗閱讀並同意隱私權告知與服務條款。
//! Nothing was sent. This version's privacy notice and terms aren't finished, so it can't use the cloud.
//! 沒有送出任何資料。這個版本的隱私權告知與服務條款還沒完成，不能使用雲端功能。
//! Nothing was sent. After this interview, read the privacy notice and the terms in this window, and agree to them.
//! 沒有送出任何資料。這場面試結束後，請在這個視窗閱讀並同意隱私權告知與服務條款。
//! What you agreed to can't be updated on this Mac, so you aren't signed in. Check that the disk isn't full, and try again.
//! 無法更新這台 Mac 上的同意紀錄，所以沒有登入。請確認磁碟還有空間，再試一次。
//! What you agreed to is still on this Mac and can't be updated, so whoever signs in next may not be asked. Check that the disk isn't full.
//! 你的同意紀錄還留在這台 Mac 上，無法更新，下一位登入的人可能不會被詢問。請確認磁碟還有空間。
//! This version of the App is too old: the privacy notice and the terms have changed. Update the App and try again.
//! 這個版本的 App 太舊，隱私權告知與服務條款已經更新。請更新 App 再試。
//! ```
//!
//! The third takes the place of the first while an interview is on the screen, as there is no
//! button for it then ([`while_it_runs`]). The command line keeps the first.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

use anyhow::{Result, ensure};

use crate::interview::{account, budget};

pub mod texts;
#[cfg(test)]
pub mod for_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod told_tests;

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
        account::challenge(&format!("{}\0{}", self.zh, self.en))
    }

    /// No placeholder, in neither language.
    pub fn finished(&self) -> bool {
        [self.zh, self.en].iter().all(|t| !t.trim().is_empty() && !t.contains("待填"))
    }
}

/// Those of this build.
pub fn texts() -> Texts {
    #[cfg(any(test, debug_assertions))]
    if cfg!(test) || made_up().is_some() {
        return texts::MADE_UP;
    }
    texts::REAL
}

/// How somebody asked for the made-up texts, in a build that has them.
pub fn made_up() -> Option<std::ffi::OsString> {
    #[cfg(any(test, debug_assertions))]
    return std::env::var_os("OPENWHY_MADE_UP_TEXTS");
    #[cfg(not(any(test, debug_assertions)))]
    None
}

/// It is as if they had agreed, whatever the file says.
fn settled() -> bool {
    #[cfg(test)]
    if for_tests::is_agreed() {
        return true;
    }
    made_up().is_some_and(|how| how == "agreed")
}

/// As `agreement.json` has it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Agreement {
    /// The version of each.
    pub privacy: String,
    pub terms: String,
    /// Milliseconds since 1970.
    pub at: u64,
    /// By a sign-in, or by whoever was signed in already: the next sign-in needs another.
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
        match self {
            Stop::Unagreed => "Nothing was sent. First read the privacy notice and the terms in the Interview window, and agree to them.",
            Stop::Unfinished => "Nothing was sent. This version's privacy notice and terms aren't finished, so it can't use the cloud.",
        }
    }
}

/// See [`Notice::left_behind`]: a key for `i18n`.
pub const LEFT_BEHIND: &str = "What you agreed to is still on this Mac and can't be updated, so whoever signs in next may not be asked. Check that the disk isn't full.";

/// Why there are no suggestions, as an interview on the screen says it: what isn't about
/// this stays as it is.
pub fn while_it_runs(why: &str) -> &str {
    if why == Stop::Unagreed.text() { "Nothing was sent. After this interview, read the privacy notice and the terms in this window, and agree to them." } else { why }
}

/// What the gate goes by, and the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Now {
    Agreed,
    /// `again`: they have agreed to other versions before, so the texts have changed.
    Ask { again: bool },
    Unfinished,
}

/// What was agreed to, in this file.
pub struct Notice {
    file: PathBuf,
    texts: Texts,
    /// Since the App opened.
    held: Mutex<Option<Agreement>>,
    /// See [`Notice::left_behind`]. Only changes while `held` is locked.
    left: AtomicBool,
}

impl Notice {
    /// As when the App opens.
    pub fn new(file: &Path, texts: Texts) -> Notice {
        Notice { file: file.into(), texts, held: Mutex::new(std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok())), left: AtomicBool::new(false) }
    }

    pub fn texts(&self) -> Texts {
        self.texts
    }

    pub fn now(&self) -> Now {
        if !self.finished() {
            return Now::Unfinished;
        }
        match &*self.held.lock().unwrap() {
            Some(a) if (&a.privacy, &a.terms) == (&self.texts.privacy.version(), &self.texts.terms.version()) => Now::Agreed,
            a => Now::Ask { again: a.is_some() },
        }
    }

    fn finished(&self) -> bool {
        self.texts.privacy.finished() && self.texts.terms.finished()
    }

    /// The same for the next sign-in, which needs one that isn't used.
    pub fn at_the_door(&self) -> Now {
        match self.agreement() {
            Some(a) if a.used => Now::Ask { again: false },
            _ => self.now(),
        }
    }

    /// What they agreed to, if that is good for these texts.
    pub fn agreement(&self) -> Option<Agreement> {
        if self.now() == Now::Agreed { self.held.lock().unwrap().clone() } else { None }
    }

    /// `ticked`: the privacy notice, and the terms. Both, or it is an error. `signed_in`:
    /// whether somebody is, at the service; then it is used at once.
    pub fn agree(&self, ticked: [bool; 2], signed_in: bool) -> Result<()> {
        ensure!(ticked == [true, true] && self.finished(), "there is nothing they have agreed to");
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis() as u64;
        let new = Agreement { privacy: self.texts.privacy.version(), terms: self.texts.terms.version(), at, used: signed_in };
        let mut held = self.held.lock().unwrap();
        self.write(&new)?;
        *held = Some(new);
        self.left.store(false, SeqCst);
        Ok(())
    }

    /// Somebody is about to be signed in, or out, or has deleted the account. An error if the
    /// file still has one that isn't used: for a sign-in, a reason to stop.
    pub fn use_up(&self) -> Result<()> {
        let mut held = self.held.lock().unwrap();
        let Some(a) = held.as_mut().filter(|a| !a.used || self.left_behind()) else { return Ok(()) };
        a.used = true;
        let done = self.write(a).or_else(|e| {
            eprintln!("rec: agreement.json can't be written: {e:#}");
            // Else the next one could sign in with it once the App opens again.
            match std::fs::remove_file(&self.file) {
                Err(gone) if gone.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        });
        self.left.store(done.is_err(), SeqCst);
        done
    }

    /// Whether the file still has one that isn't used, though it is: the App would take it
    /// for good when it opens again.
    pub fn left_behind(&self) -> bool {
        self.left.load(SeqCst)
    }

    fn write(&self, a: &Agreement) -> Result<()> {
        budget::write_private(&self.file, &serde_json::to_vec(a)?)
    }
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
    if settled() { Now::Agreed } else { real().now() }
}

/// The same for a sign-in.
pub fn at_the_door() -> Now {
    if settled() { Now::Agreed } else { real().at_the_door() }
}

/// The same as [`Notice::use_up`].
pub fn use_up() -> Result<()> {
    if settled() { Ok(()) } else { real().use_up() }
}

fn open(now: Now) -> std::result::Result<(), Stop> {
    match now {
        Now::Agreed => Ok(()),
        Now::Ask { .. } => Err(Stop::Unagreed),
        Now::Unfinished => Err(Stop::Unfinished),
    }
}

thread_local! {
    /// See [`leaving`].
    static LEAVING: Cell<bool> = const { Cell::new(false) };
}

/// Whether this request may go. `path`: with the slash in front, or the whole address
/// of somebody else's.
pub fn may_go(method: &str, path: &str) -> std::result::Result<(), Stop> {
    if LEAVING.get() && way_out(method, path) { Ok(()) } else { open(now()) }
}

pub fn may_sign_in() -> std::result::Result<(), Stop> {
    open(at_the_door())
}

/// Whether it is one that signing out or deleting the account needs: exactly these,
/// with nothing before or behind them.
///
/// `GET /v1/me`, `DELETE /v1/me`, `POST /v1/auth/logout`, `POST /v1/auth/refresh`,
/// `POST /v1/interviews/<id>/end`
pub fn way_out(method: &str, path: &str) -> bool {
    let id = |id: &str| id.len() == 36 && id.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit());
    match (method, path) {
        ("GET" | "DELETE", "/v1/me") | ("POST", "/v1/auth/logout" | "/v1/auth/refresh") => true,
        ("POST", p) => p.strip_prefix("/v1/interviews/").and_then(|p| p.strip_suffix("/end")).is_some_and(id),
        _ => false,
    }
}

/// Does what signing out or deleting needs, for as long as it takes and on this
/// thread only.
pub fn leaving<T>(act: impl FnOnce() -> T) -> T {
    /// Also when it breaks off.
    struct Before(bool);
    impl Drop for Before {
        fn drop(&mut self) {
            LEAVING.set(self.0);
        }
    }
    let _before = Before(LEAVING.replace(true));
    act()
}
