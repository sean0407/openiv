//! The account, where a build without a service has the key: who is signed in,
//! how many interviews are left, and what is in the way.
//!
//! **Not built yet**: [`show`] says so, and `claude` in `interview.rs` doesn't call
//! it. What it will do:
//!
//! - `State::backend` is `Backend::real()`. With one, the page before an interview has
//!   this in place of the key, the month's limit and its costs: no field for a key,
//!   no dollars, nothing that tells them to save one. The choice of the model
//!   stays. Without one there isn't a word of all this anywhere, and the page
//!   is as it was.
//! - Where the other pages say to save a key, they say to sign in: the last three texts
//!   below, for the practice and the six questions, the import and the check.
//! - `State::has_key` stands for "Claude can be asked": with a service, that somebody
//!   is signed in. `State::refresh` looks, and asks who it is and how many are left, away
//!   from the window; so does the end of an interview.
//! - [`show`] only draws, and returns what was clicked. The window acts on it, on
//!   a thread of its own, and never waits for the service.
//! - Being signed in, it has the address, what is left, and the two ways out. With
//!   none left it says that, and that practice still works. Any trouble comes on top
//!   (`Trouble::text`), in every state, and takes nothing away: who is signed in stays
//!   so without a connection.
//! - Deleting: all of the texts below that are about it, then the field, then the
//!   button, which works once the address in the field is the account's (blanks around it and
//!   capitals don't matter). During an interview there is `Trouble::Running` in place of
//!   the field and the button. Any interviews that are left are said to be lost
//!   before that, with their number; with none left there is nothing to say.
//!
//! Its words, a key for `i18n` and the Chinese below it:
//!
//! ```text
//! Sign In
//! 登入
//! Sign in with Google in your browser. Without it, the text and your cards still work.
//! 用瀏覽器以 Google 帳號登入。沒登入時，逐字稿和經歷卡照常可用。
//! Waiting for the browser…
//! 等待瀏覽器完成登入…
//! {} interviews left
//! 還有 {} 場
//! An interview counts once its first suggestion appears. Practice and preparation don't count.
//! 第一個 AI 建議出現時才扣一場；練習和事前準備不扣場。
//! No interviews left
//! 沒有剩餘場次
//! Practice and preparation still work.
//! 練習和事前準備仍然可以使用。
//! Sign Out
//! 登出
//! Delete Account
//! 刪除帳號
//! This deletes the account and everything the service has of it. It can't be undone.
//! 會刪除帳號和服務上的所有資料，刪除後無法復原。
//! The {} interviews you have left are lost, including those you paid for.
//! 剩下的 {} 場會一併作廢，包含已付款的場次。
//! Your cards and saved interviews stay on this Mac. Delete them here yourself if you don't need them.
//! 這台 Mac 上的經歷卡和面試紀錄不會刪除；不需要時請自己刪。
//! To confirm, type {}
//! 請輸入 {} 確認
//! Delete for Good
//! 永久刪除
//! To start, sign in above.
//! 請先在上方登入，才能開始。
//! Sign in first, or add the cards by hand.
//! 請先登入，或手動新增經歷卡。
//! Sign in for the full check. What is below was found on this Mac.
//! 登入後才能完整審查。下面是在這台 Mac 上先檢查到的。
//! ```

#![allow(dead_code)]

use egui::{Label, RichText, Ui};

use crate::interview::account::Me;
use crate::interview::service::Trouble;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Who {
    #[default]
    Out,
    SigningIn,
    In(Me),
}

