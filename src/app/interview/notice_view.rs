//! The privacy notice and the terms on the screen: what it means that somebody agreed,
//! and what may go when, is in `notice`.
//!
//! - It is in the interview window, the only one from which anything can be sent, in
//!   place of all its pages ([`window`](super::window)) while [`notice::now`] isn't `Agreed` and they
//!   haven't said "Not Now". The toolbar stays, and says what it always says. The window
//!   for recording has nothing of it. What is already running in the window isn't
//!   covered.
//! - [`page`] only draws, and returns what was clicked. The window agrees
//!   (`Notice::agree`); if that can't be kept, the page stays, with both ticks, and says so.
//! - Both texts are there in full, one below the other, letter by letter as they are in
//!   `notice/texts.rs` and in the App's language, each with its own box right below. Neither box
//!   is ticked, whatever was agreed to before. The rest scrolls; the two buttons are always
//!   there. The text can be selected.
//! - A tick is for what was on the screen. In the frame that the App's language is another one, both
//!   are gone ([`page`] does that), and so they are when the window is closed (`State::closed`): Agree
//!   never works for a text in a language that wasn't there.
//! - Agree works once both are ticked. Not Now always does, and leads to the
//!   window as it always was, with everything on this Mac. On top of each page there is
//!   then [`strip`]: that nothing goes, and a button that brings the page back, with
//!   empty boxes. After Not Now it doesn't come by itself again until the App is opened again.
//! - Signing in brings the page if `notice::at_the_door` isn't `Agreed`, also when
//!   everything else goes on; Not Now leads back. That the texts have changed is only
//!   there if they have.
//! - The window tells `Notice::agree` whether somebody is signed in (`Account::signed_in`).
//! - With unfinished texts there are no texts, no boxes and nothing to agree to: only
//!   that this version can't use the cloud, and the way on.
//! - By keyboard: Tab goes to the boxes and the buttons in the order they are in, Space ticks and
//!   presses, Return presses; Page Down, Page Up, Home, End, Space with nothing chosen,
//!   and the arrows scroll, and what Tab gets to scrolls into view. There is no
//!   shortcut that agrees.
//! - For VoiceOver the boxes are check boxes with their whole sentence as the name, the
//!   buttons are buttons, a button that doesn't work yet says so, and each paragraph is a
//!   text of its own.
//! - At the smallest window, 360 × 420, nothing is cut short or lies on something
//!   else, in both languages, in the light and in the dark.
//! - The account's card (`account_view`): without agreeing, somebody who is signed in
//!   gets `Stop::text` there, and both ways out. Delete Account asks whose account
//!   it is only then (`Backend::who_leaves`), and goes on as ever. Sign In brings the page.
//! - Above that card there is `notice::LEFT_BEHIND`, for as long as `Notice::left_behind`.
//! - During an interview this page isn't there, nor right after it, until New Interview. What is said
//!   there in place of suggestions goes through `notice::while_it_runs`.
//! - A window of a self-test (`app::scripted`) doesn't show it unless it is asked to:
//!   nothing goes from there either.
//!
//! Its words, a key for `i18n` and the Chinese below it:
//!
//! ```text
//! Before Anything Goes to the Cloud
//! 使用雲端功能之前
//! Nothing leaves this Mac until you agree. Recording, your cards and saved interviews work without it.
//! 在你同意之前，任何資料都不會離開這台 Mac。不同意也能錄影、使用經歷卡和查看面試紀錄。
//! These texts have changed since you last agreed. Please read them again.
//! 內容在你上次同意之後有更新，請重新閱讀。
//! Privacy Notice
//! 隱私權告知
//! Terms of Service
//! 服務條款
//! I have read the privacy notice and agree to it
//! 我已閱讀並同意隱私權告知
//! I have read the terms of service and agree to them
//! 我已閱讀並同意服務條款
//! Agree
//! 同意
//! Not Now
//! 先不要
//! Your agreement can't be saved on this Mac, so nothing is sent. Try again.
//! 你的同意無法存在這台 Mac 上，所以不會送出任何資料。請再試一次。
//! This version can't use the cloud: its privacy notice and terms aren't finished. Nothing is sent.
//! 這個版本不能使用雲端功能：隱私權告知與服務條款還沒完成。不會送出任何資料。
//! Go On Without the Cloud
//! 不用雲端，繼續
//! Nothing goes to the cloud: you haven't agreed yet.
//! 還沒同意，不會送出任何資料到雲端。
//! Read and Agree…
//! 閱讀並同意…
//! ```

use egui::{Checkbox, EventFilter, Key, Label, Margin, RichText, Ui, vec2};

