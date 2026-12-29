//! Claude by way of the service, for a build that has one: sessions, questions,
//! their end, and what is said when something is in the way. The other side is the
//! service's contract ("HTTP" and "扣場規則"); `fake` stands in for it.
//!
//! **Which build it is.** `OPENWHY_API` at compile time is the service's address:
//! `https://…`, or `http://127.0.0.1:<port>` for a debug build (see `address`).
//! Without it the App asks Claude itself with the person's own key, and nothing of
//! this is ever used or shown. Another address isn't taken for "none": `build.rs`
//! stops there. Everything goes by whether there is a [`Backend`], so that one test
//! program has both; only [`Service::built`] looks at the constant, and
//! `claude::DIRECT`, for the next line.
//! - In a build with a service Claude's own address, the header with the key and
//!   the beginning of such keys aren't in the program at all.
//!
//! **Who asks.** Every call to Claude begins with a `coach::Setup`. All of the App
//! takes `Setup::of(kind)`: `Setup::real()` as ever without a service, else
//! `Setup::through(backend, kind)`.
//! - The interview itself is [`Kind::Interview`], and what helps during a practice
//!   [`Kind::Practice`] ([`Kind::of`]). All the rest is [`Kind::Prep`]: the import,
//!   the check, the six questions, the review, the facts, and also a practice's
//!   questions and its score. There are only three practices a day, and one takes
//!   4096 tokens at most, which the score doesn't fit in.
//! - What goes is to the letter what goes to Claude directly, so nothing secret or
//!   private is in it. It goes to `POST /v1/interviews/<id>/messages` with
//!   `Authorization: Bearer`, and with no key.
//! - The call without words (`pace`) doesn't go: the service only takes streamed
//!   ones of a token or more. Early calls do. In its place [`warm`] has one word
//!   written as the App begins an interview, once, so that the first question
//!   finds its beginning in Anthropic's cache. That goes by [`Kind::Prep`], as the
//!   first word in an interview's own session is what it is charged for. Nobody
//!   waits for it or hears of it if it fails.
//! - The month's limit in dollars doesn't count and nothing is written into the
//!   book: it isn't the person's money. Only the model is taken from there. `Shown`
//!   has no costs.
//!
//! **A session** ([`Backend::seat`])
//! - Its id is a new random UUID in lower case. It is in `file` before it goes out,
//!   with its kind, when it was made and the number of the program that has it, and
//!   nothing else: no words, no credentials, no address.
//! - After a 5xx, no answer for 10 seconds, or a broken connection the same id
//!   goes again: three times at most, within a second or two of each other, and
//!   then once more whenever there is a question. Never another id, which might
//!   take one more interview. Only a plain 4xx does away with it.
//! - An App that is opened again after it crashed goes on with the session of that
//!   kind that is in the file: an interview's if it is less than 2 hours old, as the
//!   next one has to fit into the 4 hours it has, too. An older one is ended first. If
//!   the service says 409 to it, there is a new id, once. One that is in use, also by
//!   another program, is nobody else's.
//! - A 403 `agreement_required`: the service hasn't been told what they agreed to. See `notice`.
//! - A 409 for a new id: too many are open. Those that the file has and nobody uses
//!   are ended, and it goes once more.
//! - If the service says 409 or 404 to a question of an interview, its session is
//!   over, and no other question goes to it. Another session would take another
//!   interview, so there is none until the person says so ([`coach::Offer`]).
//! - An interview opens it as it begins, before the first question, and over the
//!   same connection as the questions, which stays open: no handshake for
//!   a question.
//! - The end is always sent: when an interview or a practice is over, whatever
//!   ended it, without anybody waiting for it. If it doesn't get there, it stays in
//!   the file as owed, and [`Backend::catch_up`] sends it: when the App opens and
//!   before each new session. Owed ones are never gone on with. A 404 is as good
//!   as an end. Then it is out of the file.
//! - What is `Prep` shares one session, one after the other or at once, as there
//!   are only ten a day: until it is 3.5 hours old or the service says 409 or 404
//!   (then there is a new one, and the question goes again, once). The App quits
//!   without ending it, and goes on with it when it is opened again: else ten times a
//!   day would be all. Everything else that is open ends then ([`Backend::close`], 3
//!   seconds at most). A practice's isn't gone on with after 3.5 hours either.
//!
//! **A question** ([`Seat::send`])
//! - The events are read exactly as Claude's own. Dropping the call hangs up at once:
//!   when it stops, or another question takes its place.
//! - One that failed goes once more at most, as with Claude directly, and in the
//!   same session. After "too fast" nothing goes until the seconds are over that
//!   the service said.
//! - During an interview the credentials are renewed before they run out, and not
//!   when a question waits for it.
//!
//! **A practice** takes one of the few of the day, so that is what is asked for
//! first ([`Setup::for_a_practice`]): with none left it says so before anything went
//! to Claude. The session waits in the file, and the practice goes on with it once it
//! begins. If the questions don't come, or the score, another try takes no other.
//!
//! **When something is in the way** nothing else of an interview changes: the text
//! goes on, cards come up, what is there stays. `Ai::Stopped` or `Ai::Failed` has
//! [`Trouble::text`], one of these, a key for `i18n`; never the service's own words,
//! a code or a number:
//!
//! ```text
//! You are signed out, so there are no suggestions. Text and cards go on. Sign in again before the next interview.
//! 你已登出，這場不會有 AI 建議；逐字稿和經歷卡照常。下次面試前請重新登入。
//! There are no interviews left, so there are no suggestions. Text and cards go on.
//! 沒有剩餘場次，這場不會有 AI 建議；逐字稿和經歷卡照常。
//! Today's uses are used up. There are more tomorrow. Text and cards go on.
//! 今天的使用次數已用完，明天可以再用；逐字稿和經歷卡照常。
//! Today's limit for the AI is reached. It works again tomorrow. Text and cards go on.
//! 今天的 AI 用量已達上限，明天恢復；逐字稿和經歷卡照常。
//! Too many questions in a short time. It goes on in a moment.
//! 短時間內問了太多題，稍後會自動繼續。
//! This connection to the AI is over, or too many are open at once. Text and cards go on.
//! 和 AI 的這次連線已經結束，或同時開了太多個；逐字稿和經歷卡照常。
//! That was too much to send at once. Send less and try again.
//! 一次送出的內容太多，請減少後再試。
//! The AI didn't answer. Try again in a moment.
//! AI 沒有回應，請稍後再試。
//! The service isn't available right now. Try again in a moment.
//! 服務暫時無法使用，請稍後再試。
//! The service can't be reached. Check the network and try again.
//! 連不上服務，請檢查網路後再試。
//! The service couldn't do this. Try again later.
//! 服務沒辦法處理這一次，請稍後再試。
//! The browser didn't come back in time. Sign in again.
//! 等不到瀏覽器完成登入，請再登入一次。
//! Signing in was cancelled.
//! 已取消登入。
//! Signing in didn't work. Sign in again.
//! 登入沒有成功，請再登入一次。
//! The sign-in can't be kept in this Mac's keychain, so you aren't signed in.
//! 登入資料存不進這台 Mac 的鑰匙圈，所以沒有登入。
//! An interview is running. End it before you delete the account.
//! 面試還在進行中，請先結束再刪除帳號。
//! That isn't the account's email address.
//! 輸入的 Email 和帳號不同。
//! ```
//!
//! Outside of an interview there is no "this interview", and nothing goes on by itself
//! ([`Trouble::elsewhere`]). These take the place of the first, the second and the
//! fifth there; the other three are the same everywhere:
//!
//! ```text
//! You are signed out. Sign in to go on.
//! 你已登出，請登入後再繼續。
//! There are no interviews left. Practice and preparation still work.
//! 沒有剩餘場次；練習和事前準備仍然可以使用。
//! Too many questions in a short time. Try again in a moment.
//! 短時間內問了太多題，請稍後再試。
//! The sign-in can't be read from this Mac's keychain. Allow OpenWhy to use it, then try again.
//! 讀不到這台 Mac 鑰匙圈裡的登入資料，請允許 OpenWhy 使用後再試。
//! The account may already be deleted. Try again in a moment, or sign in again to see.
//! 帳號可能已經刪除，目前還無法確認。請稍後再試，或重新登入查看。
//! The account is deleted.
//! 帳號已刪除。
//! ```
//!
//! - In this order: [`Trouble::SignedOut`] for 401; `NoneLeft` 402; `DailyLimit`,
//!   `SpendLimit` and `TooFast` for the three kinds of 429; `Conflict` 409;
//!   `TooLarge` 413; `AiFailed` 502 and an error in the stream; `Unavailable` 408 and the
//!   other 5xx;
//!   `NoConnection` for every error of the network, no answer in time and one that
//!   breaks off; `Other` for the rest; and `Late`, `Cancelled`, `Refused`, `Keychain`
//!   (`account`), `Running` and `NotYours` (below); then `Locked`, `Unsure` and `Deleted`.
//!   `Unmarked`, `Notice` and `TooOld` are in `notice`.
//! - For good, in an interview (`Stopped`): the first four, `Conflict` and `TooOld`. The rest is
//!   `Failed`: the next question is asked.
//!
//! **Deleting the account** ([`Backend::delete_or_ask`]) takes the account's own address,
//! typed by the person; blanks around it and capitals don't matter. What goes is
//! the address as the account has it. Another one is `NotYours`, and while an
//! interview or a practice is on it is `Running`: neither asks the service. Then the
//! store is empty and `file` is gone. If the service couldn't do it, the person is
//! still signed in. If nobody knows whether it did, it is asked who they are: somebody
//! means that it didn't, a 401 for the renewal, too, that it did. Until then it is
//! [`Trouble::Unsure`], `file` stays, and [`Backend::me`] finds out. Cards, saved interviews and all else on this Mac stay.

use std::cell::Cell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde_json::{Value, json};

use super::account::{Account, Me, PATIENCE, Secret, Store, nap};
use super::cards::Card;
use super::claude::{self, Call, Key, Out, Reply};
use super::coach::{self, Setup};
use super::{Source, address, budget};
use crate::notice::{self, Stop};

/// Where the service is, without a slash at the end.
#[derive(Clone, Debug, PartialEq)]
pub struct Service(String);

impl Service {
    /// The one that this program was built for.
    pub fn built() -> Option<Service> {
        Service::of(option_env!("OPENWHY_API")).expect("build.rs looked at it")
    }

    /// What `OPENWHY_API` means.
    pub fn of(built: Option<&str>) -> Result<Option<Service>> {
        built.map(Service::at).transpose()
    }

    pub fn at(url: &str) -> Result<Service> {
        address::checked(url, true).map(|u| Service(u.into())).map_err(anyhow::Error::msg)
    }

    pub fn url(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Interview,
    Practice,
    Prep,
}

impl Kind {
    /// Of an interview with this sound.
    pub fn of(source: &Source) -> Kind {
        if matches!(source, Source::Practice(..)) { Kind::Practice } else { Kind::Interview }
    }

    /// How old one may be, in milliseconds, to go on with it. The service ends all of
    /// them after 4 hours, and an interview may take a while.
    fn good_for(self) -> u64 {
        if self == Kind::Interview { FOUR_HOURS / 2 } else { FOUR_HOURS / 8 * 7 }
    }

    /// The service counts the open ones of these together.
    fn beside(self, other: Kind) -> bool {
        (self == Kind::Prep) == (other == Kind::Prep)
    }
}

const FOUR_HOURS: u64 = 4 * 3600 * 1000;

/// Why it didn't work.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    SignedOut,
    NoneLeft,
    DailyLimit,
    SpendLimit,
    /// Not before this long.
    TooFast(Duration),
    Conflict,
    TooLarge,
    AiFailed,
    Unavailable,
    NoConnection,
    Other,
    Late,
    Cancelled,
    Refused,
    Keychain,
    Running,
    NotYours,
    /// The keychain doesn't say who is signed in.
    Locked,
    /// Whether the account is deleted.
    Unsure,
    Deleted,
    /// What they agreed to can't be marked as used, so nobody is signed in: see `notice`.
    Unmarked,
    /// The service wants texts that this build doesn't have: see `notice`.
    TooOld,
    /// It never went, as they haven't agreed: see `notice`.
    Notice(Stop),
}

/// What nothing says any more: a check looks out for it.
#[cfg(test)]
const UNBUILT: &str = "The service isn't built yet";

