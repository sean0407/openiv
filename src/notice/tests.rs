//! What `notice` promises, but for the screen (`app/interview/notice_view.rs`), an
//! interview that runs (`interview/mod.rs`), pages and files (`interview/import.rs`),
//! questions in a batch (`interview/batch.rs`) and the move (`moving/tests.rs`).

use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::texts::{MADE_UP, REAL};
use super::*;
use crate::interview::account::{Account, Secret, Store};
use crate::interview::budget::Book;
use crate::interview::cards::Card;
use crate::interview::claude::{Call, Client, Out, Trouble as InACall};
use crate::interview::coach::Setup;
use crate::interview::fake::{Fake, Plan};
use crate::interview::import::State;
use crate::interview::once::Running;
use crate::interview::service::{self, Backend, Kind, Service, Trouble};
use crate::interview::{Lang, Line, Who, practice, review, vet};

const UNAGREED: Trouble = Trouble::Notice(Stop::Unagreed);

/// The next ones: a letter of the terms is another.
const NEWER: Texts = Texts { terms: Text { zh: "另一份假條款。", ..MADE_UP.terms }, ..MADE_UP };

struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("openwhy-notice-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Folder(d)
    }

    fn file(&self) -> PathBuf {
        self.0.join("agreement.json")
    }

    /// The App opens, with these texts.
    fn opens(&self, texts: Texts) -> Notice {
        Notice::new(&self.file(), texts)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn clock() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

// ---- The texts

#[test]
fn a_version_is_what_the_text_says_letter_by_letter() {
    // Pinned: else an update of the App would ask again without a new text.
    assert_eq!(Text { zh: "甲", en: "a" }.version(), "IcwQsq5tg1-MNASZBwPjVOJ3sZ-iLqHuSBvGRylDxqU");
    assert_eq!(MADE_UP.privacy.version(), "1vwo-c6zaLhB_l8pYffqoBJs9QhTlyXI0pOFlrkcew0");
    let is = |zh, en| Text { zh, en }.version();
    let all = [is("甲乙", "ab"), is("甲乙。", "ab"), is("甲乙", "ab."), is("甲乙 ", "ab"), is("甲乙", "Ab"), is("甲乙a", "b"), is("甲", "乙ab"), is("ab", "甲乙"), is("甲乙ab", "")];
    for (i, v) in all.iter().enumerate() {
        assert!(v.len() == 43 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)), "{v}");
        assert!(!all[i + 1..].contains(v), "the {i}th is the same as another");
    }
}

#[test]
fn a_text_with_a_gap_in_either_language_isnt_finished() {
    assert!(Text { zh: "甲", en: "a" }.finished() && MADE_UP.privacy.finished() && MADE_UP.terms.finished());
    for (zh, en) in [("【待填】", "a"), ("甲", "【待填】"), ("聯絡方式：【待填：信箱】。", "a"), ("甲", "Write to 待填."), ("", "a"), ("甲", ""), (" \n\t", "a"), ("甲", "\u{3000}\n")] {
        assert!(!Text { zh, en }.finished(), "{zh:?}, {en:?}");
    }
    // Until a lawyer's are here. Then this goes, and nothing else.
    assert!(!REAL.privacy.finished() && !REAL.terms.finished());
}

#[test]
fn the_made_up_texts_say_so_and_are_long_enough() {
    assert_eq!(texts(), MADE_UP, "in a test");
    for (t, says) in [(MADE_UP.privacy.zh, "假告知"), (MADE_UP.privacy.en, "made-up"), (MADE_UP.terms.zh, "假條款"), (MADE_UP.terms.en, "made-up")] {
        assert!(t.split("\n\n").count() > 10 && t.split("\n\n").all(|p| p.contains("假") || p.to_lowercase().contains("made-up")), "{says}: {t}");
    }
}

#[test]
fn what_nothing_goes_for_is_said_in_both_languages() {
    let head = include_str!("../notice.rs").split("#![allow").next().unwrap();
    let block = head.split("//! ```text\n").nth(1).unwrap().split("//! ```").next().unwrap();
    let lines: Vec<&str> = block.lines().map(|l| l.trim_start_matches("//!").trim()).collect();
    assert_eq!(lines.len(), 12);
    for words in lines.chunks(2) {
        assert_eq!(crate::i18n::translate(true, words[0]), words[1]);
    }
    assert_eq!((Trouble::Unmarked.text(), LEFT_BEHIND, Trouble::TooOld.text(), Trouble::TooOld.elsewhere()), (lines[6], lines[8], lines[10], lines[10]));
    assert!(Trouble::says(Trouble::TooOld.text()), "it says all there is to say");
    // While there is no button, it says when there will be one. The rest is as it was.
    assert_eq!(while_it_runs(Stop::Unagreed.text()), lines[4]);
    for other in [Stop::Unfinished.text(), Trouble::NoneLeft.text(), "HTTP 500", ""] {
        assert_eq!(while_it_runs(other), other);
    }
    for (stop, words) in [Stop::Unagreed, Stop::Unfinished].into_iter().zip(lines.chunks(2)) {
        assert_eq!((stop.text(), crate::i18n::translate(true, stop.text())), (words[0], words[1]));
        // Those from the service say all there is to say, and none is worth another try.
        assert!(Trouble::says(Trouble::Notice(stop).text()));
        assert_eq!(Trouble::Notice(stop).elsewhere(), words[0]);
    }
}

// ---- What is kept

#[test]
fn nothing_counts_but_both() {
    let f = Folder::new();
    let n = f.opens(MADE_UP);
    assert_eq!((n.now(), n.at_the_door(), n.agreement()), (Now::Ask { again: false }, Now::Ask { again: false }, None));
    for ticked in [[false, false], [true, false], [false, true]] {
        assert!(n.agree(ticked, false).is_err(), "{ticked:?}");
        assert!(n.now() == Now::Ask { again: false } && !f.file().exists(), "{ticked:?}");
    }
    let before = clock();
    n.agree([true, true], false).unwrap();
    assert_eq!((n.now(), n.at_the_door()), (Now::Agreed, Now::Agreed));
    let kept = n.agreement().unwrap();
    assert_eq!((&kept.privacy, &kept.terms, kept.used), (&MADE_UP.privacy.version(), &MADE_UP.terms.version(), false));
    assert!((before..=clock()).contains(&kept.at), "{}", kept.at);
    // And in the file, for this user only, and nothing else in there.
    let there: Value = serde_json::from_slice(&std::fs::read(f.file()).unwrap()).unwrap();
    assert_eq!(there, json!({"privacy": kept.privacy, "terms": kept.terms, "at": kept.at, "used": false}));
    assert_eq!(std::fs::metadata(f.file()).unwrap().permissions().mode() & 0o777, 0o600);
    // The App opens again.
    let n = f.opens(MADE_UP);
    assert_eq!((n.now(), n.agreement()), (Now::Agreed, Some(kept)));
}

