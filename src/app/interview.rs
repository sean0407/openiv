//! The interview window: what was agreed and the cards before it starts; the
//! card that fits and the words while it runs. An ordinary window: whoever
//! sees the screen sees it too.

use std::sync::Arc;
use std::time::Duration;

use egui::{Align, Button, Color32, CornerRadius, Label, Layout, Margin, RichText, ScrollArea, Sense, TextEdit, Ui, vec2};

use super::theme::{self, BODY, SECONDARY, TOOLBAR_H};
use super::ui::toolbar;
use super::widgets::{self as w};
use crate::i18n::{t, tf};
use crate::interview::budget::{Book, Model};
use crate::interview::cards::{self, Card};
use crate::interview::claude::KEY;
use crate::interview::coach::{Ai, Shown};
use crate::interview::{Consent, Interview, Lang, Log, Phase, Source};

const ORANGE: Color32 = Color32::from_rgb(0xff, 0x95, 0x00);
const GREEN: Color32 = Color32::from_rgb(0x28, 0xa7, 0x45);
const LANGS: [(Lang, &str, bool, &str); 2] = [(Lang::Chinese, "Chinese", true, ""), (Lang::English, "English", true, "")];
/// Quiet for this long after the start: something may be set up wrong.
const QUIET: Duration = Duration::from_secs(12);

/// What the window holds.
pub struct State {
    /// For the next interview only: cleared after each.
    pub consent: Consent,
    cards: Vec<Card>,
    /// The cards on disk differ.
    unsaved: bool,
    /// Why the cards can't be read or saved.
    problem: Option<String>,
    /// The file is there but unreadable: it must not be replaced.
    locked: bool,
    live: Option<Interview>,
    /// What they speak; stays for the next interview.
    pub lang: Lang,
    /// The card whose Remove was clicked once.
    removing: Option<usize>,
    /// The month's limit and costs, as read when the window last showed them
    /// anew; None if the file is broken.
    book: Option<Book>,
    has_key: bool,
    /// The key being typed in; gone once it is in the keychain.
    key: String,
    key_problem: Option<String>,
    removing_key: bool,
}

impl State {
    pub fn new() -> State {
        let (cards, problem) = match cards::load(&cards::path()) {
            Ok(c) => (c, None),
            Err(e) => (vec![], Some(format!("{e:#}"))),
        };
        State {
            consent: Consent::default(),
            cards,
            unsaved: false,
            locked: problem.is_some(),
            problem,
            live: None,
            lang: Lang::default(),
            removing: None,
            book: None,
            has_key: false,
            key: String::new(),
            key_problem: None,
            removing_key: false,
        }
    }

    /// It is listening, or about to.
    pub fn running(&self) -> bool {
        self.live.as_ref().is_some_and(|l| !l.is_over())
    }

    /// An interview runs or its text is still there: an update must wait.
    pub fn open(&self) -> bool {
        self.live.is_some()
    }

    fn save(&mut self) {
        if self.unsaved && !self.locked {
            match cards::save(&cards::path(), &self.cards) {
                Ok(()) => (self.unsaved, self.problem) = (false, None),
                Err(e) => self.problem = Some(format!("{e:#}")),
            }
        }
    }

    pub fn start(&mut self, source: Source) {
        self.save();
        if self.running() || super::updater::installing() {
            return;
        }
        if let Some(agreed) = self.consent.agreed() {
            self.live = Some(Interview::start(agreed, source, self.cards.clone(), self.lang, Arc::new(super::wake)));
        }
    }

    /// The window closes: nothing goes on listening unseen, and the text and
    /// the consent are gone.
    pub fn closed(&mut self) {
        self.save();
        if let Some(l) = self.live.take() {
            // It waits for the transcriber to end.
            std::thread::spawn(move || drop(l));
        }
        self.again();
    }

    /// The app quits: what must end first (it may take a moment).
    pub fn take(&mut self) -> Option<Interview> {
        self.save();
        self.live.take()
    }

    /// The window opens, or shows the time before an interview again.
    pub fn refresh(&mut self) {
        self.book = Book::load(&Book::path()).ok();
        self.has_key = KEY.exists();
    }

    /// Change the limit or the model.
    fn set_book(&mut self, change: impl FnOnce(&mut Book)) {
        self.book = Book::update(&Book::path(), change).ok().map(|b| b.0);
    }