impl Trouble {
    /// In plain words: a key for `i18n`.
    pub fn text(&self) -> &'static str {
        match self {
            Trouble::SignedOut => "You are signed out, so there are no suggestions. Text and cards go on. Sign in again before the next interview.",
            Trouble::NoneLeft => "There are no interviews left, so there are no suggestions. Text and cards go on.",
            Trouble::DailyLimit => "Today's uses are used up. There are more tomorrow. Text and cards go on.",
            Trouble::SpendLimit => "Today's limit for the AI is reached. It works again tomorrow. Text and cards go on.",
            Trouble::TooFast(_) => "Too many questions in a short time. It goes on in a moment.",
            Trouble::Conflict => "This connection to the AI is over, or too many are open at once. Text and cards go on.",
            Trouble::TooLarge => "That was too much to send at once. Send less and try again.",
            Trouble::AiFailed => "The AI didn't answer. Try again in a moment.",
            Trouble::Unavailable => "The service isn't available right now. Try again in a moment.",
            Trouble::NoConnection => "The service can't be reached. Check the network and try again.",
            Trouble::Other => "The service couldn't do this. Try again later.",
            Trouble::Late => "The browser didn't come back in time. Sign in again.",
            Trouble::Cancelled => "Signing in was cancelled.",
            Trouble::Refused => "Signing in didn't work. Sign in again.",
            Trouble::Keychain => "The sign-in can't be kept in this Mac's keychain, so you aren't signed in.",
            Trouble::Running => "An interview is running. End it before you delete the account.",
            Trouble::NotYours => "That isn't the account's email address.",
            Trouble::Locked => "The sign-in can't be read from this Mac's keychain. Allow OpenWhy to use it, then try again.",
            Trouble::Unsure => "The account may already be deleted. Try again in a moment, or sign in again to see.",
            Trouble::Deleted => "The account is deleted.",
            Trouble::Unmarked => "What you agreed to can't be updated on this Mac, so you aren't signed in. Check that the disk isn't full, and try again.",
            Trouble::TooOld => "This version of the App is too old: the privacy notice and the terms have changed. Update the App and try again.",
            Trouble::Notice(why) => why.text(),
        }
    }

    /// The same where there is no interview.
    pub fn elsewhere(&self) -> &'static str {
        match self {
            Trouble::SignedOut => "You are signed out. Sign in to go on.",
            Trouble::NoneLeft => "There are no interviews left. Practice and preparation still work.",
            Trouble::TooFast(_) => "Too many questions in a short time. Try again in a moment.",
            t => t.text(),
        }
    }

    /// Whether this text is one of a question that went through the service. Those
    /// say all there is to say.
    pub fn says(text: &str) -> bool {
        use Trouble::*;
        [SignedOut, NoneLeft, DailyLimit, SpendLimit, TooFast(Duration::ZERO), Conflict, TooLarge, AiFailed, Unavailable, NoConnection, Other, Keychain, Locked, TooOld, Notice(Stop::Unagreed), Notice(Stop::Unfinished)].iter().any(|t| t.text() == text || t.elsewhere() == text)
    }

    /// What this reply, which is no good one, means.
    pub(super) fn said(r: &Reply) -> Trouble {
        // Its own words may repeat what was sent.
        eprintln!("rec: interview: the service refused ({})", r.status);
        match (r.status, r.code().as_str()) {
            (401, _) => Trouble::SignedOut,
            (402, _) => Trouble::NoneLeft,
            (409, _) => Trouble::Conflict,
            (413, _) => Trouble::TooLarge,
            (429, "daily_limit") => Trouble::DailyLimit,
            (429, "spend_limit") => Trouble::SpendLimit,
            (429, _) => Trouble::TooFast(Duration::from_secs(r.wait.unwrap_or(2).clamp(1, 300))),
            (502, _) => Trouble::AiFailed,
            (408 | 500.., _) => Trouble::Unavailable,
            _ => Trouble::Other,
        }
    }

    /// As whoever asks Claude knows it: for good, or for now.
    pub(super) fn in_a_call(&self) -> claude::Trouble {
        self.as_said(self.text())
    }

    fn as_said(&self, text: &str) -> claude::Trouble {
        let text = text.to_string();
        match self {
            Trouble::SignedOut | Trouble::NoneLeft | Trouble::DailyLimit | Trouble::SpendLimit | Trouble::Conflict | Trouble::TooOld | Trouble::Notice(_) => claude::Trouble::Never(text),
            Trouble::TooFast(wait) => claude::Trouble::Later(*wait, text),
            _ => claude::Trouble::Later(Duration::from_secs(1), text),
        }
    }
}

/// What went wrong with a single question, outside of an interview.
pub(super) fn outside(t: claude::Trouble) -> claude::Trouble {
    let said = |why: String| [Trouble::SignedOut, Trouble::NoneLeft, Trouble::TooFast(Duration::ZERO)].iter().find(|t| t.text() == why).map_or(why, |t| t.elsewhere().into());
    match t {
        claude::Trouble::Later(wait, why) => claude::Trouble::Later(wait, said(why)),
        claude::Trouble::Never(why) => claude::Trouble::Never(said(why)),
    }
}

impl Reply {
    /// It, if it is a good one.
    pub(super) fn done(self) -> Result<Reply, Trouble> {
        if (200..300).contains(&self.status) { Ok(self) } else { Err(Trouble::said(&self)) }
    }

    /// Which error it is, in the service's own word for it.
    fn code(&self) -> String {
        let v: Value = serde_json::from_slice(&self.body).unwrap_or_default();
        v["error"]["code"].as_str().unwrap_or_default().into()
    }

    /// See `notice`.
    fn wants_agreement(&self) -> bool {
        self.status == 403 && self.code() == "agreement_required"
    }
}

/// A session that may be open, as the file has it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Note {
    id: String,
    kind: Kind,
    /// When it was made: milliseconds since 1970.
    at: u64,
    /// It is over, and the service doesn't know yet.
    #[serde(default)]
    owed: bool,
    /// The process that has it, or had it last.
    #[serde(default)]
    by: u32,
}

impl Note {
    /// Another program that still runs has it. `Prep` is for all.
    fn elsewhere(&self) -> bool {
        // SAFETY: signal 0 only asks whether it is there.
        self.kind != Kind::Prep && self.by != 0 && self.by != std::process::id() && unsafe { libc::kill(self.by as i32, 0) } == 0
    }
}

/// A session that is being opened, with whatever a 409 makes of it.
struct Opening<'a> {
    /// The sign-in that it is for.
    whose: u64,
    began: Instant,
    /// The service was told what they agreed to: see `notice`.
    told: Cell<bool>,
    stop: &'a dyn Fn() -> bool,
}

struct In {
    account: Account,
    file: PathBuf,
    /// Interviews and practices that are on.
    on: Mutex<HashSet<String>>,
    /// What all of `Prep` shares, and when it was made.
    prep: Mutex<Option<(String, u64)>>,
    /// Those that weren't there after all three tries.
    tried: Mutex<HashSet<String>>,
    /// Held while one opens, of each kind.
    opening: [Mutex<()>; 3],
    disk: Mutex<()>,
    /// A deletion went out, and nobody knows what came of it.
    unsure: AtomicBool,
}

/// The service, for the account of this Mac. A clone is the same one.
#[derive(Clone)]
pub struct Backend {
    it: Arc<In>,
    /// What is asked is for a practice, which has to have its place first.
    practice: bool,
}

impl std::fmt::Debug for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Backend")
    }
}

/// The login keychain, for the credentials. No test gets there.
struct Keychain(Key);

impl Keychain {
    /// Each service has an entry of its own: nobody else's are ever sent to it.
    fn of(service: &Service) -> Keychain {
        // There is one in a program.
        Keychain(Key(Box::leak(format!("OpenWhy account at {}", service.url()).into_boxed_str())))
    }
}

fn beside_the_settings(name: &str) -> PathBuf {
    crate::settings::Settings::path().with_file_name(name)
}

/// The service, and where it is kept who is signed in there.
#[cfg(not(test))]
fn kept(service: Service) -> (Service, Arc<dyn Store>) {
    let store = Arc::new(Keychain::of(&service));
    (service, store)
}

/// In a test nobody is signed in, there is no keychain, and nobody answers.
#[cfg(test)]
fn kept(_: Service) -> (Service, Arc<dyn Store>) {
    (Service::at("http://127.0.0.1:9").unwrap(), Arc::new(super::fake::Memory::default()))
}

impl Store for Keychain {
    fn exists(&self) -> bool {
        self.0.exists()
    }
    fn read(&self) -> Result<Option<String>> {
        self.0.read()
    }
    fn save(&self, text: &str) -> Result<()> {
        self.0.save(text)
    }
    fn remove(&self) -> Result<()> {
        self.0.remove()
    }
    fn lock(&self) -> Option<PathBuf> {
        Some(beside_the_settings("account.lock"))
    }
}

/// Nothing, for pictures of the window.
struct Nowhere;

impl Store for Nowhere {
    fn exists(&self) -> bool {
        false
    }
    fn read(&self) -> Result<Option<String>> {
        Ok(None)
    }
    fn save(&self, _: &str) -> Result<()> {
        anyhow::bail!("only for a picture")
    }
    fn remove(&self) -> Result<()> {
        Ok(())
    }
}

impl Backend {
    /// For the window's self-test: no service, no keychain.
    pub fn nowhere() -> Backend {
        let account = Account::new(Service("http://127.0.0.1:9".into()), Arc::new(Nowhere), Arc::new(|| 0));
        Backend::new(account, std::env::temp_dir().join(format!("openwhy-nowhere-{}.json", std::process::id())))
    }

    /// `file`: where it remembers sessions that aren't over.
    pub fn new(account: Account, file: PathBuf) -> Backend {
        let it = In { account, file, on: Mutex::default(), prep: Mutex::default(), tried: Mutex::default(), opening: Default::default(), disk: Mutex::default(), unsure: AtomicBool::new(false) };
        Backend { it: Arc::new(it), practice: false }
    }

    /// The App's own, if it was built for a service: with the keychain, and a
    /// file beside the settings.
    pub fn real() -> Option<Backend> {
        static ONE: std::sync::OnceLock<Option<Backend>> = std::sync::OnceLock::new();
        ONE.get_or_init(|| {
            let service = Service::built()?;
            let (service, store) = kept(service);
            let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            Some(Backend::new(Account::new(service, store, Arc::new(now)), beside_the_settings("sessions.json")))
        })
        .clone()
    }

    pub fn account(&self) -> &Account {
        &self.it.account
    }

    /// An open session of this kind; may take a while. `stop` gives it up.
    pub fn seat(&self, kind: Kind, stop: &AtomicBool) -> Result<Seat, Trouble> {
        self.seat_until(kind, &|| stop.load(SeqCst))
    }

    pub(super) fn seat_until(&self, kind: Kind, stop: &dyn Fn() -> bool) -> Result<Seat, Trouble> {
        let _turn = self.turn(kind, stop)?;
        let seat = |id: String| Seat { id, kind, backend: self.clone(), over: kind == Kind::Prep };
        if kind == Kind::Prep {
            let mut prep = self.it.prep.lock().unwrap();
            match &*prep {
                Some((id, at)) if self.account().now() < at + kind.good_for() => return Ok(seat(id.clone())),
                Some((id, _)) => self.owe(id),
                None => {}
            }
            *prep = None;
        }
        // Those that are over may be in its way.
        self.retire(kind);
        self.send_some_ends(stop);
        let (mut id, mut at, old) = self.claim(kind);
        let opening = Opening { whose: self.account().whose(), began: Instant::now(), told: Cell::new(false), stop };
        let mut r = self.open(&id, kind, &opening);
        if r == Err(Trouble::Conflict) && old {
            self.give_back(&id, true);
            (id, at, _) = self.claim(kind);
            r = self.open(&id, kind, &opening);
        }
        if r == Err(Trouble::Conflict) && self.make_room(kind, &id) {
            self.send_some_ends(&|| self.over(&opening));
            r = self.open(&id, kind, &opening);
        }
        if let Err(t) = r {
            // Only then is it certain that it isn't open. Else it is this one next time.
            let for_good = matches!(t, Trouble::NoneLeft | Trouble::DailyLimit | Trouble::SpendLimit | Trouble::Conflict | Trouble::TooLarge | Trouble::TooOld | Trouble::Other);
            self.give_back(&id, for_good);
            return Err(t);
        }
        if kind == Kind::Prep {
            *self.it.prep.lock().unwrap() = Some((id.clone(), at));
        }
        Ok(seat(id))
    }

