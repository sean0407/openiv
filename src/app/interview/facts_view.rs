//! The person's memory in the interview window: what they said that could be
//! remembered, the list of what is, and where a suggestion got it from. What
//! counts and what is kept is in `interview::facts`.
//!
//! The window holds one [`Desk`] (`State::facts`). It reads the file when the
//! window opens ([`Desk::refresh`], in `State::refresh`) and when an interview or
//! a practice is about to start or its questions are made ([`Desk::material`]),
//! never in between: not in every frame, and not while an interview runs.
//!
//! - **After an interview** ([`after`], in `running`, below the score and the
//!   review, for a practice and for a real one): nothing at all unless `facts::may`. Then a card with a button and,
//!   before it is pressed, what goes to Claude and what it costs at most. While
//!   Claude reads, one line. Then each possible fact in a card of its own, marked
//!   "To confirm": a field with Claude's words to change, below it the whole line
//!   that the person said, and the two buttons. Nothing is ticked beforehand and
//!   there is no button for all of them. Each says that Claude put it in its own
//!   words and is to be held against the line below it; and above the first one it
//!   says not to remember other people's private details or company secrets, which
//!   OpenWhy can't tell. What clashes stands right there, with the
//!   other line. A confirmed one becomes one line, one that is left out too. If it
//!   can't be remembered it says why, and what they typed is still there.
//!   Leaving (New Interview, closing the window) forgets what isn't confirmed.
//!   While Claude reads it says so beforehand: leaving stops it, what it cost so
//!   far counts (in the month's book too), and nothing is kept.
//! - **An answer that was cut off** (`State::Done(false)`) isn't like a whole one:
//!   it says that there may be more, also if nothing was found ("found nothing"
//!   would be wrong). What came is decided first; until then it only says that one
//!   can try again after that. Then there is "Try Again", with what that costs at
//!   most. So it is if Claude failed. Pressing it searches at once, as the price is
//!   there; what is remembered or was left out doesn't come up a second time.
//! - **Before an interview** ([`row`], in `prepare`, below the cards): how many
//!   are remembered, and a button that opens the list (`Desk::open`); or why the
//!   file can't be read. It never holds up the start.
//! - **The list** ([`list`], a page like the saved interviews, with Back): each
//!   with its text, where it is from, the line that was said, what clashes and
//!   that it isn't used until then, "Change" and "Delete…". Deleting takes a
//!   second click, as everywhere (`delete_button`); "Delete All…" too, and it is
//!   there for a damaged or newer file as well, when nothing else is.
//! - **A saved interview** ([`also`], in `saved`): if facts are from it
//!   (`Fact::at` and `practice` are its own), a switch above Delete, off, to delete
//!   them with it. "Delete All…" of the saved ones never deletes facts. Wherever an
//!   interview is deleted (this one, all, and the one that just ended, in `kept`),
//!   it says between the first click and the second that what is remembered isn't
//!   deleted with it, and where to do that: for one, if facts are from it and the
//!   switch is off; for all, if there are any. If the file can't be read it says
//!   that instead, whatever is deleted.
//! - **During an interview** ([`sources`], in `ai`, instead of the one that is
//!   there): below the answer a fact says which interview it is from; two facts
//!   from two interviews are two lines. A card stays as it is. Right below the
//!   sentence, where a card says "Your card: …" (`card_says`), a fact says "From
//!   your memory: …".
//! - **Without cards, but with facts** (`practicing`): facts that will go along
//!   count as cards. One can start with nothing else, and nothing says that there
//!   are no cards or no suggestions. Facts that aren't used (they clash) don't.
//!
//! In Chinese, below each English key ("You said: “{}”", "View", "Save", "Cancel",
//! "Leave Out", "Left out: {}", "Delete…", "Delete for good?", "Delete All…",
//! "Delete all for good?", "Try Again" and "Claude didn't answer: {}" are there):
//!
//! ```text
//! My memory
//! 我的記憶
//! What did you say that is worth remembering?
//! 這次說的，有哪些值得記住？
//! Look for Facts
//! 找出事實
//! Only what you said goes to Claude, not what they said or asked. It costs at most US${}. Nothing is remembered until you confirm it.
//! 只把你說的話送給 Claude，不送對方說的話和題目。最多花費 US${}。你確認之前，什麼都不會記住。
//! Claude is going through what you said…
//! Claude 正在看你說過的話…
//! These are only possible facts. Confirm what really happened: what you read aloud from a suggestion may be here too. What you don't confirm is gone when you leave.
//! 這些只是可能的事實，真的發生過才確認；你照著建議唸的話也可能在裡面。沒確認的，離開後就清除。
//! To confirm
//! 待確認
//! This Is True, Remember It
//! 這是真的，記住
//! Remembered: {}
//! 已記住：{}
//! Claude found nothing new to remember.
//! 沒有找到新的、值得記住的事。
//! {} were left out: they don't match what you said.
//! 略過 {} 則：和你說的話對不上。
//! Some of what you said wasn't sent: there was too much, or what they said was in the same line.
//! 有些你說的話沒有送出：內容太多，或同一句裡夾著對方說的話。
//! Lines that looked like a password or private details and weren't sent to the AI: {}
//! 有 {} 行像密碼或個資，沒有送給 AI。
//! Please don't remember other people's private details or company secrets. OpenWhy can't tell them.
//! 別人的個資和公司機密請不要記住，OpenWhy 判斷不出來。
//! Claude put this in its own words. Compare it with what you said.
//! 這句是 AI 改寫，請對照你說的話。
//! Claude didn't finish, so some facts may be missing.
//! Claude 沒有說完，可能少了一些。
//! Once you have decided on the ones above, you can try again.
//! 上面的都處理完，就可以再試一次。
//! If you leave now it stops: what it cost so far counts, and nothing it found is kept.
//! 現在離開就會停止：已花的費用照算，找到的不會保留。
//! What is remembered isn't deleted with it. To delete that, go to “My memory” on the page before an interview.
//! 記住的事實不會一起刪。要刪，請到準備面試那一頁的「我的記憶」。
//! The memory file can't be read, and what is remembered isn't deleted with it. To delete that, go to “My memory” on the page before an interview and press “Delete All…”.
//! 記憶檔讀不出來，記住的事實不會一起刪。要刪，請到準備面試那一頁的「我的記憶」，按「全部刪除…」。
//! From your memory: {}
//! 你的記憶：{}
//! The numbers don't agree
//! 數字不一致
//! Your card “{}” says: {}
//! 經歷卡「{}」寫的是：{}
//! Remembered from another time: {}
//! 另一次記住的是：{}
//! It isn't used until you change one of them, or press “Both Are Right” in My memory.
//! 先不會用在建議裡，等你改成一致，或在「我的記憶」按「兩個都對」。
//! Both Are Right
//! 兩個都對
//! {} facts remembered
//! 已記住 {} 條
//! Nothing is remembered yet. After a practice you can look for facts in what you said.
//! 還沒有記住任何事。練習結束後，可以從你說的話裡找。
//! Kept only on this Mac, not in Time Machine. The ones that fit go to Claude with your cards when you practice and in the interview.
//! 只存在這台 Mac，不進 Time Machine 備份。練習和面試時，相關的會和經歷卡一起送給 Claude。
//! Deleting one here changes neither a saved interview nor a card that says the same.
//! 在這裡刪除，不會動到存下的面試，或寫著同一件事的經歷卡。
//! From the practice on {}
//! 來自 {} 的練習
//! From the interview on {}
//! 來自 {} 的面試
//! Change
//! 修改
//! Also delete its {} facts
//! 一併刪除記住的 {} 條
//! ```
//!
//! Every text is wrapped, none cut short, at 360 and at 460 points, and the last
//! button can be reached in the smallest window (360 x 420). A long fact, a long
//! line and a long title are shown whole.
//!
//! What `State` does with it: `start` and `practice` give `Plan::cards` from
//! [`Desk::material`]; the questions and the review, and what they cost at most,
//! get the same cards, never `State::cards` alone. The review reads the file anew
//! when it is pressed ([`Desk::anew`]): a fact that another window deleted
//! meanwhile doesn't go. `sent` stays, as the last answer still counts on it;
//! the switch of a saved interview is off again for each one; `again` calls
//! [`Desk::again`]. A file that can't be read is no reason not to start.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use egui::{Button, Color32, Label, RichText, TextEdit, Ui, vec2};

use super::{GREEN, ORANGE, by_way, delete_button, heading, label, priced, silent};
use crate::app::theme::{self, BODY, SECONDARY};
use crate::app::widgets as w;
use crate::i18n::{t, tf};
use crate::interview::cards::Card;
use crate::interview::coach::{Answer, Setup};
use crate::interview::facts::{self, Clash, Fact, Found, Known, New, Store, Trouble, With};
use crate::interview::import::State;
use crate::interview::once::Running;
use crate::interview::{Agreed, Log};

/// What the window has of it.
pub(super) struct Desk {
    pub store: Store,
    /// As they were when the file was last read; none if it couldn't be.
    pub facts: Vec<Fact>,
    /// Why it couldn't be read, or what they last wanted couldn't be done.
    pub trouble: Option<Trouble>,
    /// The list is open.
    pub open: bool,
    /// The cards that the last interview got.
    pub sent: Vec<Card>,
    /// The saved interview (`Past::at` and `practice`) that takes its facts along
    /// when it is deleted.
    pub along: Option<(i64, bool)>,
    /// Claude looks for facts in the interview that is over.
    search: Option<Running<Found>>,
    /// What it found, and what became of it; first what came of the searches
    /// before, all of it decided.
    items: Vec<Item>,
    before: usize,
    /// It isn't their money: see `service`.
    pub free: bool,
    /// What looking costs at most.
    most: Option<f64>,
    edit: Option<Edit>,
    /// Delete was clicked once: the fact, or `ALL`.
    sure: Option<u64>,
    known: RefCell<Option<Made<Known>>>,
    clashing: RefCell<Option<Made<Vec<Vec<Clash>>>>>,
    with: RefCell<Option<Made<Vec<Card>>>>,
}

/// One that Claude found.
struct Item {
    new: New,
    /// As they changed it.
    text: String,
    trouble: Option<Trouble>,
    /// What became of it; nothing yet.
    done: Option<Become>,
}

enum Become {
    Remembered,
    LeftOut,
}