#[test]
fn a_new_version_of_either_asks_again() {
    let f = Folder::new();
    f.opens(MADE_UP).agree([true, true], false).unwrap();
    let privacy = Texts { privacy: Text { en: "Another made-up notice.", ..MADE_UP.privacy }, ..MADE_UP };
    // The one in the place of the other isn't what they agreed to either.
    let swapped = Texts { privacy: MADE_UP.terms, terms: MADE_UP.privacy };
    for newer in [NEWER, privacy, swapped] {
        let n = f.opens(newer);
        assert_eq!((n.now(), n.at_the_door(), n.agreement()), (Now::Ask { again: true }, Now::Ask { again: true }, None));
    }
    assert_eq!(f.opens(MADE_UP).now(), Now::Agreed, "looking changes nothing");
    f.opens(NEWER).agree([true, true], false).unwrap();
    assert_eq!((f.opens(NEWER).now(), f.opens(MADE_UP).now()), (Now::Agreed, Now::Ask { again: true }));
}

#[test]
fn a_damaged_file_asks_again_and_can_be_replaced() {
    let f = Folder::new();
    f.opens(MADE_UP).agree([true, true], false).unwrap();
    let good = std::fs::read(f.file()).unwrap();
    let v: Value = serde_json::from_slice(&good).unwrap();
    let mut bad = vec![vec![], b"{".to_vec(), good[..good.len() / 2].to_vec(), vec![0; good.len()], b"null".to_vec(), b"true".to_vec(), b"[]".to_vec(), b"{}".to_vec(), vec![0xff, 0xfe, 0x00]];
    for k in ["privacy", "terms", "at", "used"] {
        let mut less = v.clone();
        less.as_object_mut().unwrap().remove(k);
        bad.push(less.to_string().into_bytes());
        for other in [Value::Null, json!([]), json!("")] {
            let mut wrong = v.clone();
            wrong[k] = other;
            bad.push(wrong.to_string().into_bytes());
        }
    }
    for b in bad {
        std::fs::write(f.file(), &b).unwrap();
        let (n, what) = (f.opens(MADE_UP), String::from_utf8_lossy(&b).into_owned());
        assert!(matches!(n.now(), Now::Ask { .. }) && matches!(n.at_the_door(), Now::Ask { .. }) && n.agreement().is_none(), "{what}");
        assert_eq!(std::fs::read(f.file()).unwrap(), b, "not touched before they agree");
        n.agree([true, true], false).unwrap();
        assert_eq!((n.now(), f.opens(MADE_UP).now()), (Now::Agreed, Now::Agreed), "{what}");
    }
}

#[test]
fn what_cant_be_kept_isnt_agreed_to() {
    let f = Folder::new();
    // A file where the folder would be.
    std::fs::write(f.0.join("no-folder"), "x").unwrap();
    let n = Notice::new(&f.0.join("no-folder/agreement.json"), MADE_UP);
    for _ in 0..2 {
        assert!(n.agree([true, true], false).is_err());
        assert_eq!((n.now(), n.at_the_door(), n.agreement()), (Now::Ask { again: false }, Now::Ask { again: false }, None));
    }
}

#[test]
fn what_was_agreed_to_counts_until_the_app_quits() {
    for how in ["gone", "damaged", "another"] {
        let f = Folder::new();
        f.opens(MADE_UP).agree([true, true], false).unwrap();
        let n = f.opens(MADE_UP);
        assert_eq!(n.now(), Now::Agreed);
        match how {
            "gone" => std::fs::remove_file(f.file()).unwrap(),
            "damaged" => std::fs::write(f.file(), "{").unwrap(),
            // An App with newer texts, beside this one.
            _ => f.opens(NEWER).agree([true, true], false).unwrap(),
        }
        assert_eq!(n.now(), Now::Agreed, "{how}: an interview may be running");
        assert!(matches!(f.opens(MADE_UP).now(), Now::Ask { .. }), "{how}: and then it asks");
    }
}

#[test]
fn unfinished_texts_ask_nobody_and_take_no_agreement() {
    let half = Texts { terms: REAL.terms, ..MADE_UP };
    for texts in [REAL, half, Texts { privacy: REAL.privacy, ..MADE_UP }] {
        let f = Folder::new();
        let n = f.opens(texts);
        assert_eq!((n.now(), n.at_the_door()), (Now::Unfinished, Now::Unfinished));
        assert!(n.agree([true, true], false).is_err() && !f.file().exists());
        // Not even if a file says that they did.
        let forged = Agreement { privacy: texts.privacy.version(), terms: texts.terms.version(), at: clock(), used: false };
        std::fs::write(f.file(), serde_json::to_vec(&forged).unwrap()).unwrap();
        let n = f.opens(texts);
        assert_eq!((n.now(), n.at_the_door(), n.agreement()), (Now::Unfinished, Now::Unfinished, None));
    }
}

#[test]
fn one_agreement_is_good_for_one_sign_in() {
    let f = Folder::new();
    let n = f.opens(MADE_UP);
    n.agree([true, true], false).unwrap();
    n.use_up().unwrap();
    let again = f.opens(MADE_UP);
    for n in [&n, &again] {
        assert_eq!((n.now(), n.at_the_door()), (Now::Agreed, Now::Ask { again: false }), "who is signed in goes on, and no text has changed");
        assert!(n.agreement().unwrap().used);
    }
    again.agree([true, true], false).unwrap();
    assert_eq!((again.at_the_door(), again.agreement().unwrap().used, f.opens(MADE_UP).at_the_door()), (Now::Agreed, false, Now::Agreed));
    // With nothing agreed to there is nothing to use up.
    let f = Folder::new();
    f.opens(MADE_UP).use_up().unwrap();
    assert!(!f.file().exists() && f.opens(MADE_UP).now() == Now::Ask { again: false });
}

#[test]
fn agreeing_while_signed_in_is_used_at_once() {
    let f = Folder::new();
    let n = f.opens(MADE_UP);
    assert!(n.agree([true, false], true).is_err() && !f.file().exists());
    n.agree([true, true], true).unwrap();
    for n in [&n, &f.opens(MADE_UP)] {
        assert_eq!((n.now(), n.at_the_door()), (Now::Agreed, Now::Ask { again: false }));
        assert!(n.agreement().unwrap().used);
    }
    let there: Value = serde_json::from_slice(&std::fs::read(f.file()).unwrap()).unwrap();
    assert_eq!(there["used"], json!(true));
    // Only other texts are other texts, used or not.
    assert_eq!(f.opens(NEWER).at_the_door(), Now::Ask { again: true });
    n.agree([true, true], false).unwrap();
    assert_eq!(f.opens(NEWER).at_the_door(), Now::Ask { again: true });
}

