//! The account, where a build without a service has the key: who is signed in,
//! how many interviews are left, and what is in the way.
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
//!   a thread of its own, and never waits for the service ([`Desk`]). While it signs
//!   out or deletes, nothing else can be clicked.
//! - The browser only ever gets the service's own address.
//! - Signing out always works here. If the service couldn't be told, it says both.
//! - Being signed in, it has the address, what is left, and the two ways out. With
//!   none left it says that, and that practice still works. Any trouble comes on top
//!   (`Trouble::text`), in every state, and takes nothing away: who is signed in stays
//!   so without a connection.
//! - Deleting: all of the texts below that are about it, then the field, then the
//!   button, which works once the address in the field is the account's (blanks around it and
//!   capitals don't matter). During an interview there is `Trouble::Running` in place of
//!   the field and the button. Any interviews that are left are said to be lost
//!   before that, with their number; with none left there is nothing to say.
//! - Without having agreed to the notice and the terms (`notice`) nobody can say who it
//!   is: there are both ways out, and Delete Account asks that first. Sign In leads to the
//!   texts instead, which is up to the window.
//! - If nobody knows whether it was deleted, it says that it may be, and asks. Until
//!   that is known there is only that, trying again, and signing out.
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
//! This deletes the account and its data, and can't be undone. Records of payments and invoices are kept as the law requires.
//! 帳號和資料會刪除，無法復原；付款與發票紀錄依法保留。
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

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use egui::{Button, Color32, Label, RichText, TextEdit, Ui, vec2};

use super::{BODY, SECONDARY, theme, w, warning};
use crate::i18n::{t, tf};
use crate::interview::account::Me;
use crate::interview::service::{Backend, Service, Trouble, same_address};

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
    /// What came of the last click, if that isn't plain to see.
    pub said: Option<&'static str>,
    /// It is signing out, or deleting.
    pub busy: bool,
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
    /// Ask once more who it is.
    Again,
}