#[derive(Clone, Debug, Default)]
pub(super) struct Shown {
    pub who: Who,
    pub trouble: Option<Trouble>,
    /// The account is about to be deleted: what they typed so far.
    pub deleting: Option<String>,
    /// An interview is on.
    pub running: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Click {
    SignIn,
    /// Signing in, or deleting: neither.
    Cancel,
    SignOut,
    /// Not yet: it asks first.
    AskToDelete,
    Delete,
}

pub(super) fn show(ui: &mut Ui, _: &mut Shown) -> Option<Click> {
    ui.add(Label::new(RichText::new(Trouble::Unbuilt.text())).wrap());
    None
}

#[cfg(test)]
mod tests {
    use super::super::score_view::tests::{Seen, Window, all, chinese, neat_but};
    use super::super::*;
    use super::{Click, Shown, Who, show};
    use crate::interview::account::Me;
    use crate::interview::fake::Fake;
    use crate::interview::service::Trouble;

    /// What may be in English.
    const NAMES: [&str; 7] = ["Google", "Mac", "AI", "Email", "me@example.com", LONG, "OpenIV"];
    const LONG: &str = "somebody-with-a-rather-long-name@a-department.example.com";
    const WAIT: &str = "等待瀏覽器完成登入…";
    const FOR_GOOD: &str = "永久刪除";

    fn me(left: u32) -> Who {
        Who::In(Me { id: "user-1".into(), email: "me@example.com".into(), interviews_left: left })
    }

    fn of(who: Who) -> Shown {
        Shown { who, ..Shown::default() }
    }

    /// The words of the contract at the top: the key, and the Chinese below it.
    fn words() -> Vec<(&'static str, &'static str)> {
        let head = include_str!("account_view.rs").split("#![allow").next().unwrap();
        let block = head.split("//! ```text\n").nth(1).unwrap().split("//! ```").next().unwrap();
        let lines: Vec<&str> = block.lines().map(|l| l.trim_start_matches("//!").trim()).collect();
        assert_eq!(lines.len(), 34);
        lines.chunks(2).map(|c| (c[0], c[1])).collect()
    }

    /// The states that there are, with what has to be there and what may not.
    fn states() -> Vec<(Shown, Vec<&'static str>, Vec<&'static str>)> {
        const OUT: &[&str] = &["登出", "刪除帳號", "還有"];
        let trouble = |who: Who, trouble: Trouble| Shown { who, trouble: Some(trouble), ..Shown::default() };
        let deleting = |left: u32| Shown { deleting: Some(String::new()), ..of(me(left)) };
        vec![
            (of(Who::Out), vec!["登入", "用瀏覽器以 Google 帳號登入", "逐字稿和經歷卡照常"], [OUT, &[WAIT]].concat()),
            (of(Who::SigningIn), vec![WAIT, "取消"], OUT.to_vec()),
            (trouble(Who::Out, Trouble::Late), vec!["登入", "等不到瀏覽器完成登入"], [OUT, &[WAIT]].concat()),
            (of(me(5)), vec!["me@example.com", "還有 5 場", "第一個 AI 建議出現時才扣一場", "登出", "刪除帳號"], vec!["沒有剩餘場次", FOR_GOOD, "Google"]),
            (of(me(0)), vec!["me@example.com", "沒有剩餘場次", "練習和事前準備仍然可以使用。", "登出"], vec!["還有 0 場", FOR_GOOD]),
            (trouble(me(5), Trouble::DailyLimit), vec!["今天的使用次數已用完，明天可以再用", "還有 5 場", "登出"], vec![FOR_GOOD]),
            (trouble(me(5), Trouble::SpendLimit), vec!["今天的 AI 用量已達上限，明天恢復", "還有 5 場", "登出"], vec![FOR_GOOD]),
            (trouble(me(5), Trouble::NoConnection), vec!["連不上服務，請檢查網路後再試。", "me@example.com", "登出"], vec!["Google"]),
            (deleting(5), vec!["無法復原", "剩下的 5 場會一併作廢，包含已付款的場次。", "這台 Mac 上的經歷卡和面試紀錄不會刪除", "請輸入 me@example.com 確認", FOR_GOOD, "取消"], vec!["面試還在進行中"]),
            (deleting(0), vec!["無法復原", "這台 Mac 上的經歷卡和面試紀錄不會刪除", FOR_GOOD, "取消"], vec!["作廢"]),
            (Shown { running: true, ..deleting(5) }, vec!["面試還在進行中，請先結束再刪除帳號。", "取消"], vec![FOR_GOOD, "請輸入"]),
        ]
    }