use super::{BODY, SECONDARY, body, heading, large, theme, w, warning};
use crate::i18n::{chinese, t};
use crate::notice::{Now, Texts};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Shown {
    /// The privacy notice, and the terms.
    pub ticked: [bool; 2],
    /// They agreed, and it couldn't be kept.
    pub unsaved: bool,
    /// Whether it was in Chinese when it was last drawn.
    pub chinese: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Click {
    Agree,
    NotNow,
}

/// Draws all of it, below the toolbar.
pub(super) fn page(ui: &mut Ui, s: &mut Shown, now: Now, texts: &Texts) -> Option<Click> {
    if s.chinese.replace(chinese()).is_some_and(|was| was != chinese()) {
        s.ticked = [false, false];
    }
    if s.unsaved {
        egui::Panel::top("notice-unsaved").frame(egui::Frame::NONE.fill(theme::pal(ui).sidebar).inner_margin(Margin::symmetric(16, 4))).show(ui, |ui| {
            warning(ui, t("Your agreement can't be saved on this Mac, so nothing is sent. Try again."));
        });
    }
    // Before the buttons, so that Tab gets to the boxes first.
    egui::Panel::top("notice-texts").exact_size(ui.available_height() - 52.0).frame(egui::Frame::NONE).show(ui, |ui| {
        body(ui, "notice", |ui| {
            scroll(ui);
            heading(ui, "Before Anything Goes to the Cloud");
            let Now::Ask { again } = now else {
                warning(ui, t("This version can't use the cloud: its privacy notice and terms aren't finished. Nothing is sent."));
                return;
            };
            let color = theme::pal(ui).text;
            ui.add(Label::new(RichText::new(t("Nothing leaves this Mac until you agree. Recording, your cards and saved interviews work without it.")).size(SECONDARY + 1.0).color(color)).wrap());
            if again {
                warning(ui, t("These texts have changed since you last agreed. Please read them again."));
            }
            for ((title, text, agree), ticked) in [
                ("Privacy Notice", texts.privacy, "I have read the privacy notice and agree to it"),
                ("Terms of Service", texts.terms, "I have read the terms of service and agree to them"),
            ]
            .into_iter()
            .zip(&mut s.ticked)
            {
                heading(ui, title);
                w::card(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    for p in if chinese() { text.zh } else { text.en }.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
                        ui.add(Label::new(RichText::new(p).size(BODY).color(color)).wrap().selectable(true));
                    }
                });
                ui.add_space(8.0);
                let tick = ui.add(Checkbox::new(ticked, RichText::new(t(agree)).size(BODY).color(color)));
                if tick.gained_focus() {
                    tick.scroll_to_me(None);
                }
            }
        });
    });
    let p = theme::pal(ui);
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(16, 10)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if now == Now::Unfinished {
                    return large(ui, true, false, "Go On Without the Cloud").then_some(Click::NotNow);
                }
                let agree = large(ui, s.ticked == [true, true], true, "Agree").then_some(Click::Agree);
                large(ui, true, false, "Not Now").then_some(Click::NotNow).or(agree)
            })
            .inner
        })
        .inner
}

/// By keyboard, what egui doesn't do itself.
fn scroll(ui: &mut Ui) {
    let chosen = ui.memory(|m| m.focused());
    if let Some(id) = chosen {
        // The arrows would go to another box.
        ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { vertical_arrows: true, ..Default::default() }));
    }
    // Two lines stay.
    let (line, whole) = (40.0, ui.clip_rect().height() - 40.0);
    let down: f32 = ui.input(|i| {
        [(Key::ArrowDown, line), (Key::ArrowUp, -line), (Key::PageDown, whole), (Key::PageUp, -whole), (Key::Home, -1e6), (Key::End, 1e6), (Key::Space, if chosen.is_none() { whole } else { 0.0 })]
            .into_iter()
            .map(|(key, by)| i.num_presses(key) as f32 * by)
            .sum()
    });
    if down != 0.0 {
        ui.scroll_with_delta_animation(vec2(0.0, -down), egui::style::ScrollAnimation::none());
    }
}