/// A fact of the list that is being changed.
struct Edit {
    id: u64,
    text: String,
    trouble: Option<Trouble>,
}

/// What was made of these cards and facts: too much for every frame.
struct Made<T> {
    cards: Vec<Card>,
    facts: Vec<Fact>,
    job: String,
    it: Rc<T>,
}

/// The one that was made, or a new one if something is different by now.
fn made<T>(last: &RefCell<Option<Made<T>>>, cards: &[Card], facts: &[Fact], job: &str, make: impl FnOnce() -> T) -> Rc<T> {
    let mut last = last.borrow_mut();
    if let Some(m) = last.as_ref().filter(|m| m.cards == cards && m.facts == facts && m.job == job) {
        return m.it.clone();
    }
    let it = Rc::new(make());
    *last = Some(Made { cards: cards.to_vec(), facts: facts.to_vec(), job: job.into(), it: it.clone() });
    it
}

/// For `Desk::sure`: no fact has it.
const ALL: u64 = 0;

impl Desk {
    pub fn new(store: Store) -> Desk {
        Desk {
            free: false,
            store,
            facts: vec![],
            trouble: None,
            open: false,
            sent: vec![],
            along: None,
            search: None,
            items: vec![],
            before: 0,
            most: None,
            edit: None,
            sure: None,
            known: RefCell::default(),
            clashing: RefCell::default(),
            with: RefCell::default(),
        }
    }

    /// Reads the file.
    pub fn refresh(&mut self) {
        (self.facts, self.trouble) = match self.store.load() {
            Ok(f) => (f, None),
            Err(e) => (vec![], Some(e)),
        };
    }

    /// The cards for what is about to start, with the facts as they are on the
    /// disk now; also in `sent`.
    pub fn material(&mut self, cards: &[Card], job: &str) -> Vec<Card> {
        self.refresh();
        self.sent = self.cards(cards, job);
        self.sent.clone()
    }

    /// The cards for a review, with the facts as they are on the disk now. What
    /// the interview got stays in `sent`.
    pub fn anew(&mut self, cards: &[Card], job: &str) -> Vec<Card> {
        self.refresh();
        self.cards(cards, job)
    }

    /// The same without reading the file, for what it would cost.
    pub fn cards(&self, cards: &[Card], job: &str) -> Vec<Card> {
        made(&self.with, cards, &self.facts, job, || facts::with(cards, &self.facts, job)).to_vec()
    }

    /// The interview is gone, and with it what wasn't confirmed.
    pub fn again(&mut self) {
        (self.search, self.most, self.along) = (None, None, None);
        (self.items, self.before) = (vec![], 0);
        self.sent.clear();
        self.close();
    }

    /// Back from the list.
    pub fn close(&mut self) {
        (self.open, self.edit, self.sure) = (false, None, None);
    }

    /// Shows what is on the disk after this was done, or why it wasn't.
    fn did(&mut self, r: Result<(), Trouble>) {
        self.refresh();
        self.trouble = r.err().or(self.trouble.take());
    }

    /// Deletes these. What went wrong, if it did.
    pub fn forget(&mut self, ids: &[u64]) -> Option<String> {
        let r = self.store.remove(ids);
        let problem = r.as_ref().err().map(why);
        self.did(r);
        problem
    }

    fn known(&self, cards: &[Card]) -> Rc<Known> {
        made(&self.known, cards, &self.facts, "", || Known::new(cards, &self.facts))
    }
}

fn why(e: &Trouble) -> String {
    tf(e.says(), &[&e.what()])
}

fn text(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) {
    ui.add(Label::new(RichText::new(s).size(size).color(color)).wrap());
}

/// How many lines had something in them that didn't go, below what came of the
/// others. The review says it, too. The text itself has them still.
pub(super) fn not_sent(ui: &mut Ui, lines: usize) {
    if lines > 0 {
        small(ui, tf("Lines that looked like a password or private details and weren't sent to the AI: {}", &[&lines]));
    }
}

fn small(ui: &mut Ui, s: impl Into<String>) {
    text(ui, s, SECONDARY + 1.0, theme::pal(ui).secondary);
}

fn problem(ui: &mut Ui, s: impl Into<String>) {
    text(ui, s, SECONDARY + 1.0, ORANGE);
}

/// As high as its text.
fn field(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, s: &mut String) {
    ui.add(TextEdit::multiline(s).id_salt(id).desired_rows(1).char_limit(600).margin(vec2(8.0, 4.0)).desired_width(ui.available_width()));
}

/// The numbers that don't agree, each with the other line.
fn disagrees(ui: &mut Ui, all: &[Clash]) {
    ui.add_space(4.0);
    ui.add(Label::new(RichText::new(t("The numbers don't agree")).font(theme::semibold(SECONDARY + 1.0)).color(ORANGE)).wrap());
    for c in all {
        let line = match &c.with {
            With::Card(title) => tf("Your card “{}” says: {}", &[title, &c.line]),
            With::Fact(_) => tf("Remembered from another time: {}", &[&c.line]),
        };
        text(ui, line, SECONDARY + 1.0, theme::pal(ui).text);
    }
    w::hint(ui, "It isn't used until you change one of them, or press “Both Are Right” in My memory.");
}

/// After an interview. `agreed` is what was agreed to for it.
pub(super) fn after(ui: &mut Ui, d: &mut Desk, agreed: Option<Agreed>, log: &Log, cards: &[Card], has_key: bool, setup: impl FnOnce() -> Setup) {
    let Some(agreed) = agreed.filter(|a| facts::may(*a, log)) else { return };
    label(ui, "What did you say that is worth remembering?");
    // Going over all of the text takes too long for every frame.
    let (free, most) = (d.free, *d.most.get_or_insert_with(|| facts::most(log)));
    let Some(search) = &d.search else {
        w::card(ui, |ui| {
            let says = ["Only what you said goes to Claude, not what they said or asked. It costs at most US${}. Nothing is remembered until you confirm it.", "Only what you said goes to Claude, not what they said or asked. Nothing is remembered until you confirm it."];
            w::hint(ui, &priced(free, says, &[], || most));
            if ui.add_enabled(has_key, Button::new(t("Look for Facts"))).clicked() {
                d.search = facts::find(setup, agreed, log, &d.facts, Arc::new(crate::app::wake));
            }
        });
        ui.add_space(12.0);
        return;
    };
    let (found, state) = search.now();
    for new in found.news.iter().skip(d.items.len() - d.before) {
        d.items.push(Item { text: new.text().into(), new: new.clone(), trouble: None, done: None });
    }
    if state == State::Working {
        text(ui, t("Claude is going through what you said…"), SECONDARY + 1.0, theme::accent());
        small(ui, t(if free { "If you leave now it stops, and nothing it found is kept." } else { "If you leave now it stops: what it cost so far counts, and nothing it found is kept." }));
    }
    if !d.items.is_empty() {
        small(ui, t("These are only possible facts. Confirm what really happened: what you read aloud from a suggestion may be here too. What you don't confirm is gone when you leave."));
        ui.add_space(4.0);
        small(ui, t("Please don't remember other people's private details or company secrets. OpenWhy can't tell them."));
        ui.add_space(6.0);
    }
    let known = d.known(cards);
    let mut remembered = false;
    for (i, item) in d.items.iter_mut().enumerate() {
        match item.done {
            Some(Become::Remembered) => text(ui, tf("Remembered: {}", &[&item.text]), BODY, GREEN),
            Some(Become::LeftOut) => small(ui, tf("Left out: {}", &[&item.text])),
            None => w::card(ui, |ui| remembered |= possible(ui, i, item, &known, &d.store)),
        }
        ui.add_space(8.0);
    }
    if remembered {
        d.refresh();
    }
    if found.dropped > 0 {
        small(ui, tf("{} were left out: they don't match what you said.", &[&found.dropped]));
    }
    not_sent(ui, found.private);
    if found.cut {
        small(ui, t("Some of what you said wasn't sent: there was too much, or what they said was in the same line."));
    }
    let whole = match &state {
        State::Working | State::Done(true) => true,
        State::Done(false) => {
            problem(ui, t("Claude didn't finish, so some facts may be missing."));
            false
        }
        State::Failed(e) => {
            problem(ui, silent(e));
            false
        }
    };
    if state == State::Done(true) && found.news.is_empty() {
        small(ui, t("Claude found nothing new to remember."));
    } else if !whole && d.items.iter().any(|i| i.done.is_none()) {
        // What came is theirs to decide first.
        small(ui, t("Once you have decided on the ones above, you can try again."));
    } else if !whole {
        if !free {
            small(ui, priced(free, ["Another try costs at most US${}."; 2], &[], || most));
        }
        if ui.add_enabled(has_key, Button::new(t("Try Again"))).clicked() {
            // As Claude put them, too: it may say the same once more.
            let known: Vec<Fact> = d.facts.iter().cloned().chain(d.items.iter().map(|i| i.new.fact(i.new.text()))).collect();
            d.before = d.items.len();
            d.search = facts::find(setup, agreed, log, &known, Arc::new(crate::app::wake));
        }
    }
    ui.add_space(12.0);
}

/// One that waits for their yes or no. Returns whether it is remembered now.
fn possible(ui: &mut Ui, i: usize, item: &mut Item, known: &Known, store: &Store) -> bool {
    ui.label(RichText::new(t("To confirm")).font(theme::semibold(SECONDARY + 1.0)).color(ORANGE));
    field(ui, ("possible", i), &mut item.text);
    small(ui, t("Claude put this in its own words. Compare it with what you said."));
    small(ui, tf("You said: “{}”", &[&item.new.said()]));
    let clashes = known.clashes(&item.new.fact(&item.text));
    if !clashes.is_empty() {
        disagrees(ui, &clashes);
    }
    if let Some(e) = &item.trouble {
        problem(ui, why(e));
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button(t("This Is True, Remember It")).clicked() {
            match store.confirm(&item.new, &item.text) {
                Ok(f) => (item.text, item.trouble, item.done) = (f.text, None, Some(Become::Remembered)),
                Err(e) => item.trouble = Some(e),
            }
        }
        if ui.button(t("Leave Out")).clicked() {
            item.done = Some(Become::LeftOut);
        }
    });
    matches!(item.done, Some(Become::Remembered))
}