    /// Ready for the next one, which needs its own consent.
    fn again(&mut self) {
        self.live = None;
        self.key.clear();
        self.refresh();
        self.consent = Consent::default();
    }

    /// Example cards for the window's self-test; they are not saved.
    pub fn for_test(&mut self, cards: Vec<Card>) {
        self.locked = true;
        self.cards = cards;
    }
}

pub fn window(ui: &mut Ui, st: &mut State) {
    let p = theme::pal(ui);
    let log = st.live.as_ref().map(|l| l.log().clone());
    egui::Panel::top("interview-toolbar")
        .exact_size(TOOLBAR_H)
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(12, 0)))
        .show(ui, |ui| {
            toolbar(ui, |ui| {
                ui.label(RichText::new(t("Interview")).font(theme::semibold(BODY)));
                ui.add_space(6.0);
                if let Some(log) = &log {
                    status(ui, log);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| match log.as_ref().map(|l| &l.phase) {
                    None => {}
                    Some(Phase::Ended(_)) => {
                        if ui.button(t("New Interview")).on_hover_text(t("Clears this one's text. The next one needs its own consent.")).clicked() {
                            st.again();
                        }
                    }
                    Some(Phase::Stopping) => {
                        ui.add_enabled(false, Button::new(t("End")));
                    }
                    Some(_) => {
                        if ui.button(t("End")).clicked()
                            && let Some(l) = &st.live
                        {
                            l.stop();
                        }
                    }
                });
            });
        });
    match &log {
        Some(log) => running(ui, st, log),
        None => prepare(ui, st),
    }
}

fn status(ui: &mut Ui, log: &Log) {
    let gray = theme::pal(ui).secondary;
    let (text, color) = match &log.phase {
        Phase::Starting => (t("Starting…").to_string(), gray),
        Phase::Downloading => (t("Downloading Apple's speech model…").to_string(), gray),
        Phase::Listening => {
            let s = log.since.map_or(0, |s| s.elapsed().as_secs());
            ui.ctx().request_repaint_after(Duration::from_millis(500));
            (tf("● Listening  {}", &[&format!("{}:{:02}", s / 60, s % 60)]), GREEN)
        }
        Phase::Stopping => (t("Stopping…").to_string(), gray),
        Phase::Ended(None) => (t("Ended").to_string(), gray),
        Phase::Ended(Some(_)) => (t("Stopped by a problem").to_string(), ORANGE),
    };
    ui.label(RichText::new(text).font(theme::semibold(SECONDARY + 1.0)).color(color));
}

/// `id`: what is shown, each with its own scroll position.
fn body(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut Ui)) {
    let p = theme::pal(ui);
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(p.sidebar)).show(ui, |ui| {
        ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
            egui::Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 0, bottom: 16 }).show(ui, add);
        });
    });
}

/// A heading above a card.
fn heading(ui: &mut Ui, title: &str) {
    ui.add_space(16.0);
    ui.label(RichText::new(t(title)).font(theme::semibold(BODY)));
    ui.add_space(6.0);
}