/// Draws it in a card that is already there.
pub(super) fn show(ui: &mut Ui, s: &mut Shown) -> Option<Click> {
    let text = |ui: &mut Ui, words: String, size: f32, color: Color32| _ = ui.add(Label::new(RichText::new(words).size(size).color(color)).wrap());
    let plain = theme::pal(ui).text;
    // It has to be easy to read, also in the light.
    let strong = |ui: &mut Ui, words: String, size: f32| _ = ui.add(Label::new(RichText::new(words).font(theme::semibold(size)).color(plain)).wrap());
    let mut click = None;
    let button = |ui: &mut Ui, on: bool, words: &str| ui.add_enabled(on, Button::new(words)).clicked();
    let on = !s.busy;
    for why in [s.trouble.as_ref().map(Trouble::elsewhere), s.said].into_iter().flatten() {
        warning(ui, t(why));
        ui.add_space(6.0);
    }
    match &s.who {
        Who::Out => {
            let words = RichText::new(t("Sign In")).font(theme::semibold(BODY));
            let b = if on { Button::new(words.color(Color32::WHITE)).fill(theme::accent()) } else { Button::new(words) };
            if ui.horizontal(|ui| ui.add_enabled(on, b.min_size(vec2(120.0, 32.0))).clicked()).inner {
                click = Some(Click::SignIn);
            }
            w::hint(ui, "Sign in with Google in your browser. Without it, the text and your cards still work.");
        }
        Who::SigningIn => {
            text(ui, t("Waiting for the browser…").into(), BODY, theme::accent());
            if button(ui, on, t("Cancel")) {
                click = Some(Click::Cancel);
            }
        }
        // Somebody is signed in, and the service hasn't said who.
        Who::In(me) if me.email.is_empty() || s.trouble == Some(Trouble::Unsure) => {
            if !me.email.is_empty() {
                text(ui, me.email.clone(), BODY, plain);
            }
            if s.trouble.is_none() {
                w::hint(ui, "Reading…");
            }
            let unagreed = matches!(s.trouble, Some(Trouble::Notice(_)));
            ui.horizontal(|ui| {
                if s.trouble.is_some() && !unagreed && button(ui, on, t("Try Again")) {
                    click = Some(Click::Again);
                }
                if button(ui, on, t("Sign Out")) {
                    click = Some(Click::SignOut);
                }
                if unagreed && button(ui, on, t("Delete Account")) {
                    click = Some(Click::AskToDelete);
                }
            });
        }
        Who::In(me) => {
            text(ui, me.email.clone(), BODY, plain);
            if me.interviews_left > 0 {
                ui.label(RichText::new(tf("{} interviews left", &[&me.interviews_left])).font(theme::semibold(BODY)));
                w::hint(ui, "An interview counts once its first suggestion appears. Practice and preparation don't count.");
            } else {
                strong(ui, t("No interviews left").into(), BODY);
                w::hint(ui, "Practice and preparation still work.");
            }
            ui.add_space(4.0);
            let Some(typed) = &mut s.deleting else {
                ui.horizontal(|ui| {
                    if button(ui, on, t("Sign Out")) {
                        click = Some(Click::SignOut);
                    }
                    if button(ui, on, t("Delete Account")) {
                        click = Some(Click::AskToDelete);
                    }
                });
                return click;
            };
            w::divider(ui);
            strong(ui, t("This deletes the account and its data, and can't be undone. Records of payments and invoices are kept as the law requires.").into(), SECONDARY + 1.0);
            if me.interviews_left > 0 {
                strong(ui, tf("The {} interviews you have left are lost, including those you paid for.", &[&me.interviews_left]), SECONDARY + 1.0);
            }
            text(ui, t("Your cards and saved interviews stay on this Mac. Delete them here yourself if you don't need them.").into(), SECONDARY + 1.0, plain);
            ui.add_space(4.0);
            if s.running {
                warning(ui, t(Trouble::Running.text()));
            } else {
                text(ui, tf("To confirm, type {}", &[&me.email]), SECONDARY + 1.0, plain);
                ui.add_enabled(on, TextEdit::singleline(typed).char_limit(320).margin(vec2(8.0, 4.0)).desired_width(ui.available_width()));
            }
            ui.add_space(4.0);
            let sure = on && same_address(typed, &me.email);
            ui.horizontal(|ui| {
                if !s.running && ui.add_enabled(sure, Button::new(t("Delete for Good"))).clicked() {
                    click = Some(Click::Delete);
                }
                if button(ui, on, t("Cancel")) {
                    click = Some(Click::Cancel);
                }
            });
        }
    }
    click
}

/// How long the browser may take: the service forgets it after that.
const PATIENCE: Duration = Duration::from_secs(600);

/// What came of a click.
enum Came {
    In(Result<(), Trouble>),
    Out(Result<(), Trouble>),
    Deleted(Result<(), Trouble>),
    /// Whose account is about to be deleted.
    Leaves(Me),
}

/// The account in the window: what shows, and what is on its way.
pub(super) struct Desk {
    pub shown: Shown,
    /// Shows an address in the browser.
    open: Arc<dyn Fn(&str) + Send + Sync>,
    asked: Option<Receiver<Result<Me, Trouble>>>,
    doing: Option<Receiver<Came>>,
    /// Gives up signing in.
    stop: Arc<AtomicBool>,
    /// It is finding out whether it is deleted.
    unsure: Arc<AtomicBool>,
    /// For pictures: what shows is all there is.
    still: bool,
}

impl Default for Desk {
    fn default() -> Desk {
        // No test gets to the browser.
        let open = |url: &str| if !cfg!(test) { crate::app::macos::open_url(url) };
        Desk { shown: Shown::default(), open: Arc::new(open), asked: None, doing: None, stop: Arc::default(), unsure: Arc::default(), still: false }
    }
}

