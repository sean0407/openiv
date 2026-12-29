//! What `notice` promises about telling the service, but for the window
//! (`app/interview/notice_view.rs`) and an interview that runs (`interview/service.rs`).
//! Each begins with `alone`: only then there is an agreement to tell of.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::for_tests::{Alone, alone};
use super::texts::{MADE_UP, REAL};
use super::*;
use crate::interview::fake::{Fake, Plan, versions};
use crate::interview::service::{Backend, Kind, Seat, Trouble};

const UNAGREED: Trouble = Trouble::Notice(Stop::Unagreed);
/// The next ones: a letter of the terms is another.
const NEWER: Texts = Texts { terms: Text { zh: "另一份假條款。", ..MADE_UP.terms }, ..MADE_UP };
const BOTH: [&str; 2] = ["agree", "open"];

/// They agreed to the made-up texts and signed in, at a service that knows these and hasn't been
/// told.
fn ready(a: &Alone, f: &Fake, knows: &[Texts]) -> Backend {
    f.wants(knows);
    a.agree();
    f.ready()
}

fn seat(b: &Backend, kind: Kind) -> Result<Seat, Trouble> {
    b.seat(kind, &AtomicBool::new(false))
}

/// The requests that this is about, in their order.
fn trail(f: &Fake) -> Vec<&'static str> {
    f.all().iter().map(|a| a.what).filter(|w| BOTH.contains(w)).collect()
}

fn body_of(t: &Texts) -> Value {
    let [privacy, terms] = versions(t);
    json!({"privacy": privacy, "terms": terms})
}