    fn drawn(w: &mut Window, s: &mut Shown) -> Seen {
        w.settled(|ui| body(ui, "account", |ui| assert_eq!(show(ui, s), None)))
    }

    #[test]
    fn every_state_says_what_is_the_matter() {
        for (en, zh) in words() {
            assert_eq!(crate::i18n::translate(true, en), zh);
        }
        for (mut s, there, not) in states() {
            for width in [360.0, 460.0] {
                for dark in [false, true] {
                    let mut w = Window::new(width, 2000.0).in_theme(dark);
                    let seen = drawn(&mut w, &mut s);
                    let text = all(&seen);
                    assert!(there.iter().all(|t| text.contains(t)) && !not.iter().any(|t| text.contains(t)), "{s:?}: {text}");
                    neat_but(&seen, width, &NAMES);
                }
            }
        }
    }

    #[test]
    fn every_state_is_said_in_english_too() {
        for (mut s, ..) in states() {
            let seen = drawn(&mut Window::english(360.0, 2000.0), &mut s);
            let text = all(&seen);
            assert!(!chinese(&text) && text.len() > 10 && !text.contains("{}") && !text.contains("built yet"), "{s:?}: {text}");
            for (r, g, _) in &seen {
                assert!(r.left() >= 15.0 && r.right() <= 345.0 && !g.elided, "at {r:?}: {}", g.text());
            }
        }
    }

    #[test]
    fn it_can_be_read_in_the_light_and_in_the_dark() {
        for (mut s, there, _) in states() {
            for dark in [false, true] {
                let mut w = Window::new(360.0, 2000.0).in_theme(dark);
                let all = w.contrasts(|ui| body(ui, "account", |ui| _ = show(ui, &mut s)));
                assert!(all.iter().any(|(t, _)| t.contains(there[0])), "{all:?}");
                for (text, c) in &all {
                    assert!(*c >= 2.0, "{c:.1} to 1, dark {dark}: {text}");
                }
            }
        }
    }

    #[test]
    fn a_long_address_finds_its_place() {
        let mut s = of(Who::In(Me { email: LONG.into(), interviews_left: 128, ..Me::default() }));
        for deleting in [None, Some(LONG[..20].to_string())] {
            s.deleting = deleting;
            let seen = drawn(&mut Window::new(360.0, 2000.0), &mut s);
            let text = all(&seen);
            assert!(text.contains(LONG) && text.contains("128 場"), "{text}");
            for (r, g, _) in &seen {
                assert!(r.left() >= 15.0 && r.right() <= 345.0 && !g.elided, "at {r:?}: {}", g.text());
            }
        }
    }

    /// Clicks on the first text that is `label`, and what that means.
    fn click(s: &mut Shown, label: &str) -> Option<Click> {
        let mut w = Window::new(360.0, 2000.0);
        let seen = w.settled(|ui| body(ui, "account", |ui| _ = show(ui, s)));
        let at = seen.iter().find(|(_, g, _)| g.text() == label).unwrap_or_else(|| panic!("no {label}: {}", all(&seen))).0.center();
        let mut clicked = None;
        w.click(at, |ui| body(ui, "account", |ui| clicked = show(ui, s).or(clicked)));
        clicked
    }

    #[test]
    fn a_click_does_what_it_says() {
        assert_eq!(click(&mut of(Who::Out), "登入"), Some(Click::SignIn));
        assert_eq!(click(&mut of(Who::SigningIn), "取消"), Some(Click::Cancel));
        assert_eq!(click(&mut of(me(5)), "登出"), Some(Click::SignOut));
        assert_eq!(click(&mut of(me(5)), "刪除帳號"), Some(Click::AskToDelete), "it only asks");
        for (typed, is) in [("", None), ("me@example.co", None), ("you@example.com", None), ("me@example.com", Some(Click::Delete)), (" Me@Example.com ", Some(Click::Delete))] {
            let mut s = Shown { deleting: Some(typed.into()), ..of(me(5)) };
            assert_eq!(click(&mut s, FOR_GOOD), is, "{typed}");
            assert_eq!(click(&mut s, "取消"), Some(Click::Cancel));
        }
    }

