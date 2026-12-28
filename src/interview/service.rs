//! Claude by way of the service, for a build that has one: sessions, questions,
//! their end, and what is said when something is in the way.
//!
//! **Not built yet**: what is here says what it will do, and every function
//! answers [`Trouble::Unbuilt`], which goes once all of it is there. The other
//! side is the service's contract ("HTTP" and "扣場規則"); `fake` stands in for it.
//!
//! **Which build it is.** `OPENWHY_API` at compile time is the service's address:
//! `https://…`, or `http://127.0.0.1:<port>` for a test build. Without it the App
//! asks Claude itself with the person's own key, and nothing of this is ever used
//! or shown. Another address isn't taken for "none": `build.rs` stops there. Only
//! [`Service::built`] looks at the constant, and everything else goes by whether
//! there is a [`Backend`], so that one test program has both.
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
//!   ones of a token or more. Early calls do.
//! - The month's limit in dollars doesn't count and nothing is written into the
//!   book: it isn't the person's money. Only the model is taken from there. `Shown`
//!   has no costs.
//!
//! **A session** ([`Backend::seat`])
//! - Its id is a new random UUID in lower case. It is in `file` before it goes out,
//!   with its kind and when it was made, and nothing else: no words, no
//!   credentials, no address.
//! - After a 503, no answer for 10 seconds, or a broken connection the same id
//!   goes again: three times at most, within a second or two of each other, and
//!   then once more whenever there is a question. Never another id, which might
//!   take one more interview.
//! - An App that is opened again after it crashed goes on with the session of that
//!   kind that is in the file, if it is less than 4 hours old. If the service
//!   says 409 to it, there is a new id, once. One that is in use is nobody else's.
//! - An interview opens it as it begins, before the first question, and over the
//!   same connection as the questions, which stays open: no handshake for
//!   a question.
//! - The end is always sent: when an interview or a practice is over, whatever
//!   ended it, without anybody waiting for it. If it doesn't get there, it stays in
//!   the file as owed, and [`Backend::catch_up`] sends it: when the App opens and
//!   before each new session. Owed ones are never gone on with. A 404 is as good
//!   as an end. Then it is out of the file.
//! - What is `Prep` shares one session, one after the other or at once, as there
//!   are only ten a day: until it is 3.5 hours old or the service says 409 (then
//!   there is a new one, and the question goes again, once). It ends when the App
//!   quits ([`Backend::close`], 3 seconds at most).
//!
//! **A question** ([`Seat::send`])
//! - The events are read exactly as Claude's own. Dropping the call hangs up at once:
//!   when it stops, or another question takes its place.
//! - One that failed goes once more at most, as with Claude directly, and in the
//!   same session. After "too fast" nothing goes until the seconds are over that
//!   the service said.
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
//! This session is over, or too many are open at once. Text and cards go on.
//! 這一場已經結束，或同時開了太多場；逐字稿和經歷卡照常。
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
//! - In this order: [`Trouble::SignedOut`] for 401; `NoneLeft` 402; `DailyLimit`,
//!   `SpendLimit` and `TooFast` for the three kinds of 429; `Conflict` 409;
//!   `TooLarge` 413; `AiFailed` 502 and an error in the stream; `Unavailable` 503;
//!   `NoConnection` for every error of the network, no answer in time and one that
//!   breaks off; `Other` for the rest; and `Late`, `Cancelled`, `Refused`, `Keychain`
//!   (`account`), `Running` and `NotYours` (below).
//! - For good, in an interview (`Stopped`): the first four and `Conflict`. The rest is
//!   `Failed`: the next question is asked.
//!
//! **Deleting the account** ([`Backend::delete`]) takes the account's own address,
//! typed by the person; blanks around it and capitals don't matter. What goes is
//! the address as the account has it. Another one is `NotYours`, and while an
//! interview or a practice is on it is `Running`: neither asks the service. Then the
//! store is empty and `file` is gone. If the service couldn't do it, the person is
//! still signed in. Cards, saved interviews and all else on this Mac stay.

#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use anyhow::{Result, bail};
use serde_json::Value;

use super::account::{Account, Me};
use super::claude::Call;
use super::coach::Setup;
use super::{Source, budget};

/// Where the service is, without a slash at the end.
#[derive(Clone, Debug, PartialEq)]
pub struct Service(String);