#[test]
fn it_says_so_if_an_unused_one_is_still_there() {
    let f = Folder::new();
    let n = f.opens(MADE_UP);
    n.agree([true, true], false).unwrap();
    in_the_way(&f.file());
    for _ in 0..2 {
        assert!(n.use_up().is_err() && n.left_behind());
        assert!(matches!(n.at_the_door(), Now::Ask { .. }), "and this process doesn't use it again");
    }
    // It tries again, though it is used here.
    std::fs::remove_dir_all(f.file()).unwrap();
    assert!(n.use_up().is_ok() && !n.left_behind());
    assert_ne!(f.opens(MADE_UP).at_the_door(), Now::Agreed);
    // Or somebody agrees.
    n.agree([true, true], false).unwrap();
    in_the_way(&f.file());
    assert!(n.use_up().is_err() && n.left_behind());
    std::fs::remove_dir_all(f.file()).unwrap();
    n.agree([true, true], false).unwrap();
    assert!(!n.left_behind() && n.at_the_door() == Now::Agreed);
}

/// They were asked, and what is kept is used from then on: signing out has nothing to write.
#[test]
fn who_signs_out_has_used_theirs_already() {
    for newer in [false, true] {
        let a = for_tests::alone();
        let f = Fake::new();
        a.agree();
        let b = f.ready();
        if newer {
            a.opens_with(NEWER);
            a.agree_signed_in();
        }
        let kept = std::fs::read(file()).unwrap();
        assert!(real().agreement().unwrap().used, "newer: {newer}");
        // Whatever is wrong with the disk by now: nothing is written.
        std::fs::remove_file(file()).unwrap();
        b.sign_out().unwrap();
        assert!(!file().exists() && !real().left_behind());
        std::fs::write(file(), kept).unwrap();
        a.opens_with(if newer { NEWER } else { MADE_UP });
        assert_eq!((now(), may_sign_in()), (Now::Agreed, Err(Stop::Unagreed)));
    }
}

/// One that isn't used came some other way, and stays there.
#[test]
fn both_ways_out_go_on_and_it_is_said_what_stays() {
    for delete in [false, true] {
        let a = for_tests::alone();
        let f = Fake::new();
        a.agree();
        let b = f.ready();
        let me = b.me().unwrap();
        a.agree();
        in_the_way(&file());
        let r = if delete { b.delete(&me, "me@example.com") } else { b.sign_out() };
        let said = real().left_behind();
        std::fs::remove_dir_all(file()).unwrap();
        assert_eq!((r, said, f.kept(), may_sign_in()), (Ok(()), true, None, Err(Stop::Unagreed)));
    }
}

/// Now the file can be neither written nor removed.
fn in_the_way(file: &Path) {
    std::fs::remove_file(file).unwrap();
    std::fs::create_dir_all(file.join("something")).unwrap();
}

// ---- The gate

const ID: &str = "0b0e7a52-6f0a-4c39-9a51-2f6d1f0a7c11";

fn ways_out() -> Vec<(&'static str, String)> {
    vec![("GET", "/v1/me".into()), ("DELETE", "/v1/me".into()), ("POST", "/v1/auth/logout".into()), ("POST", "/v1/auth/refresh".into()), ("POST", format!("/v1/interviews/{ID}/end"))]
}

fn others() -> Vec<(&'static str, String)> {
    let mut all: Vec<(&str, String)> = [
        ("POST", "/v1/auth/token"), ("GET", "/v1/auth/start"), ("POST", "/v1/me"), ("PUT", "/v1/me"), ("get", "/v1/me"), ("GET", "/v1/me/"), ("GET", "/v1/me?a=b"), ("GET", "v1/me"), ("GET", "/v2/me"), ("GET", "/v1/auth/logout"),
        ("GET", "https://evil.example/v1/me"), ("POST", "https://api.anthropic.com/v1/messages"), ("POST", "http://127.0.0.1:9/v1/messages"), ("GET", "https://example.com/job"), ("POST", ""), ("", ""),
        ("POST", "/v1/interviews//end"), ("POST", "/v1/interviews/end"), ("POST", "/v1/interviews/../me/end"), ("POST", "/v1/agreements"),
    ].map(|(m, p)| (m, p.to_string())).into();
    all.extend([("PUT", format!("/v1/interviews/{ID}")), ("POST", format!("/v1/interviews/{ID}/messages")), ("POST", format!("/v1/interviews/{ID}/end/messages")), ("POST", format!("/v1/interviews/{ID}/messages/end")), ("POST", format!("/v1/interviews/{ID}x/end")), ("PUT", format!("/v1/interviews/{ID}/end"))]);
    all
}

#[test]
fn only_five_requests_are_a_way_out() {
    for (m, p) in ways_out() {
        assert!(way_out(m, &p), "{m} {p}");
    }
    for (m, p) in others() {
        assert!(!way_out(m, &p), "{m} {p}");
    }
}

#[test]
fn the_gate_is_shut_until_they_agree_and_nobody_leaves_by_accident() {
    let a = for_tests::alone();
    let all = || ways_out().into_iter().chain(others());
    for (texts, stop) in [(MADE_UP, Stop::Unagreed), (REAL, Stop::Unfinished)] {
        a.opens_with(texts);
        let shut = |when: &str| {
            for (m, p) in all() {
                assert_eq!(may_go(m, &p), Err(stop), "{when}: {m} {p}");
            }
            assert_eq!(may_sign_in(), Err(stop), "{when}");
        };
        shut("at first");
        let said = leaving(|| {
            // Two inside of one another are still one.
            leaving(|| {});
            for (m, p) in ways_out() {
                assert_eq!(may_go(m, &p), Ok(()), "{m} {p}");
            }
            for (m, p) in others() {
                assert_eq!(may_go(m, &p), Err(stop), "{m} {p}");
            }
            assert_eq!(may_sign_in(), Err(stop));
            // On this thread, and no other.
            std::thread::scope(|s| s.spawn(|| shut("beside it")).join().unwrap());
            "what it does"
        });
        assert_eq!(said, "what it does");
        shut("after it");
        let _ = std::panic::catch_unwind(|| leaving(|| std::panic::resume_unwind(Box::new(()))));
        shut("after it broke off");
    }
    a.opens_with(MADE_UP);
    a.agree();
    for (m, p) in all() {
        assert_eq!(may_go(m, &p), Ok(()), "{m} {p}");
    }
    assert_eq!(may_sign_in(), Ok(()));
    real().use_up().unwrap();
    assert_eq!((may_go("POST", "/v1/auth/token"), may_sign_in()), (Ok(()), Err(Stop::Unagreed)));
    a.opens_with(NEWER);
    assert_eq!(may_go("GET", "/v1/me"), Err(Stop::Unagreed));
}