fn prepare(ui: &mut Ui, st: &mut State) {
    let p = theme::pal(ui);
    egui::Panel::bottom("interview-start")
        .exact_size(64.0)
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(16, 10)))
        .show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let installing = super::updater::installing();
                let ready = st.consent.agreed().is_some() && !installing;
                let text = RichText::new(t("Start Listening")).font(theme::semibold(BODY));
                let text = if ready { text.color(Color32::WHITE) } else { text };
                let mut button = Button::new(text).min_size(vec2(120.0, 32.0));
                if ready {
                    button = button.fill(theme::accent());
                }
                if ui.add_enabled(ready, button).clicked() {
                    st.start(Source::System);
                }
                let why = if installing {
                    "Installing an update; OpenIV reopens in a moment."
                } else if !ready {
                    "Turn on the first two to start."
                } else if !st.consent.suggestions {
                    "Only the text: cards stay hidden without consent to suggestions."
                } else {
                    "Listens to everything this Mac plays, so mute other sounds."
                };
                ui.add_space(8.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| w::hint(ui, why));
            });
        });
    body(ui, "prepare", |ui| {
        heading(ui, "What did they agree to this time?");
        w::card(ui, |ui| {
            let c = &mut st.consent;
            for (label, tip, on) in [
                ("They know I use AI", "You told them before this interview, and they said yes.", &mut c.told),
                ("Turning their words into text", "Done on this Mac. The text isn't saved, and is gone when you close it.", &mut c.transcript),
                ("Suggestions during the interview", "Your own cards show up when they fit the question.", &mut c.suggestions),
                ("Sending the text to a cloud AI", "The latest words and your cards go to Claude, which picks your points. Needs suggestions too.", &mut c.cloud),
            ] {
                w::row(ui, label, |ui| w::switch(ui, on, true)).on_hover_text(t(tip));
                w::hint(ui, tip);
            }
        });
        if st.consent.cloud && !st.consent.suggestions {
            ui.add_space(6.0);
            w::hint(ui, "Claude stays off: turn on suggestions as well.");
        }
        heading(ui, "What do they speak?");
        w::card(ui, |ui| {
            w::segmented(ui, &mut st.lang, &LANGS);
            w::hint(ui, "Chinese also hears English words in between. For whole English sentences choose English. You can change it while they talk.");
        });
        heading(ui, "Claude");
        claude(ui, st);
        heading(ui, "My experience cards");
        w::hint(ui, "The card whose keywords come up shows its first three points. Use only what you really did.");
        ui.add_space(6.0);
        if let Some(e) = &st.problem {
            ui.add(Label::new(RichText::new(tf("The cards can't be read or saved: {}", &[e])).size(SECONDARY + 1.0).color(ORANGE)).wrap());
            ui.add_space(6.0);
        }
        let mut gone = None;
        let mut editing = false;
        ui.add_enabled_ui(!st.locked, |ui| {
            for (i, c) in st.cards.iter_mut().enumerate() {
                w::card(ui, |ui| {
                    let mut edit = |ui: &mut Ui, text: &mut String, hint: &str, rows: usize| {
                        let e = if rows > 1 { TextEdit::multiline(text).desired_rows(rows) } else { TextEdit::singleline(text) };
                        let r = ui.add(e.hint_text(t(hint)).char_limit(600).margin(vec2(8.0, 4.0)).desired_width(ui.available_width()));
                        st.unsaved |= r.changed();
                        editing |= r.has_focus();
                    };
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // It can't be undone: a second click.
                            let sure = st.removing == Some(i);
                            let b = ui.button(if sure { RichText::new(t("Remove?")).color(ORANGE) } else { t("Remove").into() });
                            if b.clicked() && sure {
                                gone = Some(i);
                            } else if b.clicked() {
                                st.removing = Some(i);
                            } else if sure && b.clicked_elsewhere() {
                                st.removing = None;
                            }
                            edit(ui, &mut c.title, "Title, such as RAG support bot", 1);
                        });
                    });
                    edit(ui, &mut c.keywords, "Keywords, separated by commas", 1);
                    edit(ui, &mut c.points, "Points, one a line", cards::POINTS);
                });
                ui.add_space(8.0);
            }
            if ui.button(t("Add Card")).clicked() {
                st.cards.push(Card::default());
            }
        });
        if let Some(i) = gone {
            st.cards.remove(i);
            st.removing = None;
            st.unsaved = true;
        }
        // Once the typing in a field is done.
        if !editing {
            st.save();
        }
    });
}