/// Before an interview.
pub(super) fn row(ui: &mut Ui, d: &mut Desk) {
    heading(ui, "My memory");
    w::card(ui, |ui| {
        if let Some(e) = &d.trouble {
            problem(ui, why(e));
            d.open |= ui.button(t("View")).clicked();
        } else {
            w::row(ui, &tf("{} facts remembered", &[&d.facts.len()]), |ui| d.open |= ui.button(t("View")).clicked());
        }
    });
}

pub(super) fn list(ui: &mut Ui, d: &mut Desk, cards: &[Card]) {
    ui.add_space(14.0);
    ui.label(RichText::new(t("My memory")).font(theme::semibold(BODY + 1.0)));
    w::hint(ui, &by_way(d.free, t("Kept only on this Mac, not in Time Machine. The ones that fit go to Claude with your cards when you practice and in the interview.")));
    w::hint(ui, "Deleting one here changes neither a saved interview nor a card that says the same.");
    ui.add_space(8.0);
    if let Some(e) = &d.trouble {
        problem(ui, why(e));
        ui.add_space(8.0);
    }
    if d.facts.is_empty() && d.trouble.is_none() {
        small(ui, t("Nothing is remembered yet. After a practice you can look for facts in what you said."));
        return;
    }
    let clashing = made(&d.clashing, cards, &d.facts, "", || {
        let known = d.known(cards);
        d.facts.iter().map(|f| known.clashes(f)).collect::<Vec<_>>()
    });
    let facts = std::mem::take(&mut d.facts);
    // At most one is pressed in a frame, and it changes them all.
    let mut now = None;
    for (f, clashes) in facts.iter().zip(clashing.iter()) {
        w::card(ui, |ui| now = one(ui, d, f, clashes).or(now.take()));
        ui.add_space(8.0);
    }
    d.facts = facts;
    let unread = matches!(d.trouble, Some(Trouble::Damaged | Trouble::Newer));
    if (unread || !d.facts.is_empty()) && sure(ui, d, ALL, "Delete All…", "Delete all for good?") {
        now = Some(d.store.clear());
    }
    if let Some(r) = now {
        d.did(r);
    }
}

/// Each needs its own second click.
fn sure(ui: &mut Ui, d: &mut Desk, id: u64, text: &str, really: &str) -> bool {
    let before = d.sure == Some(id);
    let mut sure = before;
    let yes = delete_button(ui, &mut sure, text, really);
    if sure != before {
        d.sure = sure.then_some(id);
    }
    yes
}

/// A fact of the list. Returns what came of a button that changes the file.
fn one(ui: &mut Ui, d: &mut Desk, f: &Fact, clashes: &[Clash]) -> Option<Result<(), Trouble>> {
    let mut now = None;
    let editing = d.edit.as_ref().is_some_and(|e| e.id == f.id);
    match d.edit.take_if(|_| editing) {
        Some(mut e) => {
            field(ui, ("fact", f.id), &mut e.text);
            if let Some(e) = &e.trouble {
                problem(ui, why(e));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("Save")).clicked() {
                    match d.store.change(f.id, &e.text) {
                        // What they typed stays, unless there is nothing to change.
                        Err(t) if t != Trouble::Gone => e.trouble = Some(t),
                        r => now = Some(r),
                    }
                }
                if !ui.button(t("Cancel")).clicked() && now.is_none() {
                    d.edit = Some(e);
                }
            });
        }
        None => text(ui, &f.text, BODY, theme::pal(ui).text),
    }
    small(ui, f.from());
    small(ui, tf("You said: “{}”", &[&f.said]));
    if !clashes.is_empty() {
        disagrees(ui, clashes);
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if !clashes.is_empty() && ui.button(t("Both Are Right")).clicked() {
            now = Some(clashes.iter().try_for_each(|c| d.store.settle(f.id, c.key)));
        }
        if !editing && ui.button(t("Change")).clicked() {
            d.edit = Some(Edit { id: f.id, text: f.text.clone(), trouble: None });
        }
        if sure(ui, d, f.id, "Delete…", "Delete for good?") {
            now = Some(d.store.remove(&[f.id]));
        }
    });
    now
}

/// The switch to delete the facts of a saved interview with it: which they are,
/// if it is on.
pub(super) fn also(ui: &mut Ui, d: &Desk, at: i64, practice: bool, on: &mut bool) -> Vec<u64> {
    let ids: Vec<u64> = d.facts.iter().filter(|f| f.at == at && f.practice == practice).map(|f| f.id).collect();
    if ids.is_empty() {
        return ids;
    }
    w::card(ui, |ui| w::row(ui, &tf("Also delete its {} facts", &[&ids.len()]), |ui| w::switch(ui, on, true)));
    ui.add_space(8.0);
    if *on { ids } else { vec![] }
}

/// What to know before the second click on Delete: what is remembered isn't
/// deleted with `it` (`Past::at` and `practice`; None: with all of them).
pub(super) fn stays(ui: &mut Ui, d: &Desk, it: Option<(i64, bool)>) {
    let unread = d.facts.is_empty() && d.trouble.is_some();
    if unread {
        w::hint(ui, "The memory file can't be read, and what is remembered isn't deleted with it. To delete that, go to “My memory” on the page before an interview and press “Delete All…”.");
    } else if d.facts.iter().any(|f| it.is_none_or(|it| it == (f.at, f.practice))) {
        w::hint(ui, "What is remembered isn't deleted with it. To delete that, go to “My memory” on the page before an interview.");
    }
}