// ---- Every way there is to the service and to Claude

const SOON: Duration = Duration::from_secs(5);

fn until(what: &str, mut is: impl FnMut() -> bool) {
    let t = Instant::now();
    while !is() {
        assert!(t.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn cards() -> Vec<Card> {
    vec![Card { title: "虛構的專案".into(), keywords: "幻覺".into(), points: "準確率 92%".into(), ..Card::default() }]
}

fn lines() -> Vec<Line> {
    vec![Line { who: Who::Them, text: "你怎麼處理幻覺？".into(), start: 0.0, end: 2.0 }, Line { who: Who::Me, text: "我先整理資料，準確率 92%。".into(), start: 2.0, end: 9.0 }]
}

/// How it ended.
fn over<T: Clone + Default + Send + 'static>(r: Running<T>) -> State {
    until("its end", || !matches!(r.now().1, State::Working));
    r.now().1
}

fn body() -> Value {
    json!({"model": "claude-haiku-5-5", "max_tokens": 16, "stream": true, "messages": [{"role": "user", "content": "虛構"}]})
}

fn first(mut c: Call) -> Option<InACall> {
    let mut said = None;
    until("an answer", || {
        said = c.poll().into_iter().find(|o| matches!(o, Out::Done(_) | Out::Failed(_)));
        said.is_some()
    });
    assert!(!matches!(said, Some(Out::Failed(_))) || !c.reached, "it costs nothing");
    if let Some(Out::Failed(t)) = said { Some(t) } else { None }
}

/// All that asks by one's own key or through the service, but for an interview; and
/// whether it says why nothing went.
fn askers() -> Vec<(&'static str, fn(Setup) -> State)> {
    vec![
        ("review", |s| over(review::start(s, &lines(), cards(), "虛構的職缺", Arc::new(|| {})))),
        ("vet", |s| over(vet::start(s, &cards(), "虛構的履歷：排班三年", "虛構的職缺", &vet::Vet::default(), Arc::new(|| {})))),
        ("questions", |s| over(practice::questions(s, &cards(), "虛構的職缺", Lang::Chinese, Arc::new(|| {})))),
        ("questions for a practice", |s| over(practice::questions(s.for_a_practice(), &cards(), "虛構的職缺", Lang::Chinese, Arc::new(|| {})))),
    ]
}

/// Somebody who is signed in, and hasn't agreed to the texts that the App has now.
/// How much the service was asked before that.
fn asks_again(a: &for_tests::Alone, f: &Fake) -> (Backend, usize) {
    a.agree();
    let b = f.ready();
    a.opens_with(NEWER);
    (b, f.all().len())
}

fn quiet(f: &Fake, before: usize, who: &str) {
    std::thread::sleep(Duration::from_millis(300));
    let more: Vec<_> = f.all().iter().skip(before).map(|a| a.what).collect();
    assert!(more.is_empty(), "{who} sent {more:?}");
}

#[test]
fn nobody_asks_through_the_service_before_that() {
    let a = for_tests::alone();
    let f = Fake::new();
    let (b, before) = asks_again(&a, &f);
    for (who, ask) in askers() {
        assert_eq!(ask(Setup::through(&b, Kind::Prep)), State::Failed(Stop::Unagreed.text().into()), "{who}");
        quiet(&f, before, who);
    }
    for kind in [Kind::Interview, Kind::Practice, Kind::Prep] {
        let t = Instant::now();
        assert_eq!(b.seat(kind, &AtomicBool::new(false)).unwrap_err(), UNAGREED);
        assert!(t.elapsed() < Duration::from_millis(500), "it isn't tried three times");
    }
    assert!(!b.running());
    service::warm(&Setup::through(&b, Kind::Interview), &cards(), "虛構的職缺");
    quiet(&f, before, "a session, or warming the cache");
    // They agree, and all of these are real ways.
    a.agree();
    for (who, ask) in askers() {
        let n = f.asked("messages").len();
        assert!(!matches!(ask(Setup::through(&b, Kind::Prep)), State::Failed(why) if why == Stop::Unagreed.text()), "{who}");
        assert!(f.asked("messages").len() > n, "{who}");
    }
}

#[test]
fn nothing_goes_in_the_background_before_that() {
    let a = for_tests::alone();
    let f = Fake::new();
    a.agree();
    let b = f.ready();
    // One end is owed, one interview was open when it crashed, and the sign-in has run out.
    f.always("end", Plan::Drop);
    assert!(b.seat(Kind::Practice, &AtomicBool::new(false)).unwrap().end().is_err());
    std::mem::forget(b.seat(Kind::Interview, &AtomicBool::new(false)).unwrap());
    f.always("end", Plan::Pass);
    f.later(Duration::from_secs(20 * 60));
    a.opens_with(NEWER);
    let (b, before, kept) = (f.backend(), f.all().len(), f.kept());
    assert_eq!(b.catch_up(), 1, "it stays owed");
    assert_eq!((b.me(), b.account().me(), b.account().access().err()), (Err(UNAGREED), Err(UNAGREED), Some(UNAGREED)));
    b.account().keep_fresh();
    b.close();
    quiet(&f, before, "the background");
    assert!(b.account().signed_in() && f.kept() == kept, "that signs nobody out");
    a.agree();
    assert!(b.me().is_ok() && b.catch_up() == 0 && !f.asked("end").is_empty());
}

#[test]
fn nobody_asks_claude_itself_before_that() {
    let a = for_tests::alone();
    let f = Fake::new();
    let folder = Folder::new();
    let direct = || {
        let book = folder.0.join("claude.json");
        Book::update(&book, |b| b.limit = 200.0).unwrap();
        Setup { url: format!("{}/v1/messages", f.url), book, key: Box::new(|| Ok(Some("sk-test".into()))), service: None }
    };
    let client = Client::new(&format!("{}/v1/messages", f.url), "sk-test".into(), SOON).unwrap();
    for (texts, stop) in [(MADE_UP, Stop::Unagreed), (REAL, Stop::Unfinished)] {
        a.opens_with(texts);
        for (who, ask) in askers() {
            assert_eq!(ask(direct()), State::Failed(stop.text().into()), "{who}");
            quiet(&f, 0, who);
        }
        assert!(matches!(first(client.send(&body())), Some(InACall::Never(why)) if why == stop.text()), "and not later either");
        quiet(&f, 0, "the client");
        assert_eq!(Book::load(&folder.0.join("claude.json")).unwrap().spent(), 0.0);
    }
    a.opens_with(MADE_UP);
    a.agree();
    assert!(first(client.send(&body())).is_none());
    for (who, ask) in askers() {
        let n = f.all().len();
        ask(direct());
        assert!(f.all().len() > n, "{who}");
    }
}

#[test]
fn a_question_with_a_seat_waits_too() {
    let a = for_tests::alone();
    let f = Fake::new();
    let (b, before) = asks_again(&a, &f);
    let client = Arc::new(Client::new(&f.url, String::new(), SOON).unwrap());
    let renewed = Arc::new(AtomicUsize::new(0));
    let again = renewed.clone();
    let renew = Box::new(move || {
        again.fetch_add(1, SeqCst);
        std::sync::mpsc::channel().1
    });
    let call = client.ask(&format!("/v1/interviews/{ID}/messages"), &Secret::new("made-up".into()), &body(), SOON, renew, Box::new(|_| {}));
    assert!(matches!(first(call), Some(InACall::Never(why)) if why == Stop::Unagreed.text()));
    assert!(renewed.load(SeqCst) == 0 && b.account().signed_in());
    quiet(&f, before, "a question by itself");
}

// ---- Signing in, and the ways out

#[test]
fn no_browser_opens_before_that_and_each_sign_in_needs_its_own() {
    let a = for_tests::alone();
    let f = Fake::new();
    let opened = AtomicUsize::new(0);
    let sign_in = |works: bool| {
        f.account().sign_in(&|url| {
            opened.fetch_add(1, SeqCst);
            anyhow::ensure!(works, "no browser");
            f.browse(url)
        }, SOON, &AtomicBool::new(false))
    };
    assert_eq!((sign_in(true), opened.load(SeqCst)), (Err(UNAGREED), 0));
    a.opens_with(REAL);
    assert_eq!((sign_in(true), opened.load(SeqCst)), (Err(Trouble::Notice(Stop::Unfinished)), 0));
    assert!(f.all().is_empty());
    a.opens_with(MADE_UP);
    a.agree();
    // One that came to nothing hasn't used it.
    assert_eq!(sign_in(false), Err(Trouble::Refused));
    assert!(!real().agreement().unwrap().used);
    f.plan("token", &[Plan::Say(400, "bad_request", None)]);
    assert_eq!(sign_in(true), Err(Trouble::Refused));
    assert_eq!(sign_in(true), Ok(()));
    assert!(real().agreement().unwrap().used && f.backend().me().is_ok());
    let n = opened.load(SeqCst);
    assert_eq!((sign_in(true), opened.load(SeqCst)), (Err(UNAGREED), n), "it may be somebody else");
    a.agree();
    assert_eq!(sign_in(true), Ok(()));
}

/// A new version, agreed to by who is signed in. Then the service signs them out.
#[test]
fn whoever_comes_after_somebody_who_was_signed_out_is_asked() {
    let a = for_tests::alone();
    let f = Fake::new();
    a.agree();
    let b = f.ready();
    a.opens_with(NEWER);
    a.agree_signed_in();
    assert!(b.me().is_ok(), "they go on");
    f.always("me", Plan::Say(401, "signed_out", None));
    f.always("refresh", Plan::Say(401, "signed_out", None));
    assert_eq!(b.me(), Err(Trouble::SignedOut));
    assert!(!b.account().signed_in());
    for opened_again in [false, true] {
        if opened_again {
            a.opens_with(NEWER);
        }
        let n = f.all().len();
        assert_eq!(at_the_browser(&f, f.store(), &AtomicBool::new(false)), (Err(UNAGREED), 0), "it may be somebody else");
        assert_eq!(f.all().len(), n);
    }
}

/// Signs in, and how often the browser opened.
fn at_the_browser(f: &Fake, store: Arc<dyn Store>, stop: &AtomicBool) -> (Result<(), Trouble>, usize) {
    let opened = AtomicUsize::new(0);
    let r = Account::new(Service::at(&f.url).unwrap(), store, f.now()).sign_in(&|url| {
        opened.fetch_add(1, SeqCst);
        f.browse(url)
    }, SOON, stop);
    (r, opened.load(SeqCst))
}

/// A store that looks, when the credentials come, at what an App that opened now would
/// find: it is what is there after a crash.
struct Crash {
    takes: bool,
    then: Mutex<Vec<(bool, Now)>>,
}

impl Store for Crash {
    fn exists(&self) -> bool {
        false
    }
    fn read(&self) -> Result<Option<String>> {
        Ok(None)
    }
    fn save(&self, _: &str) -> Result<()> {
        let n = Notice::new(&file(), MADE_UP);
        self.then.lock().unwrap().push((n.agreement().is_some_and(|a| a.used), n.at_the_door()));
        anyhow::ensure!(self.takes, "locked");
        Ok(())
    }
    fn remove(&self) -> Result<()> {
        Ok(())
    }
}

#[test]
fn it_is_used_on_disk_before_the_credentials_are_kept() {
    let a = for_tests::alone();
    let f = Fake::new();
    for takes in [true, false] {
        a.agree();
        let store = Arc::new(Crash { takes, then: Mutex::default() });
        let (r, _) = at_the_browser(&f, store.clone(), &AtomicBool::new(false));
        assert_eq!(r, if takes { Ok(()) } else { Err(Trouble::Keychain) });
        assert_eq!(*store.then.lock().unwrap(), [(true, Now::Ask { again: false })]);
        assert_eq!(may_sign_in(), Err(Stop::Unagreed), "there were credentials");
    }
    // A 200 may have been credentials.
    a.agree();
    f.plan("token", &[Plan::Say(200, "nonsense", None)]);
    assert_eq!(at_the_browser(&f, f.store(), &AtomicBool::new(false)).0, Err(Trouble::Other));
    assert!(real().agreement().unwrap().used && f.kept().is_none());
}

#[test]
fn if_it_cant_be_marked_nobody_is_signed_in() {
    let a = for_tests::alone();
    let f = Fake::new();
    a.agree();
    in_the_way(&file());
    let r = at_the_browser(&f, f.store(), &AtomicBool::new(false)).0;
    // The tests' folder is for others too.
    std::fs::remove_dir_all(file()).unwrap();
    assert_eq!((r, f.kept(), f.asked("token").len()), (Err(Trouble::Unmarked), None, 1));
}

#[test]
fn a_sign_in_without_credentials_doesnt_use_it() {
    let a = for_tests::alone();
    let f = Fake::new();
    a.agree();
    let busy = || Plan::Say(503, "unavailable", None);
    for (plans, stopped, says) in [
        (vec![Plan::Say(400, "bad_request", None)], false, Trouble::Refused),
        (vec![busy(), busy(), busy()], false, Trouble::Unavailable),
        (vec![], true, Trouble::Cancelled),
    ] {
        f.plan("token", &plans);
        assert_eq!(at_the_browser(&f, f.store(), &AtomicBool::new(stopped)).0, Err(says));
        assert!(!Notice::new(&file(), MADE_UP).agreement().unwrap().used && !real().agreement().unwrap().used);
    }
    f.always("token", Plan::Drop);
    assert_eq!(at_the_browser(&f, f.store(), &AtomicBool::new(false)).0, Err(Trouble::NoConnection));
    assert!(!real().agreement().unwrap().used && f.kept().is_none());
    f.always("token", Plan::Pass);
    assert_eq!(at_the_browser(&f, f.store(), &AtomicBool::new(false)).0, Ok(()));
}

#[test]
fn signing_out_always_tells_the_service() {
    for old in [false, true] {
        let a = for_tests::alone();
        let f = Fake::new();
        a.agree();
        let b = f.ready();
        std::mem::forget(b.seat(Kind::Interview, &AtomicBool::new(false)).unwrap());
        if old {
            f.later(Duration::from_secs(20 * 60));
        }
        // Agreed to and not used: by somebody who was signed in already.
        a.opens_with(NEWER);
        let n = f.all().len();
        assert_eq!(b.sign_out(), Ok(()));
        assert!(!b.account().signed_in() && f.asked("logout").len() == 1);
        let went: Vec<_> = f.all().iter().skip(n).map(|a| a.what).collect();
        assert!(went.iter().all(|w| ["end", "refresh", "logout"].contains(w)) && (old || went.contains(&"end")), "{went:?}");
        assert_eq!(may_go("GET", "/v1/me"), Err(Stop::Unagreed), "and the door is shut again");
        // What they agree to before they sign out isn't for whoever is next.
        a.agree();
        f.backend().sign_out().unwrap();
        assert_eq!(may_sign_in(), Err(Stop::Unagreed));
    }
}

#[test]
fn deleting_the_account_always_works() {
    for (texts, old) in [(NEWER, false), (NEWER, true), (REAL, false)] {
        let a = for_tests::alone();
        let f = Fake::new();
        a.agree();
        let b = f.ready();
        if old {
            f.later(Duration::from_secs(20 * 60));
        }
        a.opens_with(texts);
        let n = f.all().len();
        assert!(matches!(b.me(), Err(Trouble::Notice(_))), "the window doesn't ask by itself");
        assert_eq!(f.all().len(), n);
        let me = b.who_leaves().unwrap();
        assert_eq!(b.delete(&me, "somebody@example.com"), Err(Trouble::NotYours));
        assert_eq!(b.delete(&me, "me@example.com"), Ok(()));
        assert!(!b.account().signed_in() && f.asked("delete").len() == 1);
        assert!(f.all().iter().skip(n).all(|a| ["me", "refresh", "delete"].contains(&a.what)));
    }
    // An answer that got lost is still asked about.
    let a = for_tests::alone();
    let f = Fake::new();
    let (b, _) = asks_again(&a, &f);
    let me = b.who_leaves().unwrap();
    f.plan("delete", &[Plan::Lose]);
    assert_eq!(b.delete(&me, "me@example.com"), Ok(()));
}

// ---- The whole source: who sends, and by which door

/// The files of the repo that end up in the App or build it, without their tests and
/// comments.
fn source() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut dirs = ["src", "helper"].map(|d| root.join(d)).to_vec();
    let mut all = vec![];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let (p, name) = (e.path(), e.path().strip_prefix(root).unwrap().to_string_lossy().into_owned());
            if p.is_dir() {
                dirs.push(p);
            } else if name.ends_with(".swift") || name.ends_with(".rs") && !["/tests.rs", "_tests.rs", "/for_tests.rs", "/fake.rs", "/samples.rs"].iter().any(|t| name.ends_with(t)) {
                all.push((name, code(&std::fs::read_to_string(p).unwrap())));
            }
        }
    }
    all.push(("build.rs".into(), code(&std::fs::read_to_string(root.join("build.rs")).unwrap())));
    all.sort();
    assert!(all.len() > 50, "{}", all.len());
    all
}