    /// One at a time of a kind.
    fn turn(&self, kind: Kind, stop: &dyn Fn() -> bool) -> Result<MutexGuard<'_, ()>, Trouble> {
        loop {
            match self.it.opening[kind as usize].try_lock() {
                Ok(turn) => return Ok(turn),
                Err(TryLockError::Poisoned(e)) => return Ok(e.into_inner()),
                Err(TryLockError::WouldBlock) => nap(Duration::from_millis(10), stop)?,
            }
        }
    }

    /// The id for a session: of one that the file has and nobody uses (then it is
    /// `old`), or a new one, which is in the file before this returns. And when it
    /// was made.
    fn claim(&self, kind: Kind) -> (String, u64, bool) {
        let now = self.account().now();
        let mut on = self.it.on.lock().unwrap();
        let (id, at, old) = self.change(|notes| {
            if let Some(n) = notes.iter_mut().rfind(|n| !n.owed && n.kind == kind && now < n.at + kind.good_for() && !on.contains(&n.id) && !n.elsewhere()) {
                n.by = std::process::id();
                return (n.id.clone(), n.at, true);
            }
            let id = uuid();
            notes.push(Note { id: id.clone(), kind, at: now, owed: false, by: std::process::id() });
            (id, now, false)
        });
        if kind != Kind::Prep {
            on.insert(id.clone());
        }
        (id, at, old)
    }

    /// Those of this kind that are too old to go on with are over.
    fn retire(&self, kind: Kind) {
        let now = self.account().now();
        let on = self.it.on.lock().unwrap();
        self.change(|notes| {
            // The service has ended these itself.
            notes.retain(|n| n.owed || now < n.at + FOUR_HOURS);
            notes.iter_mut().filter(|n| n.kind == kind && now >= n.at + kind.good_for() && !on.contains(&n.id) && !n.elsewhere()).for_each(|n| n.owed = true);
        });
    }

    /// Too many are open for this one: those that nobody uses are over. Returns
    /// whether there are any.
    fn make_room(&self, kind: Kind, id: &str) -> bool {
        let on = self.it.on.lock().unwrap();
        self.change(|notes| {
            let mut some = false;
            for n in notes.iter_mut().filter(|n| !n.owed && n.kind.beside(kind) && n.id != id && !on.contains(&n.id) && !n.elsewhere()) {
                (n.owed, some) = (true, true);
            }
            some
        })
    }

    /// It isn't used here. `gone`: nor is it open over there.
    fn give_back(&self, id: &str, gone: bool) {
        self.it.on.lock().unwrap().remove(id);
        if gone {
            self.forget(id);
        }
    }

    /// Asks for it until it is there: three times, or only once if that didn't help
    /// before. The service is told what they agreed to if it wants that, once for all of an
    /// opening.
    fn open(&self, id: &str, kind: Kind, opening: &Opening) -> Result<(), Trouble> {
        let mut left = if self.it.tried.lock().unwrap().contains(id) { 0 } else { 2 };
        let over = || self.over(opening);
        let put = || self.account().ask_of(opening.whose, "PUT", &format!("/v1/interviews/{id}"), Some(&json!({"kind": kind})), &over);
        let why = |t: Trouble| match t {
            _ if opening.told.get() && self.account().whose() != opening.whose => Trouble::SignedOut,
            Trouble::Cancelled if !(opening.stop)() => Trouble::NoConnection,
            t => t,
        };
        loop {
            let mut r = put();
            if r.as_ref().is_ok_and(Reply::wants_agreement) && !opening.told.replace(true) {
                left = 0;
                r = self.tell(opening.whose, &over).and_then(|()| put());
            }
            if r.as_ref().is_ok_and(Reply::wants_agreement) {
                r = Err(Trouble::TooOld);
            }
            match r.map_err(why).and_then(Reply::done) {
                Err(Trouble::Unavailable | Trouble::NoConnection | Trouble::AiFailed) if left > 0 => {
                    left -= 1;
                    nap(PAUSE, &over).map_err(why)?;
                }
                Err(t) => {
                    if matches!(t, Trouble::Unavailable | Trouble::NoConnection | Trouble::AiFailed) {
                        self.it.tried.lock().unwrap().insert(id.into());
                    }
                    return Err(t);
                }
                Ok(_) => return Ok(()),
            }
        }
    }

    /// Whether to give it up. Once it was told, all of it has the time that a session may take, and
    /// is for whoever it began with.
    fn over(&self, o: &Opening) -> bool {
        (o.stop)() || o.told.get() && (o.began.elapsed() >= LONGEST || self.account().whose() != o.whose)
    }

    /// Tells the service what they agreed to, by the way: nobody waits for it or hears of it.
    /// See `notice`.
    pub fn tell_agreed(&self) {
        // First whose it is: if they leave from here on, nothing goes.
        let (account, whose) = (self.account().clone(), self.account().whose());
        let Some(both) = agreed() else { return };
        std::thread::spawn(move || {
            let _ = account.ask_once(whose, "POST", AGREEMENTS, &both);
        });
    }

    /// The same for a session that was refused without it.
    fn tell(&self, whose: u64, stop: &dyn Fn() -> bool) -> Result<(), Trouble> {
        let both = agreed().ok_or(Trouble::Notice(Stop::Unagreed))?;
        let r = self.account().ask_of(whose, "POST", AGREEMENTS, Some(&both), stop)?;
        match r.status {
            204 => Ok(()),
            400 => Err(Trouble::TooOld),
            404 => Err(Trouble::Unavailable),
            _ => Err(Trouble::said(&r)),
        }
    }

    /// An interview or a practice is on.
    pub fn running(&self) -> bool {
        !self.it.on.lock().unwrap().is_empty()
    }

    /// Sends the ends that are owed. Returns how many still are.
    pub fn catch_up(&self) -> usize {
        self.send_ends(&|| false);
        self.notes().iter().filter(|n| n.owed).count()
    }

    /// For somebody who waits.
    fn send_some_ends(&self, stop: &dyn Fn() -> bool) {
        let t = Instant::now();
        self.send_ends(&|| stop() || t.elapsed() > Duration::from_secs(3));
    }

    fn send_ends(&self, stop: &dyn Fn() -> bool) {
        for n in self.notes().iter().filter(|n| n.owed) {
            // Without a connection the others won't get there either.
            if stop() || matches!(self.finish(&n.id, stop), Err(Trouble::NoConnection | Trouble::SignedOut | Trouble::Notice(_))) {
                break;
            }
        }
    }

    /// Sends the end of one that is owed.
    fn finish(&self, id: &str, stop: &dyn Fn() -> bool) -> Result<(), Trouble> {
        self.ended(id, self.account().ask("POST", &end_of(id), None, stop)?)
    }

    fn ended(&self, id: &str, r: Reply) -> Result<(), Trouble> {
        // It is over, or they know none like it.
        if !matches!(r.status, 404 | 409) {
            r.done()?;
        }
        self.forget(id);
        Ok(())
    }

    /// The App quits. What `Prep` shares stays, for when it is opened again.
    pub fn close(&self) {
        // Nothing is renewed now: see there.
        self.end_all(false, |stop| self.account().at_hand(stop));
    }

    /// Within 3 seconds.
    fn end_all(&self, prep: bool, access: impl Fn(&dyn Fn() -> bool) -> Option<Secret>) {
        let t = Instant::now();
        let stop = || t.elapsed() >= Duration::from_secs(3);
        let prep = if prep { self.it.prep.lock().unwrap().take().map(|p| p.0) } else { None };
        let on = std::mem::take(&mut *self.it.on.lock().unwrap());
        // A practice that never began, too.
        self.change(|notes| notes.iter_mut().filter(|n| on.contains(&n.id) || prep.as_ref() == Some(&n.id) || n.kind == Kind::Practice && !n.elsewhere()).for_each(|n| n.owed = true));
        for n in self.notes().iter().filter(|n| n.owed) {
            let Some(access) = access(&stop) else { return };
            let left = Duration::from_secs(3).saturating_sub(t.elapsed());
            if let Ok(r) = self.account().client().fetch("POST", &end_of(&n.id), Some(&access), None, left, &stop) {
                let _ = self.ended(&n.id, r);
            }
            if stop() {
                return;
            }
        }
    }

    /// At once nobody is signed in on this Mac. Then it ends what is open, and tells
    /// the service.
    pub fn sign_out(&self) -> Result<(), Trouble> {
        let _ = notice::use_up();
        notice::leaving(|| {
            let kept = self.account().leave();
            let had = kept.as_ref().ok().cloned().flatten();
            self.end_all(true, |_| self.account().of(&had));
            self.account().log_out(kept)
        })
    }

    /// Who is signed in. After a deletion that nobody knows about, that also says
    /// what came of it.
    pub fn me(&self) -> Result<Me, Trouble> {
        let r = self.account().me();
        if !self.unsure() {
            return r;
        }
        match r {
            Ok(_) => self.it.unsure.store(false, SeqCst),
            Err(Trouble::SignedOut) if self.account().is_out() => {
                self.clear();
                return Err(Trouble::Deleted);
            }
            Err(_) => return Err(Trouble::Unsure),
        }
        r
    }

    /// The same for somebody who is about to delete it, also without having agreed to
    /// the notice.
    pub fn who_leaves(&self) -> Result<Me, Trouble> {
        notice::leaving(|| self.me())
    }

    /// Whether the account may be deleted: `me` finds out.
    pub fn unsure(&self) -> bool {
        self.it.unsure.load(SeqCst)
    }

    #[cfg(test)]
    pub fn delete(&self, me: &Me, typed: &str) -> Result<(), Trouble> {
        self.delete_or_ask(me, typed, &|| {})
    }

    /// `unsure` is called if it has to find out whether it is deleted.
    pub fn delete_or_ask(&self, me: &Me, typed: &str, unsure: &dyn Fn()) -> Result<(), Trouble> {
        notice::leaving(|| {
            if !same_address(typed, &me.email) {
                return Err(Trouble::NotYours);
            }
            // None begins meanwhile.
            let turns = [Kind::Interview, Kind::Practice].map(|k| self.it.opening[k as usize].try_lock());
            if turns.iter().any(|t| matches!(t, Err(TryLockError::WouldBlock))) || self.running() {
                return Err(Trouble::Running);
            }
            let began = Instant::now();
            let (trouble, lost) = match self.account().ask_for("DELETE", "/v1/me", Some(&json!({"confirm": me.email})), &|| false) {
                Ok(r) if (200..300).contains(&r.status) => {
                    self.clear();
                    return Ok(());
                }
                Ok(r) if r.status >= 500 || r.status == 408 => (Trouble::said(&r), false),
                Ok(r) => return Err(Trouble::said(&r)),
                Err((t, false)) => return Err(t),
                Err((t, true)) => (t, true),
            };
            self.it.unsure.store(true, SeqCst);
            unsure();
            if lost {
                // It may still be at it.
                let _ = nap(AT_IT.saturating_sub(began.elapsed()), &|| false);
            }
            match self.me() {
                Ok(_) => Err(trouble),
                Err(Trouble::Deleted) => Ok(()),
                Err(t) => Err(t),
            }
        })
    }

    /// The account is deleted: nothing of it is left here.
    fn clear(&self) {
        self.it.unsure.store(false, SeqCst);
        let _ = notice::use_up();
        self.account().forget();
        *self.it.prep.lock().unwrap() = None;
        let _disk = self.it.disk.lock().unwrap();
        match std::fs::remove_file(&self.it.file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => eprintln!("rec: interview: sessions.json is still there: {e}"),
            _ => {}
        }
    }

    /// The service says that this one of `Prep` is over: the next one is another.
    fn lost(&self, id: &str) {
        let mut prep = self.it.prep.lock().unwrap();
        if prep.as_ref().is_some_and(|p| p.0 == id) {
            *prep = None;
        }
        drop(prep);
        self.forget(id);
    }

    fn owe(&self, id: &str) {
        self.change(|notes| notes.iter_mut().filter(|n| n.id == id).for_each(|n| n.owed = true));
    }

    fn forget(&self, id: &str) {
        self.change(|notes| notes.retain(|n| n.id != id));
    }

    /// What the file has. One that can't be read has nothing.
    fn notes(&self) -> Vec<Note> {
        let all: Vec<Note> = std::fs::read(&self.it.file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // They go into addresses.
        all.into_iter().filter(|n| n.id.len() == 36 && n.id.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit())).collect()
    }

    fn change<T>(&self, change: impl FnOnce(&mut Vec<Note>) -> T) -> T {
        let _disk = self.it.disk.lock().unwrap();
        let old = self.notes();
        let mut notes = old.clone();
        let r = change(&mut notes);
        if notes != old
            && let Err(e) = serde_json::to_vec(&notes).map_err(Into::into).and_then(|b| budget::write_private(&self.it.file, &b))
        {
            eprintln!("rec: interview: sessions.json can't be written: {e:#}");
        }
        r
    }
}

/// The service is done with a request after 8 seconds, whatever comes of it.
const AT_IT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 9 });

/// Between two tries for a session.
const PAUSE: Duration = Duration::from_millis(700);
/// What a session may take: three tries that nobody answers.
const LONGEST: Duration = Duration::from_millis(3 * PATIENCE.as_millis() as u64 + 2 * PAUSE.as_millis() as u64);

const AGREEMENTS: &str = "/v1/agreements";

/// What the service is told: the versions they agreed to, and never just those of this build.
fn agreed() -> Option<Value> {
    notice::real().agreement().map(|a| json!({"privacy": a.privacy, "terms": a.terms}))
}

fn end_of(id: &str) -> String {
    format!("/v1/interviews/{id}/end")
}

/// Whether they typed that address; blanks around it and capitals don't matter.
pub fn same_address(typed: &str, email: &str) -> bool {
    !email.is_empty() && typed.trim().to_lowercase() == email.trim().to_lowercase()
}