impl Service {
    /// The one that this program was built for.
    pub fn built() -> Option<Service> {
        None
    }

    /// What `OPENWHY_API` means.
    pub fn of(_built: Option<&str>) -> Result<Option<Service>> {
        bail!("not built yet")
    }

    pub fn at(url: &str) -> Result<Service> {
        Ok(Service(url.into()))
    }

    pub fn url(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Interview,
    Practice,
    Prep,
}

impl Kind {
    /// Of an interview with this sound. Not built yet: always `Prep`.
    pub fn of(_: &Source) -> Kind {
        Kind::Prep
    }
}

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
    /// Until all of this is there.
    Unbuilt,
}

const UNBUILT: &str = "The service isn't built yet";

impl Trouble {
    /// In plain words: a key for `i18n`.
    pub fn text(&self) -> &'static str {
        UNBUILT
    }
}

/// The service, for the account of this Mac. A clone is the same one.
#[derive(Clone, Debug)]
pub struct Backend {
    account: Account,
    file: PathBuf,
}

impl Backend {
    /// `file`: where it remembers sessions that aren't over.
    pub fn new(account: Account, file: PathBuf) -> Backend {
        Backend { account, file }
    }

    /// The App's own, if it was built for a service: with the keychain, and a
    /// file beside the settings.
    pub fn real() -> Option<Backend> {
        None
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    /// An open session of this kind; may take a while. `stop` gives it up.
    pub fn seat(&self, _kind: Kind, _stop: &AtomicBool) -> Result<Seat, Trouble> {
        Err(Trouble::Unbuilt)
    }

    /// An interview or a practice is on.
    pub fn running(&self) -> bool {
        false
    }

    /// Sends the ends that are owed. Returns how many still are.
    pub fn catch_up(&self) -> usize {
        usize::MAX
    }

    /// The App quits.
    pub fn close(&self) {}

    pub fn delete(&self, _me: &Me, _typed: &str) -> Result<(), Trouble> {
        Err(Trouble::Unbuilt)
    }
}

/// A place in an open session. Dropping it ends an interview or a practice,
/// without waiting for that.
#[derive(Debug)]
pub struct Seat {
    id: String,
    kind: Kind,
}

impl Seat {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Dropping the call hangs up. An error here is one from before it went.
    pub fn send(&self, _body: &Value) -> Result<Call, Trouble> {
        Err(Trouble::Unbuilt)
    }

    /// Ends it, and waits for that.
    pub fn end(self) -> Result<(), Trouble> {
        Err(Trouble::Unbuilt)
    }
}

impl Setup {
    /// For whatever the App asks Claude.
    pub fn of(_kind: Kind) -> Setup {
        Setup::real()
    }

    pub fn through(backend: &Backend, kind: Kind) -> Setup {
        let book = if cfg!(test) { std::env::temp_dir().join("openiv-claude-test.json") } else { budget::Book::path() };
        Setup { url: String::new(), book, key: Box::new(|| bail!(UNBUILT)), service: Some((backend.clone(), kind)) }
    }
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
    use super::super::fake::{Asked, Fake, Plan, breaks_off, events, is_uuid};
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

    #[test]
    fn a_build_has_a_service_or_none_and_nothing_in_between() {
        assert_eq!(Service::of(None).unwrap(), None);
        for (url, is) in [("https://api.example.com", "https://api.example.com"), ("https://api.example.com/", "https://api.example.com"), ("http://127.0.0.1:8787", "http://127.0.0.1:8787")] {
            assert_eq!(Service::of(Some(url)).unwrap().unwrap().url(), is);
        }
        for bad in ["", "api.example.com", "http://api.example.com", "http://127.0.0.1.example.com:80", "http://127.0.0.1", "http://localhost:8787", "http://127.0.0.1:80@example.com", "ftp://example.com", "https://"] {
            assert!(Service::of(Some(bad)).is_err() && Service::at(bad).is_err(), "{bad}");
        }
        // These tests are of the build without one.
        assert!(Service::built().is_none() && Backend::real().is_none());
        assert!(Setup::of(Kind::Interview).service.is_none());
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
        assert!(f.asked("end").iter().any(|a| a.id == last) && !f.files().contains(&last));
        // Quitting waits for nobody for long.
        let last = open(&b, Kind::Prep).id().to_string();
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
        let mut files = vec![target.join("release/openiv"), target.join("release/openiv-transcriber")];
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
}