/// On top of a page, after "Not Now". Whether they want to read it after all.
pub(super) fn strip(ui: &mut Ui, now: Now) -> bool {
    match now {
        Now::Agreed => false,
        Now::Unfinished => {
            warning(ui, t("This version can't use the cloud: its privacy notice and terms aren't finished. Nothing is sent."));
            false
        }
        Now::Ask { .. } => {
            warning(ui, t("Nothing goes to the cloud: you haven't agreed yet."));
            ui.button(t("Read and Agree…")).clicked()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::super::score_view::tests::{Seen, Window, all, chinese, neat_but};
    use super::super::*;
    use super::{Click, Shown, page, strip};
    use crate::notice::texts::{MADE_UP, REAL};
    use crate::notice::{Now, Text, Texts};

    /// The smallest that the window gets.
    const SMALL: (f32, f32) = (360.0, 420.0);
    const ASK: Now = Now::Ask { again: false };
    const AGREE: &str = "同意";
    const NOT_NOW: &str = "先不要";
    const BOXES: [&str; 2] = ["我已閱讀並同意隱私權告知", "我已閱讀並同意服務條款"];
    /// What may be in English.
    const NAMES: [&str; 1] = ["Mac"];

    /// The words of the contract at the top: the key, and the Chinese below it.
    fn words() -> Vec<(&'static str, &'static str)> {
        let head = include_str!("notice_view.rs").split("#![allow").next().unwrap();
        let block = head.split("//! ```text\n").nth(1).unwrap().split("//! ```").next().unwrap();
        let lines: Vec<&str> = block.lines().map(|l| l.trim_start_matches("//!").trim()).collect();
        assert_eq!(lines.len(), 28);
        lines.chunks(2).map(|c| (c[0], c[1])).collect()
    }

    fn draw(ui: &mut Ui, s: &mut Shown, now: Now) -> Option<Click> {
        page(ui, s, now, if now == Now::Unfinished { &REAL } else { &MADE_UP })
    }

    fn paragraphs(t: &str) -> Vec<&str> {
        t.split("\n\n").map(str::trim).filter(|p| !p.is_empty()).collect()
    }

    fn squeezed(t: &str) -> String {
        t.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn its_words_are_in_both_languages() {
        for (en, zh) in words() {
            assert_eq!(crate::i18n::translate(true, en), zh);
        }
    }

    #[test]
    fn both_texts_are_there_in_full_with_a_box_right_below_each() {
        for (zh, width) in [(true, 360.0), (true, 460.0), (false, 360.0), (false, 460.0)] {
            for dark in [false, true] {
                let mut w = if zh { Window::new(width, 9000.0) } else { Window::english(width, 9000.0) }.in_theme(dark);
                let mut s = Shown::default();
                let seen = w.settled(|ui| assert_eq!(draw(ui, &mut s, ASK), None));
                let (text, of) = (squeezed(&all(&seen)), |t: Text| if zh { t.zh } else { t.en });
                let mut at = 0;
                let boxes = if zh { BOXES } else { [words()[5].0, words()[6].0] };
                for (t, tick) in [(of(MADE_UP.privacy), boxes[0]), (of(MADE_UP.terms), boxes[1])] {
                    for p in paragraphs(t).into_iter().chain([tick]) {
                        let p = squeezed(p);
                        assert_eq!(text.matches(&p).count(), 1, "{p}\n{text}");
                        let here = text.find(&p).unwrap();
                        assert!(here >= at, "out of order: {p}");
                        at = here;
                    }
                }
                if zh {
                    neat_but(&seen, width, &NAMES);
                } else {
                    assert!(!chinese(&text), "{text}");
                }
                assert!(!text.contains(words()[2].0) && !text.contains(words()[2].1), "nothing has changed yet");
                for (r, g, _) in &seen {
                    assert!(r.left() >= 15.0 && r.right() <= width - 15.0 && !g.elided, "at {r:?}: {}", g.text());
                }
            }
        }
    }

    fn key(key: egui::Key) -> Vec<Vec<egui::Event>> {
        [true, false].map(|pressed| vec![egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }]).into()
    }

    /// The rows of text that can be seen whole, by what they are and where in it.
    fn rows(seen: &Seen, size: (f32, f32)) -> HashSet<(String, usize)> {
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(size.0, size.1));
        let mut out = HashSet::new();
        for (r, g, clip) in seen {
            let moved = r.min - g.mesh_bounds.min;
            for (i, row) in g.rows.iter().enumerate() {
                if clip.intersect(window).expand(1.0).contains_rect(row.rect().translate(moved)) {
                    out.insert((g.text().to_string(), i));
                }
            }
        }
        out
    }

    #[test]
    fn every_line_can_be_got_to_by_keyboard_in_the_smallest_window() {
        for zh in [true, false] {
            for how in [egui::Key::PageDown, egui::Key::Space, egui::Key::ArrowDown] {
                let mut w = if zh { Window::new(SMALL.0, SMALL.1) } else { Window::english(SMALL.0, SMALL.1) };
                let mut s = Shown::default();
                let mut whole = HashSet::new();
                let mut read = rows(&w.settled(|ui| _ = draw(ui, &mut s, ASK)), SMALL);
                for _ in 0..if how == egui::Key::ArrowDown { 400 } else { 60 } {
                    for events in key(how) {
                        let seen = w.frame(events, |ui| assert_eq!(draw(ui, &mut s, ASK), None));
                        read.extend(rows(&seen, SMALL));
                        whole.extend(seen.iter().flat_map(|(_, g, _)| (0..g.rows.len()).map(|i| (g.text().to_string(), i))));
                        // The two buttons are always there.
                        let there = rows(&seen, SMALL);
                        for b in if zh { [AGREE, NOT_NOW] } else { ["Agree", "Not Now"] } {
                            assert!(there.contains(&(b.to_string(), 0)), "no {b}");
                        }
                    }
                }
                let text: String = whole.iter().map(|(t, _)| squeezed(t) + "\n").collect();
                for t in [MADE_UP.privacy, MADE_UP.terms] {
                    for p in paragraphs(if zh { t.zh } else { t.en }) {
                        assert!(text.contains(&squeezed(p)), "{how:?} never got to: {p}");
                    }
                }
                let never: Vec<_> = whole.iter().filter(|r| !read.contains(r) && !r.0.trim().is_empty()).collect();
                assert!(never.is_empty(), "{how:?}: {never:?}");
                assert_eq!((s.ticked, s.unsaved), ([false, false], false), "scrolling ticks nothing");
                // And back to where it began.
                let mut seen = vec![];
                for events in key(egui::Key::Home) {
                    seen = w.frame(events, |ui| _ = draw(ui, &mut s, ASK));
                }
                seen.extend(w.settled(|ui| _ = draw(ui, &mut s, ASK)));
                assert!(all(&seen).contains(if zh { words()[0].1 } else { words()[0].0 }));
            }
        }
    }

    /// Clicks on this text of a page that is as high as it needs.
    fn click(s: &mut Shown, now: Now, label: &str) -> Option<Click> {
        let mut w = Window::new(360.0, 9000.0);
        let seen = w.settled(|ui| _ = draw(ui, s, now));
        let at = seen.iter().find(|(_, g, _)| g.text() == label).unwrap_or_else(|| panic!("no {label}: {}", all(&seen))).0.center();
        let mut clicked = None;
        w.click(at, |ui| clicked = draw(ui, s, now).or(clicked));
        clicked
    }

    #[test]
    fn agreeing_takes_both_boxes_and_saying_no_takes_none() {
        for ticked in [[false, false], [true, false], [false, true], [true, true]] {
            for again in [false, true] {
                let (mut s, now) = (Shown { ticked, unsaved: false, ..Shown::default() }, Now::Ask { again });
                assert_eq!(click(&mut s, now, AGREE), (ticked == [true, true]).then_some(Click::Agree), "{ticked:?}");
                assert_eq!(click(&mut s, now, NOT_NOW), Some(Click::NotNow));
                assert_eq!(s.ticked, ticked);
            }
        }
        // The whole sentence is the box, and a second click takes it back.
        for (i, label) in BOXES.iter().enumerate() {
            let mut s = Shown::default();
            for on in [true, false] {
                assert_eq!(click(&mut s, ASK, label), None);
                assert_eq!((s.ticked[i], s.ticked[1 - i]), (on, false));
            }
        }
    }

    #[test]
    fn it_says_what_has_changed_and_what_went_wrong() {
        let mut w = Window::new(SMALL.0, SMALL.1);
        let mut say = |s: &mut Shown, now| all(&w.settled(|ui| _ = draw(ui, s, now)));
        let (changed, unsaved) = (words()[2].1, words()[9].1);
        let first = say(&mut Shown::default(), ASK);
        assert!(first.contains(words()[0].1) && first.contains(words()[1].1) && !first.contains(changed) && !first.contains(unsaved), "{first}");
        assert!(say(&mut Shown::default(), Now::Ask { again: true }).contains(changed), "at once, in the smallest window");
        assert!(say(&mut Shown { ticked: [true, true], unsaved: true, ..Shown::default() }, ASK).contains(unsaved));
    }

    #[test]
    fn a_tick_is_only_for_the_language_it_was_made_in() {
        let mut s = Shown::default();
        for label in BOXES {
            assert_eq!(click(&mut s, ASK, label), None);
        }
        let mut same = Window::new(SMALL.0, SMALL.1);
        same.settled(|ui| _ = draw(ui, &mut s, ASK));
        assert_eq!(s.ticked, [true, true], "drawn again they stay");
        // Return and a click in the very first frame agree to nothing.
        let mut other = Window::english(360.0, 9000.0);
        let mut first = s.clone();
        other.frame(vec![], |ui| assert_eq!(draw(ui, &mut first, ASK), None));
        assert_eq!(first.ticked, [false, false], "at once");
        let seen = other.settled(|ui| _ = draw(ui, &mut s, ASK));
        let at = seen.iter().find(|(_, g, _)| g.text() == "Agree").unwrap().0.center();
        other.click(at, |ui| assert_eq!(draw(ui, &mut s, ASK), None));
        // And they don't come back with the language.
        Window::new(SMALL.0, SMALL.1).settled(|ui| _ = draw(ui, &mut s, ASK));
        assert_eq!(s.ticked, [false, false]);
    }

    #[test]
    fn unfinished_texts_are_neither_shown_nor_agreed_to() {
        for zh in [true, false] {
            let mut w = if zh { Window::new(SMALL.0, SMALL.1) } else { Window::english(SMALL.0, SMALL.1) };
            let mut s = Shown { ticked: [true, true], unsaved: false, ..Shown::default() };
            let seen = w.settled(|ui| _ = draw(ui, &mut s, Now::Unfinished));
            let (text, of) = (all(&seen), |i: usize| if zh { words()[i].1 } else { words()[i].0 });
            assert!(text.contains(of(10)) && text.contains(of(11)), "{text}");
            assert!(!text.contains("待填") && !seen.iter().any(|(_, g, _)| [of(5), of(6), of(7)].contains(&g.text())), "{text}");
        }
        assert_eq!(click(&mut Shown::default(), Now::Unfinished, words()[11].1), Some(Click::NotNow));
    }

    #[test]
    fn it_can_be_read_in_the_light_and_in_the_dark() {
        for dark in [false, true] {
            for (now, s) in [(ASK, Shown::default()), (Now::Ask { again: true }, Shown { ticked: [true, true], unsaved: true, ..Shown::default() }), (Now::Unfinished, Shown::default())] {
                let mut s = s;
                let all = Window::new(360.0, 9000.0).in_theme(dark).contrasts(|ui| _ = draw(ui, &mut s, now));
                assert!(all.len() >= 2, "{all:?}");
                for (text, c) in &all {
                    // A button that doesn't work yet may be paler; `heading` is just
                    // under 4.5 in the dark everywhere in the App.
                    let title = ["Before Anything Goes to the Cloud", "Privacy Notice", "Terms of Service"].iter().any(|h| crate::i18n::translate(true, h) == text);
                    let least = if text == AGREE { 2.0 } else if title { 4.0 } else { 4.5 };
                    assert!(*c >= least, "{c:.1} to 1, dark {dark}: {text}");
                }
            }
        }
    }

    /// What a screen reader is told: role, name, whether it is ticked, whether it is off.
    fn told(s: &mut Shown, now: Now) -> Vec<(egui::accesskit::Role, String, Option<bool>, bool)> {
        crate::i18n::CHINESE_HERE.set(true);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        ctx.enable_accesskit();
        let mut told = None;
        for n in 0..4 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 9000.0))), time: Some(n as f64 * 0.3), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| _ = draw(ui, s, now));
            out.textures_delta.clear();
            told = out.platform_output.accesskit_update;
        }
        let name = |n: &egui::accesskit::Node| n.label().or(n.value()).unwrap_or_default().to_string();
        told.expect("told").nodes.iter().map(|(_, n)| (n.role(), name(n), n.toggled().map(|t| t == egui::accesskit::Toggled::True), n.is_disabled())).collect()
    }

    #[test]
    fn a_screen_reader_gets_all_of_it() {
        use egui::accesskit::Role;
        for ticked in [[false, false], [true, false], [true, true]] {
            let all = told(&mut Shown { ticked, unsaved: false, ..Shown::default() }, ASK);
            for (label, on) in BOXES.iter().zip(ticked) {
                let boxes: Vec<_> = all.iter().filter(|n| n.0 == Role::CheckBox && n.1 == *label).collect();
                assert_eq!(boxes.len(), 1, "{all:?}");
                assert_eq!((boxes[0].2, boxes[0].3), (Some(on), false), "{label}");
            }
            assert_eq!(all.iter().filter(|n| n.0 == Role::CheckBox).count(), 2);
            let button = |name: &str| all.iter().find(|n| n.0 == Role::Button && n.1 == name).unwrap_or_else(|| panic!("{name} is no button: {all:?}")).3;
            assert_eq!((button(AGREE), button(NOT_NOW)), (ticked != [true, true], false));
            for p in paragraphs(MADE_UP.privacy.zh).into_iter().chain(paragraphs(MADE_UP.terms.zh)) {
                assert_eq!(all.iter().filter(|n| n.0 == Role::Label && n.1.trim() == p).count(), 1, "a text of its own: {p}");
            }
        }
    }

    #[test]
    fn it_can_all_be_done_by_keyboard() {
        for press in [egui::Key::Space, egui::Key::Enter] {
            // Tab this often, then the key: what came of it, in the smallest window.
            let go = |from: Shown, tabs: usize, press: egui::Key| {
                let mut w = Window::new(SMALL.0, SMALL.1);
                let (mut s, mut clicked) = (from, None);
                w.settled(|ui| _ = draw(ui, &mut s, ASK));
                for events in (0..tabs).flat_map(|_| key(egui::Key::Tab)) {
                    w.frame(events, |ui| clicked = draw(ui, &mut s, ASK).or(clicked));
                }
                let seen = w.settled(|ui| _ = draw(ui, &mut s, ASK));
                for events in key(press) {
                    w.frame(events, |ui| clicked = draw(ui, &mut s, ASK).or(clicked));
                }
                (s.ticked, clicked, rows(&seen, SMALL))
            };
            let first = |from: Shown, press, is: &dyn Fn(&([bool; 2], Option<Click>, HashSet<(String, usize)>)) -> bool| (1..9).find(|n| is(&go(from.clone(), *n, press)));
            let none = Shown::default();
            let both = Shown { ticked: [true, true], unsaved: false, ..Shown::default() };
            // What Tab got to can be seen.
            let one = first(none.clone(), egui::Key::Space, &|r| r.0 == [true, false] && r.2.contains(&(BOXES[0].into(), 0))).expect("the first box");
            let two = first(none.clone(), egui::Key::Space, &|r| r.0 == [false, true] && r.2.contains(&(BOXES[1].into(), 0))).expect("the second box");
            assert!(one < two, "in their order");
            let agree = first(both, press, &|r| r.1 == Some(Click::Agree)).expect("agreeing");
            assert!(agree > two);
            first(none.clone(), press, &|r| r.1 == Some(Click::NotNow)).expect("saying no");
            assert!((0..9).all(|n| go(none.clone(), n, press).1 != Some(Click::Agree)), "nothing agrees without the boxes");
            // And no key by itself.
            let (ticked, clicked, _) = go(Shown { ticked: [true, true], unsaved: false, ..Shown::default() }, 0, press);
            assert_eq!((ticked, clicked), ([true, true], None));
        }
    }

    #[test]
    fn the_strip_says_that_nothing_goes_and_leads_back() {
        for zh in [true, false] {
            for (now, says) in [(ASK, 12), (Now::Ask { again: true }, 12), (Now::Unfinished, 10)] {
                let mut w = if zh { Window::new(SMALL.0, SMALL.1) } else { Window::english(SMALL.0, SMALL.1) };
                let of = |i: usize| if zh { words()[i].1 } else { words()[i].0 };
                let seen = w.settled(|ui| body(ui, "strip", |ui| assert!(!strip(ui, now))));
                assert!(all(&seen).contains(of(says)), "{}", all(&seen));
                let button = seen.iter().find(|(_, g, _)| g.text() == of(13)).map(|b| b.0.center());
                assert_eq!(button.is_some(), now != Now::Unfinished, "there is nothing to read yet");
                let mut back = false;
                if let Some(at) = button {
                    w.click(at, |ui| body(ui, "strip", |ui| back |= strip(ui, now)));
                    assert!(back);
                }
            }
        }
        let seen = Window::new(360.0, 420.0).settled(|ui| body(ui, "strip", |ui| assert!(!strip(ui, Now::Agreed))));
        assert_eq!(all(&seen), "", "and then there is none");
    }

    // ---- In the window

    use crate::interview::fake::{Fake, Plan};
    use crate::notice::for_tests::{Alone, alone};
    use crate::notice::{self, Agreement};

    type Suggested = crate::interview::coach::Shown;
    const START: &str = "開始聆聽";
    const NEWER: Texts = Texts { terms: Text { zh: "另一份假條款。", ..MADE_UP.terms }, ..MADE_UP };

    fn opens(backend: Option<Backend>) -> State {
        let mut st = State::new();
        st.for_test(vec![Card { title: "帶團隊".into(), points: "帶 25 人".into(), ..Card::default() }]);
        (st.book, st.backend) = (Some(Book::default()), backend);
        st.refresh();
        st
    }

    fn drawn(w: &mut Window, st: &mut State) -> String {
        all(&w.settled(|ui| window(ui, st)))
    }

    fn press(w: &mut Window, st: &mut State, label: &str) {
        let seen = w.settled(|ui| window(ui, st));
        let at = seen.iter().find(|(_, g, _)| g.text() == label).unwrap_or_else(|| panic!("no {label}: {}", all(&seen))).0.center();
        w.click(at, |ui| window(ui, st));
    }

    fn once(w: &mut Window, st: &mut State, is: &str) -> String {
        let t0 = Instant::now();
        loop {
            let text = drawn(w, st);
            if text.contains(is) {
                return text;
            }
            assert!(t0.elapsed() < Duration::from_secs(5), "no {is}: {text}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Until the signing out that was pressed is over: Sign In is there before that, and can't be
    /// clicked yet.
    fn signed_out(w: &mut Window, st: &mut State) {
        let t0 = Instant::now();
        while st.account.shown.busy {
            assert!(t0.elapsed() < Duration::from_secs(5), "it never ends");
            drawn(w, st);
            std::thread::sleep(Duration::from_millis(20));
        }
        once(w, st, "登入");
    }

    #[test]
    fn it_comes_before_everything_else_and_only_until_they_agree() {
        let a = alone();
        let mut st = opens(None);
        let mut w = Window::new(SMALL.0, SMALL.1);
        let text = drawn(&mut w, &mut st);
        assert!(text.contains(words()[0].1) && !text.contains(START), "{text}");
        let mut w = Window::new(360.0, 9000.0);
        press(&mut w, &mut st, BOXES[0]);
        press(&mut w, &mut st, AGREE);
        assert!(!notice::file().exists());
        press(&mut w, &mut st, BOXES[1]);
        press(&mut w, &mut st, AGREE);
        let Some(Agreement { privacy, terms, .. }) = notice::real().agreement() else { panic!("they agreed") };
        assert_eq!((privacy, terms), (MADE_UP.privacy.version(), MADE_UP.terms.version()));
        let text = drawn(&mut w, &mut st);
        assert!(text.contains(START) && !text.contains(words()[0].1) && !text.contains(words()[12].1), "{text}");
        // Opened again; and with other texts, whose boxes are empty.
        a.opens_with(MADE_UP);
        assert!(drawn(&mut w, &mut opens(None)).contains(START));
        a.opens_with(NEWER);
        let mut st = opens(None);
        assert!(drawn(&mut w, &mut st).contains(words()[2].1));
        press(&mut w, &mut st, AGREE);
        assert!(notice::real().agreement().is_none());
    }

    #[test]
    fn no_tick_is_left_when_the_window_opens_again() {
        let _a = alone();
        let mut st = opens(None);
        let mut w = Window::new(360.0, 9000.0);
        for label in BOXES {
            press(&mut w, &mut st, label);
        }
        st.closed();
        st.refresh();
        press(&mut w, &mut st, AGREE);
        assert!(notice::real().agreement().is_none() && drawn(&mut w, &mut st).contains(words()[0].1));
    }

    #[test]
    fn an_interview_says_when_they_can_agree() {
        let says = |why: notice::Stop, free| {
            let c = Suggested { ai: Ai::Stopped(why.text().into()), free, ..Default::default() };
            all(&Window::new(360.0, 600.0).settled(|ui| body(ui, "ai", |ui| suggested(ui, &c, &[]))))
        };
        for free in [false, true] {
            let (now, later) = (notice::Stop::Unagreed.text(), crate::notice::while_it_runs(notice::Stop::Unagreed.text()));
            let text = says(notice::Stop::Unagreed, free);
            assert!(now != later && text.contains(crate::i18n::translate(true, later)) && !text.contains(crate::i18n::translate(true, now)), "{text}");
            assert!(says(notice::Stop::Unfinished, free).contains(crate::i18n::translate(true, notice::Stop::Unfinished.text())));
        }
    }

    #[test]
    fn what_stays_behind_is_said_above_the_account() {
        let a = alone();
        let f = Fake::new();
        a.agree();
        let mut st = opens(Some(f.ready()));
        let mut w = Window::new(360.0, 9000.0);
        // Who it is moves the buttons.
        once(&mut w, &mut st, "還有 5 場");
        a.agree();
        std::fs::remove_file(notice::file()).unwrap();
        std::fs::create_dir_all(notice::file().join("in the way")).unwrap();
        press(&mut w, &mut st, "登出");
        let text = once(&mut w, &mut st, "登入");
        let said = once(&mut w, &mut st, crate::i18n::translate(true, notice::LEFT_BEHIND));
        std::fs::remove_dir_all(notice::file()).unwrap();
        assert!(!text.is_empty() && said.contains("登入"));
    }

    #[test]
    fn saying_no_leaves_everything_that_is_on_this_mac() {
        for texts in [MADE_UP, REAL] {
            let a = alone();
            a.opens_with(texts);
            let mut st = opens(None);
            let mut w = Window::new(360.0, 9000.0);
            let (no, says) = if texts == REAL { (words()[11].1, words()[10].1) } else { (NOT_NOW, words()[12].1) };
            press(&mut w, &mut st, no);
            let text = drawn(&mut w, &mut st);
            assert!(text.contains(START) && text.contains("我的經歷卡") && text.contains(says), "{text}");
            st.refresh();
            assert!(drawn(&mut w, &mut st).contains(START), "it doesn't come by itself again");
            // Listening, for the text and the cards, needs the other side's consent and nothing of this.
            (st.consent.told, st.consent.transcript) = (true, true);
            assert!(st.consent.agreed().is_some() && !notice::file().exists());
            if texts == MADE_UP {
                press(&mut w, &mut st, words()[13].1);
                assert!(drawn(&mut w, &mut st).contains(words()[0].1));
            }
        }
    }

    #[test]
    fn what_cant_be_kept_is_said_and_can_be_tried_again() {
        let _a = alone();
        // A folder in the file's place.
        std::fs::create_dir_all(notice::file().join("in the way")).unwrap();
        let mut st = opens(None);
        let mut w = Window::new(360.0, 9000.0);
        for label in [BOXES[0], BOXES[1], AGREE] {
            press(&mut w, &mut st, label);
        }
        let text = drawn(&mut w, &mut st);
        std::fs::remove_dir_all(notice::file()).unwrap();
        assert!(text.contains(words()[9].1) && !text.contains(START), "{text}");
        press(&mut w, &mut st, AGREE);
        assert!(drawn(&mut w, &mut st).contains(START) && notice::file().is_file());
    }

    /// The window of somebody who is signed in and has said no to newer texts, and how
    /// often the service was asked before.
    fn said_no(a: &Alone, f: &Fake, w: &mut Window) -> (State, usize) {
        // They signed in with the older ones, also if somebody has seen the newer by now.
        a.opens_with(MADE_UP);
        a.agree();
        let b = f.ready();
        a.opens_with(NEWER);
        let n = f.all().len();
        let mut st = opens(Some(b));
        press(w, &mut st, NOT_NOW);
        once(w, &mut st, crate::i18n::translate(true, notice::Stop::Unagreed.text()));
        assert_eq!(f.all().len(), n, "opening the window asks nobody");
        (st, n)
    }

    #[test]
    fn who_said_no_can_still_sign_out_or_delete_the_account() {
        let a = alone();
        let mut w = Window::new(360.0, 9000.0);
        let f = Fake::new();
        let (mut st, _) = said_no(&a, &f, &mut w);
        press(&mut w, &mut st, "登出");
        let t0 = Instant::now();
        while f.asked("logout").is_empty() {
            assert!(t0.elapsed() < Duration::from_secs(5), "the service was never told");
            drawn(&mut w, &mut st);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(f.kept().is_none());
        let f = Fake::new();
        let (mut st, n) = said_no(&a, &f, &mut w);
        press(&mut w, &mut st, "刪除帳號");
        once(&mut w, &mut st, "請輸入 me@example.com 確認");
        st.account.shown.deleting = Some("me@example.com".into());
        press(&mut w, &mut st, "永久刪除");
        once(&mut w, &mut st, "帳號已刪除");
        assert!(f.kept().is_none() && f.all().iter().skip(n).all(|a| ["me", "delete"].contains(&a.what)));
    }

    /// A new version while they are signed in; then the service signs them out.
    #[test]
    fn what_somebody_agreed_to_while_signed_in_is_not_for_the_next() {
        let a = alone();
        let f = Arc::new(Fake::new());
        a.agree();
        let b = f.ready();
        a.opens_with(NEWER);
        let mut st = opens(Some(b));
        let browser = f.clone();
        st.account.open_with(move |url| _ = browser.browse(url));
        let mut w = Window::new(360.0, 9000.0);
        for label in [BOXES[0], BOXES[1], AGREE] {
            press(&mut w, &mut st, label);
        }
        once(&mut w, &mut st, "還有 5 場");
        assert!(notice::real().agreement().unwrap().used);
        f.always("me", Plan::Say(401, "signed_out", None));
        f.always("refresh", Plan::Say(401, "signed_out", None));
        assert!(f.backend().me().is_err() && f.kept().is_none());
        // The App opens again, and somebody presses Sign In.
        a.opens_with(NEWER);
        let mut st = opens(Some(f.backend()));
        let n = f.asked("start").len();
        once(&mut w, &mut st, "登入");
        press(&mut w, &mut st, "登入");
        let text = once(&mut w, &mut st, words()[0].1);
        assert!(f.asked("start").len() == n && !text.contains(words()[2].1), "{text}");
    }

    #[test]
    fn signing_in_asks_first_and_each_time() {
        let a = alone();
        let f = Arc::new(Fake::new());
        a.agree();
        let mut st = opens(Some(f.backend()));
        let browser = f.clone();
        st.account.open_with(move |url| _ = browser.browse(url));
        let mut w = Window::new(360.0, 9000.0);
        press(&mut w, &mut st, "登入");
        once(&mut w, &mut st, "還有 5 場");
        // Slow enough to be seen.
        f.plan("logout", &[Plan::Late(Duration::from_millis(300))]);
        press(&mut w, &mut st, "登出");
        assert!(st.account.shown.busy && drawn(&mut w, &mut st).contains("登入"));
        signed_out(&mut w, &mut st);
        let n = f.asked("start").len();
        press(&mut w, &mut st, "登入");
        let text = once(&mut w, &mut st, words()[0].1);
        assert!(f.asked("start").len() == n && !text.contains(START) && !text.contains(words()[2].1), "{text}");
        for label in [BOXES[0], BOXES[1], AGREE] {
            press(&mut w, &mut st, label);
        }
        once(&mut w, &mut st, START);
        press(&mut w, &mut st, "登入");
        once(&mut w, &mut st, "還有 5 場");
        assert_eq!(f.asked("start").len(), n + 1);
    }

    // ---- Telling the service, by the way: see `notice`

    /// The window of somebody who agreed and presses Sign In, at a service that wants to be told.
    fn signs_in(a: &Alone, w: &mut Window, plan: Plan) -> (Arc<Fake>, State, String) {
        let f = Arc::new(Fake::new());
        f.wants(&[MADE_UP]);
        f.always("agree", plan);
        a.agree();
        let mut st = opens(Some(f.backend()));
        let browser = f.clone();
        st.account.open_with(move |url| _ = browser.browse(url));
        press(w, &mut st, "登入");
        let text = once(w, &mut st, "還有 5 場");
        (f, st, text)
    }

    /// Goes on drawing until the service was told, or asked at least.
    fn hears(w: &mut Window, st: &mut State, f: &Fake) {
        let t0 = Instant::now();
        while f.asked("agree").is_empty() {
            assert!(t0.elapsed() < Duration::from_secs(5), "the service was never told");
            drawn(w, st);
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(500));
    }

    fn body_of(t: &Texts) -> serde_json::Value {
        serde_json::json!({"privacy": t.privacy.version(), "terms": t.terms.version()})
    }

    #[test]
    fn whoever_signs_in_has_the_service_told_and_never_hears_of_it() {
        let a = alone();
        let mut w = Window::new(360.0, 9000.0);
        let (f, mut st, _) = signs_in(&a, &mut w, Plan::Pass);
        hears(&mut w, &mut st, &f);
        let good = drawn(&mut w, &mut st);
        let sent = f.asked("agree");
        assert_eq!((sent.len(), &sent[0].body), (1, &body_of(&MADE_UP)));
        // The window opens again, and so does the App: that is no reason.
        st.refresh();
        let mut again = opens(Some(f.backend()));
        once(&mut w, &mut again, "還有 5 場");
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(f.asked("agree").len(), 1);
        // Whatever comes of it, and also if nothing does: the same window, and both ways out.
        for plan in [Plan::Never, Plan::Drop, Plan::Say(400, "bad_request", None), Plan::Say(401, "signed_out", None), Plan::Say(404, "not_found", None), Plan::Say(503, "unavailable", None)] {
            let (f, mut st, _) = signs_in(&a, &mut w, plan.clone());
            hears(&mut w, &mut st, &f);
            assert_eq!(drawn(&mut w, &mut st), good, "{plan:?}");
            assert!(st.has_key && f.kept().is_some(), "{plan:?}");
            press(&mut w, &mut st, "登出");
            let t0 = Instant::now();
            while f.asked("logout").is_empty() {
                assert!(t0.elapsed() < Duration::from_secs(2), "{plan:?}: signing out waits for it");
                drawn(&mut w, &mut st);
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    #[test]
    fn agreeing_tells_the_service_only_if_somebody_is_signed_in_there() {
        let a = alone();
        let mut w = Window::new(360.0, 9000.0);
        let agrees = |w: &mut Window, st: &mut State| [BOXES[0], BOXES[1], AGREE].map(|label| press(w, st, label));
        // Newer texts, and they have signed in with the older ones.
        let f = Fake::new();
        f.wants(&[MADE_UP, NEWER]);
        a.agree();
        let b = f.ready();
        a.opens_with(NEWER);
        let mut st = opens(Some(b));
        drawn(&mut w, &mut st);
        assert!(f.asked("agree").is_empty(), "not before they agree");
        agrees(&mut w, &mut st);
        hears(&mut w, &mut st, &f);
        let sent = f.asked("agree");
        assert_eq!((sent.len(), &sent[0].body), (1, &body_of(&NEWER)));
        // Nobody is signed in; and with one's own key there is nobody to tell.
        for service in [true, false] {
            let f = Fake::new();
            f.wants(&[NEWER]);
            std::fs::remove_file(notice::file()).unwrap();
            a.opens_with(NEWER);
            let mut st = opens(service.then(|| f.backend()));
            agrees(&mut w, &mut st);
            assert!(drawn(&mut w, &mut st).contains(START) && notice::file().is_file());
            std::thread::sleep(Duration::from_millis(500));
            assert!(f.all().is_empty(), "with a service: {service}");
        }
    }
}