/// Without modules, functions and statements that only tests have, and without comments.
fn code(text: &str) -> String {
    let mut out = String::new();
    let mut lines = text.lines();
    while let Some(l) = lines.next() {
        if l.trim() == "#[cfg(test)]" {
            let indent = &l[..l.len() - l.trim_start().len()];
            // To the end of what it is about, which is indented like it.
            for l in lines.by_ref() {
                let own = l.strip_prefix(indent).unwrap_or("");
                if own.starts_with('}') || !own.starts_with([' ', '#', '/']) && own.ends_with([';', ',', '}']) {
                    break;
                }
            }
        } else if !l.trim_start().starts_with("//") {
            out += l;
            out.push('\n');
        }
    }
    out
}

/// The function that begins with this, to its end.
fn function<'a>(code: &'a str, begins: &str) -> &'a str {
    let at = code.find(begins).unwrap_or_else(|| panic!("no {begins}"));
    let indent = code[..at].rsplit('\n').next().unwrap().len() - code[..at].rsplit('\n').next().unwrap().trim_start().len();
    let end = code[at..].find(&format!("\n{}}}", " ".repeat(indent))).unwrap();
    &code[at..at + end]
}

/// Names that something has to use to get off this Mac, or to have another program or macOS
/// do it.
const DOORS: [&str; 46] = [
    "NSURLSession", "URLSession", "NSURLConnection", "dataTask", "uploadTask", "downloadTask", "webSocketTask", "streamTask", "CFHTTP", "CFStream", "CFSocket", "nw_", "NWConnection", "NWListener", "WKWebView", "WebView",
    "URLWithString", "URL(string", "contentsOf", "ContentsOfURL", "openURL", "open_url", "hyperlink(", "hyperlink_to", "Hyperlink", "OpenUrl", "webbrowser", "NSSharingService", "CKContainer", "NSUbiquitous",
    "TcpStream", "TcpListener", "UdpSocket", "ToSocketAddrs", "libc::socket", "libc::connect", "getaddrinfo",
    "curl", "/usr/bin/open", "osascript", "/usr/bin/ssh", "wget",
    "SPUUpdater", "SPUStandardUpdaterController", "AssetInventory", "SFSpeechRecognizer",
];