    fn page(w: &mut Window, st: &mut State, whole: bool) -> String {
        all(&w.settled(|ui| if whole { prepare(ui, st) } else { body(ui, "claude", |ui| claude(ui, st)) }))
    }

    fn window(backend: Option<crate::interview::service::Backend>) -> State {
        let mut st = State::new();
        st.for_test(vec![Card { title: "帶團隊".into(), points: "帶 25 人".into(), ..Card::default() }]);
        st.book = Some(Book::default());
        st.backend = backend;
        st
    }

    /// Until this is on the page.
    fn once(w: &mut Window, st: &mut State, is: &str) -> String {
        let t0 = Instant::now();
        loop {
            let text = page(w, st, false);
            if text.contains(is) {
                return text;
            }
            assert!(t0.elapsed() < Duration::from_secs(5), "no {is}: {text}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn with_a_service_the_window_has_the_account_and_no_key() {
        let f = Fake::new();
        let mut st = window(Some(f.backend()));
        let mut w = Window::new(360.0, 9000.0);
        st.refresh();
        assert!(!st.has_key);
        let text = once(&mut w, &mut st, "用瀏覽器以 Google 帳號登入");
        assert!(text.contains("Sonnet 5.6") && !text.contains("US$"), "{text}");
        let whole = page(&mut w, &mut st, true);
        assert!(!["金鑰", "Claude Console", "每月上限"].iter().any(|t| whole.contains(t)) && whole.contains("請先在上方登入，才能開始。"), "{whole}");
        st.import = Some(Importing { masked: Some(0), text: "虛構的履歷：在門市排班三年，也帶過新人。".into(), ..Importing::new(Into::Cards) });
        let import = all(&w.settled(|ui| importing(ui, &mut st)));
        assert!(import.contains("請先登入，或手動新增經歷卡。") && !import.contains("金鑰"), "{import}");
        st.checking = Some(Checking::new("虛構的履歷：在門市排班三年，也帶過新人。"));
        let check = all(&w.settled(|ui| checking(ui, &mut st)));
        assert!(check.contains("登入後才能完整審查。") && !check.contains("金鑰"), "{check}");
        let mut st = window(Some(f.ready()));
        st.refresh();
        assert!(st.has_key, "Claude can be asked");
        once(&mut w, &mut st, "還有 5 場");
        let whole = page(&mut w, &mut st, true);
        assert!(!["金鑰", "Claude Console", "每月上限"].iter().any(|t| whole.contains(t)), "{whole}");
        // The service is away: they are still signed in.
        f.always("me", crate::interview::fake::Plan::Say(503, "unavailable", None));
        st.refresh();
        let text = once(&mut w, &mut st, "服務暫時無法使用");
        assert!(st.has_key && text.contains("me@example.com") && text.contains("登出"), "{text}");
    }

    /// As it was before there was a service, and so it stays.
    #[test]
    fn with_their_own_key_there_is_no_word_of_an_account() {
        let mut st = window(None);
        assert!(State::new().backend.is_none());
        for has_key in [false, true] {
            st.has_key = has_key;
            let mut w = Window::new(360.0, 9000.0);
            let own = page(&mut w, &mut st, false);
            assert!(own.contains("金鑰") && own.contains("US$") && own.contains("Sonnet 5.6"), "{own}");
            let text = own + &page(&mut w, &mut st, true);
            for no in ["登入", "登出", "刪除帳號", "剩餘場次", "還有 5 場", "Google"] {
                assert!(!text.contains(no), "{no}: {text}");
            }
        }
    }
}
