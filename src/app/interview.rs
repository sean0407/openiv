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
use crate::interview::cards::{self, Card};
use crate::interview::{Consent, Interview, Log, Phase, Source};

const ORANGE: Color32 = Color32::from_rgb(0xff, 0x95, 0x00);
const GREEN: Color32 = Color32::from_rgb(0x28, 0xa7, 0x45);
/// The language the other side mostly speaks; English words in between are
/// heard too, if not as well.
const LOCALE: &str = "zh-TW";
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
    /// The card whose Remove was clicked once.
    removing: Option<usize>,
}

impl State {
    pub fn new() -> State {
        let (cards, problem) = match cards::load(&cards::path()) {
            Ok(c) => (c, None),
            Err(e) => (vec![], Some(format!("{e:#}"))),
        };
        State { consent: Consent::default(), cards, unsaved: false, locked: problem.is_some(), problem, live: None, removing: None }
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
            self.live = Some(Interview::start(agreed, source, self.cards.clone(), LOCALE, Arc::new(super::wake)));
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

    /// Ready for the next one, which needs its own consent.
    fn again(&mut self) {
        self.live = None;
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
                ("Turning their words into text", "The text stays on this Mac, and only until you close it.", &mut c.transcript),
                ("Suggestions during the interview", "Your own cards show up when they fit the question.", &mut c.suggestions),
                ("Sending the text to a cloud AI", "Nothing is sent in this version. This is for later.", &mut c.cloud),
            ] {
                w::row(ui, label, |ui| w::switch(ui, on, true)).on_hover_text(t(tip));
                w::hint(ui, tip);
            }
        });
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

fn running(ui: &mut Ui, st: &State, log: &Log) {
    let p = theme::pal(ui);
    let tall = ui.available_height();
    egui::Panel::bottom("interview-text")
        .exact_size((tall * 0.34).max(110.0))
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(16, 10)))
        .show(ui, |ui| {
            ui.label(RichText::new(t("What they say")).font(theme::semibold(SECONDARY)).color(p.secondary));
            ui.add_space(4.0);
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
        match &log.shown {
            Some(s) => card(ui, &s.card),
            None if st.consent.suggestions => w::hint(ui, "The card that fits the question appears here."),
            None => w::hint(ui, "Suggestions are off: they didn't agree to them."),
        }
    });
}

/// A card to glance at while talking.
fn card(ui: &mut Ui, c: &Card) {
    let p = theme::pal(ui);
    if !c.title.trim().is_empty() {
        ui.add(Label::new(RichText::new(c.title.trim()).font(theme::semibold(20.0)).color(p.text)).wrap());
        ui.add_space(8.0);
    }
    for point in c.shown_points() {
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(14.0, 24.0), Sense::hover());
            ui.painter().rect_filled(egui::Rect::from_center_size(r.center(), vec2(6.0, 6.0)), CornerRadius::same(3), theme::accent());
            ui.add(Label::new(RichText::new(point).size(17.0).color(p.text)).wrap());
        });
        ui.add_space(4.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_the_window_ends_it_and_forgets_the_consent() {
        let mut st = State { consent: Consent::default(), cards: vec![], unsaved: false, problem: None, locked: true, live: None, removing: None };
        st.start(Source::File("/none".into()));
        assert!(st.live.is_none(), "not without consent");
        st.consent = Consent { told: true, transcript: true, suggestions: true, cloud: true };
        st.start(Source::File("/none".into()));
        assert!(st.open(), "an update waits");
        st.closed();
        assert!(!st.open() && !st.running());
        assert_eq!(st.consent, Consent::default());
    }
}