/// Who has them, and why that is fine. Another file, or another door in one of these, needs the
/// gate first (`notice::may_go`) and then its line here.
const KNOWN: [(&str, &[&str], &str); 10] = [
    ("src/interview/claude.rs", &["NSURLSession", "URLSession", "dataTask", "URLWithString"], "the gate is in `begin`"),
    ("src/interview/account.rs", &["TcpStream", "TcpListener"], "listens on this Mac for the browser; the gate is in `sign_in`"),
    ("src/interview/import.rs", &["curl"], "the gate is in `read_url`"),
    ("src/interview/secrets.rs", &["curl", "wget"], "looks for them in what somebody wrote"),
    ("src/app/interview.rs", &["open_url"], "the person's own address, in their own browser"),
    ("src/app/interview/account_view.rs", &["open_url"], "only from `sign_in`"),
    ("src/app/macos.rs", &["openURL", "URLWithString", "open_url"], "shows a folder or an address, for the three above and below"),
    ("src/app/updater.rs", &["URLWithString", "openURL", "SPUUpdater", "SPUStandardUpdaterController"], "updates: nothing of the person"),
    ("src/app/arrival.rs", &["/usr/bin/open"], "opens the App itself again"),
    ("helper/transcriber.swift", &["AssetInventory"], "Apple's own speech model"),
];