fn running(ui: &mut Ui, st: &mut State, log: &Log) {
    // The next interview starts in the one that works.
    st.lang = log.lang;
    let p = theme::pal(ui);
    let tall = ui.available_height();
    egui::Panel::bottom("interview-text")
        .exact_size((tall * 0.34).max(110.0))
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(16, 10)))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), Layout::right_to_left(Align::Center), |ui| {
                if log.phase == Phase::Listening {
                    ui.allocate_ui_with_layout(vec2(132.0, 28.0), Layout::left_to_right(Align::Center), |ui| {
                        let mut lang = log.want;
                        if w::segmented(ui, &mut lang, &LANGS)
                            && let Some(l) = &st.live
                        {
                            l.speak(lang);
                        }
                    });
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let text = match log.want != log.lang {
                        true if log.fetching => "Downloading the language…",
                        true => "Changing the language…",
                        false => "What they say",
                    };
                    ui.add(Label::new(RichText::new(t(text)).font(theme::semibold(SECONDARY)).color(p.secondary)).truncate());
                });
            });
            ui.add_space(4.0);
            if let Some(e) = &log.lang_problem {
                ui.add(Label::new(RichText::new(tf("The language stays as it was: {}", &[&t(e)])).size(SECONDARY).color(ORANGE)).truncate()).on_hover_text(t(e));
            }
            ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                for l in &log.lines {
                    ui.add(Label::new(RichText::new(&l.text).size(BODY)).wrap());
                }
                if !log.partial.is_empty() {
                    ui.add(Label::new(RichText::new(&log.partial).size(BODY).color(p.secondary)).wrap());
                }
                if log.lines.is_empty() && log.partial.is_empty() {
                    let quiet = log.since.is_some_and(|s| s.elapsed() > QUIET) && !log.heard_sound;
                    let text = match log.phase {
                        Phase::Ended(_) => "Nothing was heard.",
                        _ if quiet => "No sound yet. Check that the call plays on this Mac and isn't muted.",
                        _ => "Their words appear here.",
                    };
                    w::hint(ui, text);
                }
            });
        });
    body(ui, ("card", log.shown.as_ref().map(|s| s.at)), |ui| {
        if let Phase::Ended(Some(why)) = &log.phase {
            ui.add_space(12.0);
            ui.add(Label::new(RichText::new(tf("Listening stopped: {}", &[&t(why)])).color(ORANGE)).wrap());
        }
        ui.add_space(14.0);
        let c = &log.coach;
        ai(ui, c);
        match &log.shown {
            Some(s) => {
                if c.ai != Ai::Off {
                    label(ui, "My experience cards");
                }
                card(ui, &s.card);
            }
            None if st.consent.suggestions => w::hint(ui, "The card that fits the question appears here."),
            None => w::hint(ui, "Suggestions are off: they didn't agree to them."),
        }
    });
}

/// The key, the model and the money.
fn claude(ui: &mut Ui, st: &mut State) {
    w::card(ui, |ui| {
        if st.has_key {
            w::row(ui, "API key: in the keychain", |ui| {
                let b = ui.button(if st.removing_key { RichText::new(t("Remove?")).color(ORANGE) } else { t("Remove").into() });
                if b.clicked() && st.removing_key {
                    st.key_problem = KEY.remove().err().map(|e| format!("{e:#}"));
                    (st.has_key, st.removing_key) = (KEY.exists(), false);
                } else if b.clicked() {
                    st.removing_key = true;
                } else if b.clicked_elsewhere() {
                    st.removing_key = false;
                }
            });
        } else {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ok = !st.key.trim().is_empty();
                    if ui.add_enabled(ok, Button::new(t("Save Key"))).clicked() {
                        match KEY.save(st.key.trim()) {
                            Ok(()) => {
                                st.key.clear();
                                (st.has_key, st.key_problem) = (true, None);
                            }
                            Err(e) => st.key_problem = Some(format!("{e:#}")),
                        }
                    }
                    ui.add(TextEdit::singleline(&mut st.key).password(true).hint_text(t("Claude API key")).char_limit(300).margin(vec2(8.0, 4.0)).desired_width(ui.available_width()));
                });
            });
            w::hint(ui, "Kept only in this Mac's keychain. Without a key, the cards work by themselves.");
        }
        if let Some(e) = &st.key_problem {
            ui.add(Label::new(RichText::new(tf("The key can't be saved or removed: {}", &[e])).size(SECONDARY + 1.0).color(ORANGE)).wrap());
        }
        ui.add_space(4.0);
        let Some(mut b) = st.book.clone() else {
            ui.add(Label::new(RichText::new(t("claude.json can't be read, so Claude stays off.")).color(ORANGE)).wrap());
            return;
        };
        let models = [(Model::Sonnet, "Sonnet 5.6", true, "Understands more, takes longer"), (Model::Haiku, "Haiku 5.5", true, "Faster, and a twentieth of the price")];
        if w::segmented(ui, &mut b.model, &models) {
            let m = b.model;
            st.set_book(|b| b.model = m);
        }
        for (name, value, limit) in [("Limit a month", b.limit, true), ("Tell me from", b.warn, false)] {
            w::row(ui, name, |ui| {
                let mut v = value;
                let r = ui.add(egui::DragValue::new(&mut v).prefix("US$").range(0.0..=1000.0).max_decimals(0).speed(1.0).update_while_editing(false));
                if r.changed() {
                    st.set_book(|b| if limit { b.limit = v } else { b.warn = v });
                }
            });
        }
        w::row(ui, "OpenIV used this month", |ui| ui.label(format!("US${:.2}", b.spent())));
        w::hint(ui, "Only what OpenIV used. Set the limit for the whole account in Claude Console.");
    });
}