/// A random one (version 4), in lower case.
fn uuid() -> String {
    let mut b = [0u8; 16];
    // SAFETY: it writes as many bytes as it is told.
    unsafe { libc::arc4random_buf(b.as_mut_ptr().cast(), b.len()) };
    (b[6], b[8]) = (b[6] & 0x0f | 0x40, b[8] & 0x3f | 0x80);
    let h: String = b.iter().map(|b| format!("{b:02x}")).collect();
    [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join("-")
}

/// A place in an open session. Dropping it ends an interview or a practice,
/// without waiting for that.
#[derive(Debug)]
pub struct Seat {
    id: String,
    kind: Kind,
    backend: Backend,
    /// Nothing is left to be done about it.
    over: bool,
}

impl Seat {
    #[cfg(test)]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Dropping the call hangs up. An error here is one from before it went.
    pub fn send(&self, body: &Value) -> Result<Call, Trouble> {
        let account = self.backend.account();
        let access = account.access()?;
        // As long as with Claude directly.
        let patience = Duration::from_secs(if self.kind == Kind::Prep { 300 } else { 30 });
        let (again, old) = (account.clone(), access.clone());
        let renew = Box::new(move || {
            let (tx, rx) = std::sync::mpsc::channel::<Result<Secret, Trouble>>();
            std::thread::spawn(move || tx.send(again.renewed(Some(&old))));
            rx
        });
        let out = account.clone();
        let refused = Box::new(move |newer: Secret| _ = std::thread::spawn(move || out.refused(&newer)));
        Ok(account.client().ask(&format!("/v1/interviews/{}/messages", self.id), &access, body, patience, renew, refused))
    }

    /// Ends it, and waits for that.
    #[cfg(test)]
    pub fn end(mut self) -> Result<(), Trouble> {
        self.leave();
        self.backend.finish(&self.id, &|| false)
    }

    /// Stays open, for whoever is next.
    fn keep(mut self) {
        self.over = true;
        self.backend.give_back(&self.id, false);
    }

    fn leave(&mut self) {
        self.over = true;
        self.backend.owe(&self.id);
        self.backend.give_back(&self.id, false);
    }

    /// The service says that this interview's or practice's is over.
    pub(super) fn gone(mut self) {
        self.over = true;
        self.backend.give_back(&self.id, true);
    }

    /// The same of what is `Prep`.
    pub(super) fn lost(&self) {
        self.backend.lost(&self.id);
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        if self.over {
            return;
        }
        self.leave();
        let (backend, id) = (self.backend.clone(), self.id.clone());
        std::thread::spawn(move || {
            for wait in [2, 5, 0] {
                // What isn't sent by then is owed.
                if backend.finish(&id, &|| false).is_ok() || wait == 0 {
                    break;
                }
                std::thread::sleep(Duration::from_secs(wait));
            }
        });
    }
}

impl Setup {
    /// For whatever the App asks Claude.
    pub fn of(kind: Kind) -> Setup {
        Backend::real().map_or_else(Setup::real, |b| Setup::through(&b, kind))
    }

    pub fn through(backend: &Backend, kind: Kind) -> Setup {
        let book = if cfg!(test) { std::env::temp_dir().join("openwhy-claude-test.json") } else { budget::Book::path() };
        Setup { url: String::new(), book, key: Box::new(|| Ok(None)), service: Some((backend.clone(), kind)) }
    }

    /// What it asks is for a practice, which takes its place among the day's before
    /// that. Without a service there is no such thing.
    pub fn for_a_practice(mut self) -> Setup {
        if let Some((b, _)) = &mut self.service {
            b.practice = true;
        }
        self
    }
}

impl Backend {
    /// If it is for a practice: that has a place, for when it begins.
    pub(super) fn practice_first(&self, stop: &dyn Fn() -> bool) -> Result<(), Trouble> {
        if self.practice {
            self.seat_until(Kind::Practice, stop)?.keep();
        }
        Ok(())
    }
}

/// How long the cache may take, and nobody waits for it.
const WARMING: Duration = Duration::from_secs(20);

/// Has the beginning that every question of this interview has put into
/// Anthropic's cache, by the way: see "Who asks" above. Nothing without a service.
pub fn warm(setup: &Setup, cards: &[Card], job: &str) {
    let Some((backend, _)) = setup.service.clone() else { return };
    let (cards, job, book) = (coach::useful(cards.to_vec()), job.to_string(), setup.book.clone());
    if cards.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        objc2::rc::autoreleasepool(|_| {
            let t = Instant::now();
            let stop = || t.elapsed() > WARMING;
            let Ok(book) = budget::Book::load(&book) else { return };
            let body = coach::one_word(book.model, &cards, &job);
            let Ok(mut call) = backend.seat_until(Kind::Prep, &stop).and_then(|s| s.send(&body)) else { return };
            while !stop() && !call.poll().iter().any(|o| matches!(o, Out::Done(_) | Out::Failed(_))) {
                std::thread::sleep(Duration::from_millis(30));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Instant;

    use serde_json::json;

    use super::super::cards::Card;
    use super::super::claude::{Client, Out};
    use super::super::coach::Ai;
    use super::super::fake::{Asked, Fake, Plan, breaks_off, events, is_uuid, versions};
    use super::super::import::State;
    use super::super::{Consent, Interview, Lang, Line, Log, Phase, Plan as Goes, once, practice, review, vet};
    use super::*;

    fn go() -> AtomicBool {
        AtomicBool::new(false)
    }

    /// It is there, or why not.
    fn open(b: &Backend, kind: Kind) -> Seat {
        b.seat(kind, &go()).unwrap_or_else(|e| panic!("no session: {e:?}"))
    }

    fn body(text: &str) -> Value {
        json!({"model": "claude-haiku-5-5", "max_tokens": 1000, "stream": true, "messages": [{"role": "user", "content": text}]})
    }

    fn ids(asked: &[Asked]) -> HashSet<String> {
        asked.iter().map(|a| a.id.clone()).collect()
    }

    fn until(what: &str, secs: u64, is: impl Fn() -> bool) {
        let t = Instant::now();
        while !is() {
            assert!(t.elapsed() < Duration::from_secs(secs), "it didn't come: {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// All that comes of a call, as words.
    fn all_of(mut call: Call) -> Vec<String> {
        let (t, mut all) = (Instant::now(), vec![]);
        loop {
            for o in call.poll() {
                let (said, last) = match o {
                    Out::Text(t) => (format!("text {t}"), false),
                    Out::Done(why) => (format!("done {why}"), true),
                    Out::Failed(t) => (format!("failed {t:?}"), true),
                };
                all.push(said);
                if last {
                    all.push(format!("{:?}", call.usage));
                    return all;
                }
            }
            assert!(t.elapsed() < Duration::from_secs(10), "no end: {all:?}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    const ALL: [Trouble; 17] = [
        Trouble::SignedOut, Trouble::NoneLeft, Trouble::DailyLimit, Trouble::SpendLimit, Trouble::TooFast(Duration::from_secs(3)), Trouble::Conflict, Trouble::TooLarge, Trouble::AiFailed, Trouble::Unavailable,
        Trouble::NoConnection, Trouble::Other, Trouble::Late, Trouble::Cancelled, Trouble::Refused, Trouble::Keychain, Trouble::Running, Trouble::NotYours,
    ];

    #[test]
    fn every_trouble_is_said_in_plain_words_in_both_languages() {
        let head = include_str!("service.rs").split("#![allow").next().unwrap();
        let block = head.split("//! ```text\n").nth(1).unwrap().split("//! ```").next().unwrap();
        let lines: Vec<&str> = block.lines().map(|l| l.trim_start_matches("//!").trim()).collect();
        assert_eq!(lines.len(), ALL.len() * 2);
        for (trouble, words) in ALL.iter().zip(lines.chunks(2)) {
            assert_eq!((trouble.text(), crate::i18n::translate(true, trouble.text())), (words[0], words[1]), "{trouble:?}");
        }
    }

    /// The stand-in for the service, as its contract has it: not the App.
    #[test]
    fn the_stand_in_takes_two_versions_and_nothing_else() {
        use crate::notice::texts::{MADE_UP, REAL};
        let f = Fake::new();
        let b = f.ready();
        let status = |method: &str, path: &str, body: &Value| b.account().ask(method, path, Some(body), &|| false).unwrap().status;
        let tell = |body: &Value| status("POST", "/v1/agreements", body);
        let put = |id: &str| status("PUT", &format!("/v1/interviews/{id}"), &json!({"kind": "interview"}));
        let of = |t| {
            let [privacy, terms] = versions(&t);
            json!({"privacy": privacy, "terms": terms})
        };
        // One that is older than all this.
        let first = uuid();
        assert_eq!((tell(&of(MADE_UP)), put(&first)), (404, 200));
        f.wants(&[MADE_UP, REAL]);
        let next = uuid();
        assert_eq!((put(&first), put(&next)), (200, 403), "one that is open goes on");
        let [p, t] = versions(&MADE_UP);
        for bad in [json!({}), json!({"privacy": p}), json!({"privacy": p, "terms": t, "at": 1}), json!({"privacy": p, "terms": 1}), json!({"privacy": p, "terms": &t[1..]}), json!({"privacy": t, "terms": p}), json!([p, t])] {
            assert_eq!(tell(&bad), 400, "{bad}");
        }
        assert!(f.told().is_empty());
        // Known, and not in force: it is kept, and opens nothing.
        assert_eq!((tell(&of(MADE_UP)), tell(&of(MADE_UP)), put(&next)), (204, 204, 403));
        assert_eq!((f.told(), tell(&of(REAL)), put(&next)), (vec![versions(&MADE_UP)], 204, 200));
        // Another account begins with nothing.
        b.delete(&b.me().unwrap(), "me@example.com").unwrap();
        assert!(f.told().is_empty());
        let out = Client::new(&f.url, String::new(), Duration::from_secs(5)).unwrap();
        assert_eq!(out.fetch("POST", "/v1/agreements", None, Some(&of(REAL)), Duration::from_secs(5), &|| false).unwrap().status, 401);
    }

    /// Somebody leaves and the next one signs in, in the pause before another try and while it is
    /// told what they agreed to. `stop` is asked all the while, so that is where it happens.
    #[test]
    fn a_session_is_only_opened_for_who_asked_for_it() {
        use crate::notice::{for_tests::alone, texts::MADE_UP};
        let a = alone();
        for (what, in_between) in [("open", "a pause"), ("agree", "telling")] {
            for signs_out in [true, false] {
                let how = format!("{in_between}, signs out: {signs_out}");
                let f = Fake::new();
                a.agree();
                let b = f.ready();
                f.wants(&[MADE_UP]);
                let told = Arc::new(AtomicBool::new(false));
                f.plan(what, &[if what == "open" { Plan::Say(503, "unavailable", None) } else { Plan::Held(told.clone()) }]);
                let next = std::cell::RefCell::new(None);
                let r = b.seat_until(Kind::Interview, &|| {
                    if next.borrow().is_none() && f.asked(what).len() == 1 {
                        if signs_out {
                            b.sign_out().unwrap();
                        } else {
                            // The service says that they are out.
                            f.plan("me", &[Plan::Say(401, "signed_out", None)]);
                            f.plan("refresh", &[Plan::Say(401, "signed_out", None)]);
                            assert_eq!(b.me(), Err(Trouble::SignedOut));
                        }
                        assert!(f.kept().is_none());
                        a.agree();
                        b.account().sign_in(&|url| f.browse(url), Duration::from_secs(5), &go()).unwrap();
                        *next.borrow_mut() = Some(f.kept());
                        told.store(true, SeqCst);
                    }
                    false
                });
                assert_eq!(next.into_inner(), Some(f.kept()), "{how}: the next one is signed in, and stays so");
                assert_eq!((r.map(|_| ()), f.asked("open").len(), f.asked("agree").len()), (Err(Trouble::SignedOut), 1, (what == "agree") as usize), "{how}");
            }
        }
    }

    /// The service says that whoever is signed in is out, and somebody else signs in.
    fn next_one(f: &Fake, b: &Backend) {
        f.plan("me", &[Plan::Say(401, "signed_out", None)]);
        f.plan("refresh", &[Plan::Say(401, "signed_out", None)]);
        assert_eq!(b.me(), Err(Trouble::SignedOut));
        assert!(f.kept().is_none());
        b.account().sign_in(&|url| f.browse(url), Duration::from_secs(5), &go()).unwrap();
    }

    /// The first PUT is on its way while they change, and has its 409 only then.
    #[test]
    fn a_new_id_for_one_that_is_used_up_isnt_opened_for_the_next_one() {
        let f = Fake::new();
        let b = f.ready();
        let s = open(&b, Kind::Interview);
        let old = s.id().to_string();
        std::mem::forget(s);
        b.account().ask("POST", &end_of(&old), None, &|| false).and_then(Reply::done).unwrap();
        let (b, n) = (f.backend(), f.asked("open").len());
        let (go_on, kept) = (Arc::new(AtomicBool::new(false)), std::cell::RefCell::new(None));
        f.plan("open", &[Plan::Held(go_on.clone())]);
        let r = b.seat_until(Kind::Interview, &|| {
            if kept.borrow().is_none() && f.asked("open").len() > n {
                next_one(&f, &b);
                *kept.borrow_mut() = Some(f.kept());
                go_on.store(true, SeqCst);
            }
            false
        });
        let went: Vec<_> = f.asked("open")[n..].iter().map(|a| a.id.clone()).collect();
        assert_eq!((r.map(|_| ()), went), (Err(Trouble::SignedOut), vec![old.clone()]));
        assert!(!f.files().contains(&old), "its 409 did come");
        assert_eq!(kept.into_inner(), Some(f.kept()), "the next one is signed in, and stays so");
    }

    /// Two practices that are left over, and somebody who is signed in. Returns their ids.
    fn no_room(f: &Fake) -> (Backend, [String; 2]) {
        let b = f.ready();
        let ids = [(); 2].map(|_| {
            let s = open(&b, Kind::Practice);
            let id = s.id().to_string();
            std::mem::forget(s);
            id
        });
        (f.backend(), ids)
    }

    /// `stop` is asked before anything else is looked at. So the time that it is asked in is the
    /// last: whoever asks once more goes on, and gets the answer that is held.
    #[test]
    fn no_room_is_made_for_somebody_who_is_gone() {
        use crate::notice::{for_tests::alone, texts::MADE_UP};
        let a = alone();
        let f = Fake::new();
        a.agree();
        let (b, ids) = no_room(&f);
        f.wants(&[MADE_UP]);
        let (n, go_on, kept) = (f.asked("open").len(), Arc::new(AtomicBool::new(false)), std::cell::RefCell::new(None));
        f.plan("end", &[Plan::Held(go_on.clone())]);
        let r = b.seat_until(Kind::Interview, &|| {
            if kept.borrow().is_some() {
                go_on.store(true, SeqCst);
            } else if !f.asked("end").is_empty() {
                a.agree();
                next_one(&f, &b);
                *kept.borrow_mut() = Some(f.kept());
            }
            false
        });
        go_on.store(true, SeqCst);
        assert_eq!((r.map(|_| ()), f.asked("open").len() - n, f.asked("agree").len(), f.asked("end").len()), (Err(Trouble::SignedOut), 2, 1, 1));
        assert!(ids.iter().all(|id| f.files().contains(id)), "the one that was held was given up");
        assert_eq!(kept.into_inner(), Some(f.kept()), "the next one is signed in, and stays so");
    }

    /// The same with its time. Two tries that nobody answers and a slow answer to what it is told leave
    /// two seconds for making room, which has three by itself.
    #[test]
    fn making_room_after_it_was_told_has_no_time_of_its_own() {
        use crate::notice::{for_tests::alone, texts::MADE_UP};
        let a = alone();
        let f = Fake::new();
        a.agree();
        let (b, ids) = no_room(&f);
        f.wants(&[MADE_UP]);
        let (n, told, ended) = (f.asked("open").len(), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        f.plan("open", &[Plan::Never, Plan::Never]);
        f.plan("agree", &[Plan::Held(told.clone())]);
        f.plan("end", &[Plan::Held(ended.clone())]);
        let r = b.seat_until(Kind::Interview, &|| {
            // It began before that.
            let since = f.asked("open").get(n).map_or(Duration::ZERO, |a| a.at.elapsed());
            told.fetch_or(since >= LONGEST - Duration::from_millis(2200), SeqCst);
            ended.fetch_or(since >= LONGEST, SeqCst);
            false
        });
        ended.store(true, SeqCst);
        assert_eq!((r.map(|_| ()), f.asked("open").len() - n, f.asked("agree").len(), f.asked("end").len()), (Err(Trouble::NoConnection), 4, 1, 1));
        assert!(ids.iter().all(|id| f.files().contains(id)), "the one that was held was given up");
    }

    /// See `notice`: another question changes nothing about it.
    #[test]
    fn an_app_that_is_too_old_is_so_for_good() {
        let why = Trouble::TooOld.text();
        assert!(matches!(Trouble::TooOld.in_a_call(), claude::Trouble::Never(w) if w == why));
        assert!(matches!(outside(Trouble::TooOld.in_a_call()), claude::Trouble::Never(w) if w == why));
    }

    /// The service has other texts in force: everything on this Mac goes on, and nobody asks on and on.
    #[test]
    fn an_interview_with_an_app_that_is_too_old_only_lacks_the_suggestions() {
        use crate::notice::{for_tests::alone, texts::{MADE_UP, REAL}};
        let a = alone();
        let f = Fake::new();
        a.agree();
        let b = f.ready();
        // Which ones these are makes no difference.
        f.wants(&[MADE_UP, REAL]);
        let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(1.0, Q1), (3.0, Q2)]);
        let l = see(&iv, "both questions", 10, |l| l.lines.len() == 2 && l.shown.is_some());
        goes_on(&l, 2);
        let l = see(&iv, "why", 5, |l| l.coach.ai == Ai::Stopped(Trouble::TooOld.text().into()));
        assert_eq!(l.coach.offer, coach::Offer::No, "another try wouldn't help");
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!((f.asked("open").len(), f.asked("agree").len(), messages(&f), f.left()), (2, 1, 0, 5));
        goes_on(&iv.log().clone(), 2);
        end(iv);
        assert!(!f.files().contains(&f.asked("open")[0].id), "it was never open");
    }

    #[test]
    fn an_interview_that_is_refused_at_first_has_its_answer_and_costs_one() {
        use crate::notice::{for_tests::alone, texts::{MADE_UP, REAL}};
        let a = alone();
        let f = Fake::new();
        a.agree();
        let b = f.ready();
        f.wants(&[MADE_UP]);
        let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(1.0, Q1), (4.0, Q2)]);
        see(&iv, "the answer", 10, |l| answered(l) && l.coach.ai == Ai::Ready);
        assert_eq!((ids(&f.asked("open")).len(), f.asked("open").len(), f.asked("agree").len(), f.left()), (1, 2, 1, 4));
        // What is open goes on, whatever is in force by now.
        f.wants(&[MADE_UP, REAL]);
        see(&iv, "the second answer", 10, |l| messages(&f) == 2 && answered(l) && l.coach.ai == Ai::Ready);
        assert_eq!((f.asked("open").len(), f.asked("agree").len(), f.left()), (2, 1, 4));
        end(iv);
        until("its end", 5, || f.asked("end").len() == 1);
    }

    /// See `notice`: it won't be any better in a moment.
    #[test]
    fn what_wasnt_agreed_to_isnt_tried_again() {
        for stop in [crate::notice::Stop::Unagreed, crate::notice::Stop::Unfinished] {
            assert!(matches!(Trouble::Notice(stop).in_a_call(), claude::Trouble::Never(why) if why == stop.text()));
        }
    }

    #[test]
    fn a_build_has_a_service_or_none_and_nothing_in_between() {
        assert_eq!(Service::of(None).unwrap(), None);
        for (url, is) in [("https://api.example.com", "https://api.example.com"), ("https://api.example.com/", "https://api.example.com"), ("http://127.0.0.1:8787", "http://127.0.0.1:8787")] {
            assert_eq!(Service::of(Some(url)).unwrap().unwrap().url(), is);
        }
        for bad in ["", "api.example.com", "http://api.example.com", "http://127.0.0.1.example.com:80", "http://127.0.0.1", "http://localhost:8787", "http://127.0.0.1:80@example.com", "ftp://example.com", "https://"] {
            assert!(Service::of(Some(bad)).is_err() && Service::at(bad).is_err(), "{bad}");
        }
        let is = cfg!(service);
        assert_eq!(is, !claude::DIRECT);
        assert_eq!((Service::built().is_some(), Backend::real().is_some(), Setup::of(Kind::Interview).service.is_some()), (is, is, is));
        // Of a test, whatever it was built for: no keychain, no one there.
        if let Some(b) = Backend::real() {
            assert!(b.account().service().url().starts_with("http://127.0.0.1:") && !b.account().signed_in());
        }
    }

    #[test]
    fn a_session_is_asked_for_with_the_same_id_until_it_is_there() {
        for (plan, most) in [(Plan::Say(503, "unavailable", None), 6), (Plan::Drop, 6), (Plan::Lose, 6), (Plan::Never, 16)] {
            let f = Fake::new();
            let b = f.ready();
            f.plan("open", &[plan.clone()]);
            let t = Instant::now();
            let s = open(&b, Kind::Interview);
            assert!(t.elapsed() < Duration::from_secs(most), "{plan:?}: {:?}", t.elapsed());
            let asked = f.asked("open");
            assert_eq!(asked.len(), 2, "{plan:?}");
            assert!(is_uuid(s.id()) && asked.iter().all(|a| a.id == s.id() && a.body == json!({"kind": "interview"})), "{plan:?}: {asked:?}");
            assert_eq!(all_of(s.send(&body("你怎麼處理幻覺？")).unwrap()).len(), 3);
            assert_eq!(f.left(), 4, "{plan:?}: it takes one interview");
            assert!(s.end().is_ok());
        }
    }

    #[test]
    fn it_isnt_asked_for_again_and_again_nor_with_another_id() {
        let f = Fake::new();
        let b = f.ready();
        f.always("open", Plan::Say(503, "unavailable", None));
        let t = Instant::now();
        assert_eq!(b.seat(Kind::Interview, &go()).unwrap_err(), Trouble::Unavailable);
        assert!(t.elapsed() < Duration::from_secs(8));
        assert!((2..=3).contains(&f.asked("open").len()), "{}", f.asked("open").len());
        // It may be open over there: also later it is this one.
        f.always("open", Plan::Pass);
        let s = open(&b, Kind::Interview);
        assert_eq!(ids(&f.asked("open")), HashSet::from([s.id().to_string()]));
        // What it says for good isn't asked twice.
        for (plan, is) in [(Plan::Say(402, "no_interviews_left", None), Trouble::NoneLeft), (Plan::Say(429, "daily_limit", None), Trouble::DailyLimit), (Plan::Say(400, "bad_request", None), Trouble::Other)] {
            let f = Fake::new();
            let b = f.ready();
            f.always("open", plan);
            assert_eq!(b.seat(Kind::Interview, &go()).unwrap_err(), is);
            assert_eq!(f.asked("open").len(), 1);
        }
        // Nobody there; and one that is given up.
        let f = Fake::new();
        f.signed_in();
        let away = Backend::new(Account::new(Service::at("http://127.0.0.1:1").unwrap(), f.store(), f.now()), f.file());
        assert_eq!(away.seat(Kind::Interview, &go()).unwrap_err(), Trouble::NoConnection);
        f.always("open", Plan::Never);
        let (b, stop, t) = (f.backend(), go(), Instant::now());
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(500));
                stop.store(true, std::sync::atomic::Ordering::SeqCst);
            });
            assert_eq!(b.seat(Kind::Interview, &stop).unwrap_err(), Trouble::Cancelled);
        });
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    }

    #[test]
    fn after_a_crash_it_goes_on_with_the_same_session() {
        let f = Fake::new();
        let b = f.ready();
        let s = open(&b, Kind::Interview);
        let id = s.id().to_string();
        // One that is on belongs to nobody else.
        let other = open(&b, Kind::Interview);
        assert_ne!(other.id(), id);
        other.end().unwrap();
        let file = f.files();
        assert!(file.contains(&id) && !["access-fake", "refresh-fake", "example.com"].iter().any(|w| file.contains(w)), "{file}");
        // Gone without a word.
        std::mem::forget(s);
        f.later(Duration::from_secs(600));
        let b = f.backend();
        let s = open(&b, Kind::Interview);
        assert_eq!(s.id(), id);
        // It is over: the next one is another.
        s.end().unwrap();
        assert!(!f.files().contains(&id), "{}", f.files());
        let s = open(&b, Kind::Interview);
        assert_ne!(s.id(), id);
        // Too old, and for a practice.
        let old = s.id().to_string();
        std::mem::forget(s);
        let p = open(&f.backend(), Kind::Practice);
        assert_ne!(p.id(), old);
        p.end().unwrap();
        f.later(Duration::from_secs(4 * 3600 + 60));
        let before = f.asked("open").len();
        let s = open(&f.backend(), Kind::Interview);
        assert_ne!(s.id(), old);
        assert_eq!(f.asked("open").len(), before + 1, "the old one isn't even tried");
        // The service knows that it is over.
        let old = s.id().to_string();
        std::mem::forget(s);
        f.plan("open", &[Plan::Say(409, "conflict", None)]);
        assert_ne!(open(&f.backend(), Kind::Interview).id(), old);
        // Or has too many: a new id once, and that is it.
        let f = Fake::new();
        let b = f.ready();
        f.always("open", Plan::Say(409, "conflict", None));
        assert_eq!(b.seat(Kind::Interview, &go()).unwrap_err(), Trouble::Conflict);
        assert!(f.asked("open").len() <= 2);
    }

    #[test]
    fn the_end_is_always_sent_if_need_be_later() {
        let f = Fake::new();
        let b = f.ready();
        let s = open(&b, Kind::Interview);
        assert!(b.running());
        let (id, t) = (s.id().to_string(), Instant::now());
        drop(s);
        assert!(t.elapsed() < Duration::from_millis(300), "nobody waits for it");
        until("the end", 5, || f.asked("end").iter().any(|a| a.id == id));
        until("out of the file", 5, || !f.files().contains(&id));
        assert!(!b.running());
        // It doesn't get there: it is owed.
        f.always("end", Plan::Say(503, "unavailable", None));
        let s = open(&b, Kind::Practice);
        let id = s.id().to_string();
        assert!(s.end().is_err());
        assert!(f.asked("end").iter().filter(|a| a.id == id).count() <= 3 && f.files().contains(&id));
        let b = f.backend();
        assert_eq!(b.catch_up(), 1);
        let next = open(&b, Kind::Practice);
        assert_ne!(next.id(), id, "one that is over isn't gone on with");
        f.always("end", Plan::Pass);
        assert_eq!(b.catch_up(), 0);
        assert!(f.asked("end").last().unwrap().id == id && !f.files().contains(&id));
        assert!(f.files().contains(next.id()), "that one is on");
        // They no longer know it.
        f.always("end", Plan::Say(404, "not_found", None));
        assert_eq!(next.end(), Ok(()));
        assert_eq!(b.catch_up(), 0);
    }

    #[test]
    fn what_comes_before_and_after_shares_a_session() {
        let f = Fake::new();
        let b = f.ready();
        let id = std::thread::scope(|s| {
            let all: Vec<_> = (0..4).map(|_| s.spawn(|| open(&b, Kind::Prep).id().to_string())).collect();
            all.into_iter().map(|t| t.join().unwrap()).collect::<HashSet<_>>()
        });
        assert_eq!((id.len(), f.asked("open").len(), f.asked("end").len()), (1, 1, 0));
        assert!(!b.running(), "that is no interview");
        // It is over over there: another one, and the question goes again.
        f.plan("messages", &[Plan::Say(409, "conflict", None)]);
        let mut got = String::new();
        assert!(once::ask(setup(&f, &b, Kind::Prep), budget::Model::Haiku, &body("整理"), &go(), |t| got += t).unwrap() && got.contains("幻覺"), "{got}");
        assert_eq!((ids(&f.asked("open")).len(), f.asked("messages").len()), (2, 2));
        f.always("messages", Plan::Say(409, "conflict", None));
        let e = once::ask(setup(&f, &b, Kind::Prep), budget::Model::Haiku, &body("整理"), &go(), |_| {}).unwrap_err();
        assert_eq!(e.to_string(), Trouble::Conflict.text());
        assert!(f.asked("messages").len() <= 4);
        let f = Fake::new();
        let b = f.ready();
        let first = open(&b, Kind::Prep).id().to_string();
        f.later(Duration::from_secs(3 * 3600 + 40 * 60));
        let last = open(&b, Kind::Prep).id().to_string();
        assert_ne!(last, first, "it has little time left");
        b.close();
        assert!(!f.asked("end").iter().any(|a| a.id == last) && f.files().contains(&last), "it stays for the next time");
        // Quitting waits for nobody for long.
        let s = open(&b, Kind::Interview);
        let last = s.id().to_string();
        std::mem::forget(s);
        f.always("end", Plan::Never);
        let t = Instant::now();
        b.close();
        assert!(t.elapsed() < Duration::from_secs(4) && f.files().contains(&last), "{:?}", t.elapsed());
    }

    #[test]
    fn the_events_are_read_as_claudes_own() {
        let f = Fake::new();
        let b = f.ready();
        let s = open(&b, Kind::Interview);
        let whole = events("Q: 幻覺怎麼辦\n- [1] 準確率 92%\n").into_bytes();
        let long = [events("第一段").split("event: message_delta").next().unwrap(), events("，第二段").split_once("event: content").unwrap().1].join("event: content").into_bytes();
        let crlf = events("換行").replace('\n', "\r\n").into_bytes();
        for text in [whole, long, crlf] {
            for size in [1, 7, 50, text.len()] {
                let pieces: Vec<_> = text.chunks(size).map(|p| (if size == 1 { 0 } else { 1 }, p.to_vec())).collect();
                f.only_says(pieces);
                let q = body("你怎麼處理幻覺？");
                let direct = Client::new(&format!("{}/v1/messages", f.url), "sk-test".into(), Duration::from_secs(30)).unwrap();
                let one = all_of(direct.send(&q));
                assert!(one.len() >= 3 && one.iter().any(|o| o == "done end_turn"), "{one:?}");
                assert_eq!(all_of(s.send(&q).unwrap()), one, "in pieces of {size}");
            }
        }
        let q = f.asked("messages");
        assert!(q.iter().all(|q| q.id == s.id() && q.bearer.as_deref().is_some_and(|b| b.starts_with("access-fake")) && !q.head.contains_key("x-api-key")));
    }

    #[test]
    fn whoever_drops_a_call_hangs_up_at_once() {
        let f = Fake::new();
        let b = f.ready();
        let s = open(&b, Kind::Interview);
        let all = events("說到一半");
        let n = all.find("event: message_delta").unwrap();
        f.says(vec![(0, all[..n].into()), (8000, all[n..].into())]);
        let mut call = s.send(&body("你怎麼處理幻覺？")).unwrap();
        until("the first words", 5, || !f.asked("messages").is_empty());
        let t = Instant::now();
        while !call.poll().iter().any(|o| matches!(o, Out::Text(_))) {
            assert!(t.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        let t = Instant::now();
        drop(call);
        until("hanging up", 1, || !f.hung_up().is_empty());
        assert!(f.hung_up()[0] - t < Duration::from_millis(500));
        // The same for what is asked outside of an interview.
        let r = once::Running::<String>::start(setup(&f, &b, Kind::Prep), budget::Model::Haiku, body("整理"), Arc::new(|| {}), |s, l| *s += l);
        until("the call", 5, || f.asked("messages").len() == 2);
        std::thread::sleep(Duration::from_millis(200));
        drop(r);
        until("hanging up", 1, || f.hung_up().len() == 2);
    }

    #[test]
    fn deleting_the_account_takes_its_address_and_no_interview() {
        let f = Fake::new();
        let b = f.ready();
        std::fs::write(f.dir.join("cards.json"), "[\"虛構的經歷卡\"]").unwrap();
        std::fs::create_dir(f.dir.join("Interviews")).unwrap();
        let me = b.account().me().unwrap();
        for wrong in ["", "you@example.com", "me@example.co", "delete"] {
            assert_eq!(b.delete(&me, wrong), Err(Trouble::NotYours), "{wrong}");
        }
        for kind in [Kind::Interview, Kind::Practice] {
            let s = open(&b, kind);
            assert_eq!(b.delete(&me, "me@example.com"), Err(Trouble::Running));
            s.end().unwrap();
        }
        assert!(f.asked("delete").is_empty() && b.account().signed_in());
        f.plan("delete", &[Plan::Say(503, "unavailable", None)]);
        assert_eq!(b.delete(&me, "me@example.com"), Err(Trouble::Unavailable));
        assert!(b.account().signed_in() && b.account().me().is_ok(), "nothing happened");
        // What only serves the import isn't in the way.
        open(&b, Kind::Prep);
        assert_eq!(b.delete(&me, " Me@Example.com "), Ok(()));
        assert_eq!(f.asked("delete").last().unwrap().body, json!({"confirm": "me@example.com"}));
        assert!(!b.account().signed_in() && f.kept().is_none());
        let left = f.files();
        assert!(left.contains("虛構的經歷卡") && left.contains("Interviews") && !left.contains("sessions.json"), "{left}");
        assert_eq!(b.catch_up(), 0);
    }

    /// What this Mac's side takes, by the stand-in. No limit: a busy Mac would
    /// fail it. `cargo test how_much_longer -- --nocapture` shows it.
    #[test]
    fn how_much_longer_a_question_takes_than_directly() {
        let f = Fake::new();
        let b = f.ready();
        let s = open(&b, Kind::Interview);
        let direct = Client::new(&format!("{}/v1/messages", f.url), "sk-test".into(), Duration::from_secs(30)).unwrap();
        let q = body(&"你怎麼處理幻覺？".repeat(500));
        let first = |mut call: Call, t: Instant| {
            let mut first = None;
            while !call.poll().iter().fold(false, |done, o| {
                if matches!(o, Out::Text(_)) {
                    first.get_or_insert(t.elapsed().as_secs_f64() * 1000.0);
                }
                assert!(!matches!(o, Out::Failed(_)));
                done || matches!(o, Out::Done(_))
            }) {
                assert!(t.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_micros(100));
            }
            first.expect("words")
        };
        let (mut with, mut without) = (vec![], vec![]);
        for i in 0..40 {
            let t = Instant::now();
            let a = first(direct.send(&q), t);
            let t = Instant::now();
            let b = first(s.send(&q).unwrap_or_else(|e| panic!("{e:?}")), t);
            // The first ones open the connection.
            if i > 0 {
                without.push(a);
                with.push(b);
            }
        }
        let at = |v: &mut Vec<f64>, part: f64| {
            v.sort_by(f64::total_cmp);
            v[(v.len() as f64 * part) as usize]
        };
        let [a, b, c, d] = [at(&mut without, 0.5), at(&mut with, 0.5), at(&mut without, 0.9), at(&mut with, 0.9)];
        println!("to the first words, directly / through the service: median {a:.2} / {b:.2} ms ({:+.2}), nine of ten within {c:.2} / {d:.2} ms ({:+.2})", b - a, d - c);
        let lines: HashSet<usize> = f.asked("messages").iter().map(|a| a.line).collect();
        assert!(lines.len() <= 2, "{} connections for 40 questions", lines.len());
    }

    // Whole interviews. What is said comes from a script, as in `mod.rs`.

    const KEY_IN_A_CARD: &str = "API_KEY=stg_key_Lm4Nq8Rv2Tx6Wz0Bd";

    fn cards() -> Vec<Card> {
        vec![Card { title: "RAG 客服系統".into(), keywords: "幻覺,成本".into(), points: format!("準確率 92%\n成本下降四成\n{KEY_IN_A_CARD}"), ..Card::default() }]
    }

    /// The month's limit is nothing: here it doesn't count.
    fn setup(f: &Fake, b: &Backend, kind: Kind) -> Setup {
        let book = f.dir.join("claude.json");
        budget::Book::update(&book, |b| b.limit = 0.0).unwrap();
        Setup { book, ..Setup::through(b, kind) }
    }

    fn directly(f: &Fake) -> Setup {
        let book = f.dir.join("own.json");
        budget::Book::update(&book, |b| b.limit = 200.0).unwrap();
        Setup { url: format!("{}/v1/messages", f.url), book, key: Box::new(|| Ok(Some("sk-test".into()))), service: None }
    }

    /// They say these, so many seconds in.
    fn listen(f: &Fake, setup: Setup, cloud: bool, said: &[(f64, &str)]) -> Interview {
        use std::os::unix::fs::PermissionsExt;
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let path = f.dir.join(format!("helper-{}", N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        let mut script = String::from("#!/bin/sh\nexec 3<&0\ncat <&3 >/dev/null &\necho '{\"type\":\"ready\"}'\n");
        let mut now = 0.0;
        for (at, text) in said {
            script += &format!("sleep {:.1}\necho '{}'\n", at - now, json!({"type": "final", "text": text, "start": at - 0.1, "end": at}));
            now = *at;
        }
        std::fs::write(&path, script + "wait\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let agreed = Consent { told: true, transcript: true, suggestions: true, cloud, ..Consent::default() }.agreed().unwrap();
        let iv = Interview::saving(Ok(path), setup, agreed, Source::Silence, Goes { cards: cards(), ..Goes::default() }, Arc::new(|| {}), f.dir.join("Interviews"));
        until("listening", 10, || iv.log().since.is_some());
        iv
    }

    /// Once `is` holds for the log. What isn't built is said at once.
    fn see(iv: &Interview, what: &str, secs: u64, is: impl Fn(&Log) -> bool) -> Log {
        let t = Instant::now();
        loop {
            let l = iv.log().clone();
            if is(&l) {
                return l;
            }
            assert!(!matches!(&l.coach.ai, Ai::Stopped(e) if e == UNBUILT), "{what}: {UNBUILT}");
            assert!(t.elapsed() < Duration::from_secs(secs), "{what}: {:?} {:?}", l.coach, l.lines);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn answered(l: &Log) -> bool {
        !l.coach.thinking && l.coach.answer.as_ref().is_some_and(|a| !a.points.is_empty())
    }

    /// The text and the cards, whatever Claude does.
    fn goes_on(l: &Log, said: usize) {
        assert_eq!((l.lines.len(), &l.phase), (said, &Phase::Listening));
        assert!(l.shown.as_ref().is_some_and(|s| s.card.title == "RAG 客服系統"), "the card stays");
    }

    fn end(iv: Interview) {
        iv.stop();
        until("the end of the interview", 10, || iv.is_over());
    }

    const Q1: &str = "你怎麼處理幻覺？";
    const Q2: &str = "那成本你怎麼控制？";
    const Q3: &str = "你為什麼想做這份工作？";

    #[test]
    fn an_interview_asks_the_service_what_it_would_ask_claude() {
        let f = Fake::new();
        let b = f.ready();
        let began = Instant::now();
        let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(2.0, Q1), (4.0, Q2), (6.0, Q3)]);
        until("the session", 2, || !f.asked("open").is_empty() || matches!(iv.log().coach.ai, Ai::Stopped(_)));
        see(&iv, "three answers", 12, |l| f.asked("messages").len() == 3 && answered(l));
        let l = iv.log().clone();
        goes_on(&l, 3);
        assert_eq!((l.coach.cost, l.coach.month, l.coach.warn, &l.coach.ai), (0.0, 0.0, false, &Ai::Ready), "it isn't their money");
        // The session and the connection were there before the first question.
        let (opened, asked) = (f.asked("open"), f.asked("messages"));
        assert_eq!((opened.len(), &opened[0].body), (1, &json!({"kind": "interview"})));
        assert!(opened[0].at - began < Duration::from_millis(1900), "{:?}", opened[0].at - began);
        let all = f.all();
        for q in &asked {
            assert!(all.iter().any(|a| a.at < q.at && a.line == q.line), "a new connection for a question");
            assert!(q.id == opened[0].id && q.body["stream"] == true && q.bearer.is_some() && !q.head.contains_key("x-api-key"));
        }
        assert_eq!(f.left(), 4, "three questions are one interview");
        assert!(f.asked("end").is_empty());
        end(iv);
        until("the session's end", 5, || f.asked("end").len() == 1);
        assert_eq!(f.asked("end")[0].id, opened[0].id);
        assert!(f.asked("direct").is_empty() && f.asked("other").is_empty());
        // To the letter the same.
        let iv = listen(&f, directly(&f), true, &[(0.5, Q1)]);
        until("the question", 10, || f.asked("direct").iter().any(|a| a.body["max_tokens"] != 0));
        end(iv);
        let direct = f.asked("direct").into_iter().find(|a| a.body["max_tokens"] != 0).unwrap();
        assert_eq!(asked[0].body, direct.body);
        assert!(!f.all().iter().any(|a| a.body.to_string().contains("stg_key")), "a secret on a card stays here");
    }

    #[test]
    fn without_their_consent_the_service_hears_nothing() {
        let f = Fake::new();
        let b = f.ready();
        let before = f.all().len();
        let iv = listen(&f, setup(&f, &b, Kind::Interview), false, &[(0.3, Q1)]);
        see(&iv, "the card", 10, |l| l.shown.is_some());
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(f.all().len(), before);
        end(iv);
        // And with it, it does.
        let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1)]);
        see(&iv, "the answer", 10, answered);
    }

    #[test]
    fn whatever_is_in_the_way_the_text_and_the_cards_go_on() {
        let cases: [(&'static str, u16, &'static str, Trouble, bool); 9] = [
            ("open", 402, "no_interviews_left", Trouble::NoneLeft, true),
            ("open", 429, "daily_limit", Trouble::DailyLimit, true),
            ("open", 409, "conflict", Trouble::Conflict, true),
            ("open", 503, "unavailable", Trouble::Unavailable, false),
            ("messages", 429, "spend_limit", Trouble::SpendLimit, true),
            ("messages", 409, "conflict", Trouble::Conflict, true),
            ("messages", 413, "too_large", Trouble::TooLarge, false),
            ("messages", 502, "ai_failed", Trouble::AiFailed, false),
            ("messages", 503, "unavailable", Trouble::Unavailable, false),
        ];
        std::thread::scope(|s| {
            for (what, status, code, trouble, for_good) in cases {
                s.spawn(move || {
                    let f = Fake::new();
                    let b = f.ready();
                    f.always(what, Plan::Say(status, code, None));
                    let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1), (4.0, Q2)]);
                    let is = |l: &Log| match &l.coach.ai {
                        Ai::Stopped(e) => for_good && e == trouble.text(),
                        Ai::Failed(e) => !for_good && e == trouble.text(),
                        _ => false,
                    };
                    see(&iv, code, 12, |l| is(l) && l.lines.len() == 2);
                    std::thread::sleep(Duration::from_secs(5));
                    let l = iv.log().clone();
                    assert!(is(&l), "{status}: {:?}", l.coach);
                    goes_on(&l, 2);
                    // A question goes twice at most, and not at all for good.
                    let (opens, sent) = (f.asked("open").len(), f.asked("messages").len());
                    assert!(opens <= 12 && sent <= if for_good { 1 } else { 4 }, "{status}: {opens} sessions, {sent} questions");
                    assert!(what == "open" || ids(&f.asked("open")).len() == 1, "{status}: no second interview");
                    assert_eq!(f.left(), 5, "{status}: nothing for nothing");
                    end(iv);
                });
            }
        });
    }

    #[test]
    fn too_fast_waits_as_long_as_it_is_told() {
        std::thread::scope(|s| {
            s.spawn(|| {
                let f = Fake::new();
                let b = f.ready();
                f.plan("messages", &[Plan::Say(429, "too_fast", Some(3))]);
                let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1)]);
                see(&iv, "the trouble", 8, |l| l.coach.ai == Ai::Failed(Trouble::TooFast(Duration::from_secs(3)).text().into()));
                see(&iv, "the answer after all", 12, answered);
                let sent = f.asked("messages");
                assert_eq!(sent.len(), 2);
                assert!(sent[1].at - sent[0].at >= Duration::from_secs(3), "{:?}", sent[1].at - sent[0].at);
                end(iv);
            });
            s.spawn(|| {
                let f = Fake::new();
                let b = f.ready();
                f.always("messages", Plan::Say(429, "too_fast", Some(60)));
                let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1), (4.0, Q2)]);
                see(&iv, "both questions", 8, |l| l.lines.len() == 2 && matches!(l.coach.ai, Ai::Failed(_)));
                std::thread::sleep(Duration::from_secs(4));
                assert_eq!(f.asked("messages").len(), 1, "not before the minute is over");
                goes_on(&iv.log().clone(), 2);
                end(iv);
            });
        });
    }

    #[test]
    fn an_answer_that_breaks_off_is_asked_for_once_more() {
        let f = Fake::new();
        let b = f.ready();
        f.says(vec![(0, breaks_off("Q: 幻覺\n- [1] 準確").into_bytes())]);
        f.says(vec![(0, events("Q: 幻覺\n- [1] 準確率 92%").into_bytes())]);
        let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1)]);
        let l = see(&iv, "the whole answer", 12, |l| answered(l) && l.coach.ai == Ai::Ready && f.asked("messages").len() == 2);
        assert_eq!(l.coach.answer.unwrap().points[0].text, "準確率 92%");
        assert_eq!((f.left(), ids(&f.asked("open")).len()), (4, 1), "one interview, not two");
        end(iv);
        // It always does.
        let f = Fake::new();
        let b = f.ready();
        f.says(vec![(0, breaks_off("Q: 幻覺\n- [1] 準確").into_bytes())]);
        let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1)]);
        see(&iv, "the trouble", 12, |l| f.asked("messages").len() == 2 && l.coach.ai == Ai::Failed(Trouble::AiFailed.text().into()));
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(f.asked("messages").len(), 2);
        goes_on(&iv.log().clone(), 1);
        end(iv);
    }

    #[test]
    fn losing_the_sign_in_only_takes_the_suggestions() {
        let f = Fake::new();
        let b = f.ready();
        let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1), (6.0, Q2), (9.0, Q3)]);
        see(&iv, "the first answer", 5, answered);
        // The answer to the renewal gets lost on the way.
        f.always("refresh", Plan::Lose);
        f.later(Duration::from_secs(3600));
        see(&iv, "the trouble", 12, |l| l.coach.ai == Ai::Stopped(Trouble::SignedOut.text().into()));
        let l = see(&iv, "the third question", 12, |l| l.lines.len() == 3);
        goes_on(&l, 3);
        assert_eq!(l.lines[0].text, Q1);
        assert!(answered(&l), "what is there stays");
        assert!(f.asked("refresh").len() <= 2 && f.asked("messages").len() <= 2);
        assert!(!b.account().signed_in());
        end(iv);
    }

    /// Only the service knows that the sign-in ran out: nobody sees any of it.
    #[test]
    fn a_question_goes_again_with_a_renewed_sign_in() {
        let f = Fake::new();
        let b = f.ready();
        let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1), (5.0, Q2)]);
        see(&iv, "the first answer", 5, answered);
        f.service_later(Duration::from_secs(3600));
        until("the second question, twice", 12, || f.asked("messages").len() == 3);
        see(&iv, "both answers", 8, |l| l.lines.len() == 2 && l.coach.ai == Ai::Ready && answered(l));
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!((f.asked("messages").len(), f.asked("refresh").len(), f.left()), (3, 1, 4));
        assert_eq!(ids(&f.asked("messages")).len(), 1);
        end(iv);
    }

    #[test]
    fn a_service_that_comes_back_is_asked_again() {
        let f = Fake::new();
        let b = f.ready();
        f.always("open", Plan::Say(503, "unavailable", None));
        let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1), (12.0, Q2)]);
        see(&iv, "the trouble", 10, |l| l.coach.ai == Ai::Failed(Trouble::Unavailable.text().into()));
        std::thread::sleep(Duration::from_secs(4));
        assert!(f.asked("open").len() <= 9, "{}", f.asked("open").len());
        f.always("open", Plan::Pass);
        see(&iv, "an answer", 20, answered);
        assert_eq!((ids(&f.asked("open")).len(), f.left()), (1, 4));
        end(iv);
    }

    #[test]
    fn another_question_and_the_end_hang_up() {
        let f = Fake::new();
        let b = f.ready();
        let all = events("Q: 幻覺\n- [1] 準確率 92%\n");
        let n = all.find("event: message_delta").unwrap();
        f.says(vec![(0, all[..n].into()), (20_000, all[n..].into())]);
        let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1), (3.0, Q2)]);
        see(&iv, "the second question", 10, |_| f.asked("messages").len() == 2);
        until("hanging up", 1, || f.hung_up().len() == 1);
        iv.stop();
        let t = Instant::now();
        until("hanging up", 2, || f.hung_up().len() == 2);
        assert!(f.hung_up()[1] - t < Duration::from_secs(1));
        end(iv);
        until("the session's end", 5, || f.asked("end").len() == 1);
    }

    #[test]
    fn the_rest_goes_the_same_way_as_preparation() {
        let f = Fake::new();
        let b = f.ready();
        let wake: super::super::Wake = Arc::new(|| {});
        let lines = [Line { text: Q1.into(), ..Line::default() }];
        let mut states = vec![];
        for through in [false, true] {
            let setup = || if through { setup(&f, &b, Kind::Prep) } else { directly(&f) };
            let done = |s: &dyn Fn() -> State| {
                until("the end of it", 10, || !matches!(s(), State::Working));
                s()
            };
            let r = practice::questions(setup(), &cards(), "虛構的職缺", Lang::Chinese, wake.clone());
            states.push(done(&|| r.now().1));
            let r = review::start(setup(), &lines, cards(), "虛構的職缺", wake.clone());
            states.push(done(&|| r.now().1));
            let r = vet::start(setup(), &cards(), "虛構的履歷：在門市排班三年", "虛構的職缺", &Default::default(), wake.clone());
            states.push(done(&|| r.now().1));
        }
        assert!(states.iter().all(|s| *s == State::Done(true)), "{states:?}");
        let of = |what: &str| f.asked(what).into_iter().map(|a| a.body).collect::<Vec<_>>();
        assert_eq!(of("messages"), of("direct"), "to the letter the same");
        assert_eq!(of("open"), [json!({"kind": "prep"})]);
        assert_eq!((f.left(), budget::Book::load(&f.dir.join("claude.json")).unwrap().spent()), (5, 0.0));
        // What went wrong is said as it is in an interview.
        f.always("messages", Plan::Say(429, "spend_limit", None));
        let r = practice::questions(setup(&f, &b, Kind::Prep), &cards(), "", Lang::Chinese, wake);
        until("the trouble", 10, || !matches!(r.now().1, State::Working));
        assert_eq!(r.now().1, State::Failed(Trouble::SpendLimit.text().into()));
        assert_eq!(of("messages").len(), 4, "once");
    }

    #[test]
    fn nobody_in_the_app_goes_past_the_service() {
        assert_eq!([Kind::of(&Source::System), Kind::of(&Source::File("a.wav".into())), Kind::of(&Source::Practice(vec![], false))], [Kind::Interview, Kind::Interview, Kind::Practice]);
        let own = |src: &'static str| src.split("#[cfg(test)]\nmod tests").next().unwrap().split("#[cfg(test)]\npub(crate) mod tests").next().unwrap();
        for (name, src) in [("app/interview.rs", include_str!("../app/interview.rs")), ("import.rs", include_str!("import.rs")), ("yours.rs", include_str!("yours.rs"))] {
            let src = own(src);
            assert!(!src.contains("Setup::real"), "{name} asks Claude itself");
            assert!(src.contains("Setup::of(Kind::Prep)") && !src.contains("Kind::Interview") && !src.contains("Kind::Practice"), "{name}");
        }
        let start = include_str!("mod.rs").split("pub fn start(agreed: Agreed").nth(1).unwrap().split("\n    }").next().unwrap();
        assert!(start.contains("Setup::of(Kind::of(&source))") && !start.contains("Setup::real"), "{start}");
    }

    fn messages(f: &Fake) -> usize {
        f.asked("messages").len()
    }

    /// Kinds of the sessions that were asked for, in their order.
    fn kinds(f: &Fake) -> Vec<String> {
        f.asked("open").iter().map(|a| a.body["kind"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn the_cache_is_warmed_once_and_takes_no_interview() {
        let f = Fake::new();
        let b = f.ready();
        warm(&setup(&f, &b, Kind::Interview), &cards(), "虛構的職缺");
        until("the call", 5, || messages(&f) == 1);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!((kinds(&f), messages(&f), f.left()), (vec!["prep".to_string()], 1, 5));
        assert!(!b.running() && f.asked("end").is_empty(), "the next preparation has the session");
        let warming = f.asked("messages").remove(0).body;
        assert_eq!((&warming["max_tokens"], &warming["stream"]), (&json!(1), &json!(true)), "the service takes nothing less");
        assert!(!warming.to_string().contains("stg_key"), "a secret on a card stays here");
        // It fails: nobody hears of it, and it isn't tried again.
        for (what, plan) in [("open", Plan::Say(429, "daily_limit", None)), ("messages", Plan::Say(503, "unavailable", None)), ("messages", Plan::Drop)] {
            let f = Fake::new();
            let b = f.ready();
            f.plan(what, &[plan]);
            warm(&setup(&f, &b, Kind::Interview), &cards(), "");
            until("the try", 5, || !f.asked(what).is_empty());
            std::thread::sleep(Duration::from_secs(1));
            assert!(f.asked("open").len() == 1 && messages(&f) <= 1 && f.left() == 5);
            open(&b, Kind::Interview).end().unwrap();
        }
        // Nothing to warm, and nobody to ask.
        let f = Fake::new();
        let b = f.ready();
        warm(&setup(&f, &b, Kind::Interview), &[Card { title: "空的".into(), ..Card::default() }], "職缺");
        warm(&directly(&f), &cards(), "職缺");
        std::thread::sleep(Duration::from_millis(500));
        assert!(f.asked("open").is_empty() && f.asked("messages").is_empty() && f.asked("direct").is_empty());
        // Once an interview, and only if Claude may be asked.
        let start = include_str!("mod.rs").split("pub fn start(agreed: Agreed").nth(1).unwrap().split("\n    }").next().unwrap();
        assert!(start.matches("service::warm(").count() == 1 && start.contains("if agreed.cloud() {\n            service::warm("), "{start}");
    }

    /// The beginning that is in the cache is the one that the question has.
    #[test]
    fn a_question_begins_as_the_cache_was_warmed() {
        let f = Fake::new();
        let b = f.ready();
        let s = setup(&f, &b, Kind::Interview);
        warm(&s, &cards(), "");
        until("the call", 5, || messages(&f) == 1);
        let iv = listen(&f, s, true, &[(0.3, Q1)]);
        see(&iv, "the answer", 10, answered);
        end(iv);
        let asked = f.asked("messages");
        let [mut warming, mut question] = [asked[0].body.clone(), asked[1].body.clone()];
        for b in [&mut warming, &mut question] {
            b.as_object_mut().unwrap().remove("max_tokens");
            assert!(b.as_object_mut().unwrap().remove("messages").is_some());
        }
        assert_eq!(warming, question);
        assert_eq!((kinds(&f), f.left()), (vec!["prep".to_string(), "interview".into()], 4), "one interview, for the question");
    }

    #[test]
    fn a_practice_has_its_place_before_anything_goes_to_claude() {
        let ask = |f: &Fake, b: &Backend| {
            let r = practice::questions(setup(f, b, Kind::Prep).for_a_practice(), &cards(), "虛構的職缺", Lang::Chinese, Arc::new(|| {}));
            until("the end of it", 10, || !matches!(r.now().1, State::Working));
            r.now().1
        };
        // None left today: nothing went to Claude.
        let f = Fake::new();
        let b = f.ready();
        f.always("open", Plan::Say(429, "daily_limit", None));
        assert_eq!(ask(&f, &b), State::Failed(Trouble::DailyLimit.text().into()));
        assert_eq!((kinds(&f), messages(&f)), (vec!["practice".to_string()], 0));
        // The questions don't come: another try takes no other place.
        f.always("open", Plan::Pass);
        f.plan("messages", &[Plan::Say(502, "ai_failed", None)]);
        assert_eq!(ask(&f, &b), State::Failed(Trouble::AiFailed.text().into()));
        assert_eq!(ask(&f, &b), State::Done(true));
        let places = |f: &Fake| f.asked("open").into_iter().filter(|a| a.body["kind"] == "practice").skip(1).map(|a| a.id).collect::<HashSet<_>>();
        assert_eq!(places(&f).len(), 1);
        assert_eq!(kinds(&f)[1..3], ["practice", "prep"]);
        assert!(!b.running() && f.asked("end").is_empty(), "it hasn't begun");
        // It begins, with that one, and ends it.
        let s = open(&b, Kind::Practice);
        assert!(places(&f) == HashSet::from([s.id().to_string()]) && b.running());
        // Its score, twice.
        for _ in 0..2 {
            assert!(once::ask(setup(&f, &b, Kind::Prep), budget::Model::Sonnet, &body("評分"), &go(), |_| {}).is_ok());
        }
        assert_eq!((places(&f).len(), kinds(&f).iter().filter(|k| *k == "prep").count(), f.left()), (1, 1, 5));
        s.end().unwrap();
        // Another practice is another place. It never begins: the App ends it.
        assert_eq!(ask(&f, &b), State::Done(true));
        assert_eq!(places(&f).len(), 2);
        b.close();
        assert_eq!((ids(&f.asked("end")).len(), f.files().contains("practice")), (2, false), "both practices");
        // The window does it so.
        let window = include_str!("../app/interview.rs");
        assert_eq!(window.matches("practice::questions(prep(&st.backend).for_a_practice(),").count(), 1);
        // Without a service there are no places.
        assert!(directly(&f).for_a_practice().service.is_none());
    }

    #[test]
    fn a_preparation_that_the_service_forgot_goes_on_with_another() {
        for (status, code) in [(404, "not_found"), (409, "conflict")] {
            let f = Fake::new();
            let b = f.ready();
            let first = open(&b, Kind::Prep).id().to_string();
            f.plan("messages", &[Plan::Say(status, code, None)]);
            assert!(once::ask(setup(&f, &b, Kind::Prep), budget::Model::Haiku, &body("整理"), &go(), |_| {}).unwrap());
            assert_eq!((ids(&f.asked("open")).len(), messages(&f)), (2, 2));
            assert!(!f.files().contains(&first));
            // Not for ever.
            f.always("messages", Plan::Say(status, code, None));
            assert!(once::ask(setup(&f, &b, Kind::Prep), budget::Model::Haiku, &body("整理"), &go(), |_| {}).is_err());
            assert!(f.asked("open").len() <= 3 && messages(&f) <= 4, "{} {}", f.asked("open").len(), messages(&f));
        }
    }

    #[test]
    fn signing_out_ends_what_is_open_and_empties_the_keychain_first() {
        let f = Fake::new();
        let b = f.ready();
        let prep = open(&b, Kind::Prep).id().to_string();
        assert_eq!(b.sign_out(), Ok(()));
        assert!(!b.account().signed_in() && f.kept().is_none() && f.asked("logout").len() == 1);
        assert_eq!(ids(&f.asked("end")), HashSet::from([prep]));
        // The service doesn't answer: here it is over at once.
        let f = Fake::new();
        let b = f.ready();
        open(&b, Kind::Prep);
        f.always("end", Plan::Never);
        f.always("logout", Plan::Say(503, "unavailable", None));
        std::thread::scope(|s| {
            let out = s.spawn(|| b.sign_out());
            until("nothing in the keychain", 1, || f.kept().is_none());
            assert!(!b.account().signed_in());
            assert_eq!(out.join().unwrap(), Err(Trouble::Unavailable));
        });
        // Nobody there.
        let away = Backend::new(Account::new(Service::at("http://127.0.0.1:1").unwrap(), f.store(), f.now()), f.file());
        f.signed_in();
        assert_eq!(away.sign_out(), Err(Trouble::NoConnection));
        assert!(f.kept().is_none());
    }

    /// During an interview nobody waits for a renewal.
    #[test]
    fn the_sign_in_is_renewed_before_a_question_needs_it() {
        let f = Fake::new();
        let b = f.ready();
        let access = b.account().access().unwrap();
        b.account().keep_fresh();
        std::thread::sleep(Duration::from_millis(200));
        assert!(f.asked("refresh").is_empty(), "it has a while left");
        f.later(Duration::from_secs(3600));
        for _ in 0..5 {
            b.account().keep_fresh();
        }
        until("the renewal", 5, || f.asked("refresh").len() == 1);
        std::thread::sleep(Duration::from_millis(300));
        assert_ne!(b.account().access().unwrap(), access);
        assert_eq!(f.asked("refresh").len(), 1);
    }

    /// Only for the test below, in a process of its own: what goes wrong is
    /// written to its log.
    #[test]
    #[ignore = "for another test"]
    fn a_day_with_the_service() {
        let f = Fake::new();
        let b = f.ready();
        let s = open(&b, Kind::Interview);
        for (status, code) in [(401, "signed_out"), (402, "no_interviews_left"), (409, "conflict"), (413, "too_large"), (429, "too_fast"), (502, "ai_failed"), (503, "unavailable"), (400, "bad_request")] {
            f.plan("messages", &[Plan::Say(status, code, Some(1))]);
            all_of(s.send(&body("一個虛構的祕密題目")).unwrap());
        }
        f.plan("messages", &[Plan::Drop]);
        all_of(s.send(&body("一個虛構的祕密題目")).unwrap());
        f.plan("end", &[Plan::Drop, Plan::Say(503, "unavailable", None), Plan::Lose]);
        let _ = s.end();
        f.always("me", Plan::Drop);
        assert!(b.account().me().is_err());
        f.later(Duration::from_secs(3600));
        f.always("refresh", Plan::Lose);
        assert_eq!(b.account().access(), Err(Trouble::SignedOut));
        f.signed_in();
        f.always("logout", Plan::Drop);
        assert!(b.account().sign_out().is_err());
    }

    #[test]
    fn the_log_has_no_credentials_and_no_words() {
        let me = std::env::current_exe().unwrap();
        let out = std::process::Command::new(me).args(["--ignored", "--exact", "--nocapture", "interview::service::tests::a_day_with_the_service"]).output().unwrap();
        let log = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && log.contains("1 passed"), "{log}");
        for never in ["access-fake", "refresh-fake", "code-fake", "Bearer", "祕密題目", "example.com"] {
            assert!(!log.contains(never), "{never} is in the log: {log}");
        }
    }

    /// BE4, by itself, as it builds the App once more, in a folder of its own:
    /// `cargo test --release a_build_for_the_service -- --ignored`
    #[test]
    #[ignore = "builds the App once more"]
    fn a_build_for_the_service_has_nothing_of_claudes_own() {
        const AT: &str = "https://api.example.com";
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let target = root.join("target/service");
        let cargo = std::env::var("CARGO").unwrap_or("cargo".into());
        let built = std::process::Command::new(cargo).current_dir(root).args(["build", "--release", "--locked", "-j", "4"]).env("OPENWHY_API", AT).env("CARGO_TARGET_DIR", &target).status().unwrap();
        assert!(built.success());
        let has = |file: &Path, text: &str| std::fs::read(file).unwrap().windows(text.len()).any(|w| w == text.as_bytes());
        let mut files = vec![target.join("release/openwhy"), target.join("release/openwhy-transcriber")];
        let mut dirs = vec![root.join("support")];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                if e.path().is_dir() { dirs.push(e.path()) } else { files.push(e.path()) }
            }
        }
        let found: Vec<_> = files.iter().flat_map(|f| ["api.anthropic.com", "x-api-key", "sk-ant-"].into_iter().filter(|w| has(f, w)).map(move |w| (f, w))).collect();
        assert!(found.is_empty(), "{found:?}");
        assert!(has(&files[0], AT), "this isn't a build for the service");
    }

    #[test]
    fn a_practice_has_a_session_that_takes_no_interview() {
        let f = Fake::new();
        let b = f.ready();
        let iv = listen(&f, setup(&f, &b, Kind::Practice), true, &[(0.3, Q1)]);
        see(&iv, "the answer", 10, answered);
        assert!(b.running());
        end(iv);
        until("the session's end", 5, || f.asked("end").len() == 1);
        assert_eq!((f.asked("open").len(), &f.asked("open")[0].body, f.left()), (1, &json!({"kind": "practice"}), 5));
    }

    #[test]
    fn what_is_said_outside_of_an_interview_is_about_none() {
        let head = include_str!("service.rs").split("#![allow").next().unwrap();
        let block = head.split("//! ```text\n").nth(2).unwrap().split("//! ```").next().unwrap();
        let lines: Vec<&str> = block.lines().map(|l| l.trim_start_matches("//!").trim()).collect();
        let six = [Trouble::SignedOut, Trouble::NoneLeft, Trouble::TooFast(Duration::ZERO), Trouble::Locked, Trouble::Unsure, Trouble::Deleted];
        assert_eq!(lines.len(), 12);
        for (t, words) in six.iter().zip(lines.chunks(2)) {
            assert_eq!((t.elsewhere(), crate::i18n::translate(true, t.elsewhere())), (words[0], words[1]), "{t:?}");
        }
        for t in ALL.iter().chain(&six) {
            let zh = crate::i18n::translate(true, t.elsewhere());
            assert!(!zh.contains("這場") && !zh.contains("這一場") && !zh.contains("自動繼續"), "{zh}");
        }
        // And so it is where a single question is asked.
        for (status, code, trouble) in [(429, "too_fast", Trouble::TooFast(Duration::ZERO)), (401, "signed_out", Trouble::SignedOut)] {
            for what in ["open", "messages"] {
                let f = Fake::new();
                let b = f.ready();
                f.always(what, Plan::Say(status, code, Some(1)));
                let e = once::ask(setup(&f, &b, Kind::Prep), budget::Model::Haiku, &body("整理"), &go(), |_| {}).unwrap_err().to_string();
                assert!(e == trouble.elsewhere() && Trouble::says(&e), "{what}: {e}");
            }
        }
    }

    #[test]
    fn each_service_has_an_entry_of_its_own_in_the_keychain() {
        let of = |url: &str| Keychain::of(&Service::at(url).unwrap()).0.0;
        let (a, b) = (of("https://api.example.com"), of("https://api.example.org"));
        assert!(a != b && a.contains("https://api.example.com") && b.contains("https://api.example.org"), "{a} {b}");
    }

    #[test]
    fn an_old_interview_is_ended_before_another_begins() {
        let f = Fake::new();
        let b = f.ready();
        let s = open(&b, Kind::Interview);
        let old = s.id().to_string();
        std::mem::forget(s);
        f.later(Duration::from_secs(2 * 3600 - 60));
        let s = open(&f.backend(), Kind::Interview);
        assert_eq!(s.id(), old, "less than two hours");
        std::mem::forget(s);
        f.later(Duration::from_secs(120));
        let s = open(&f.backend(), Kind::Interview);
        assert_ne!(s.id(), old);
        let all = f.all();
        let end = all.iter().position(|a| a.what == "end" && a.id == old).expect("the old one's end");
        let new = all.iter().position(|a| a.what == "open" && a.id == s.id()).unwrap();
        assert!(end < new);
        s.end().unwrap();
    }

    #[test]
    fn a_session_that_may_be_open_keeps_its_id() {
        for (status, code) in [(500, "internal"), (502, "bad_gateway"), (504, "timeout"), (408, "timeout")] {
            let f = Fake::new();
            let b = f.ready();
            f.always("open", Plan::Say(status, code, None));
            assert!(b.seat(Kind::Interview, &go()).is_err());
            assert!(f.asked("open").len() > 1, "{status}");
            f.always("open", Plan::Pass);
            open(&b, Kind::Interview).end().unwrap();
            assert_eq!(ids(&f.asked("open")).len(), 1, "{status}");
        }
    }

    #[test]
    fn if_too_many_are_open_those_that_nobody_uses_are_ended() {
        let f = Fake::new();
        let b = f.ready();
        for _ in 0..2 {
            std::mem::forget(open(&b, Kind::Practice));
        }
        let b = f.backend();
        let s = open(&b, Kind::Interview);
        assert_eq!((f.asked("end").len(), f.asked("open").iter().filter(|a| a.id == s.id()).count()), (2, 2));
        // One that is on stays, and it isn't tried on and on.
        let p = open(&b, Kind::Practice);
        let before = f.asked("open").len();
        assert_eq!(b.seat(Kind::Practice, &go()).unwrap_err(), Trouble::Conflict);
        assert_eq!((f.asked("end").len(), f.asked("open").len()), (2, before + 1));
        s.end().unwrap();
        p.end().unwrap();
    }

    #[test]
    fn another_programs_interview_is_left_alone() {
        let f = Fake::new();
        let b = f.ready();
        let s = open(&b, Kind::Interview);
        let id = s.id().to_string();
        std::mem::forget(s);
        let mut other = std::process::Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let text = std::fs::read_to_string(f.file()).unwrap();
        std::fs::write(f.file(), text.replace(&format!("\"by\":{}", std::process::id()), &format!("\"by\":{}", other.id()))).unwrap();
        let mine = open(&f.backend(), Kind::Interview);
        assert_ne!(mine.id(), id);
        mine.end().unwrap();
        assert!(f.files().contains(&id));
        // It is gone.
        other.kill().unwrap();
        other.wait().unwrap();
        assert_eq!(open(&f.backend(), Kind::Interview).id(), id);
    }

    #[test]
    fn opening_the_app_again_and_again_takes_one_preparation() {
        let f = Fake::new();
        f.signed_in();
        for _ in 0..12 {
            let b = f.backend();
            open(&b, Kind::Prep);
            b.close();
        }
        assert_eq!((ids(&f.asked("open")).len(), f.asked("end").len()), (1, 0));
        f.later(Duration::from_secs(3 * 3600 + 40 * 60));
        open(&f.backend(), Kind::Prep);
        assert_eq!((ids(&f.asked("open")).len(), f.asked("end").len()), (2, 1), "an old one is ended");
    }

    #[test]
    fn a_new_sign_in_that_is_refused_too_is_over() {
        let f = Fake::new();
        let b = f.ready();
        let s = open(&b, Kind::Interview);
        f.always("messages", Plan::Say(401, "signed_out", None));
        let said = all_of(s.send(&body("你怎麼處理幻覺？")).unwrap());
        assert!(said[0].contains(Trouble::SignedOut.text()), "{said:?}");
        until("nobody signed in", 3, || f.kept().is_none());
        assert!(!b.account().signed_in());
        assert_eq!((f.asked("messages").len(), f.asked("refresh").len()), (2, 1));
    }

    #[test]
    fn nobody_says_an_account_is_deleted_or_not_before_that_is_known() {
        let start = || {
            let f = Fake::new();
            let b = f.ready();
            open(&b, Kind::Prep);
            let me = b.me().unwrap();
            (f, b, me)
        };
        let delete = |b: &Backend, me: &Me| {
            let unsure = std::cell::Cell::new(0);
            (b.delete_or_ask(me, "me@example.com", &|| unsure.set(unsure.get() + 1)), unsure.get())
        };
        // It is done, and the answer got lost.
        let (f, b, me) = start();
        f.plan("delete", &[Plan::Lose]);
        assert_eq!(delete(&b, &me), (Ok(()), 1));
        assert!(!f.file().exists() && f.kept().is_none() && !b.unsure());
        // It isn't.
        for plan in [Plan::Drop, Plan::Say(500, "internal", None), Plan::Say(504, "timeout", None)] {
            let (f, b, me) = start();
            f.plan("delete", &[plan]);
            let (r, said) = delete(&b, &me);
            assert!(matches!(r, Err(Trouble::NoConnection | Trouble::Unavailable)) && said == 1, "{r:?}");
            assert!(f.file().exists() && b.account().signed_in() && !b.unsure());
        }
        // Nobody can say so yet: later it turns out either way.
        for done in [true, false] {
            let (f, b, me) = start();
            f.plan("delete", &[if done { Plan::Lose } else { Plan::Drop }]);
            f.always("me", Plan::Say(503, "unavailable", None));
            assert_eq!(delete(&b, &me), (Err(Trouble::Unsure), 1));
            assert!(f.file().exists() && b.unsure());
            assert_eq!(b.me(), Err(Trouble::Unsure));
            f.always("me", Plan::Pass);
            assert_eq!(b.me().err(), done.then_some(Trouble::Deleted));
            assert!(f.file().exists() != done && b.account().signed_in() != done && !b.unsure());
        }
        // The answer to the renewal got lost: that says nothing about the account.
        let (f, b, me) = start();
        f.plan("delete", &[Plan::Drop]);
        f.always("me", Plan::Say(401, "signed_out", None));
        f.always("refresh", Plan::Lose);
        // The stand-in takes the second one for a stolen one.
        f.plan("refresh", &[Plan::Drop, Plan::Drop]);
        assert_eq!(delete(&b, &me), (Err(Trouble::Unsure), 1));
        assert!(f.file().exists() && b.unsure());
    }

    /// Another session takes another interview: only if they say so, and once.
    #[test]
    fn a_session_that_is_over_is_only_followed_by_another_if_they_want_it() {
        use super::super::coach::Offer;
        std::thread::scope(|s| {
            for (status, code) in [(409, "conflict"), (404, "not_found")] {
                s.spawn(move || {
                    let f = Fake::new();
                    let b = f.ready();
                    let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1), (6.0, Q2), (11.0, Q3)]);
                    see(&iv, "the first answer", 5, answered);
                    f.always("messages", Plan::Say(status, code, None));
                    let l = see(&iv, "the offer", 12, |l| l.coach.offer == Offer::Open);
                    assert_eq!(l.coach.ai, Ai::Stopped(Trouble::Conflict.text().into()));
                    see(&iv, "the third question", 12, |l| l.lines.len() == 3);
                    std::thread::sleep(Duration::from_secs(3));
                    assert_eq!((messages(&f), f.asked("open").len(), f.left()), (2, 1, 4), "{status}: nothing goes to one that is over");
                    f.always("messages", Plan::Pass);
                    f.plan("open", &[Plan::Late(Duration::from_millis(500))]);
                    for _ in 0..5 {
                        iv.go_on();
                    }
                    see(&iv, "the answer after all", 10, |l| l.coach.ai == Ai::Ready && l.coach.offer == Offer::No && messages(&f) == 3 && !l.coach.thinking);
                    iv.go_on();
                    std::thread::sleep(Duration::from_secs(1));
                    assert_eq!((ids(&f.asked("open")).len(), f.asked("open").len(), f.left()), (2, 2, 3), "{status}: one more, and only one");
                    end(iv);
                });
            }
            s.spawn(|| {
                let f = Fake::new();
                let b = f.ready();
                f.always("messages", Plan::Say(409, "conflict", None));
                let iv = listen(&f, setup(&f, &b, Kind::Interview), true, &[(0.3, Q1)]);
                see(&iv, "the offer", 8, |l| l.coach.offer == Offer::Open);
                // What passes keeps the offer, and the id.
                f.always("open", Plan::Say(503, "unavailable", None));
                iv.go_on();
                see(&iv, "that it is away", 10, |l| l.coach.offer == Offer::Open && l.coach.ai == Ai::Stopped(Trouble::Unavailable.text().into()));
                assert_eq!(ids(&f.asked("open")).len(), 2);
                // None is left.
                f.always("open", Plan::Say(402, "no_interviews_left", None));
                iv.go_on();
                let l = see(&iv, "that there is none", 10, |l| l.coach.offer == Offer::No);
                assert_eq!(l.coach.ai, Ai::Stopped(Trouble::NoneLeft.text().into()));
                assert_eq!(ids(&f.asked("open")).len(), 2);
                goes_on(&l, 1);
                end(iv);
            });
            s.spawn(|| {
                // A practice takes no interview, and isn't offered another.
                let f = Fake::new();
                let b = f.ready();
                f.always("messages", Plan::Say(409, "conflict", None));
                let iv = listen(&f, setup(&f, &b, Kind::Practice), true, &[(0.3, Q1)]);
                let l = see(&iv, "the trouble", 8, |l| matches!(l.coach.ai, Ai::Stopped(_)));
                assert_eq!(l.coach.offer, Offer::No);
                end(iv);
            });
        });
    }
}