fn until(what: &str, is: impl Fn() -> bool) {
    let t = Instant::now();
    while !is() {
        assert!(t.elapsed() < Duration::from_secs(5), "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Long enough for whatever else would go.
fn a_moment() {
    std::thread::sleep(Duration::from_millis(500));
}

fn on_disk() -> Option<(Vec<u8>, std::time::SystemTime)> {
    Some((std::fs::read(file()).ok()?, std::fs::metadata(file()).ok()?.modified().ok()?))
}

fn say(status: u16, code: &'static str) -> Plan {
    Plan::Say(status, code, None)
}

// ---- A session that is refused

#[test]
fn a_refused_session_tells_what_is_held_and_asks_once_more_with_the_same_id() {
    let a = alone();
    for (kind, name) in [(Kind::Interview, "interview"), (Kind::Practice, "practice"), (Kind::Prep, "prep")] {
        let f = Fake::new();
        let b = ready(&a, &f, &[MADE_UP]);
        let before = on_disk();
        // The second one waits for the answer.
        f.plan("agree", &[Plan::Late(Duration::from_millis(700))]);
        let s = seat(&b, kind).unwrap_or_else(|t| panic!("{name}: {t:?}"));
        assert_eq!(trail(&f), ["open", "agree", "open"], "{name}");
        let (put, told) = (f.asked("open"), f.asked("agree"));
        assert!(put.iter().all(|p| p.id == s.id() && p.body == json!({"kind": name})), "{put:?}");
        assert_eq!(told[0].body, body_of(&MADE_UP), "both versions, and nothing else");
        assert!(told[0].bearer.is_some() && told[0].bearer == put[0].bearer);
        assert!(put[1].at - told[0].at >= Duration::from_millis(700));
        assert_eq!((f.told(), on_disk()), (vec![versions(&MADE_UP)], before), "and the file is as it was");
        // From then on it knows.
        s.end().unwrap();
        b.close();
        seat(&f.backend(), Kind::Practice).unwrap().end().unwrap();
        assert_eq!(f.asked("agree").len(), 1);
    }
}

#[test]
fn whatever_the_service_says_to_it_the_session_isnt_asked_for_again() {
    let a = alone();
    let cases: [(&str, &[Texts], Option<Plan>, Trouble, &[&str]); 7] = [
        ("others are in force", &[MADE_UP, NEWER], None, Trouble::TooOld, &["open", "agree", "open"]),
        ("it doesn't know them", &[NEWER], None, Trouble::TooOld, &["open", "agree"]),
        ("a 400", &[MADE_UP], Some(say(400, "bad_request")), Trouble::TooOld, &["open", "agree"]),
        ("busy", &[MADE_UP], Some(say(503, "unavailable")), Trouble::Unavailable, &["open", "agree"]),
        ("without the path", &[MADE_UP], Some(say(404, "not_found")), Trouble::Unavailable, &["open", "agree"]),
        ("too fast", &[MADE_UP], Some(Plan::Say(429, "too_fast", Some(7))), Trouble::TooFast(Duration::from_secs(7)), &["open", "agree"]),
        ("signed out", &[MADE_UP], Some(say(401, "signed_out")), Trouble::SignedOut, &["open", "agree", "agree"]),
    ];
    for (what, knows, plan, is, went) in cases {
        let f = Fake::new();
        let b = ready(&a, &f, knows);
        let before = on_disk();
        if let Some(p) = plan {
            f.always("agree", p);
        }
        let t = Instant::now();
        assert_eq!(seat(&b, Kind::Interview).unwrap_err(), is, "{what}");
        assert!(t.elapsed() < Duration::from_secs(3), "{what}: {:?}", t.elapsed());
        a_moment();
        assert_eq!((trail(&f), on_disk(), b.running()), (went.to_vec(), before, false), "{what}");
        assert_eq!(b.account().signed_in(), is != Trouble::SignedOut, "{what}");
        if is == Trouble::SignedOut {
            continue;
        }
        // Later it works: with the same id, unless it was refused for good.
        let id = f.asked("open")[0].id.clone();
        assert_eq!(f.files().contains(&id), is != Trouble::TooOld, "{what}");
        f.wants(&[MADE_UP]);
        f.always("agree", Plan::Pass);
        let s = seat(&b, Kind::Interview).unwrap_or_else(|t| panic!("{what}: {t:?}"));
        assert_eq!(s.id() == id, is != Trouble::TooOld, "{what}");
    }
}

#[test]
fn without_an_answer_to_it_the_session_isnt_asked_for_again() {
    let a = alone();
    for (plan, arrived) in [(Plan::Drop, false), (Plan::Lose, true)] {
        let f = Fake::new();
        let b = ready(&a, &f, &[MADE_UP]);
        f.always("agree", plan.clone());
        assert_eq!(seat(&b, Kind::Interview).unwrap_err(), Trouble::NoConnection, "{plan:?}");
        a_moment();
        // macOS may send one again by itself.
        assert!(f.asked("open").len() == 1 && (1..=2).contains(&f.asked("agree").len()), "{plan:?}: {:?}", trail(&f));
        let (id, n) = (f.asked("open")[0].id.clone(), trail(&f).len());
        f.always("agree", Plan::Pass);
        assert_eq!(seat(&b, Kind::Interview).unwrap().id(), id);
        assert_eq!(trail(&f)[n..], if arrived { vec!["open"] } else { vec!["open", "agree", "open"] }, "{plan:?}");
    }
}

#[test]
fn the_second_try_is_the_last_whatever_it_says() {
    let a = alone();
    for (plan, is) in [(say(503, "unavailable"), Trouble::Unavailable), (say(502, "ai_failed"), Trouble::AiFailed), (say(402, "no_interviews_left"), Trouble::NoneLeft), (say(403, "agreement_required"), Trouble::TooOld)] {
        let f = Fake::new();
        let b = ready(&a, &f, &[MADE_UP]);
        f.plan("open", &[Plan::Pass, plan.clone()]);
        assert_eq!(seat(&b, Kind::Interview).unwrap_err(), is, "{plan:?}");
        a_moment();
        assert_eq!(trail(&f), ["open", "agree", "open"], "{plan:?}");
    }
    // One that was busy before that has its other tries, with the same id.
    let f = Fake::new();
    let b = ready(&a, &f, &[MADE_UP]);
    f.plan("open", &[say(503, "unavailable")]);
    let s = seat(&b, Kind::Interview).unwrap();
    assert_eq!(trail(&f), ["open", "open", "agree", "open"]);
    assert!(f.asked("open").iter().all(|p| p.id == s.id()));
}

// ---- A 409 after it

const ASKS: Plan = Plan::Say(403, "agreement_required", None);
const CONFLICT: Plan = Plan::Say(409, "conflict", None);

/// They are signed in, at a service that asks for nothing yet.
fn before_that(a: &Alone, f: &Fake) -> Backend {
    a.agree();
    f.ready()
}

/// A session that the file still has after the App crashed, and the App that opens after it.
fn left_over(f: &Fake, b: &Backend, kind: Kind) -> (Backend, String) {
    let s = seat(b, kind).unwrap();
    let id = s.id().to_string();
    std::mem::forget(s);
    (f.backend(), id)
}

/// Which sessions were asked for from here on.
fn opened(f: &Fake, from: usize) -> Vec<String> {
    f.asked("open").into_iter().skip(from).map(|a| a.id).collect()
}

#[test]
fn a_practice_that_is_left_over_makes_room_after_it_was_told() {
    let a = alone();
    let f = Fake::new();
    let (b, practice) = left_over(&f, &before_that(&a, &f), Kind::Practice);
    let on = seat(&b, Kind::Interview).unwrap();
    f.wants(&[MADE_UP]);
    let n = f.all().len();
    let s = seat(&b, Kind::Interview).unwrap_or_else(|t| panic!("{t:?}, after {:?}", trail(&f)));
    let went: Vec<_> = f.all()[n..].iter().map(|a| a.what).collect();
    assert_eq!(went, ["open", "agree", "open", "end", "open"]);
    assert_eq!(opened(&f, 2), [s.id(); 3], "the same id");
    assert_eq!(f.asked("end")[0].id, practice);
    assert!(!f.files().contains(&practice) && f.files().contains(on.id()), "what is on stays");
}

/// By the contract a session that the service knows is refused by its 409 first, and by the 403 only
/// then. The App doesn't go by that.
#[test]
fn an_id_that_is_used_up_is_changed_after_it_was_told() {
    let a = alone();
    let f = Fake::new();
    let (b, old) = left_over(&f, &before_that(&a, &f), Kind::Interview);
    f.wants(&[MADE_UP]);
    f.plan("open", &[ASKS, CONFLICT]);
    let s = seat(&b, Kind::Interview).unwrap_or_else(|t| panic!("{t:?}, after {:?}", trail(&f)));
    assert_eq!(trail(&f), ["open", "open", "agree", "open", "open"]);
    assert_eq!(opened(&f, 1), [&old, &old, s.id()]);
    assert!(s.id() != old && !f.files().contains(&old));
}

#[test]
fn an_id_that_is_used_up_is_changed_before_it_is_told() {
    let a = alone();
    let f = Fake::new();
    let (b, old) = left_over(&f, &before_that(&a, &f), Kind::Interview);
    f.wants(&[MADE_UP]);
    f.plan("open", &[CONFLICT]);
    let s = seat(&b, Kind::Interview).unwrap();
    assert_eq!(trail(&f), ["open", "open", "open", "agree", "open"]);
    assert_eq!(opened(&f, 1), [&old, s.id(), s.id()]);
}

/// An id that never got there, and no room for it: one after the other, as the contract has it.
#[test]
fn both_kinds_of_409_are_dealt_with_after_it_was_told() {
    let a = alone();
    let f = Fake::new();
    let (b, practice) = left_over(&f, &before_that(&a, &f), Kind::Practice);
    let _on = seat(&b, Kind::Interview).unwrap();
    f.plan("open", &[say(503, "unavailable"), say(503, "unavailable"), say(503, "unavailable")]);
    assert_eq!(seat(&b, Kind::Interview).unwrap_err(), Trouble::Unavailable);
    let (old, n) = (f.asked("open")[2].id.clone(), f.all().len());
    f.wants(&[MADE_UP]);
    let s = seat(&b, Kind::Interview).unwrap_or_else(|t| panic!("{t:?}, after {:?}", trail(&f)));
    let went: Vec<_> = f.all()[n..].iter().map(|a| a.what).collect();
    assert_eq!(went, ["open", "agree", "open", "open", "end", "open"]);
    assert_eq!(opened(&f, 5), [&old, &old, s.id(), s.id()]);
    assert_eq!(f.asked("end")[0].id, practice);
}

#[test]
fn it_is_told_once_however_often_the_session_is_asked_for() {
    let a = alone();
    let cases: [(&str, Kind, &[Plan], usize); 4] = [
        ("with a new id", Kind::Interview, &[ASKS, CONFLICT, ASKS], 3),
        ("with room", Kind::Practice, &[ASKS, CONFLICT, ASKS], 3),
        ("told after a 409", Kind::Interview, &[CONFLICT, ASKS, ASKS], 3),
        ("told between two", Kind::Interview, &[CONFLICT, ASKS, CONFLICT, ASKS], 4),
    ];
    for (what, over, plans, opens) in cases {
        let f = Fake::new();
        let mut b = before_that(&a, &f);
        // Room for the last one is made by ending a practice.
        let kinds = if plans.len() == 4 { vec![Kind::Practice, over] } else { vec![over] };
        for kind in &kinds {
            b = left_over(&f, &b, *kind).0;
        }
        f.wants(&[MADE_UP]);
        f.plan("open", plans);
        assert_eq!(seat(&b, Kind::Interview).unwrap_err(), Trouble::TooOld, "{what}: {:?}", trail(&f));
        a_moment();
        assert_eq!((opened(&f, kinds.len()).len(), f.asked("agree").len()), (opens, 1), "{what}");
        assert!(!f.files().contains(&f.asked("open").last().unwrap().id), "{what}: it is given up");
    }
}

#[test]
fn only_that_very_refusal_of_a_session_has_it_told() {
    let a = alone();
    let f = Fake::new();
    let b = ready(&a, &f, &[MADE_UP]);
    f.plan("open", &[say(403, "forbidden")]);
    assert_eq!(seat(&b, Kind::Interview).unwrap_err(), Trouble::Other);
    f.plan("me", &[say(403, "agreement_required")]);
    assert!(b.me().is_err());
    a_moment();
    assert_eq!(trail(&f), ["open"]);
}

#[test]
fn a_sign_in_that_ran_out_is_renewed_for_it() {
    let a = alone();
    let f = Fake::new();
    let b = ready(&a, &f, &[MADE_UP]);
    f.plan("agree", &[say(401, "signed_out")]);
    seat(&b, Kind::Interview).unwrap();
    assert_eq!((trail(&f), f.asked("refresh").len()), (vec!["open", "agree", "agree", "open"], 1));
    assert!(f.asked("agree").iter().all(|t| t.body == body_of(&MADE_UP)));
}

// ---- Stopping, and a service that is slow

#[test]
fn stopping_in_between_ends_it_at_once() {
    let a = alone();
    // While it is told, and while it is asked once more.
    for (plan, went) in [(("agree", vec![Plan::Never]), 2), (("open", vec![Plan::Pass, Plan::Never]), 3)] {
        let f = Fake::new();
        let b = ready(&a, &f, &[MADE_UP]);
        f.plan(plan.0, &plan.1);
        let stop = AtomicBool::new(false);
        let took = std::thread::scope(|s| {
            let r = s.spawn(|| (b.seat(Kind::Interview, &stop).map(|_| ()), Instant::now()));
            until("that it is under way", || trail(&f).len() == went);
            let t = Instant::now();
            stop.store(true, SeqCst);
            let (r, done) = r.join().unwrap();
            assert_eq!(r, Err(Trouble::Cancelled));
            done - t
        });
        assert!(took < Duration::from_secs(1), "{took:?}");
        a_moment();
        assert_eq!(trail(&f), ["open", "agree", "open"][..went]);
        assert_eq!(seat(&b, Kind::Interview).unwrap().id(), f.asked("open")[0].id);
    }
}

/// All at once, as the last takes half a minute.
#[test]
fn a_slow_service_gets_no_more_time_than_it_had() {
    let a = alone();
    const SLOW: Plan = Plan::Late(Duration::from_secs(8));
    let cases: [(Vec<Plan>, Plan, Option<Trouble>, f64, Vec<&str>); 4] = [
        // As long as the service may take.
        (vec![], SLOW, None, 10.0, vec!["open", "agree", "open"]),
        (vec![], Plan::Never, Some(Trouble::NoConnection), 12.0, vec!["open", "agree"]),
        (vec![Plan::Pass, Plan::Never], Plan::Pass, Some(Trouble::NoConnection), 12.0, vec!["open", "agree", "open"]),
        // Three tries that nobody answers take 31.4 seconds. This would be 39.4.
        (vec![Plan::Never, Plan::Never, Plan::Pass, Plan::Never], SLOW, Some(Trouble::NoConnection), 33.5, vec!["open", "open", "open", "agree", "open"]),
    ];
    let all: Vec<_> = cases.into_iter().map(|c| {
        let f = Fake::new();
        let b = ready(&a, &f, &[MADE_UP]);
        f.plan("open", &c.0);
        f.plan("agree", &[c.1.clone()]);
        (f, b, c)
    }).collect();
    // A 409 after it was told begins no other half a minute.
    let f = Fake::new();
    let (b, _) = left_over(&f, &before_that(&a, &f), Kind::Interview);
    f.plan("open", &[ASKS, CONFLICT]);
    f.always("open", Plan::Never);
    f.wants(&[MADE_UP]);
    f.plan("agree", &[SLOW]);
    std::thread::scope(|s| {
        s.spawn(|| {
            let t = Instant::now();
            let r = seat(&b, Kind::Interview);
            let took = t.elapsed().as_secs_f64();
            assert_eq!((r.err(), f.asked("agree").len()), (Some(Trouble::NoConnection), 1), "a 409: {:?}", trail(&f));
            assert!(f.asked("open").len() > 3 && took < 33.5, "a 409: {took} seconds, {:?}", trail(&f));
        });
        for (f, b, (open, agree, is, most, went)) in &all {
            s.spawn(move || {
                let t = Instant::now();
                let r = seat(b, Kind::Interview);
                let took = t.elapsed().as_secs_f64();
                assert_eq!((r.err(), trail(f)), (is.clone(), went.clone()), "{open:?}, {agree:?}");
                assert!(took < *most, "{open:?}, {agree:?}: {took} seconds");
            });
        }
    });
}

// ---- By the way

#[test]
fn it_is_told_once_by_the_way() {
    let a = alone();
    let f = Fake::new();
    let b = ready(&a, &f, &[MADE_UP]);
    let before = on_disk();
    b.tell_agreed();
    until("that it is told", || !f.told().is_empty());
    a_moment();
    assert_eq!((trail(&f), f.told(), on_disk()), (vec!["agree"], vec![versions(&MADE_UP)], before));
    assert_eq!(f.asked("agree")[0].body, body_of(&MADE_UP));
    seat(&b, Kind::Interview).unwrap();
    assert_eq!(trail(&f), ["agree", "open"], "nothing is in the way of a session then");
    // The sign-in may have run out while they were reading.
    let f = Fake::new();
    let b = ready(&a, &f, &[MADE_UP]);
    f.later(Duration::from_secs(3600));
    b.tell_agreed();
    until("that it is told", || !f.told().is_empty());
    assert_eq!((trail(&f), f.asked("refresh").len()), (vec!["agree"], 1));
}

#[test]
fn nothing_that_comes_of_it_signs_anybody_out_or_is_tried_again() {
    let a = alone();
    for plan in [say(400, "bad_request"), say(401, "signed_out"), say(403, "forbidden"), say(404, "not_found"), Plan::Say(429, "too_fast", Some(1)), say(503, "unavailable"), Plan::Drop, Plan::Never] {
        let f = Fake::new();
        let b = ready(&a, &f, &[MADE_UP]);
        f.always("agree", plan.clone());
        let (kept, before, t) = (f.kept(), on_disk(), Instant::now());
        b.tell_agreed();
        assert!(t.elapsed() < Duration::from_millis(200), "nobody waits for it: {:?}", t.elapsed());
        until("that it goes", || !trail(&f).is_empty());
        std::thread::sleep(Duration::from_millis(1500));
        assert!(trail(&f).len() == 1 || matches!(plan, Plan::Drop) && trail(&f).len() == 2, "{plan:?}: {:?}", trail(&f));
        assert_eq!((f.kept(), on_disk(), f.asked("refresh").len()), (kept, before, 0), "{plan:?}");
        // Also while it is still at it.
        assert!(b.me().is_ok() && b.account().signed_in(), "{plan:?}");
    }
}

// ---- Only what they agreed to, and only of who is signed in

#[test]
fn without_a_good_agreement_nothing_is_told() {
    let a = alone();
    let f = Fake::new();
    let b = ready(&a, &f, &[MADE_UP, NEWER, REAL]);
    for texts in [NEWER, REAL] {
        a.opens_with(texts);
        let n = f.all().len();
        b.tell_agreed();
        assert!(matches!(seat(&b, Kind::Interview), Err(Trouble::Notice(_))));
        a_moment();
        assert_eq!(f.all().len(), n);
    }
    // Nor when it isn't there at all, or nobody is signed in.
    std::fs::remove_file(file()).unwrap();
    a.opens_with(MADE_UP);
    b.tell_agreed();
    a_moment();
    a.agree();
    let f = Fake::new();
    f.wants(&[MADE_UP]);
    f.backend().tell_agreed();
    assert_eq!(seat(&f.backend(), Kind::Interview).unwrap_err(), Trouble::SignedOut);
    a_moment();
    assert!(f.all().is_empty() && f.told().is_empty());
}

/// As in a self-test: it is as if they had, and they haven't.
#[test]
fn who_never_agreed_isnt_said_to_have() {
    let f = Fake::new();
    let b = f.ready();
    f.wants(&[MADE_UP]);
    assert_eq!(now(), Now::Agreed);
    b.tell_agreed();
    assert_eq!(seat(&b, Kind::Interview).unwrap_err(), UNAGREED);
    a_moment();
    assert_eq!((trail(&f), f.told()), (vec!["open"], vec![]));
    assert!(b.account().signed_in());
}

#[test]
fn other_texts_are_told_once_they_agree_to_them() {
    let a = alone();
    let f = Fake::new();
    let b = ready(&a, &f, &[MADE_UP]);
    seat(&b, Kind::Interview).unwrap().end().unwrap();
    // The App is updated, and so is the service.
    a.opens_with(NEWER);
    f.wants(&[MADE_UP, NEWER]);
    let n = trail(&f).len();
    b.tell_agreed();
    assert_eq!(seat(&b, Kind::Interview).unwrap_err(), UNAGREED);
    a_moment();
    assert_eq!(trail(&f).len(), n);
    a.agree_signed_in();
    let before = on_disk();
    b.tell_agreed();
    until("that it is told", || f.told().len() == 2);
    assert_eq!((f.asked("agree").last().unwrap().body.clone(), on_disk()), (body_of(&NEWER), before));
    seat(&b, Kind::Interview).unwrap();
    assert_eq!(trail(&f)[n..], ["agree", "open"]);
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Leaves {
    Out,
    /// And somebody else signs in.
    Next,
    Deletes,
}

/// Somebody leaves while it is being told, which takes a while.
fn leaves(a: &Alone, f: &Fake, b: &Backend, how: Leaves) -> Option<String> {
    until("that it is being told", || !f.asked("agree").is_empty());
    let t = Instant::now();
    if how == Leaves::Deletes {
        // As the window has it by then.
        let me = b.me().unwrap();
        assert_eq!(b.delete(&me, "me@example.com"), Ok(()));
    } else {
        assert_eq!(b.sign_out(), Ok(()));
    }
    assert!(t.elapsed() < Duration::from_secs(1), "{how:?} waits for nothing: {:?}", t.elapsed());
    if how == Leaves::Next {
        a.agree();
        b.account().sign_in(&|url| f.browse(url), Duration::from_secs(5), &AtomicBool::new(false)).unwrap();
    }
    f.kept()
}

const A_WHILE: Duration = Duration::from_millis(2000);

#[test]
fn a_session_of_somebody_who_left_isnt_asked_for_again() {
    let a = alone();
    for how in [Leaves::Out, Leaves::Next, Leaves::Deletes] {
        let f = Fake::new();
        let b = ready(&a, &f, &[MADE_UP]);
        f.plan("agree", &[Plan::Late(A_WHILE)]);
        // During an interview nobody can delete the account.
        let kind = if how == Leaves::Deletes { Kind::Prep } else { Kind::Interview };
        let (r, kept) = std::thread::scope(|s| {
            let r = s.spawn(|| seat(&b, kind).map(|_| ()));
            let kept = leaves(&a, &f, &b, how);
            (r.join().unwrap(), kept)
        });
        assert_eq!(r, Err(Trouble::SignedOut), "{how:?}");
        a_moment();
        assert_eq!((trail(&f), f.told()), (vec!["open", "agree"], vec![]), "{how:?}: nothing goes for whoever is next");
        assert_eq!((f.kept(), kept.is_some()), (kept, how == Leaves::Next), "{how:?}");
    }
}

#[test]
fn what_is_told_by_the_way_ends_with_the_sign_in() {
    let a = alone();
    for how in [Leaves::Out, Leaves::Next, Leaves::Deletes] {
        let f = Fake::new();
        let b = ready(&a, &f, &[MADE_UP]);
        f.plan("agree", &[Plan::Late(A_WHILE)]);
        b.tell_agreed();
        let kept = leaves(&a, &f, &b, how);
        std::thread::sleep(A_WHILE);
        a_moment();
        assert_eq!((trail(&f), f.told()), (vec!["agree"], vec![]), "{how:?}");
        assert_eq!((f.kept(), kept.is_some()), (kept, how == Leaves::Next), "{how:?}: and signs nobody out");
        if how != Leaves::Next {
            b.tell_agreed();
            a_moment();
            assert_eq!(trail(&f), ["agree"], "{how:?}");
        }
    }
}