fn label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(t(text)).font(theme::semibold(SECONDARY)).color(theme::pal(ui).secondary));
    ui.add_space(4.0);
}

/// Claude's points, or why there are none.
fn ai(ui: &mut Ui, c: &Shown) {
    let p = theme::pal(ui);
    let trouble = |ui: &mut Ui, text: String| {
        ui.add(Label::new(RichText::new(text).size(SECONDARY + 1.0).color(ORANGE)).wrap());
    };
    if c.ai == Ai::Off {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t("Claude's points")).font(theme::semibold(SECONDARY)).color(p.secondary));
        if c.thinking {
            ui.label(RichText::new(t("Thinking…")).size(SECONDARY).color(theme::accent()));
        }
        ui.label(RichText::new(tf("US${} · month US${}", &[&format!("{:.3}", c.cost), &format!("{:.2}", c.month)])).size(SECONDARY).color(if c.warn { ORANGE } else { p.secondary }));
    });
    if c.warn && c.ai != Ai::Limit {
        trouble(ui, t("This month's costs have reached the amount you set to be told.").into());
    }
    ui.add_space(4.0);
    match &c.ai {
        Ai::Off | Ai::Ready => {}
        Ai::NoKey => trouble(ui, t("Claude is off: there is no API key.").into()),
        Ai::NoCards => trouble(ui, t("Claude is off: there are no cards with points.").into()),
        Ai::Limit => trouble(ui, t("The month's limit is reached, so Claude is off. Text and cards go on.").into()),
        Ai::Failed(e) => trouble(ui, tf("Claude didn't answer: {}", &[e])),
        Ai::Stopped(e) => trouble(ui, tf("Claude is off: {}", &[e])),
    }
    if let Some(a) = &c.answer {
        if !a.question.is_empty() {
            ui.add(Label::new(RichText::new(&a.question).font(theme::semibold(BODY)).color(p.text)).wrap());
            ui.add_space(4.0);
        }
        for point in &a.points {
            bullet(ui, |ui| {
                ui.add(Label::new(RichText::new(&point.text).size(17.0).color(p.text)).wrap());
                ui.add(Label::new(RichText::new(tf("From: {}", &[&point.source])).size(SECONDARY).color(p.secondary)).truncate());
            });
        }
        if a.points.is_empty() {
            let why = if a.nothing { "Your cards have nothing on this. Say so, and how you would go about it." } else { "Left out: the points didn't match your cards." };
            ui.add(Label::new(RichText::new(t(why)).color(p.text)).wrap());
        }
    }
    ui.add_space(14.0);
}

fn bullet(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(14.0, 24.0), Sense::hover());
        ui.painter().rect_filled(egui::Rect::from_center_size(r.center(), vec2(6.0, 6.0)), CornerRadius::same(3), theme::accent());
        ui.vertical(add);
    });
    ui.add_space(4.0);
}

/// A card to glance at while talking.
fn card(ui: &mut Ui, c: &Card) {
    let p = theme::pal(ui);
    if !c.title.trim().is_empty() {
        ui.add(Label::new(RichText::new(c.title.trim()).font(theme::semibold(20.0)).color(p.text)).wrap());
        ui.add_space(8.0);
    }
    for point in c.shown_points() {
        bullet(ui, |ui| {
            ui.add(Label::new(RichText::new(point).size(17.0).color(p.text)).wrap());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_the_window_ends_it_and_forgets_the_consent() {
        let mut st = State::new();
        st.for_test(vec![]);
        st.start(Source::File("/none".into()));
        assert!(st.live.is_none(), "not without consent");
        st.consent = Consent { told: true, transcript: true, suggestions: true, cloud: false };
        st.start(Source::File("/none".into()));
        assert!(st.open(), "an update waits");
        st.closed();
        assert!(!st.open() && !st.running());
        assert_eq!(st.consent, Consent::default());
    }
}