/// Only an address of the service goes to the browser.
fn browse(service: &Service, url: &str, open: &dyn Fn(&str)) -> anyhow::Result<()> {
    let own = url.strip_prefix(service.url()).is_some_and(|rest| rest.starts_with("/v1/auth/start?"));
    // A debug build may have a stand-in on this Mac.
    anyhow::ensure!(own && (url.starts_with("https://") || cfg!(debug_assertions) || cfg!(test)), "address");
    open(url);
    Ok(())
}

impl Desk {
    /// In place of the browser.
    #[cfg(test)]
    pub fn open_with(&mut self, open: impl Fn(&str) + Send + Sync + 'static) {
        self.open = Arc::new(open);
    }

    /// Does it on a thread of its own.
    fn off<T: Send + 'static>(act: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(objc2::rc::autoreleasepool(|_| act()));
            crate::app::wake();
        });
        rx
    }

    /// Whether somebody is signed in; who it is comes later.
    pub fn refresh(&mut self, backend: &Backend) -> bool {
        self.look(backend, Backend::me)
    }

    fn look(&mut self, backend: &Backend, ask: fn(&Backend) -> Result<Me, Trouble>) -> bool {
        if self.still {
            return matches!(self.shown.who, Who::In(_));
        }
        let signed_in = backend.account().signed_in();
        // What they just clicked goes on.
        if self.doing.is_some() {
            return signed_in && !self.shown.busy;
        }
        if signed_in {
            if !matches!(self.shown.who, Who::In(_)) {
                self.shown.who = Who::In(Me::default());
            }
            let b = backend.clone();
            self.asked = Some(Desk::off(move || ask(&b)));
        } else if matches!(self.shown.who, Who::In(_)) {
            self.shown = Shown { trouble: Some(if backend.unsure() { Trouble::Unsure } else { Trouble::SignedOut }), ..Shown::default() };
        }
        signed_in
    }

    /// Takes in what came. Whether somebody is signed in now, if that is news.
    pub fn poll(&mut self, backend: &Backend) -> Option<bool> {
        if self.still {
            return None;
        }
        self.shown.running = backend.running();
        let mut news = None;
        if let Some(r) = self.asked.as_ref().and_then(|a| a.try_recv().ok()) {
            self.asked = None;
            match r {
                Ok(me) => (self.shown.who, self.shown.trouble) = (Who::In(me), None),
                Err(Trouble::SignedOut) => {
                    self.shown = Shown { trouble: Some(Trouble::SignedOut), ..Shown::default() };
                    news = Some(false);
                }
                Err(Trouble::Deleted) => {
                    self.shown = Shown { said: Some(Trouble::Deleted.text()), ..Shown::default() };
                    news = Some(false);
                }
                Err(Trouble::Unsure) => news = self.unsure(backend),
                Err(e) => self.shown.trouble = Some(e),
            }
        }
        if self.shown.busy && self.unsure.load(SeqCst) {
            self.shown.trouble = Some(Trouble::Unsure);
        }
        let Some(came) = self.doing.as_ref().and_then(|d| d.try_recv().ok()) else { return news };
        (self.doing, self.shown.busy) = (None, false);
        match came {
            Came::In(Ok(())) => {
                self.shown = Shown { who: Who::In(Me::default()), ..Shown::default() };
                news = Some(self.refresh(backend));
            }
            Came::In(Err(e)) => self.shown = Shown { trouble: Some(e), ..Shown::default() },
            Came::Out(Ok(())) => {}
            Came::Out(Err(_)) => self.shown.said = Some("You are signed out on this Mac, and nothing of it is kept here. The service couldn't be told."),
            Came::Leaves(me) => self.shown = Shown { who: Who::In(me), deleting: Some(String::new()), ..Shown::default() },
            Came::Deleted(Ok(())) => {
                self.shown = Shown { said: Some(Trouble::Deleted.text()), ..Shown::default() };
                news = Some(false);
            }
            Came::Deleted(Err(Trouble::SignedOut)) => {
                self.shown = Shown { trouble: Some(Trouble::SignedOut), ..Shown::default() };
                news = Some(false);
            }
            Came::Deleted(Err(Trouble::Unsure)) => news = self.unsure(backend),
            Came::Deleted(Err(e)) => self.shown.trouble = Some(e),
        }
        news
    }

    /// Nobody knows whether the account is deleted.
    fn unsure(&mut self, backend: &Backend) -> Option<bool> {
        (self.shown.trouble, self.shown.deleting) = (Some(Trouble::Unsure), None);
        if backend.account().signed_in() {
            return None;
        }
        self.shown.who = Who::Out;
        Some(false)
    }

    /// Whether somebody is signed in after it, if that is news.
    pub fn act(&mut self, click: Click, backend: &Backend) -> Option<bool> {
        if self.still || self.shown.busy {
            return None;
        }
        let b = backend.clone();
        match click {
            Click::SignIn => {
                self.stop = Arc::default();
                let (stop, open) = (self.stop.clone(), self.open.clone());
                self.shown = Shown { who: Who::SigningIn, ..Shown::default() };
                let browse = move |url: &str| browse(b.account().service(), url, &*open);
                let backend = backend.clone();
                self.doing = Some(Desk::off(move || {
                    let r = backend.account().sign_in(&browse, PATIENCE, &stop);
                    if r.is_ok() {
                        backend.tell_agreed();
                    }
                    Came::In(r)
                }));
            }
            // It says when it has.
            Click::Cancel if self.shown.who == Who::SigningIn => self.stop.store(true, SeqCst),
            Click::Cancel => self.shown.deleting = None,
            Click::SignOut => {
                self.asked = None;
                self.shown = Shown { busy: true, ..Shown::default() };
                self.doing = Some(Desk::off(move || Came::Out(b.sign_out())));
                return Some(false);
            }
            Click::AskToDelete if self.shown.who == Who::In(Me::default()) => {
                (self.asked, self.shown.trouble) = (None, None);
                self.doing = Some(Desk::off(move || match b.who_leaves() {
                    Ok(me) => Came::Leaves(me),
                    Err(Trouble::Deleted) => Came::Deleted(Ok(())),
                    Err(e) => Came::Deleted(Err(e)),
                }));
            }
            Click::AskToDelete => (self.shown.deleting, self.shown.trouble) = (Some(String::new()), None),
            Click::Delete => {
                let (Who::In(me), Some(typed)) = (self.shown.who.clone(), self.shown.deleting.clone()) else { return None };
                (self.asked, self.shown.busy, self.shown.trouble) = (None, true, None);
                self.unsure = Arc::default();
                let unsure = self.unsure.clone();
                self.doing = Some(Desk::off(move || {
                    Came::Deleted(b.delete_or_ask(&me, &typed, &|| {
                        unsure.store(true, SeqCst);
                        crate::app::wake();
                    }))
                }));
            }
            Click::Again => {
                if !backend.unsure() {
                    self.shown.trouble = None;
                }
                // Whether it is deleted belongs to deleting it: see `notice`.
                return Some(self.look(backend, if backend.unsure() { Backend::who_leaves } else { Backend::me }));
            }
        }
        None
    }

    /// For the window's self-test: one of the states, by name.
    pub fn for_test(&mut self, how: &str) {
        let me = |left| Who::In(Me { id: "user-1".into(), email: "me@example.com".into(), interviews_left: left });
        let of = |who| Shown { who, ..Shown::default() };
        self.still = true;
        self.shown = match how {
            "waiting" => of(Who::SigningIn),
            "in" => of(me(5)),
            "none" => of(me(0)),
            "limit" => Shown { trouble: Some(Trouble::DailyLimit), ..of(me(5)) },
            "offline" => Shown { trouble: Some(Trouble::NoConnection), ..of(Who::In(Me::default())) },
            "delete" => Shown { deleting: Some("me@example.com".into()), ..of(me(5)) },
            "running" => Shown { deleting: Some(String::new()), running: true, ..of(me(5)) },
            "unsure" => Shown { trouble: Some(Trouble::Unsure), ..of(me(5)) },
            "late" => Shown { trouble: Some(Trouble::Late), ..Shown::default() },
            "untold" => Shown { said: Some("You are signed out on this Mac, and nothing of it is kept here. The service couldn't be told."), ..Shown::default() },
            "long" => of(Who::In(Me { email: "somebody-with-a-rather-long-name@a-department.example.com".into(), interviews_left: 128, ..Me::default() })),
            _ => of(Who::Out),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::super::score_view::tests::{Seen, Window, all, chinese, neat_but};
    use super::super::*;
    use super::{Click, Service, Shown, Who, browse, show};
    use crate::interview::Who as Speaker;
    use crate::interview::account::Me;
    use crate::interview::fake::{Fake, Plan as Fails};
    use crate::interview::service::Trouble;

    /// What may be in English.
    const NAMES: [&str; 7] = ["Google", "Mac", "AI", "Email", "me@example.com", LONG, "OpenWhy"];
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

    /// The window of somebody who isn't signed in, whose browser is `f`; and what
    /// that was given.
    fn at_the_door(f: &Arc<Fake>) -> (State, Arc<std::sync::Mutex<Vec<String>>>) {
        let mut st = window(Some(f.backend()));
        let seen = Arc::new(std::sync::Mutex::new(vec![]));
        let (browser, urls) = (f.clone(), seen.clone());
        st.account.open = Arc::new(move |url: &str| {
            urls.lock().unwrap().push(url.to_string());
            let _ = browser.browse(url);
        });
        st.refresh();
        (st, seen)
    }

    /// Clicks on this in the account's card.
    fn press(w: &mut Window, st: &mut State, label: &str) {
        let seen = w.settled(|ui| body(ui, "claude", |ui| claude(ui, st)));
        let at = seen.iter().find(|(_, g, _)| g.text() == label).unwrap_or_else(|| panic!("no {label}: {}", all(&seen))).0.center();
        w.click(at, |ui| body(ui, "claude", |ui| claude(ui, st)));
    }

    #[test]
    fn the_buttons_sign_in_out_and_delete() {
        let f = Arc::new(Fake::new());
        let (mut st, urls) = at_the_door(&f);
        let mut w = Window::new(360.0, 9000.0);
        press(&mut w, &mut st, "登入");
        once(&mut w, &mut st, "還有 5 場");
        assert!(st.has_key && f.kept().is_some());
        let urls = urls.lock().unwrap().clone();
        assert!(urls.len() == 1 && urls[0].starts_with(&format!("{}/v1/auth/start?challenge=", f.url)), "{urls:?}");
        press(&mut w, &mut st, "登出");
        assert!(!st.has_key, "at once");
        once(&mut w, &mut st, "用瀏覽器以 Google 帳號登入");
        let t0 = Instant::now();
        while f.asked("logout").is_empty() || st.account.shown.busy {
            assert!(t0.elapsed() < Duration::from_secs(5));
            page(&mut w, &mut st, false);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(f.kept().is_none() && !page(&mut w, &mut st, false).contains("連不上服務"));
        // Once more, to delete it: it asks, takes only the address, and can be left.
        press(&mut w, &mut st, "登入");
        once(&mut w, &mut st, "還有 5 場");
        press(&mut w, &mut st, "刪除帳號");
        once(&mut w, &mut st, "請輸入 me@example.com 確認");
        press(&mut w, &mut st, "取消");
        assert!(!page(&mut w, &mut st, false).contains(FOR_GOOD));
        press(&mut w, &mut st, "刪除帳號");
        press(&mut w, &mut st, FOR_GOOD);
        assert!(f.asked("delete").is_empty(), "nothing was typed");
        st.account.shown.deleting = Some("me@example.com".into());
        press(&mut w, &mut st, FOR_GOOD);
        let text = once(&mut w, &mut st, "帳號已刪除。");
        assert!(text.contains("登入") && !st.has_key && f.asked("delete").len() == 1 && f.kept().is_none(), "{text}");
    }

    #[test]
    fn signing_in_can_be_given_up() {
        let f = Arc::new(Fake::new());
        let (mut st, _) = at_the_door(&f);
        // The browser never comes back.
        st.account.open = Arc::new(|_| {});
        let mut w = Window::new(360.0, 9000.0);
        press(&mut w, &mut st, "登入");
        once(&mut w, &mut st, WAIT);
        // Opening the window again doesn't change that.
        st.refresh();
        assert!(page(&mut w, &mut st, false).contains(WAIT));
        press(&mut w, &mut st, "取消");
        let text = once(&mut w, &mut st, "已取消登入。");
        assert!(text.contains("用瀏覽器以 Google 帳號登入") && !st.has_key && f.asked("token").is_empty(), "{text}");
    }

    #[test]
    fn signing_out_works_without_a_connection_and_says_so() {
        let f = Fake::new();
        f.signed_in();
        let away = Backend::new(crate::interview::account::Account::new(Service::at("http://127.0.0.1:1").unwrap(), f.store(), f.now()), f.file());
        let mut st = window(Some(away));
        st.refresh();
        let mut w = Window::new(360.0, 9000.0);
        // Nobody can say who it is; the way out is there.
        let text = once(&mut w, &mut st, "連不上服務");
        assert!(st.has_key && !text.contains("用瀏覽器以 Google"), "{text}");
        press(&mut w, &mut st, "登出");
        let text = once(&mut w, &mut st, "這台 Mac 已登出，登入資料也已清除；但沒能通知服務。");
        assert!(text.contains("登入") && !st.has_key && f.kept().is_none(), "{text}");
    }

    #[test]
    fn the_browser_only_gets_the_services_address() {
        let service = Service::at("https://api.example.com").unwrap();
        let opened = std::cell::RefCell::new(vec![]);
        let open = |url: &str| opened.borrow_mut().push(url.to_string());
        for bad in ["https://api.example.com.evil.example/v1/auth/start?a", "https://evil.example/v1/auth/start?a", "http://api.example.com/v1/auth/start?a", "https://api.example.com/other", "file:///etc/hosts", ""] {
            assert!(browse(&service, bad, &open).is_err(), "{bad}");
        }
        assert!(opened.borrow().is_empty());
        browse(&service, "https://api.example.com/v1/auth/start?a", &open).unwrap();
        assert_eq!(opened.into_inner(), ["https://api.example.com/v1/auth/start?a"]);
    }

    /// No dollars, no limit, no key: it isn't their money.
    fn free(what: &str, text: &str) {
        for no in ["US$", "花費", "費用", "收費", "計費", "上限請", "每月", "本月", "金鑰", "Console", "cost", "price", "API key", "month"] {
            assert!(!text.contains(no), "{what} says {no}: {text}");
        }
        assert!(text.len() > 30, "{what}: {text}");
    }

    #[test]
    fn with_a_service_no_page_says_anything_about_money() {
        use crate::interview::coach::{Answer, Point};
        use crate::interview::score::Why;
        let f = Fake::new();
        for english in [false, true] {
            let w = || if english { Window::english(360.0, 9000.0) } else { Window::new(360.0, 9000.0) };
            for signed_in in [false, true] {
                let mut st = window(Some(if signed_in { f.ready() } else { Fake::new().backend() }));
                st.job = "虛構的職缺：門市營運主管".into();
                st.has_key = signed_in;
                free("the page before an interview", &all(&w().settled(|ui| prepare(ui, &mut st))));
                let text = "虛構的履歷：在門市排班三年，也帶過新人。";
                st.import = Some(Importing { masked: Some(0), text: text.into(), ..Importing::new(Into::Cards) });
                free("the import", &all(&w().settled(|ui| importing(ui, &mut st))));
                let mut i = Importing::remembered();
                i.memory.as_mut().unwrap().change().pasted.text = text.into();
                i.send();
                i.settle();
                st.import = Some(i);
                let last = all(&w().settled(|ui| importing(ui, &mut st)));
                assert!(last.contains("全文到這裡結束") || last.contains("This is the end of the text."), "{last}");
                free("the last page of an AI's memory", &last);
                for resume in ["", text] {
                    st.checking = Some(Checking::new(resume));
                    free("the check", &all(&w().settled(|ui| checking(ui, &mut st))));
                }
                // While it runs, whatever happens.
                for ai in [Ai::Ready, Ai::Failed(Trouble::NoConnection.text().into()), Ai::Stopped(Trouble::DailyLimit.text().into())] {
                    let c = coach::Shown { ai, free: true, answer: Some(Answer { question: "你怎麼排班？".into(), points: vec![Point { text: "先看來客數".into(), source: "帶團隊".into(), made: false, screen: false, idea: false, guess: false }], ..Answer::default() }), ..coach::Shown::default() };
                    let text = all(&w().settled(|ui| body(ui, "ai", |ui| ai_of(ui, &c))));
                    free("an answer", &text);
                    assert!(!text.contains("Claude"), "what the service is about says it all: {text}");
                }
                // A practice is over.
                let line = |who, text: &str, start| Line { who, text: text.into(), start, ..Line::default() };
                st.live = Some(Interview::practiced_for_test(vec!["你怎麼排班？".into()], vec![0.0], vec![line(Speaker::Them, "你怎麼排班？", 1.0), line(Speaker::Me, "我先看前四週的來客數再排人", 4.0)]));
                let log = st.live.as_ref().unwrap().log().clone();
                free("after a practice", &all(&w().settled(|ui| running(ui, &mut st, &log))));
                for why in [Why::Refused(Trouble::Unavailable.text().into()), Why::Late] {
                    free("no score", &all(&w().settled(|ui| body(ui, "score", |ui| assert!(!score_view::show(ui, &score::State::Failed(why.clone()), Some(0.03), None))))));
                }
                free("the score", &all(&w().settled(|ui| body(ui, "score", |ui| assert!(!score_view::show(ui, &score::State::Working, Some(0.03), None))))));
                for mic in [Status::Granted, Status::NotDetermined, Status::Denied] {
                    free("before a practice", &all(&w().settled(|ui| body(ui, "before", |ui| score_view::ahead(ui, mic, "職缺", true)))));
                }
            }
        }
    }

    fn ai_of(ui: &mut Ui, c: &coach::Shown) {
        suggested(ui, c, &[]);
    }

    /// As it was before there was a service, and so it stays.
    #[test]
    #[cfg_attr(service, ignore = "only of a build with one's own key")]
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

    #[test]
    fn a_deletion_that_nobody_knows_about_is_looked_into() {
        for done in [true, false] {
            let f = Arc::new(Fake::new());
            f.signed_in();
            let mut st = window(Some(f.backend()));
            st.refresh();
            let mut w = Window::new(360.0, 9000.0);
            once(&mut w, &mut st, "還有 5 場");
            press(&mut w, &mut st, "刪除帳號");
            st.account.shown.deleting = Some("me@example.com".into());
            f.plan("delete", &[if done { Fails::Lose } else { Fails::Drop }]);
            f.always("me", Fails::Say(503, "unavailable", None));
            press(&mut w, &mut st, FOR_GOOD);
            once(&mut w, &mut st, "帳號可能已經刪除");
            let t0 = Instant::now();
            while st.account.shown.busy {
                assert!(t0.elapsed() < Duration::from_secs(8));
                assert!(page(&mut w, &mut st, false).contains("帳號可能已經刪除"), "also while it asks");
                std::thread::sleep(Duration::from_millis(20));
            }
            let text = page(&mut w, &mut st, false);
            assert!(!text.contains("帳號已刪除") && !text.contains("還有 5 場") && text.contains("登出"), "{text}");
            f.always("me", Fails::Pass);
            press(&mut w, &mut st, "再試一次");
            let text = once(&mut w, &mut st, if done { "帳號已刪除。" } else { "還有 5 場" });
            assert!(!text.contains("可能已經刪除") && st.has_key != done, "{text}");
        }
    }

    const BY_WAY: [&str; 2] = ["內容會先經過 OpenWhy 的服務再送給 Claude；服務不保存題目、回答與履歷。", "It goes to OpenWhy's service first, then to Claude. The service doesn't keep your questions, answers or resume."];

    /// Wherever it says that something goes to Claude.
    #[test]
    fn with_a_service_it_says_which_way_it_goes() {
        let f = Fake::new();
        for (free, english) in [(true, false), (true, true), (false, false), (false, true)] {
            let w = || if english { Window::english(360.0, 9000.0) } else { Window::new(360.0, 9000.0) };
            let mut st = window(free.then(|| f.ready()));
            (st.has_key, st.job) = (true, "虛構的職缺：門市營運主管".into());
            st.unfolded = true;
            let check = |what: &str, text: String, times: usize| {
                let n = text.matches(BY_WAY[english as usize]).count();
                assert!(if free { n == times } else { n == 0 && !["OpenWhy 的服務", "OpenWhy's service"].iter().any(|s| text.contains(s)) }, "{what}: {n} times in {text}");
            };
            // The job, both that they agree to, the practice, and the six questions.
            check("the page before an interview", all(&w().settled(|ui| prepare(ui, &mut st))), 5);
            let text = "虛構的履歷：在門市排班三年，也帶過新人。";
            st.import = Some(Importing { masked: Some(0), text: text.into(), ..Importing::new(Into::Cards) });
            check("the import", all(&w().settled(|ui| importing(ui, &mut st))), 1);
            let mut i = Importing::remembered();
            i.memory.as_mut().unwrap().change().pasted.text = text.into();
            i.send();
            i.settle();
            st.import = Some(i);
            check("the last page of an AI's memory", all(&w().settled(|ui| importing(ui, &mut st))), 1);
            st.checking = Some(Checking::new(text));
            check("the check", all(&w().settled(|ui| checking(ui, &mut st))), 1);
            for mic in [Status::Granted, Status::NotDetermined] {
                check("the score", all(&w().settled(|ui| body(ui, "before", |ui| score_view::ahead(ui, mic, "職缺", free)))), 1);
            }
            st.facts.free = free;
            check("my memory", all(&w().settled(|ui| body(ui, "facts", |ui| facts_view::list(ui, &mut st.facts, &st.cards)))), 1);
        }
    }

    #[test]
    fn deleting_says_what_the_law_keeps() {
        for (english, kept, not) in [(false, "付款與發票紀錄依法保留", "所有資料"), (true, "Records of payments and invoices are kept", "everything")] {
            let mut w = if english { Window::english(360.0, 900.0) } else { Window::new(360.0, 900.0) };
            let mut s = Shown { deleting: Some(String::new()), ..of(me(5)) };
            let text = all(&w.settled(|ui| body(ui, "account", |ui| _ = show(ui, &mut s))));
            assert!(text.contains(kept) && !text.contains(not), "{text}");
        }
    }

    #[test]
    fn going_on_is_a_button_that_says_what_it_takes() {
        let c = |offer| coach::Shown { ai: Ai::Stopped(Trouble::Conflict.text().into()), free: true, offer, ..coach::Shown::default() };
        for (offer, label, on) in [(coach::Offer::Open, "繼續建議（會再用 1 場）", true), (coach::Offer::Taken, "正在重新連線…", false)] {
            let mut w = Window::new(360.0, 600.0);
            let seen = w.settled(|ui| body(ui, "ai", |ui| suggested(ui, &c(offer), &[])));
            neat_but(&seen, 360.0, &NAMES);
            let at = seen.iter().find(|(_, g, _)| g.text() == label).unwrap_or_else(|| panic!("no {label}: {}", all(&seen))).0.center();
            let mut more = false;
            w.click(at, |ui| body(ui, "ai", |ui| more |= suggests(ui, &c(offer), &[])));
            assert_eq!(more, on);
        }
        let text = all(&Window::new(360.0, 600.0).settled(|ui| body(ui, "ai", |ui| suggested(ui, &c(coach::Offer::No), &[]))));
        assert!(!text.contains("繼續建議"), "{text}");
    }
}