#[test]
fn nobody_sends_by_a_door_that_isnt_known() {
    let (mut found, mut new) = (0, vec![]);
    for (name, code) in source() {
        let known = KNOWN.iter().find(|k| k.0 == name).map_or(&[][..], |k| k.1);
        for (n, line) in code.lines().enumerate() {
            for door in DOORS.iter().filter(|d| line.contains(**d)) {
                found += 1;
                if !known.contains(door) {
                    new.push(format!("{name}, about line {n}: {door}: {}", line.trim()));
                }
            }
        }
    }
    assert!(new.is_empty(), "each of these needs the gate, and then a line in KNOWN:\n{}", new.join("\n"));
    assert!(found > 15, "the search finds them: {found}");
    // Nor by a library that can.
    let lock = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.lock")).unwrap();
    let names: Vec<&str> = lock.lines().filter_map(|l| l.strip_prefix("name = \"")?.strip_suffix('"')).collect();
    assert!(names.contains(&"egui") && names.contains(&"interview-audio"), "{} names", names.len());
    for never in ["reqwest", "hyper", "ureq", "curl", "isahc", "attohttpc", "minreq", "tungstenite", "h2", "http", "quinn", "socket2", "rustls", "native-tls", "openssl", "open", "objc2-web-kit", "objc2-network", "sentry"] {
        assert!(!names.contains(&never), "{never} can send");
    }
}

#[test]
fn other_programs_are_only_those_that_are_known() {
    // What isn't one of these may send. A name in a variable is looked at here.
    const PROGRAMS: [&str; 10] = ["/usr/bin/tccutil", "/usr/bin/defaults", "/bin/sh", "/usr/bin/afplay", "/usr/bin/say", "/usr/bin/afconvert", "/usr/bin/curl", "/usr/bin/sandbox-exec", "exe", "program"];
    let (mut seen, mut new) = (0, vec![]);
    // `build.rs` runs on the Mac that builds.
    for (name, code) in source().into_iter().filter(|f| f.0 != "build.rs") {
        for part in code.split("Command::new(").skip(1) {
            let what = part.split(')').next().unwrap().trim_matches(['"', '&']);
            seen += 1;
            if !PROGRAMS.contains(&what) {
                new.push(format!("{name}: {what}"));
            }
        }
    }
    assert!(new.is_empty(), "does any of these send?\n{}", new.join("\n"));
    assert!(seen > 6, "{seen}");
    // Its own files may name others, which it would fetch.
    let import = code(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/interview/import.rs")).unwrap());
    for (i, _) in import.match_indices("-convert") {
        let call = &import[import[..i].rfind(['[', ';']).unwrap()..i + import[i..].find(']').unwrap()];
        assert!(call.contains("\"-noload\"") && call.contains("\"-format\""), "textutil would fetch what a file names, or guess what it is: {call}");
    }
    // And it is only ever run without a network.
    let run = import.matches("\"/usr/bin/textutil\"").count();
    assert!(run > 0 && run == import.matches("without_network(\"/usr/bin/textutil\")").count(), "textutil runs outside of `without_network`");
}

/// The window knows whether somebody is signed in, and says so.
#[test]
fn the_window_says_whether_somebody_is_signed_in() {
    let all = source();
    let window = &all.iter().find(|f| f.0 == "src/app/interview.rs").unwrap().1;
    let calls: Vec<&str> = window.split("real.agree(").skip(1).map(|c| c.split(['\n', ';']).next().unwrap()).collect();
    assert_eq!(calls.len(), 1, "one place agrees");
    assert!(!calls[0].contains("false") && !calls[0].contains("true"), "{}", calls[0]);
    assert!(function(window, "fn noticed(").contains("signed_in()"));
}

#[test]
fn the_gate_is_right_before_each_door() {
    let all = source();
    let of = |name: &str| &all.iter().find(|f| f.0 == name).unwrap().1;
    let before = |code: &str, gate: &str, door: &str| {
        let (g, d) = (code.find(gate).unwrap_or_else(|| panic!("no {gate} before {door}: {code}")), code.find(door).unwrap_or_else(|| panic!("no {door}")));
        assert!(g < d, "{gate} comes after {door}");
        assert!(!code[g..].split(';').next().unwrap().contains("cfg!") && !code[..g].lines().last().unwrap_or("").contains("if "), "not only sometimes: {code}");
    };
    let claude = of("src/interview/claude.rs");
    assert_eq!((claude.matches("dataTaskWith").count(), claude.matches(".resume()").count()), (1, 1), "one place begins them all");
    before(function(claude, "fn begin("), "notice::may_go(", "dataTaskWithRequest");
    before(function(of("src/interview/account.rs"), "pub fn sign_in("), "notice::may_sign_in(", "TcpListener::bind");
    let import = of("src/interview/import.rs");
    before(function(import, "pub fn read_url("), "notice::may_go(", "Command::new(\"/usr/bin/curl\")");
    let curls: usize = all.iter().map(|f| f.1.matches("/usr/bin/curl").count()).sum();
    assert_eq!((curls, import.matches("/usr/bin/curl").count()), (1, 1), "one place runs it");
    // In the loop: a detour goes elsewhere.
    before(function(import, "pub fn read_url(").split("for _ in").nth(1).unwrap(), "notice::may_go(", "curl");
    // Whoever is on their way out, and nobody else.
    let mut ways: Vec<(String, usize)> = all.iter().filter(|f| f.0 != "src/notice.rs").map(|(n, c)| (n.clone(), c.matches("notice::leaving(").count())).filter(|w| w.1 > 0).collect();
    ways.sort();
    assert_eq!(ways, [("src/interview/service.rs".to_string(), 3)]);
    let service = of("src/interview/service.rs");
    for f in ["pub fn sign_out(", "pub fn delete_or_ask(", "pub fn who_leaves("] {
        assert!(function(service, f).contains("notice::leaving("), "{f}");
    }
}

#[test]
fn nothing_opens_the_gate_in_a_released_build() {
    for (name, code) in source() {
        let lines: Vec<&str> = code.lines().collect();
        for (i, l) in lines.iter().enumerate().filter(|(_, l)| ["MADE_UP", "made_up/"].iter().any(|w| l.contains(w))) {
            // The attribute is on it, or on the function or block around it.
            let depth = |l: &str| l.len() - l.trim_start().len();
            let mut at = (i, depth(l));
            let behind = loop {
                let above = lines[..at.0].iter().rposition(|l| !l.trim().is_empty() && (l.trim_start().starts_with("#[cfg") || depth(l) < at.1));
                match above {
                    Some(n) if lines[n].contains("#[cfg(debug_assertions)]") || lines[n].contains("#[cfg(any(test, debug_assertions))]") => break true,
                    Some(n) if n > 0 && at.1 > 0 => at = (n, depth(lines[n])),
                    _ => break false,
                }
            };
            assert!(behind, "{name}, about line {i}: {l}");
        }
    }
    let read = |p: &str| std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).unwrap();
    let (cargo, release, build) = (read("Cargo.toml"), read(".github/workflows/release.yml"), read("scripts/build-app.sh"));
    for (name, text) in [("Cargo.toml", &cargo), ("release.yml", &release), ("build-app.sh", &build)] {
        for w in ["debug-assertions", "debug_assertions", "OPENWHY_MADE_UP", "[features]"] {
            assert!(!text.contains(w), "{name} has {w}");
        }
    }
    assert!(build.contains("cargo build --release"));
    assert!(!Path::new(env!("CARGO_MANIFEST_DIR")).join(".cargo").exists(), "it could turn them on");
    // Sparkle tells nobody about this Mac.
    let plist = read("support/Info.plist");
    assert!(plist.split("<key>SUEnableSystemProfiling</key>").nth(1).unwrap().trim_start().starts_with("<false/>"));
}