/// What the answer is from: the sentences, and the card or the interview.
pub(super) fn sources(a: &Answer, sent: &[Card]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for (i, p) in a.points.iter().enumerate().filter(|(_, p)| !p.source.is_empty()) {
        let fact = a.quotes.iter().find(|q| q.point == i).and_then(|q| facts::from_of(sent, q.card));
        let from = fact.unwrap_or(&p.source);
        match out.iter_mut().find(|(_, s)| s == from) {
            Some((n, _)) => *n += &format!("、{}", i + 1),
            None => out.push(((i + 1).to_string(), from.into())),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::score_view::tests::{Seen, Window, all, chinese, dollars, neat_but};
    use super::super::*;
    use super::{Desk, after, also, list, row, sources};
    use crate::interview::coach::{Point, Quote};
    use crate::interview::facts::tests::{Home, fact, new, practiced, worked};
    use crate::interview::facts::{self, Fact, Trouble, most};
    use crate::interview::score::tests::{Breaks, Cut, Fails, Never, No, Place, Says, claude};

    const SOON: Duration = Duration::from_secs(20);
    const LOOK: &str = "找出事實";
    const YES: &str = "這是真的，記住";
    const NO: &str = "略過";

    // All of it is made up.

    const MINE: [&str; 3] = [
        "那時候我帶的團隊將近 300 人，分成早晚兩班，每一班都有自己的組長，我每週一早上和他們開會，把上週沒有解決的問題一件一件講清楚。",
        "其實我沒有帶過人，只有帶過 3 個工讀生。",
        "我會潛水和攝影，休假的時候常常去",
    ];
    const FOUND: &str = "- [1] 我帶的團隊將近 300 人 || 我帶的團隊將近 300 人\n- [2] 我帶過 3 個工讀生 || 帶過 3 個工讀生\n- [3] 我會潛水和攝影 || 我會潛水和攝影\n- [3] 我會開船 || 我會開船";

    fn cards() -> Vec<Card> {
        vec![Card { title: "門市營運與人員排班，還有新人的教育訓練".into(), points: "每週開會追蹤\n帶領 150 人的團隊，負責北區的門市營運和新人訓練".into(), ..Card::default() }]
    }

    fn at(seen: &Seen, what: &str, n: usize) -> egui::Pos2 {
        seen.iter().filter(|(_, g, _)| g.text() == what).nth(n).unwrap_or_else(|| panic!("no {what} ({n}): {}", all(seen))).0.center()
    }

    fn count(seen: &Seen, what: &str) -> usize {
        seen.iter().filter(|(_, g, _)| g.text() == what).count()
    }

    fn neat(seen: &Seen, width: f32) {
        neat_but(seen, width, &["Time Machine", "Mac"]);
    }

    /// The page after an interview with this log.
    struct After<'a> {
        w: Window,
        log: Log,
        agreed: Option<Agreed>,
        cards: Vec<Card>,
        p: &'a Place,
    }

    impl After<'_> {
        fn new(p: &Place, width: f32) -> After<'_> {
            After { w: Window::new(width, 9000.0), log: practiced(&MINE), agreed: Some(Agreed::practice()), cards: cards(), p }
        }

        fn see(&mut self, d: &mut Desk) -> Seen {
            let After { w, log, agreed, cards, p } = self;
            w.settled(|ui| body(ui, "after", |ui| after(ui, d, *agreed, log, cards, true, || p.setup())))
        }

        fn click(&mut self, d: &mut Desk, what: &str, n: usize) -> Seen {
            let pos = at(&self.see(d), what, n);
            let After { w, log, agreed, cards, p } = self;
            w.click(pos, |ui| body(ui, "after", |ui| after(ui, d, *agreed, log, cards, true, || p.setup())));
            self.see(d)
        }

        fn until(&mut self, d: &mut Desk, what: &str) -> Seen {
            let t = Instant::now();
            loop {
                let seen = self.see(d);
                if all(&seen).contains(what) {
                    return seen;
                }
                assert!(t.elapsed() < SOON, "no {what}: {}", all(&seen));
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        /// Looked for, and there they are.
        fn found(&mut self, d: &mut Desk) -> Seen {
            self.click(d, LOOK, 0);
            self.until(d, YES);
            // One comes after the other: all of them.
            let t = Instant::now();
            while all(&self.see(d)).contains("Claude 正在看你說過的話…") {
                assert!(t.elapsed() < SOON);
            }
            self.see(d)
        }

        /// Types this in place of what is in the field with `old` in it.
        fn write(&mut self, d: &mut Desk, old: &str, new: &str) {
            let pos = at(&self.see(d), old, 0);
            let After { w, log, agreed, cards, p } = self;
            let mut add = |ui: &mut Ui| body(ui, "after", |ui| after(ui, d, *agreed, log, cards, true, || p.setup()));
            w.click(pos, &mut add);
            write(w, new, &mut add);
        }
    }

    /// All that is in the field gives way to this.
    fn write(w: &mut Window, new: &str, mut add: impl FnMut(&mut Ui)) {
        let modifiers = egui::Modifiers { mac_cmd: true, command: true, ..Default::default() };
        let key = |pressed| egui::Event::Key { key: egui::Key::A, physical_key: None, pressed, repeat: false, modifiers };
        w.frame(vec![key(true), key(false)], &mut add);
        w.frame(vec![egui::Event::Text(new.into())], &mut add);
    }

    // After an interview.

    #[test]
    fn it_asks_first_and_says_what_goes_and_what_it_costs() {
        let p = claude(&[Never]);
        for width in [360.0, 460.0] {
            let home = Home::new();
            let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, width));
            let seen = a.see(&mut d);
            neat(&seen, width);
            let text = all(&seen);
            assert!(text.contains("這次說的，有哪些值得記住？") && text.contains("只把你說的話送給 Claude") && text.contains("你確認之前，什麼都不會記住"), "{text}");
            let says = dollars(&text, "最多花費 US$");
            assert!(says >= most(&a.log) && says < most(&a.log) + 0.02, "{says}");
            assert_eq!(p.sent.try_iter().count(), 0, "nothing goes by itself");
            let seen = a.click(&mut d, LOOK, 0);
            neat(&seen, width);
            assert!(all(&seen).contains("Claude 正在看你說過的話…") && count(&seen, LOOK) == 0, "{}", all(&seen));
            p.sent.recv_timeout(SOON).unwrap();
            assert!(!home.store().dir.exists());
        }
    }

    #[test]
    fn without_the_consent_or_the_key_there_is_no_button() {
        let p = claude(&[Never]);
        let home = Home::new();
        let mut d = Desk::new(home.store());
        let mut a = After::new(&p, 360.0);
        a.log.practice = None;
        let c = Consent { told: true, transcript: true, suggestions: true, cloud: true, screen: true, keep: true };
        for (c, there) in [(c, true), (Consent { keep: false, ..c }, false), (Consent { cloud: false, ..c }, false), (Consent { suggestions: false, ..c }, false)] {
            a.agreed = c.agreed();
            assert_eq!(all(&a.see(&mut d)).is_empty(), !there, "{c:?}");
        }
        a.agreed = None;
        assert_eq!(all(&a.see(&mut d)), "");
        // Without a key the button does nothing.
        let After { w, mut log, .. } = After::new(&p, 360.0);
        let mut w = w;
        log.practice = practiced(&MINE).practice;
        let mut add = |ui: &mut Ui| body(ui, "after", |ui| after(ui, &mut d, Some(Agreed::practice()), &log, &[], false, || panic!("there is no key")));
        let seen = w.settled(&mut add);
        w.click(at(&seen, LOOK, 0), &mut add);
        assert_eq!(count(&w.settled(&mut add), LOOK), 1);
    }

    #[test]
    fn what_was_found_shows_all_of_it_and_none_is_confirmed() {
        let p = claude(&[Says(FOUND.into())]);
        for width in [360.0, 460.0] {
            let home = Home::new();
            let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, width));
            let seen = a.found(&mut d);
            neat_but(&seen, width, &["OpenWhy", "AI"]);
            let text = all(&seen);
            for m in MINE {
                assert_eq!(text.matches(&format!("你說的：「{m}」")).count(), 1, "the whole line: {text}");
            }
            assert_eq!((count(&seen, YES), count(&seen, NO), text.matches("待確認").count()), (3, 3, 3), "{text}");
            assert!(text.contains("真的發生過才確認") && text.contains("你照著建議唸的話也可能在裡面"), "{text}");
            assert!(text.contains("略過 1 則：和你說的話對不上。"), "{text}");
            // The one that doesn't agree with a card, with all of that line.
            assert_eq!(text.matches("數字不一致").count(), 1, "{text}");
            assert!(text.contains(&format!("經歷卡「{}」寫的是：帶領 150 人的團隊，負責北區的門市營運和新人訓練", cards()[0].title)), "{text}");
            assert!(!home.store().dir.exists(), "none is remembered by itself");
            assert_eq!(d.store.load(), Ok(vec![]));
        }
        let home = Home::new();
        let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, 360.0));
        a.found(&mut d);
        crate::i18n::CHINESE_HERE.set(false);
        let text = all(&a.see(&mut d));
        let mut ours = text.clone();
        for theirs in MINE.iter().copied().chain(["我帶的團隊將近 300 人", "我帶過 3 個工讀生", "我會潛水和攝影", cards()[0].title.as_str(), "帶領 150 人的團隊，負責北區的門市營運和新人訓練"]) {
            ours = ours.replace(theirs, "");
        }
        assert!(!chinese(&ours) && ours.contains("This Is True, Remember It") && ours.contains("To confirm"), "{ours}");
    }

    #[test]
    fn only_the_one_they_confirm_is_remembered_as_they_changed_it() {
        let p = claude(&[Says(FOUND.into())]);
        let home = Home::new();
        let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, 360.0));
        a.found(&mut d);
        a.write(&mut d, "我帶過 3 個工讀生", "我帶過 3 個工讀生，沒有帶過正職");
        let seen = a.click(&mut d, YES, 1);
        let all_of = home.store().load().unwrap();
        assert_eq!(all_of.iter().map(|f| (f.text.as_str(), f.said.as_str())).collect::<Vec<_>>(), [("我帶過 3 個工讀生，沒有帶過正職", MINE[1])]);
        assert!(all(&seen).contains("已記住：我帶過 3 個工讀生，沒有帶過正職"), "{}", all(&seen));
        assert_eq!((count(&seen, YES), d.facts.len()), (2, 1), "and the window knows it");
        // Another is left out: it is nowhere.
        let seen = a.click(&mut d, NO, 1);
        assert_eq!(count(&seen, YES), 1);
        assert!(home.having(&["潛水"]).is_empty() && !all(&seen).contains("你說的：「我會潛水"));
        // A clash can be remembered, but isn't used.
        a.click(&mut d, YES, 0);
        assert_eq!(home.store().load().unwrap().len(), 2);
        assert!(!d.material(&cards(), "").iter().any(|c| c.points.contains("300")));
        // The next interview begins without what is left of this one.
        d.again();
        let text = all(&a.see(&mut d));
        assert!(text.contains(LOOK) && !text.contains("已記住") && !text.contains(MINE[0]), "{text}");
    }

    #[test]
    fn what_cant_be_remembered_says_why_and_stays() {
        let p = claude(&[Says(FOUND.into())]);
        let home = Home::new();
        let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, 360.0));
        a.found(&mut d);
        a.write(&mut d, "我會潛水和攝影", "找我請打 0912-345-678");
        let seen = a.click(&mut d, YES, 2);
        neat_but(&seen, 360.0, &["Email", "OpenWhy", "AI"]);
        assert!(all(&seen).contains("請先拿掉") && all(&seen).contains("0912-345-678") && count(&seen, YES) == 3, "{}", all(&seen));
        a.write(&mut d, "找我請打 0912-345-678", "我會潛水，也會攝影");
        home.put("{\"version\":1,");
        let seen = a.click(&mut d, YES, 2);
        neat_but(&seen, 360.0, &["OpenWhy", "AI"]);
        assert!(all(&seen).contains("記憶檔已損壞") && all(&seen).contains("我會潛水，也會攝影") && count(&seen, YES) == 3, "{}", all(&seen));
        home.store().clear().unwrap();
        let seen = a.click(&mut d, YES, 2);
        assert!(all(&seen).contains("已記住：我會潛水，也會攝影") && !all(&seen).contains("記憶檔已損壞"), "{}", all(&seen));
    }

    #[test]
    fn nothing_found_or_no_answer_says_so() {
        for (reply, says, again) in [
            (Says("沒有。".into()), "沒有找到新的、值得記住的事。", false),
            (No("401 Unauthorized"), "這把 API 金鑰不能用", true),
            (No("402 Payment Required"), "額度用完了", true),
            (No("429 Too Many Requests"), "忙線", true),
            (No("529 Overloaded"), "忙線", true),
            (Fails, "忙線", true),
            (Breaks, "連不上 Claude", true),
            (No("400 Bad Request"), "沒辦法處理這一次", true),
        ] {
            let p = claude(&[reply]);
            for width in [360.0, 460.0] {
                let home = Home::new();
                let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, width));
                a.click(&mut d, LOOK, 0);
                let seen = a.until(&mut d, says);
                neat_but(&seen, width, &["API", "Mac", "Console"]);
                assert!(!["401", "402", "429", "529", "400"].iter().any(|n| all(&seen).contains(n)), "{}", all(&seen));
                assert_eq!((count(&seen, "再試一次") > 0, count(&seen, YES)), (again, 0), "{}", all(&seen));
            }
        }
    }

    #[test]
    fn without_a_connection_it_says_so() {
        let p = claude(&[Never]);
        let home = Home::new();
        let mut d = Desk::new(home.store());
        let log = practiced(&MINE);
        let mut w = Window::new(360.0, 9000.0);
        let mut add = |ui: &mut Ui| body(ui, "after", |ui| after(ui, &mut d, Some(Agreed::practice()), &log, &[], true, || Setup { url: "http://127.0.0.1:1/".into(), ..p.setup() }));
        let seen = w.settled(&mut add);
        w.click(at(&seen, LOOK, 0), &mut add);
        let t = Instant::now();
        loop {
            let seen = w.settled(&mut add);
            if all(&seen).contains("再試一次") {
                neat(&seen, 360.0);
                assert!(all(&seen).contains("連不上 Claude，請檢查網路後再試。"), "{}", all(&seen));
                break;
            }
            assert!(t.elapsed() < SOON, "{}", all(&seen));
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn each_says_that_it_is_in_claudes_words_and_what_not_to_remember() {
        let p = claude(&[Says(FOUND.into())]);
        for width in [360.0, 460.0] {
            let home = Home::new();
            let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, width));
            let seen = a.found(&mut d);
            neat_but(&seen, width, &["OpenWhy", "AI"]);
            let (own, others) = ("這句是 AI 改寫，請對照你說的話。", "別人的個資和公司機密請不要記住，OpenWhy 判斷不出來。");
            assert_eq!((count(&seen, own), count(&seen, others)), (3, 1), "{}", all(&seen));
            // Before the first button, and each between its text and the line.
            assert!(at(&seen, others, 0).y < at(&seen, YES, 0).y);
            for (n, (text, said)) in [("我帶的團隊將近 300 人", MINE[0]), ("我帶過 3 個工讀生", MINE[1]), ("我會潛水和攝影", MINE[2])].into_iter().enumerate() {
                let (text, own, said) = (at(&seen, text, 0).y, at(&seen, own, n).y, at(&seen, &format!("你說的：「{said}」"), 0).y);
                assert!(text < own && own < said, "{n}");
            }
            // One that is decided says nothing of it any more.
            let seen = a.click(&mut d, NO, 0);
            assert_eq!(count(&seen, own), 2);
        }
    }

    /// "找到的先處理完": they aren't lost, and don't come twice.
    #[test]
    fn an_answer_that_was_cut_off_says_so_and_can_be_had_again() {
        let part = "- [1] 我帶的團隊將近 300 人 || 我帶的團隊將近 300 人\n- [2] 我帶過 3 個工讀生 || 帶過 3 個工讀生\n- [3] 我會潛";
        let (cut, first) = ("Claude 沒有說完，可能少了一些。", "上面的都處理完，就可以再試一次。");
        for width in [360.0, 460.0] {
            let p = claude(&[Cut(part.into()), Says(FOUND.into())]);
            let home = Home::new();
            let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, width));
            let seen = a.found(&mut d);
            neat_but(&seen, width, &["OpenWhy", "AI", "Mac"]);
            let text = all(&seen);
            assert!(text.contains(cut) && text.contains(first) && count(&seen, "再試一次") == 0, "{text}");
            assert_eq!(count(&seen, YES), 2);
            a.click(&mut d, YES, 1);
            let seen = a.click(&mut d, NO, 0);
            neat_but(&seen, width, &["OpenWhy", "AI", "Mac"]);
            let text = all(&seen);
            assert!(text.contains(cut) && !text.contains(first) && count(&seen, "再試一次") == 1, "{text}");
            let says = dollars(&text, "最多再花 US$");
            assert!(says >= most(&a.log) && says < most(&a.log) + 0.02, "{says}");
            // The price was there: it goes at once, and what was decided stays so.
            p.sent.recv_timeout(SOON).unwrap();
            a.click(&mut d, "再試一次", 0);
            p.sent.recv_timeout(SOON).expect("the second search");
            a.until(&mut d, YES);
            let t = Instant::now();
            while all(&a.see(&mut d)).contains("Claude 正在看你說過的話…") {
                assert!(t.elapsed() < SOON);
            }
            let seen = a.see(&mut d);
            let text = all(&seen);
            assert!(count(&seen, YES) == 1 && count(&seen, "我會潛水和攝影") == 1, "{text}");
            assert!(!text.contains(cut) && home.store().load().unwrap().len() == 1, "{text}");
        }
        // Whole answers say nothing of it.
        let p = claude(&[Says(FOUND.into())]);
        let home = Home::new();
        let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, 360.0));
        assert!(!all(&a.found(&mut d)).contains(cut));
        // Cut off before the first one: that isn't "nothing".
        let p = claude(&[Cut("- [1] 我帶的".into())]);
        let mut d = Desk::new(home.store());
        let mut a = After::new(&p, 360.0);
        a.click(&mut d, LOOK, 0);
        let seen = a.until(&mut d, cut);
        neat(&seen, 360.0);
        assert!(!all(&seen).contains("沒有找到") && !all(&seen).contains(first) && count(&seen, "再試一次") == 1, "{}", all(&seen));
        assert!(all(&seen).contains("最多再花 US$"), "{}", all(&seen));
    }

    #[test]
    fn after_a_failure_another_try_says_what_it_costs() {
        let p = claude(&[No("529 Overloaded"), Says(FOUND.into())]);
        let home = Home::new();
        let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, 360.0));
        a.click(&mut d, LOOK, 0);
        let seen = a.until(&mut d, "再試一次");
        let says = dollars(&all(&seen), "最多再花 US$");
        assert!(says >= most(&a.log) && says < most(&a.log) + 0.02, "{says}");
        a.click(&mut d, "再試一次", 0);
        a.until(&mut d, YES);
    }

    #[test]
    fn leaving_while_it_looks_stops_it_and_says_so_before() {
        let p = claude(&[Never]);
        let home = Home::new();
        for width in [360.0, 460.0] {
            let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, width));
            assert!(!all(&a.see(&mut d)).contains("離開就會停止"));
            let seen = a.click(&mut d, LOOK, 0);
            neat(&seen, width);
            assert!(all(&seen).contains("現在離開就會停止：已花的費用照算，找到的不會保留。"), "{}", all(&seen));
            p.sent.recv_timeout(SOON).unwrap();
            let before = p.spent();
            d.again();
            // Nobody knows what it cost: the most, and no less for leaving.
            std::thread::sleep(Duration::from_millis(400));
            assert!(before >= most(&a.log) * 0.99 && p.spent() >= before * 0.99, "{before} {}", p.spent());
            let text = all(&a.see(&mut d));
            assert!(text.contains(LOOK) && !text.contains(MINE[0]) && !home.store().dir.exists(), "{text}");
        }
        // Once it is done there is nothing left to stop.
        let p = claude(&[Says(FOUND.into())]);
        let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, 360.0));
        assert!(!all(&a.found(&mut d)).contains("離開就會停止"));
    }

    // The list.

    fn see(w: &mut Window, d: &mut Desk) -> Seen {
        w.settled(|ui| body(ui, "list", |ui| list(ui, d, &cards())))
    }

    fn press(w: &mut Window, d: &mut Desk, what: &str, n: usize) -> Seen {
        let pos = at(&see(w, d), what, n);
        w.click(pos, |ui| body(ui, "list", |ui| list(ui, d, &cards())));
        see(w, d)
    }

    /// These are remembered.
    fn desk(home: &Home, all: &[(&str, &str)]) -> Desk {
        for (text, said) in all {
            home.store().confirm(&new(text, said), text).unwrap();
        }
        let mut d = Desk::new(home.store());
        d.refresh();
        assert_eq!(d.facts.len(), all.len());
        d
    }

    #[test]
    fn the_list_shows_where_each_is_from() {
        let long = "很長的一件事".repeat(33);
        for width in [360.0, 460.0] {
            let home = Home::new();
            let mut d = desk(&home, &[("我帶的團隊將近 300 人", MINE[0]), ("我會潛水和攝影", MINE[2])]);
            let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(home.store().dir.join("facts.json")).unwrap()).unwrap();
            v["facts"].as_array_mut().unwrap().push(serde_json::json!({"id": 99, "text": long, "said": long.repeat(4), "at": 1_700_000_000, "practice": false, "settled": []}));
            home.put(v.to_string());
            d.refresh();
            let mut w = Window::new(width, 9000.0);
            let seen = see(&mut w, &mut d);
            neat(&seen, width);
            let text = all(&seen);
            for f in &d.facts {
                assert!(text.contains(&f.text) && text.contains(&f.from()) && text.contains(&format!("你說的：「{}」", f.said)), "{text}");
            }
            assert!(text.contains(&format!("來自 {} 的面試", past::date(1_700_000_000))), "{text}");
            assert_eq!((text.matches("數字不一致").count(), count(&seen, "兩個都對"), count(&seen, "修改"), count(&seen, "刪除…")), (1, 1, 3, 3), "{text}");
            assert!(text.contains("先不會用在建議裡") && text.contains("帶領 150 人的團隊，負責北區的門市營運和新人訓練"), "{text}");
            assert!(text.contains("只存在這台 Mac，不進 Time Machine 備份") && text.contains("不會動到存下的面試"), "{text}");
            crate::i18n::CHINESE_HERE.set(false);
            let seen = see(&mut w, &mut d);
            for (r, g, _) in &seen {
                assert!(r.right() <= width - 15.0 && !g.elided, "{}", g.text());
            }
            assert!(all(&seen).contains("From the interview on") && all(&seen).contains("The numbers don't agree"), "{}", all(&seen));
        }
        let home = Home::new();
        let mut d = Desk::new(home.store());
        d.refresh();
        let seen = see(&mut Window::new(360.0, 9000.0), &mut d);
        neat(&seen, 360.0);
        assert!(all(&seen).contains("還沒有記住任何事") && count(&seen, "全部刪除…") == 0, "{}", all(&seen));
    }

    #[test]
    fn deleting_takes_two_clicks_and_only_that_one() {
        let home = Home::new();
        let mut d = desk(&home, &[("我帶過 3 個工讀生", MINE[1]), ("我會潛水和攝影", MINE[2])]);
        let mut w = Window::new(360.0, 9000.0);
        let seen = press(&mut w, &mut d, "刪除…", 1);
        assert_eq!((count(&seen, "確定刪除？無法復原"), home.store().load().unwrap().len()), (1, 2));
        // A click elsewhere takes it back.
        w.click(egui::pos2(180.0, 8000.0), |ui| body(ui, "list", |ui| list(ui, &mut d, &cards())));
        assert_eq!(count(&see(&mut w, &mut d), "確定刪除？無法復原"), 0);
        press(&mut w, &mut d, "刪除…", 1);
        let seen = press(&mut w, &mut d, "確定刪除？無法復原", 0);
        assert!(!all(&seen).contains("潛水") && all(&seen).contains("3 個工讀生"), "{}", all(&seen));
        assert!(home.having(&["潛水"]).is_empty() && home.store().load().unwrap().len() == 1);
        let seen = press(&mut w, &mut d, "全部刪除…", 0);
        assert_eq!(home.store().load().unwrap().len(), 1);
        let really = t("Delete all for good?");
        assert_eq!(count(&seen, really), 1);
        let seen = press(&mut w, &mut d, really, 0);
        assert!(all(&seen).contains("還沒有記住任何事") && home.having(&["工讀生"]).is_empty(), "{}", all(&seen));
    }

    #[test]
    fn one_can_be_changed_and_both_can_be_right() {
        let home = Home::new();
        let mut d = desk(&home, &[("我帶的團隊將近 300 人", MINE[0]), ("我會潛水和攝影", MINE[2])]);
        let mut w = Window::new(360.0, 9000.0);
        let seen = press(&mut w, &mut d, "兩個都對", 0);
        assert!(!all(&seen).contains("數字不一致"), "{}", all(&seen));
        assert!(d.material(&cards(), "").iter().any(|c| c.points.contains("300")));
        let seen = press(&mut w, &mut d, "修改", 1);
        neat(&seen, 360.0);
        assert!(count(&seen, "儲存") == 1 && count(&seen, "取消") == 1, "{}", all(&seen));
        let change = |w: &mut Window, d: &mut Desk, old: &str, new: &str| {
            let pos = at(&see(w, d), old, 0);
            w.click(pos, |ui| body(ui, "list", |ui| list(ui, d, &cards())));
            write(w, new, |ui| body(ui, "list", |ui| list(ui, d, &cards())));
        };
        change(&mut w, &mut d, "我會潛水和攝影", "我會攝影");
        press(&mut w, &mut d, "取消", 0);
        assert_eq!(home.store().load().unwrap()[1].text, "我會潛水和攝影", "nothing was saved");
        press(&mut w, &mut d, "修改", 1);
        change(&mut w, &mut d, "我會潛水和攝影", "短");
        let seen = press(&mut w, &mut d, "儲存", 0);
        assert!(all(&seen).contains("內容太少") && count(&seen, "短") == 1, "{}", all(&seen));
        change(&mut w, &mut d, "短", "我只會攝影");
        let seen = press(&mut w, &mut d, "儲存", 0);
        assert_eq!((home.store().load().unwrap()[1].text.as_str(), count(&seen, "儲存")), ("我只會攝影", 0));
        assert!(all(&seen).contains("我只會攝影") && !all(&seen).contains("內容太少"), "{}", all(&seen));
    }

    #[test]
    fn a_file_that_cant_be_read_says_so_and_can_be_deleted() {
        for (bytes, says) in [("{\"version\":1,\"facts\":[{\"text\":\"潛水", "記憶檔已損壞"), ("{\"version\":2,\"facts\":[]}", "較新版的 OpenWhy")] {
            for width in [360.0, 460.0] {
                let home = Home::new();
                home.put(bytes);
                let mut d = Desk::new(home.store());
                d.refresh();
                assert!(d.facts.is_empty() && d.trouble.is_some());
                let mut w = Window::new(width, 9000.0);
                let seen = w.settled(|ui| body(ui, "row", |ui| row(ui, &mut d)));
                neat_but(&seen, width, &["OpenWhy"]);
                assert!(all(&seen).contains(says), "{}", all(&seen));
                let seen = see(&mut w, &mut d);
                neat_but(&seen, width, &["OpenWhy", "Time Machine", "Mac"]);
                assert!(all(&seen).contains(says) && !all(&seen).contains("還沒有記住任何事"), "{}", all(&seen));
                assert_eq!(std::fs::read(home.store().dir.join("facts.json")).unwrap(), bytes.as_bytes());
                press(&mut w, &mut d, "全部刪除…", 0);
                let seen = press(&mut w, &mut d, t("Delete all for good?"), 0);
                assert!(all(&seen).contains("還沒有記住任何事") && !all(&seen).contains(says) && home.having(&["潛水"]).is_empty(), "{}", all(&seen));
            }
        }
    }

    /// The smallest window: with the wheel to the very end, of both pages.
    #[test]
    fn all_of_it_can_be_reached_in_the_smallest_window() {
        let p = claude(&[Says(FOUND.into())]);
        let to_end = |w: &mut Window, size: (f32, f32), last: &str, add: &mut dyn FnMut(&mut Ui)| {
            let clear = |seen: &Seen| seen.iter().filter(|(r, g, clip)| g.text() == last && clip.expand(1.0).contains_rect(*r)).count();
            for _ in 0..60 {
                let turn = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -300.0), phase: egui::TouchPhase::Move, modifiers: Default::default() };
                for (r, g, _) in &w.frame(vec![egui::Event::PointerMoved(egui::pos2(size.0 / 2.0, size.1 / 2.0)), turn], &mut *add) {
                    assert!(r.right() <= size.0 - 15.0, "{}", g.text());
                }
            }
            assert!(clear(&w.settled(&mut *add)) > 0, "{last} can't be reached");
        };
        for size in [(360.0, 420.0), (460.0, 420.0)] {
            let home = Home::new();
            let (mut d, mut a) = (Desk::new(home.store()), After::new(&p, size.0));
            a.found(&mut d);
            let mut w = Window::new(size.0, size.1);
            to_end(&mut w, size, YES, &mut |ui| body(ui, "after", |ui| after(ui, &mut d, a.agreed, &a.log, &a.cards, true, || p.setup())));
            let many: Vec<Fact> = (0..facts::MANY as u64).map(|i| Fact { said: "說".repeat(facts::SAID), ..fact(i + 1, &format!("第 {i} 件{}", "事".repeat(180))) }).collect();
            home.put(serde_json::json!({"version": 1, "facts": many}).to_string());
            d.refresh();
            assert_eq!(d.facts.len(), facts::MANY);
            // As fast as the window needs it, with all that there can be.
            let t = worked();
            let mut w = Window::new(size.0, 9000.0);
            for _ in 0..20 {
                w.frame(vec![], |ui| body(ui, "list", |ui| list(ui, &mut d, &cards())));
            }
            assert!(worked() - t < Duration::from_secs(4), "{:?} for 20 frames", worked() - t);
            home.put(serde_json::json!({"version": 1, "facts": many[..6]}).to_string());
            d.refresh();
            let mut w = Window::new(size.0, size.1);
            to_end(&mut w, size, "全部刪除…", &mut |ui| body(ui, "list", |ui| list(ui, &mut d, &cards())));
        }
    }

    // Elsewhere in the window.

    #[test]
    fn a_suggestion_says_which_interview_a_fact_is_from() {
        crate::i18n::CHINESE_HERE.set(true);
        let known = [fact(1, "我做了 51 個 skill"), Fact { at: 1_700_000_000, practice: false, ..fact(2, "我會潛水和攝影") }];
        let sent = facts::with(&[cards(), vec![Card::default()]].concat(), &known, "");
        let n = |text: &str| sent.iter().filter(|c| !c.points.trim().is_empty()).position(|c| c.points.contains(text)).unwrap() + 1;
        let point = |source: &str| Point { text: "一句話".into(), source: source.into(), made: false, screen: false, idea: false, guess: false };
        let quote = |point, card| Quote { point, card, text: "一句話".into(), missing: false, found: true };
        let a = Answer {
            points: vec![point(facts::TITLE), point(&cards()[0].title), point(facts::TITLE), point(facts::TITLE), Point { idea: true, ..point("") }],
            quotes: vec![quote(0, n("51")), quote(1, 1), quote(2, n("潛水")), quote(3, n("51"))],
            ..Answer::default()
        };
        assert_eq!(sources(&a, &sent), [("1、4".to_string(), known[0].from()), ("2".into(), cards()[0].title.clone()), ("3".into(), known[1].from())]);
        assert_eq!(sources(&Answer::default(), &sent), []);
        // And that is what the window shows while it runs.
        let mut st = State::new();
        st.for_test(cards());
        st.facts.sent = sent;
        st.live = Some(Interview::practiced_for_test(vec!["你做過什麼？".into()], vec![0.0], vec![]));
        let mut log = st.live.as_ref().unwrap().log().clone();
        (log.practice, log.phase, log.coach.ai, log.coach.answer) = (None, Phase::Listening, Ai::Ready, Some(a));
        let text = all(&Window::new(460.0, 3000.0).settled(|ui| running(ui, &mut st, &log)));
        assert!(text.contains(&known[0].from()) && text.contains(&known[1].from()) && text.contains(&cards()[0].title), "{text}");
    }

    #[test]
    fn a_sentence_from_the_memory_says_so_and_not_your_card() {
        let sent = facts::with(&cards(), &[fact(1, "我會潛水和攝影")], "");
        let point = |text: &str, source: &str| Point { text: text.into(), source: source.into(), made: false, screen: false, idea: false, guess: false };
        let quote = |point, card, text: &str| Quote { point, card, text: text.into(), missing: false, found: true };
        let long = "我會潛水，也會很多別的事情".repeat(9);
        for (width, height) in [(360.0, 3000.0), (460.0, 3000.0), (360.0, 420.0)] {
            for said in ["我會潛水和攝影", long.as_str()] {
                let a = Answer { points: vec![point("我平常會潛水", facts::TITLE), point("我每週開會追蹤", &cards()[0].title)], quotes: vec![quote(0, 2, said), quote(1, 1, "每週開會追蹤")], ..Answer::default() };
                let mut st = State::new();
                st.for_test(cards());
                st.facts.sent = sent.clone();
                st.live = Some(Interview::practiced_for_test(vec!["你做過什麼？".into()], vec![0.0], vec![]));
                let mut log = st.live.as_ref().unwrap().log().clone();
                (log.practice, log.phase, log.coach.ai, log.coach.answer) = (None, Phase::Listening, Ai::Ready, Some(a));
                let text = all(&Window::new(width, height).settled(|ui| running(ui, &mut st, &log)));
                assert!(text.contains("你的記憶：") && !text.contains("你的經歷卡：我會潛水"), "{text}");
                assert_eq!(text.matches("你的經歷卡：").count(), if height > 1000.0 { 1 } else { text.matches("你的經歷卡：每週").count() }, "{text}");
            }
        }
    }

    /// Why Claude is off or didn't answer, while it runs: also in Chinese.
    #[test]
    fn a_failure_during_an_interview_is_in_their_language() {
        for (why, says) in [
            ("Claude is busy. Try again in a moment.", "Claude 現在忙線，請稍後再試。"),
            ("The Claude account's credit or limit is used up. Look in Claude Console.", "Claude 帳戶的額度用完了，請到 Claude Console 查看。"),
            ("Claude doesn't take this API key. Save another one.", "這把 API 金鑰不能用，請換一把再儲存。"),
            ("There is no connection to Claude. Check the network and try again.", "連不上 Claude，請檢查網路後再試。"),
            ("Claude couldn't do this. Try again later.", "Claude 沒辦法處理這一次，請稍後再試。"),
            ("The answer was cut off", "回答太長，沒有寫完"),
        ] {
            for ai in [Ai::Failed(why.into()), Ai::Stopped(why.into())] {
                let seen = Window::new(360.0, 2000.0).settled(|ui| body(ui, "ai", |ui| suggested(ui, &Shown { ai: ai.clone(), ..Shown::default() }, &[])));
                neat_but(&seen, 360.0, &["API", "Console"]);
                assert!(all(&seen).contains(says), "{}", all(&seen));
            }
        }
    }

    /// After an interview how many lines, and during one only that there was
    /// something, below all there is to read.
    #[test]
    fn what_looked_like_a_password_and_didnt_go_is_said() {
        let home = Home::new();
        let p = claude(&[Says("".into())]);
        let (mut a, mut d) = (After::new(&p, 360.0), desk(&home, &[]));
        a.log = practiced(&["我的密碼是 sunflower2024", "我的電話是 0912 345 678", MINE[2]]);
        a.click(&mut d, LOOK, 0);
        let seen = a.until(&mut d, "沒有找到新的");
        neat_but(&seen, 360.0, &["AI"]);
        assert!(all(&seen).contains("有 2 行像密碼或個資，沒有送給 AI。"), "{}", all(&seen));
        for width in [360.0, 460.0] {
            for n in [0, 3] {
                let seen = Window::new(width, 2000.0).settled(|ui| body(ui, "review", |ui| review_items(ui, &Review { private: n, ..Review::default() })));
                neat_but(&seen, width, &["AI"]);
                assert_eq!(all(&seen).contains("有 3 行像密碼或個資，沒有送給 AI。"), n == 3, "{}", all(&seen));
            }
            let answer = Answer { question: "你怎麼排班？".into(), points: vec![Point { text: "我會先看每一班的人數".into(), source: String::new(), made: false, screen: false, idea: true, guess: false }], ..Answer::default() };
            for private in [false, true] {
                let c = Shown { ai: Ai::Ready, answer: Some(answer.clone()), private, ..Shown::default() };
                let seen = Window::new(width, 2000.0).settled(|ui| body(ui, "ai", |ui| suggested(ui, &c, &[])));
                let hint = seen.iter().find(|(_, g, _)| g.text() == "有內容像密碼或個資，沒有送給 AI。");
                assert_eq!(hint.is_some(), private, "{}", all(&seen));
                let Some((r, g, _)) = hint else { continue };
                assert!(g.job.sections.iter().all(|s| s.format.font_id.size <= SECONDARY), "small");
                assert!(seen.iter().filter(|(_, g, _)| ["你怎麼排班？", "我會先看每一班的人數"].iter().any(|t| g.text().contains(t))).all(|(o, _, _)| o.bottom() < r.top()), "below it");
            }
        }
        let mut w = Window::english(360.0, 2000.0);
        let seen = w.settled(|ui| body(ui, "review", |ui| review_items(ui, &Review { private: 3, ..Review::default() })));
        assert!(all(&seen).contains("Lines that looked like a password or private details and weren't sent to the AI: 3"), "{}", all(&seen));
    }

    /// What they said themselves isn't under "What they say".
    #[test]
    fn after_a_practice_the_text_says_who_said_what() {
        let mut st = State::new();
        st.for_test(cards());
        let lines = vec![Line { who: Who::Them, text: "你怎麼排班？".into(), start: 1.0, end: 2.0 }, Line { who: Who::Me, text: MINE[2].into(), start: 5.0, end: 9.0 }];
        st.live = Some(Interview::practiced_for_test(vec!["你怎麼排班？".into()], vec![0.0], lines));
        let log = st.live.as_ref().unwrap().log().clone();
        let text = all(&Window::new(360.0, 3000.0).settled(|ui| running(ui, &mut st, &log)));
        assert!(text.contains("對話\n") && !text.contains("對方說的話\n") && text.contains(&format!("我  {}", MINE[2])) && text.contains("對方  你怎麼排班？"), "{text}");
    }

    /// The disk and what was taken out of a long talk hold no frame up.
    #[test]
    fn after_two_hours_of_talk_the_window_is_quick() {
        let mut st = State::new();
        st.for_test(cards());
        st.has_key = true;
        let lines: Vec<Line> = (0..700).map(|i| Line { who: if i % 2 == 0 { Who::Them } else { Who::Me }, text: format!("{i}，{}", "那時候我負責門市的排班，每週一開會，把密碼和上週的問題講清楚。".repeat(3)), start: i as f64 * 10.0, end: i as f64 * 10.0 + 9.0 }).collect();
        st.live = Some(Interview::practiced_for_test(vec!["你怎麼排班？".into()], vec![0.0], lines));
        let log = st.live.as_ref().unwrap().log().clone();
        let mut w = Window::new(360.0, 900.0);
        let mut add = |ui: &mut Ui| running(ui, &mut st, &log);
        w.settled(&mut add);
        let once = (0..5).map(|_| { let t = worked(); w.frame(vec![], &mut add); worked() - t }).min().unwrap();
        assert!(once < Duration::from_millis(30), "{once:?} for a frame");
    }

    #[test]
    fn with_facts_but_no_cards_one_can_practice() {
        let home = Home::new();
        // The text, and whether the button can be pressed: one that can't is
        // half transparent. Not by a click, which would ask for the microphone.
        let shown = |st: &mut State| {
            let ctx = egui::Context::default();
            theme::install_fonts(&ctx);
            crate::i18n::CHINESE_HERE.set(true);
            let mut texts = vec![];
            for n in 0..4 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 3000.0))), time: Some(n as f64 * 0.3), ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| body(ui, "practice", |ui| practicing(ui, st)));
                out.textures_delta.clear();
                texts = out.shapes.into_iter().filter_map(|s| if let egui::Shape::Text(t) = s.shape { Some((t.galley.text().to_string(), t.fallback_color.a())) } else { None }).collect();
            }
            let button = texts.iter().find(|t| t.0 == "開始練習").expect("the button").1;
            (texts.iter().map(|t| t.0.clone() + "\n").collect::<String>(), button == 255)
        };
        let (none, start) = ("還沒有經歷卡", "請先在上方貼上職缺");
        for (job, facts, says, on) in [
            ("", vec![], Some(start), false),
            ("門市主管", vec![], Some(none), true),
            ("", vec!["我會潛水和攝影"], None, true),
            ("門市主管", vec!["我會潛水和攝影"], None, true),
            // They clash, so neither goes along.
            ("", vec!["我帶過 3 個人的團隊", "我帶過 9 個人的團隊"], Some(start), false),
            ("門市主管", vec!["我帶過 3 個人的團隊", "我帶過 9 個人的團隊"], Some(none), true),
        ] {
            let mut st = State::new();
            st.for_test(vec![]);
            (st.has_key, st.job) = (true, job.into());
            home.put(serde_json::json!({"version": 1, "facts": facts.iter().enumerate().map(|(i, t)| fact(i as u64 + 1, t)).collect::<Vec<_>>()}).to_string());
            st.facts = Desk::new(home.store());
            st.facts.refresh();
            let (text, enabled) = shown(&mut st);
            assert_eq!(enabled, on, "{job} {facts:?}: {text}");
            for w in [none, start] {
                assert_eq!(text.contains(w), says == Some(w), "{job} {facts:?}: {text}");
            }
        }
    }

    /// Between the first click and the second, wherever an interview is deleted.
    #[test]
    fn deleting_an_interview_says_that_what_is_remembered_stays() {
        let (stays, unread) = ("記住的事實不會一起刪。要刪，請到準備面試那一頁的「我的記憶」。", "記憶檔讀不出來，記住的事實不會一起刪。要刪，請到準備面試那一頁的「我的記憶」，按「全部刪除…」。");
        let from = fact(1, "我會潛水和攝影");
        let good = |all: &[Fact]| serde_json::json!({"version": 1, "facts": all}).to_string();
        let other = Fact { at: 5, ..fact(2, "我做了 51 個 skill") };
        // What is in the file, whether the switch is on, and what it says when
        // that one, all, or the one that just ended is deleted.
        for (file, on, one, every, ended) in [
            (good(std::slice::from_ref(&from)), false, stays, stays, stays),
            (good(std::slice::from_ref(&from)), true, "", stays, stays),
            (good(&[other]), false, "", stays, ""),
            (good(&[]), false, "", "", ""),
            ("damaged".into(), false, unread, unread, unread),
            ("{\"version\":2}".into(), false, unread, unread, unread),
        ] {
            for (which, says) in [("one", one), ("all", every), ("ended", ended)] {
                for width in [360.0, 460.0] {
                    let home = Home::new();
                    let mut st = State::new();
                    st.for_test(vec![]);
                    st.folder = home.store().dir.with_file_name("interviews");
                    let path = past::new_path(&st.folder);
                    past::save(&path, &Past { at: from.at, secs: 60, title: "門市".into(), practice: true, lines: vec![Line { who: Who::Me, text: "我會潛水".into(), start: 1.0, end: 2.0 }], ..Past::default() }).unwrap();
                    st.past = past::list(&st.folder);
                    home.put(&file);
                    st.facts = Desk::new(home.store());
                    st.facts.refresh();
                    st.facts.along = (which == "one" && on).then_some((from.at, true));
                    st.looking = Some((which == "one").then_some(0));
                    let mut log = practiced(&[]);
                    log.saved = Some(path);
                    let mut w = Window::new(width, 3000.0);
                    let mut add = |ui: &mut Ui| if which == "ended" { body(ui, "kept", |ui| kept(ui, &mut st, &log)) } else { saved(ui, &mut st) };
                    let seen = w.settled(&mut add);
                    assert!(!all(&seen).contains("不會一起刪"), "only when it is about to be: {}", all(&seen));
                    let delete = if which == "all" { "全部刪除…" } else { "刪除…" };
                    w.click(at(&seen, delete, 0), &mut add);
                    let seen = w.settled(&mut add);
                    neat_but(&seen, width, &["Mac"]);
                    let really = if which == "all" { t("Delete all for good?") } else { "確定刪除？無法復原" };
                    assert_eq!(count(&seen, really), 1, "{}", all(&seen));
                    for text in [stays, unread] {
                        assert_eq!(count(&seen, text), (text == says) as usize, "{which} {on} {file}: {}", all(&seen));
                    }
                    // It is still the second click that does it, and only that.
                    assert_eq!(past::list(&st.folder).0.len(), 1);
                    let mut add = |ui: &mut Ui| if which == "ended" { body(ui, "kept", |ui| kept(ui, &mut st, &log)) } else { saved(ui, &mut st) };
                    w.click(at(&seen, really, 0), &mut add);
                    assert!(past::list(&st.folder).0.is_empty());
                }
            }
        }
    }

    /// Another window deleted one after this interview began.
    #[test]
    fn a_review_doesnt_take_a_fact_that_is_gone() {
        let home = Home::new();
        let mut d = desk(&home, &[("我會潛水和攝影", MINE[2]), ("我帶過 3 個工讀生", MINE[1])]);
        let sent = d.material(&cards(), "");
        assert_eq!(sent.len(), 3);
        let other = home.store();
        other.remove(&[other.load().unwrap()[0].id]).unwrap();
        let now = d.anew(&cards(), "");
        assert_eq!(now.iter().map(|c| c.points.as_str()).collect::<Vec<_>>(), [cards()[0].points.as_str(), "我帶過 3 個工讀生"]);
        assert_eq!(d.sent, sent, "what the last answer counts on");
        // A file that can't be read is no reason not to review.
        home.put("damaged");
        assert_eq!(d.anew(&cards(), ""), cards());
        let src = include_str!("../interview.rs").split("#[cfg(test)]\nmod tests").next().unwrap();
        for (i, _) in src.match_indices("review::start(") {
            let l = src[i..].lines().next().unwrap();
            assert!(l.contains("facts.anew(&"), "{l}");
        }
    }

    #[test]
    fn a_saved_interview_can_take_its_facts_along_but_only_if_they_say_so() {
        let one = |practice| Past { at: 1_766_700_000, secs: 60, title: "門市".into(), practice, lines: vec![Line { who: Who::Me, text: "我會潛水".into(), start: 1.0, end: 2.0 }], ..Past::default() };
        for with_facts in [false, true] {
            let home = Home::new();
            let mut st = State::new();
            st.for_test(vec![]);
            st.folder = home.store().dir.with_file_name("interviews");
            past::save(&past::new_path(&st.folder), &one(true)).unwrap();
            st.past = past::list(&st.folder);
            // Two from it, and one from an interview at the same time.
            let same = [fact(1, "我會潛水和攝影"), fact(2, "我做了 51 個 skill"), Fact { practice: false, ..fact(3, "我會開船和修船") }];
            home.put(serde_json::json!({"version": 1, "facts": same}).to_string());
            st.facts = Desk::new(home.store());
            st.facts.refresh();
            st.looking = Some(Some(0));
            let mut w = Window::new(360.0, 9000.0);
            let mut add = |ui: &mut Ui| saved(ui, &mut st);
            let seen = w.settled(&mut add);
            neat(&seen, 360.0);
            let label = at(&seen, "一併刪除記住的 2 條", 0);
            if with_facts {
                // The switch is at the end of the row.
                w.click(egui::pos2(360.0 - 16.0 - 12.0 - 17.0, label.y), &mut add);
            }
            w.click(at(&seen, "刪除…", 0), &mut add);
            assert_eq!(home.store().load().unwrap().len(), 3, "not with the first click");
            let seen = w.settled(&mut add);
            w.click(at(&seen, "確定刪除？無法復原", 0), &mut add);
            w.settled(&mut add);
            assert!(past::list(&st.folder).0.is_empty());
            let left: Vec<u64> = home.store().load().unwrap().iter().map(|f| f.id).collect();
            assert_eq!(left, if with_facts { vec![3] } else { vec![1, 2, 3] });
            assert_eq!(st.facts.facts.len(), left.len());
        }
        // None from it: nothing to ask. And all saved ones never take facts along.
        let home = Home::new();
        let d = desk(&home, &[("我會潛水和攝影", MINE[2])]);
        let mut on = true;
        let seen = Window::new(360.0, 900.0).settled(|ui| body(ui, "also", |ui| assert!(also(ui, &d, 5, true, &mut on).is_empty())));
        assert_eq!(all(&seen), "");
        let mut st = State::new();
        st.for_test(vec![]);
        (st.folder, st.facts) = (home.store().dir.with_file_name("interviews"), d);
        past::save(&past::new_path(&st.folder), &one(true)).unwrap();
        st.delete(None);
        assert_eq!((past::list(&st.folder).0.len(), home.store().load().unwrap().len()), (0, 1));
    }

    #[test]
    fn the_page_before_an_interview_says_how_many_and_opens_the_list() {
        crate::notice::for_tests::agreed();
        let home = Home::new();
        let mut st = State::new();
        st.for_test(cards());
        st.facts = desk(&home, &[("我帶過 3 個工讀生", MINE[1]), ("我會潛水和攝影", MINE[2])]);
        for width in [360.0, 460.0] {
            let mut w = Window::new(width, 9000.0);
            let seen = w.settled(|ui| body(ui, "row", |ui| row(ui, &mut st.facts)));
            neat(&seen, width);
            assert!(all(&seen).contains("已記住 2 條") && !st.facts.open, "{}", all(&seen));
        }
        let mut w = Window::new(360.0, 9000.0);
        let mut add = |ui: &mut Ui| window(ui, &mut st);
        let seen = w.settled(&mut add);
        assert!(all(&seen).contains("我的記憶") && all(&seen).contains("已記住 2 條"), "{}", all(&seen));
        let row_y = at(&seen, "已記住 2 條", 0).y;
        let view = seen.iter().filter(|(_, g, _)| g.text() == "查看").map(|(r, ..)| r.center()).min_by_key(|p| (p.y - row_y).abs() as i32).expect("a button");
        w.click(view, &mut add);
        let seen = w.settled(&mut add);
        assert!(all(&seen).contains(&format!("你說的：「{}」", MINE[2])) && !all(&seen).contains("開始聆聽"), "{}", all(&seen));
        w.click(at(&seen, "返回", 0), &mut add);
        assert!(all(&w.settled(&mut add)).contains("已記住 2 條"));
        assert!(!st.facts.open);
    }

    #[test]
    fn an_interview_starts_with_the_facts_or_without_them_but_it_starts() {
        let home = Home::new();
        let mut st = State::new();
        st.for_test(cards());
        st.facts = desk(&home, &[("我會潛水和攝影", MINE[2])]);
        // Another OpenWhy remembered one meanwhile.
        home.store().confirm(&new("我帶過 3 個工讀生", MINE[1]), "我帶過 3 個工讀生").unwrap();
        let go = |st: &mut State| {
            st.consent = Consent { told: true, transcript: true, suggestions: true, cloud: false, screen: false, keep: false };
            st.start(Source::File("/none".into()));
            assert!(st.live.is_some());
            st.facts.sent.iter().map(|c| c.points.clone()).collect::<Vec<_>>()
        };
        let sent = go(&mut st);
        assert_eq!(sent[0], cards()[0].points);
        assert!(sent.len() == 3 && sent.iter().any(|p| p == "我帶過 3 個工讀生") && sent.iter().any(|p| p == "我會潛水和攝影"), "{sent:?}");
        assert_eq!(st.cards, cards(), "the person's own are as they were");
        st.again();
        home.put("damaged");
        assert_eq!(go(&mut st).len(), 1);
        assert_eq!(st.facts.trouble, Some(Trouble::Damaged));
        assert_eq!(st.facts.cards(&cards(), "").len(), 1);
    }

    /// The questions, the review and what they cost: all with the same cards.
    #[test]
    fn nothing_that_asks_claude_forgets_the_facts() {
        let src = include_str!("../interview.rs").split("#[cfg(test)]\nmod tests").next().unwrap();
        for (call, times) in [("Plan {", 2), ("practice::questions(", 1), ("practice::most(", 1), ("review::start(", 3), ("review::most(", 1)] {
            let all: Vec<&str> = src.match_indices(call).filter(|(i, _)| !src[..*i].ends_with("struct ")).map(|(i, _)| src[i..].lines().next().unwrap()).collect();
            assert_eq!(all.len(), times, "{call}: look at this check too");
            for l in all {
                let l = ["facts.cards(&self.cards", "facts.cards(&st.cards", "facts.anew(&self.cards", "facts.anew(&st.cards", "facts.material(&self.cards", "facts.material(&st.cards"].iter().fold(l.to_string(), |l, fine| l.replace(fine, ""));
                assert!(!l.contains("self.cards") && !l.contains("st.cards"), "without the facts: {l}");
            }
        }
        assert!(!src.contains("let cards = self.cards.clone()") && !src.contains("let cards = st.cards.clone()"), "without the facts");
        let home = Home::new();
        let mut d = desk(&home, &[("我會潛水和攝影", MINE[2])]);
        assert_eq!(d.cards(&cards(), ""), d.material(&cards(), ""));
        assert_eq!(d.sent.len(), 2);
    }

    #[test]
    fn it_is_offered_after_a_practice_and_only_after_an_interview_that_allows_it() {
        let lines = || MINE.iter().enumerate().map(|(i, m)| Line { who: Who::Me, text: m.to_string(), start: i as f64 * 9.0, end: i as f64 * 9.0 + 4.0 }).collect::<Vec<_>>();
        let asks = "這次說的，有哪些值得記住？";
        let mut st = State::new();
        st.for_test(cards());
        st.live = Some(Interview::practiced_for_test(vec!["你怎麼排班？".into()], vec![0.0], lines()));
        let see = |st: &mut State| {
            let log = st.live.as_ref().unwrap().log().clone();
            all(&Window::new(360.0, 9000.0).settled(|ui| running(ui, st, &log)))
        };
        assert!(see(&mut st).contains(asks));
        // A real one, by what was agreed to for it.
        st.live.as_ref().unwrap().log().practice = None;
        st.live.as_ref().unwrap().log().cloud = true;
        let c = Consent { told: true, transcript: true, suggestions: true, cloud: true, screen: false, keep: true };
        for (c, there) in [(c, true), (Consent { keep: false, ..c }, false), (Consent::default(), false)] {
            st.consent = c;
            assert_eq!(see(&mut st).contains(asks), there, "{c:?}");
        }
        // Not while it goes on.
        st.consent = c;
        st.live.as_ref().unwrap().log().phase = Phase::Listening;
        assert!(!see(&mut st).contains(asks));
    }

    /// The words of the contract at the top: the key, and the Chinese below it.
    #[test]
    fn every_text_is_in_both_languages() {
        let head = include_str!("facts_view.rs").split("use egui").next().unwrap();
        let block = head.split("//! ```text\n").nth(1).unwrap().split("//! ```").next().unwrap();
        let lines: Vec<&str> = block.lines().map(|l| l.trim_start_matches("//!").trim()).collect();
        assert!(lines.len() >= 50 && lines.len() % 2 == 0, "{}", lines.len());
        for two in lines.chunks(2) {
            assert!(!chinese(two[0]) && chinese(two[1]), "{two:?}");
            assert_eq!(crate::i18n::translate(true, two[0]), two[1]);
        }
    }
}