/// Only for a release, which stops here: `cargo test --release the_real_texts_are_finished -- --ignored`
#[test]
#[ignore = "only before a release"]
fn the_real_texts_are_finished() {
    for (what, text) in [("privacy notice", REAL.privacy), ("terms", REAL.terms)] {
        assert!(text.finished(), "No release: the {what} in src/notice/texts.rs still has 【待填】 or is empty. With it nobody could use the cloud any more. Put in the final text first.");
    }
}

/// What the workflow does with these two can only be read here.
#[test]
fn a_release_stops_before_anything_is_published() {
    let read = |p: &str| std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).unwrap();
    let (flow, own) = (read(".github/workflows/release.yml"), read("src/notice/tests.rs"));
    let steps: Vec<&str> = flow.split("\n      - ").collect();
    let step = |what: &str| steps.iter().position(|s| s.lines().any(|l| !l.trim_start().starts_with('#') && l.contains(what))).unwrap_or_else(|| panic!("no step has {what}"));
    let mut last = 0;
    for test in ["the_real_texts_are_finished", "a_released_app_has_no_made_up_texts"] {
        // By its whole name, as another one would run nothing and be fine.
        let run = format!("cargo test --release --locked notice::tests::{test} -- --ignored --exact");
        let at = step(&run);
        assert!(own.contains(&format!("]\nfn {test}() {{")), "{test} is there");
        assert!(steps[at].lines().any(|l| l.trim().trim_start_matches("run: ") == run), "nothing around it: {}", steps[at]);
        for not in ["if:", "continue-on-error", "shell:"] {
            assert!(!steps[at].contains(not), "{test} always counts: {not}");
        }
        for later in ["cargo test --release --locked -- --test-threads=1", "secrets.", "scripts/build-app.sh", "gh release"] {
            assert!(at < step(later), "{test} comes before {later}");
        }
        assert!(at > last || last == 0, "the quick one first");
        last = at;
    }
    assert!(!flow.contains("continue-on-error") && flow.matches("\n    runs-on:").count() == 1, "one job, which stops");
}

/// The build without a service asks everybody for a key of their own.
#[test]
fn a_release_is_for_a_service() {
    let flow = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows/release.yml")).unwrap();
    let (before, steps) = flow.split_once("\njobs:\n").unwrap();
    // For all steps, so that what is tested is what is built.
    assert!(before.contains("\n  OPENWHY_API: ${{ vars.OPENWHY_API }}") && !steps.contains("OPENWHY_API:"));
    let (earlier, step) = steps.split_once("      - name: It is known which service it is for\n        run: |\n").unwrap();
    assert!(!earlier.contains("cargo "));
    let step = step.split_once("\n      - ").unwrap().0;
    assert!(!step.contains("if:"));
    let goes_on = |api: &str| std::process::Command::new("/bin/bash").args(["-ec", step]).env("OPENWHY_API", api).output().unwrap().status.success();
    assert!(goes_on("https://api.example.com"));
    for none in ["", " ", "https://", "http://api.example.com"] {
        assert!(!goes_on(none), "{none:?}");
    }
}

/// By itself, as it builds the App once more, in a folder of its own:
/// `cargo test --release a_released_app_has_no_made_up_texts -- --ignored`
#[test]
#[ignore = "builds the App once more"]
fn a_released_app_has_no_made_up_texts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target = root.join("target/notice");
    let cargo = std::env::var("CARGO").unwrap_or("cargo".into());
    assert!(std::process::Command::new(cargo).current_dir(root).args(["build", "--release", "--locked", "-j", "4"]).env("CARGO_TARGET_DIR", &target).status().unwrap().success());
    let app = std::fs::read(target.join("release/openwhy")).unwrap();
    let has = |t: &str| app.windows(t.len()).any(|w| w == t.as_bytes());
    assert!(has("agreement.json"));
    for never in ["OPENWHY_MADE_UP_TEXTS", "假告知", "假條款", "made-up terms"] {
        assert!(!has(never), "{never}");
    }
}
