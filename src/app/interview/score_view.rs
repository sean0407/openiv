//! The score of a practice, in the interview window. Below "Keep this practice
//! on this Mac" and above "Review".
//!
//! The window calls `Auto::step` in every frame in which an interview is over
//! (`running`), shows this, and forgets the `Auto` with the interview
//! (`State::again`, `State::closed`) or when `show` says to try again. A saved
//! practice (`saved`) shows its score too; there `try again` isn't offered and
//! what it cost isn't known (`cost` is None).
//!
//! - `Idle`: nothing at all.
//! - `Working`: the heading, one line, and what leaving means.
//! - `Done`: the total, and right by it how many questions were answered. With
//!   fewer than half, that it is only a rough guide. The best and the weakest
//!   question, what to practice first, then each question with its points, what
//!   was said, the five marks, and below each comment the person's own words.
//!   Then what was left out, that it is for practice only, and the cost.
//!   With no answer at all: one line that says so, and no total.
//!   A mark without words of theirs behind it isn't shown; it says why.
//!   A question whose answer was held back (`Item::held`) says so where another
//!   says "Not answered, not scored". It counts as answered in "Answered 4 of 5",
//!   but not for the rough guide, which goes by those that were scored. If none was
//!   scored but one was held, it isn't "No answer was heard": each question stands
//!   there with why, and there is no total. New texts, and the last one instead of
//!   "Few questions were answered, …":
//!
//! ```text
//! Something in this answer looked like a password or private details, so it wasn't sent to be scored.
//! 這一題有內容像密碼或個資，沒有送去評分。
//! Few questions were scored, so the score is only a rough guide.
//! 評分的題數不多，分數僅供參考。
//! Part of this answer looked like a password or private details, so it wasn't sent to the AI.
//! 這題有部分內容像密碼或個資，沒有送給 AI。
//! ```
//!
//!   The last one is at a question that was scored without a part of its answer
//!   (`Item::part`), below its points. The gap costs none.
//!
//! - `Failed`: why, a button to try again, and what that costs at most.
//!
//! Every text is wrapped, none cut short, and each has its place in `i18n`.

use egui::{Align, Color32, CornerRadius, Label, Layout, RichText, Sense, Ui, vec2};

use super::{GREEN, ORANGE, bullet, label, priced, silent};
use crate::app::theme::{self, BODY, SECONDARY};
use crate::app::widgets as w;
use crate::i18n::{t, tf};
use crate::interview::score::{self, Item, Score, State, Why};
use crate::tcc::Status;

/// In the order of `score::ASPECTS`.
fn aspects() -> [&'static str; 5] {
    [t("To the point"), t("Specific"), t("Structure"), t("Results"), t("Fits the job")]
}

fn text(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) {
    ui.add(Label::new(RichText::new(s).size(size).color(color)).wrap());
}

fn small(ui: &mut Ui, s: impl Into<String>) {
    text(ui, s, SECONDARY + 1.0, theme::pal(ui).secondary);
}

/// Returns whether they want it to try again, which costs up to `more`: None if it
/// isn't their money (see `service`), and then nothing is said about any.
pub(super) fn show(ui: &mut Ui, state: &State, cost: Option<f64>, more: impl Into<Option<f64>>) -> bool {
    let more = more.into();
    let mut again = false;
    if *state != State::Idle {
        label(ui, "Score");
    }
    match state {
        State::Idle => return false,
        State::Working => {
            text(ui, t("Scoring your answers…"), SECONDARY + 1.0, theme::accent());
            small(ui, t(if more.is_some() { "If you leave now you won't see the score, and it may still cost something." } else { "If you leave now you won't see the score." }));
        }
        State::Done(s) => done(ui, s),
        State::Failed(why) => {
            let why = match why {
                Why::NoKey => t("There is no Claude API key, so it wasn't scored.").into(),
                Why::Limit => t("The month's limit for Claude is in the way, so it wasn't scored.").into(),
                Why::Late => t("Scoring took too long and was stopped.").into(),
                Why::Unreadable => t("Claude's answer couldn't be read, so there is no score.").into(),
                Why::Refused(e) => silent(e),
            };
            text(ui, why, SECONDARY + 1.0, ORANGE);
            again = ui.button(t("Try Again")).clicked();
            if let Some(more) = more {
                small(ui, tf("Another try costs at most US${}.", &[&format!("{:.2}", more + 0.005)]));
            }
        }
    }
    // One that failed may have cost something too.
    if *state != State::Working
        && let Some(c) = cost.filter(|c| *c > 0.0 && more.is_some())
    {
        small(ui, tf("The score cost US${}.", &[&format!("{c:.2}")]));
    }
    ui.add_space(12.0);
    again
}

fn done(ui: &mut Ui, s: &Score) {
    let (n, of) = (s.items.iter().filter(|i| i.answered()).count(), s.items.len());
    // There was one, and it wasn't sent.
    let held = s.items.iter().filter(|i| i.held).count();
    if n + held == 0 {
        w::card(ui, |ui| text(ui, t("No answer was heard, so there is nothing to score."), BODY, theme::pal(ui).text));
        return;
    }
    w::card(ui, |ui| {
        let p = theme::pal(ui);
        match s.total {
            Some(total) => _ = ui.add(Label::new(RichText::new(tf("{} out of 100", &[&total])).font(theme::semibold(BODY + 6.0)).color(p.text)).wrap()),
            None if n == 0 => {}
            None => text(ui, t("No comment could be checked against your words, so there is no score."), BODY, p.text),
        }
        text(ui, tf("Answered {} of {} questions", &[&(n + held), &of]), BODY, p.text);
        if n * 2 < of && s.total.is_some() {
            text(ui, t("Few questions were scored, so the score is only a rough guide."), SECONDARY + 1.0, ORANGE);
        }
        // All the same: none is the best.
        if let Some((best, worst)) = s.ends().filter(|(best, worst)| best != worst) {
            text(ui, tf("Best: question {}", &[&(best + 1)]), BODY, GREEN);
            text(ui, tf("Weakest: question {}", &[&(worst + 1)]), BODY, ORANGE);
        }
        if !s.next.is_empty() {
            w::divider(ui);
            ui.label(RichText::new(t("Practice next")).font(theme::semibold(BODY)));
            for next in &s.next {
                bullet(ui, 24.0, RichText::new(next).size(BODY).color(p.text), |_| {});
            }
        }
    });
    ui.add_space(8.0);
    for (i, item) in s.items.iter().enumerate() {
        w::card(ui, |ui| question(ui, i + 1, item));
        ui.add_space(8.0);
    }
    if s.cut {
        small(ui, t("An answer was very long, so only its beginning was scored."));
    }
    if s.dropped > 0 {
        small(ui, tf("{} remarks were left out: they had no basis or weren't fair.", &[&s.dropped]));
    }
    small(ui, t("For practice only. It isn't what an interviewer would say."));
}

/// Something on the left, and a number of so many on the right.
fn points(ui: &mut Ui, left: RichText, n: u32, of: u32, more: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 22.0), Layout::right_to_left(Align::Center), |ui| {
        ui.label(RichText::new(format!("{n}/{of}")).font(theme::semibold(SECONDARY + 1.0)));
        more(ui);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.label(left));
    });
}

fn question(ui: &mut Ui, n: usize, item: &Item) {
    let p = theme::pal(ui);
    let name = RichText::new(tf("Question {}", &[&n])).font(theme::semibold(SECONDARY + 1.0)).color(p.secondary);
    match item.points {
        Some(of_100) => points(ui, name, of_100, 100, |_| {}),
        None => _ = ui.label(name),
    }
    ui.add(Label::new(RichText::new(&item.question).font(theme::semibold(BODY)).color(p.text)).wrap());
    if item.held {
        text(ui, t("Something in this answer looked like a password or private details, so it wasn't sent to be scored."), SECONDARY + 1.0, p.text);
    } else if !item.answered() {
        small(ui, t("Not answered, not scored"));
    } else if item.points.is_none() {
        text(ui, t("It can't be scored"), SECONDARY + 1.0, ORANGE);
    }
    if item.part {
        small(ui, t("Part of this answer looked like a password or private details, so it wasn't sent to the AI."));
    }
    if !item.gist.is_empty() {
        text(ui, &item.gist, BODY, p.text);
    }
    for (name, (mark, note)) in aspects().into_iter().zip(&item.marks) {
        w::divider(ui);
        let name = RichText::new(name).font(theme::semibold(SECONDARY + 1.0)).color(p.text);
        let Some(note) = note else {
            ui.label(name);
            small(ui, t("None of your words to check, so this doesn't count"));
            continue;
        };
        points(ui, name, *mark as u32, 5, |ui| {
            // From right to left.
            for i in (1..=5).rev() {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 4.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(2), if i <= *mark { theme::accent() } else { p.secondary.gamma_multiply(0.3) });
            }
        });
        text(ui, &note.text, BODY, p.text);
        small(ui, tf("You said: “{}”", &[&note.quote]));
    }
}

/// Before a practice: that it will be scored and what that costs at most; or,
/// without the microphone (`mic`), that it can't be. Not asked yet, it is up to
/// them. It holds nothing up.
#[cfg(test)]
pub(super) fn before(ui: &mut Ui, mic: Status, job: &str) {
    ahead(ui, mic, job, false);
}

/// The same. `free`: it isn't their money.
pub(super) fn ahead(ui: &mut Ui, mic: Status, job: &str, free: bool) {
    let most = || score::ahead(job);
    if mic == Status::NotDetermined {
        let says = ["It is only scored if you allow the microphone: the questions, your answers and the job go to Claude. That costs at most US${}.", "It is only scored if you allow the microphone: the questions, your answers and the job go to Claude."];
        text(ui, priced(free, says, &[], most), SECONDARY + 1.0, ORANGE);
    } else if mic == Status::Granted {
        let says = ["When it ends it is scored by itself: the questions, your answers and the job go to Claude. That costs at most US${}.", "When it ends it is scored by itself: the questions, your answers and the job go to Claude."];
        text(ui, priced(free, says, &[], most), SECONDARY, theme::pal(ui).secondary);
    } else {
        text(ui, t("The microphone is off, so it can't be scored when it ends."), SECONDARY + 1.0, ORANGE);
    }
}

#[cfg(test)]
pub(in crate::app::interview) mod tests {
    use super::super::*;
    use super::{before, show};
    use crate::interview::score::{self, ASPECTS, Item, Note, Score, Why};
    use score::State as Now;

    const COST: &str = "這次評分花費 US$0.03。";
    /// What another go costs at most, and how it may not be rounded.
    const MORE: f64 = 0.1234;

    pub(in crate::app::interview) type Seen = Vec<(egui::Rect, Arc<egui::Galley>, egui::Rect)>;

    fn texts(s: &egui::Shape, clip: egui::Rect, out: &mut Seen) {
        match s {
            egui::Shape::Text(t) => out.push((t.visual_bounding_rect(), t.galley.clone(), clip)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, clip, out)),
            _ => {}
        }
    }

    /// A window, frame by frame; in Chinese if nothing else is said.
    pub(in crate::app::interview) struct Window {
        ctx: egui::Context,
        size: egui::Vec2,
        time: f64,
    }

    impl Window {
        pub(in crate::app::interview) fn new(width: f32, height: f32) -> Window {
            crate::i18n::CHINESE_HERE.set(true);
            let ctx = egui::Context::default();
            theme::install_fonts(&ctx);
            Window { ctx, size: vec2(width, height), time: 0.0 }
        }

        pub(in crate::app::interview) fn english(width: f32, height: f32) -> Window {
            let w = Window::new(width, height);
            crate::i18n::CHINESE_HERE.set(false);
            w
        }

        pub(in crate::app::interview) fn in_theme(self, dark: bool) -> Window {
            self.ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
            self
        }

        /// How much each text stands out from what is behind it: 1 is not at
        /// all, 21 is black on white.
        pub(in crate::app::interview) fn contrasts(&mut self, mut add: impl FnMut(&mut Ui)) -> Vec<(String, f32)> {
            fn go(s: &egui::Shape, behind: &mut Vec<(egui::Rect, Color32)>, out: &mut Vec<(String, f32)>) {
                let light = |c: Color32| {
                    let c = egui::Rgba::from(c);
                    0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b() + 0.05
                };
                match s {
                    egui::Shape::Rect(r) if r.fill.a() > 0 => {
                        let below = behind.iter().rev().find(|b| b.0.contains(r.rect.center())).map_or(Color32::BLACK, |b| b.1);
                        behind.push((r.rect, theme::blend(below, r.fill)));
                    }
                    egui::Shape::Text(t) if !t.galley.text().trim().is_empty() => {
                        let own = t.galley.job.sections[0].format.color;
                        let color = t.override_text_color.unwrap_or(if own == Color32::PLACEHOLDER { t.fallback_color } else { own });
                        let back = behind.iter().rev().find(|b| b.0.contains(t.visual_bounding_rect().center())).map_or(Color32::BLACK, |b| b.1);
                        let (a, b) = (light(theme::blend(back, color)), light(back));
                        out.push((t.galley.text().to_string(), a.max(b) / a.min(b)));
                    }
                    egui::Shape::Vec(v) => v.iter().for_each(|s| go(s, behind, out)),
                    _ => {}
                }
            }
            self.settled(&mut add);
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)), time: Some(self.time + 0.3), ..Default::default() };
            let shapes = self.ctx.run_ui(input, add).shapes;
            let (mut behind, mut out) = (vec![], vec![]);
            shapes.iter().for_each(|s| go(&s.shape, &mut behind, &mut out));
            out
        }

        pub(in crate::app::interview) fn click(&mut self, pos: egui::Pos2, mut add: impl FnMut(&mut Ui)) {
            let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            for e in [egui::Event::PointerMoved(pos), button(true), button(false)] {
                self.frame(vec![e], &mut add);
            }
        }

        pub(in crate::app::interview) fn frame(&mut self, events: Vec<egui::Event>, add: impl FnMut(&mut Ui)) -> Seen {
            self.time += 0.3;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)), time: Some(self.time), events, ..Default::default() };
            let mut out = self.ctx.run_ui(input, add);
            out.textures_delta.clear();
            let mut found = vec![];
            out.shapes.iter().for_each(|s| texts(&s.shape, s.clip_rect, &mut found));
            found.retain(|(_, g, _)| !g.text().trim().is_empty());
            found
        }

        pub(in crate::app::interview) fn settled(&mut self, mut add: impl FnMut(&mut Ui)) -> Seen {
            for _ in 0..3 {
                self.frame(vec![], &mut add);
            }
            self.frame(vec![], add)
        }
    }

    pub(in crate::app::interview) fn all(seen: &Seen) -> String {
        seen.iter().map(|(_, g, _)| g.text().to_string() + "\n").collect()
    }

    /// Nothing sticks out, is squeezed or cut short, lies on something else, or
    /// is still in English.
    fn neat(seen: &Seen, width: f32) {
        neat_but(seen, width, &[]);
    }

    /// These names are fine in English.
    pub(in crate::app::interview) fn neat_but(seen: &Seen, width: f32, names: &[&str]) {
        for (i, (r, g, _)) in seen.iter().enumerate() {
            let text = g.text();
            assert!(r.left() >= 16.0 - 1.0 && r.right() <= width - 16.0 + 1.0, "sticks out at {r:?}: {text}");
            assert!(g.rows.len() < 3 || text.chars().count() / g.rows.len() >= 8, "squeezed into {} rows: {text}", g.rows.len());
            assert!(!g.elided, "cut short: {text}");
            let english = names.iter().fold(text.replace("Claude API", "").replace("Claude", "").replace("US$", ""), |s, n| s.replace(n, ""));
            assert!(!english.chars().any(|c| c.is_ascii_alphabetic()), "not in Chinese: {text}");
            for (o, h, _) in &seen[i + 1..] {
                let both = r.intersect(*o);
                assert!(both.width() <= 1.0 || both.height() <= 3.0, "one on the other at {r:?} and {o:?}: {text} / {}", h.text());
            }
        }
    }

    /// Five long questions, the first `answered` with long comments.
    fn score(answered: usize) -> Score {
        let question = |i: usize| format!("{}如果倉庫的庫存和系統上的數字一直對不起來，而且每個人的說法都不一樣，你會怎麼找出原因，並且讓它以後不要再發生？", i + 1);
        let points = [88, 64, 40, 72, 56];
        let note = |a: &str| Note { text: format!("{a}這一項可以先用一句話講出結論，再說明當時的情況、你做了哪些事，最後補上可以比較的結果，讓對方很快聽懂你的判斷。"), quote: "我先請每一班的同事把盤點的時間寫下來，後來發現是交班的時候少登記了一次進貨".into() };
        let items = (0..5).map(|i| if i < answered {
            Item { question: question(i), points: Some(points[i]), gist: "先說明庫存為什麼對不起來，再說怎麼請各班一起找出原因，最後改了交班的做法。".into(), marks: ASPECTS.iter().map(|a| (3, Some(note(a)))).collect(), ..Item::default() }
        } else {
            Item { question: question(i), ..Item::default() }
        });
        let total = (answered > 0).then(|| points[..answered.max(1)].iter().sum::<u32>() / answered.max(1) as u32);
        let next = if answered > 0 { vec!["每一題都先用一句話講出結論，再說明情況、做法和結果，最後補上一個可以比較的數字。".to_string(); 3] } else { vec![] };
        Score { items: items.collect(), total, next, dropped: 2, cut: true }
    }

    fn view(width: f32, state: &Now) -> String {
        let seen = Window::new(width, 9000.0).settled(|ui| body(ui, "score", |ui| assert!(!show(ui, state, Some(0.03), MORE))));
        neat(&seen, width);
        all(&seen)
    }

    /// The same, in English; nothing but the texts of `state` is Chinese.
    fn english(state: &Now) -> String {
        let seen = Window::english(360.0, 9000.0).settled(|ui| body(ui, "score", |ui| assert!(!show(ui, state, Some(0.03), MORE))));
        for (r, g, _) in &seen {
            assert!(r.right() <= 360.0 - 16.0 + 1.0 && !g.elided, "at {r:?}: {}", g.text());
        }
        all(&seen)
    }

    pub(in crate::app::interview) fn chinese(s: &str) -> bool {
        s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    }

    /// The dollars after `before`.
    pub(in crate::app::interview) fn dollars(text: &str, before: &str) -> f64 {
        let after = text.split(before).nth(1).unwrap_or_else(|| panic!("no {before}: {text}"));
        after.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().trim_end_matches('.').parse().unwrap_or_else(|_| panic!("no number after {before}: {text}"))
    }

    #[test]
    fn while_it_scores_it_says_so() {
        for width in [360.0, 460.0] {
            let text = view(width, &Now::Working);
            assert!(text.contains("評分\n") && text.contains("正在評分…"), "{text}");
            assert!(text.contains("離開就看不到分數，仍可能收費"), "before they leave: {text}");
            assert!(!text.contains("滿分") && !text.contains("花費") && !text.contains("重試") && !text.contains("再試一次"), "{text}");
            assert_eq!(view(width, &Now::Idle), "", "and before that nothing");
        }
        // Once there is something to see, or nothing to wait for, it is wrong.
        for over in [Now::Done(score(5)), Now::Failed(Why::Late)] {
            assert!(!view(360.0, &over).contains("離開就看不到"));
        }
        let text = english(&Now::Working).to_lowercase();
        assert!(!chinese(&text) && text.contains("leave") && text.contains("cost"), "{text}");
    }

    #[test]
    fn a_long_score_fits_and_says_all_of_it() {
        for width in [360.0, 460.0] {
            let s = score(5);
            let text = view(width, &Now::Done(s.clone()));
            for must in ["64 分（滿分 100）", "答了 5／共 5 題", "最好：第 1 題", "最弱：第 3 題", "只供練習參考，不代表面試官的評價。", "有回答太長，只評了前段。", "略過 2 則", COST] {
                assert!(text.contains(must), "{must}\n{text}");
            }
            assert!(!text.contains("僅供參考") && !text.contains("沒有回答"), "{text}");
            for (i, item) in s.items.iter().enumerate() {
                assert!(text.contains(&item.question) && text.contains(&format!("第 {} 題", i + 1)) && text.contains(&item.points.unwrap().to_string()), "{text}");
            }
            assert_eq!(text.matches(&s.items[0].gist).count(), 5);
            assert_eq!(text.matches(&s.next[0]).count(), 3);
            assert_eq!(text.matches("你說的：「我先請每一班").count(), 25, "below every comment");
            for (_, note) in &s.items[0].marks {
                assert_eq!(text.matches(&note.as_ref().unwrap().text).count(), 5);
            }
            for a in ["切題", "具體", "結構", "成果", "職位相關"] {
                assert!(text.contains(a), "{a}");
            }
        }
    }

    #[test]
    fn the_total_never_stands_without_how_many_were_answered() {
        for width in [360.0, 460.0] {
            for (answered, few) in [(1, true), (2, true), (3, false), (4, false), (5, false)] {
                let state = Now::Done(score(answered));
                let text = view(width, &state);
                let count = format!("答了 {answered}／共 5 題");
                assert_eq!(text.contains("評分的題數不多，分數僅供參考。"), few, "{answered}: {text}");
                assert_eq!(text.matches("沒有回答，不計分").count(), 5 - answered);
                assert_eq!(text.contains("最好：") && text.contains("最弱："), answered > 1, "{text}");
                let seen = Window::new(width, 9000.0).settled(|ui| body(ui, "score", |ui| _ = show(ui, &state, Some(0.03), MORE)));
                let at = |what: &str| seen.iter().find(|(_, g, _)| g.text().contains(what)).unwrap_or_else(|| panic!("no {what}")).0;
                assert!((at("滿分 100").center().y - at(&count).center().y).abs() < 40.0, "right by it");
            }
            // No answer: no total, no zero.
            let text = view(width, &Now::Done(Score { dropped: 0, cut: false, ..score(0) }));
            assert!(text.contains("沒有聽到回答，無法評分。") && !text.contains("滿分") && !text.contains("0 分"), "{text}");
        }
    }

    #[test]
    fn an_answer_that_was_held_back_says_why_and_not_that_there_was_none() {
        const HELD: &str = "這一題有內容像密碼或個資，沒有送去評分。";
        let held = |answered: usize, held: usize| {
            let mut s = score(answered);
            s.items[answered..answered + held].iter_mut().for_each(|i| i.held = true);
            Now::Done(Score { dropped: 0, cut: false, ..s })
        };
        for width in [360.0, 460.0] {
            for (scored, back) in [(3, 1), (1, 4), (2, 2), (4, 1)] {
                let text = view(width, &held(scored, back));
                assert_eq!((text.matches(HELD).count(), text.matches("沒有回答，不計分").count()), (back, 5 - scored - back), "{text}");
                assert!(text.contains(&format!("答了 {}／共 5 題", scored + back)) && text.contains("滿分 100"), "{text}");
                assert_eq!(text.contains("評分的題數不多，分數僅供參考。"), scored * 2 < 5, "{text}");
                assert!(!text.contains("回答的題數不多"), "{text}");
            }
            // None was scored.
            let text = view(width, &held(0, 2));
            assert_eq!((text.matches(HELD).count(), text.matches("沒有回答，不計分").count()), (2, 3), "{text}");
            assert!(!text.contains("沒有聽到回答") && !text.contains("滿分") && !text.contains("0 分") && !text.contains("沒有評語對得上"), "{text}");
        }
        assert!(english(&held(3, 1)).contains("Something in this answer looked like a password or private details, so it wasn't sent to be scored."));
    }

    #[test]
    fn an_answer_that_went_without_a_part_says_so_at_that_question() {
        const PART: &str = "這題有部分內容像密碼或個資，沒有送給 AI。";
        let state = || {
            let mut s = score(4);
            s.items[1].part = true;
            Now::Done(s)
        };
        for width in [360.0, 460.0] {
            let seen = Window::new(width, 9000.0).settled(|ui| body(ui, "score", |ui| assert!(!show(ui, &state(), Some(0.03), MORE))));
            neat_but(&seen, width, &["AI"]);
            let text = all(&seen);
            assert_eq!(text.matches(PART).count(), 1, "{text}");
            let at = text.find(PART).unwrap();
            // The summary before the list names one of them, too.
            let own = &text[text[..at].rfind("第 2 題").unwrap()..at];
            assert!(!own.contains("第 3 題") && text[at..].contains("第 3 題"), "{text}");
            // It has its points all the same.
            assert!(text.contains("64/100") && text.contains("答了 4／共 5 題"), "{text}");
        }
        assert!(english(&state()).contains("Part of this answer looked like a password or private details, so it wasn't sent to the AI."));
    }

    /// The smallest window: with the wheel to the very end.
    #[test]
    fn it_scrolls_to_the_end_in_the_smallest_window() {
        for size in [(360.0, 420.0), (460.0, 420.0), (360.0, 680.0)] {
            let state = Now::Done(score(5));
            let mut w = Window::new(size.0, size.1);
            let mut add = |ui: &mut Ui| body(ui, "score", |ui| _ = show(ui, &state, Some(0.03), MORE));
            let clear = |seen: &Seen, what: &str| seen.iter().any(|(r, g, clip)| g.text().contains(what) && clip.expand(1.0).contains_rect(*r));
            let first = w.settled(&mut add);
            assert!(clear(&first, "滿分 100") && clear(&first, "答了 5／共 5 題"), "at once: {}", all(&first));
            assert!(!clear(&first, COST));
            let wheel = |w: &mut Window, add: &mut dyn FnMut(&mut Ui)| {
                let to = egui::Event::PointerMoved(egui::pos2(size.0 / 2.0, size.1 / 2.0));
                let turn = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -300.0), phase: egui::TouchPhase::Move, modifiers: Default::default() };
                w.frame(vec![to, turn], add)
            };
            for _ in 0..100 {
                let seen = wheel(&mut w, &mut add);
                for (r, g, _) in &seen {
                    assert!(r.right() <= size.0 - 16.0 + 1.0, "{}", g.text());
                }
            }
            let last = w.settled(&mut add);
            assert!(clear(&last, COST), "the last line: {}", all(&last));
        }
    }

    #[test]
    fn each_failure_says_why_and_can_be_tried_again() {
        let long = "The service is overloaded right now and could not take the request".replace(|c: char| c.is_ascii_alphabetic(), "很");
        for (why, says) in [
            (Why::NoKey, "沒有 Claude API 金鑰，沒有評分。"),
            (Why::Limit, "會超過本月的 Claude 費用上限，沒有評分。"),
            (Why::Late, "評分太久，已經停止。"),
            (Why::Unreadable, "看不懂 Claude 的回覆，沒有評分。"),
            (Why::Refused(long.clone()), long.as_str()),
        ] {
            let state = Now::Failed(why);
            for width in [360.0, 460.0] {
                let text = view(width, &state);
                assert!(text.contains(says) && text.contains(t("Try Again")), "{text}");
                assert!(!text.contains("滿分") && !text.contains("答了"), "{text}");
                let most = dollars(&text, "最多再花 US$");
                assert!((MORE..MORE + 0.02).contains(&most), "no less than it may be: {most}");
            }
            let text = english(&state);
            assert!(!chinese(&text.replace(&long, "")) && text.contains("Try Again"), "{text}");
            let after = &text[text.find("Try Again").unwrap()..];
            let most = text.match_indices("US$").map(|(i, _)| dollars(&text[i..], "US$")).find(|d| (MORE..MORE + 0.02).contains(d));
            assert!(most.is_some(), "what another go may cost: {text} / {after}");
            crate::i18n::CHINESE_HERE.set(true);
            let mut w = Window::new(360.0, 420.0);
            let mut again = 0;
            let mut add = |ui: &mut Ui| body(ui, "score", |ui| again += show(ui, &state, Some(0.0), MORE) as usize);
            let seen = w.settled(&mut add);
            let at = |what: &str| seen.iter().find(|(_, g, _)| g.text().contains(what)).unwrap_or_else(|| panic!("no {what}")).0;
            let pos = at(t("Try Again")).center();
            assert!((at("最多再花").center().y - pos.y).abs() < 40.0, "by the button");
            w.click(pos, &mut add);
            w.settled(&mut add);
            assert_eq!(again, 1, "{says}");
        }
    }

    #[test]
    fn before_it_begins_it_says_what_comes_and_what_is_missing() {
        for width in [360.0, 460.0] {
            let seen = |mic| {
                let s = Window::new(width, 900.0).settled(|ui| body(ui, "before", |ui| before(ui, mic, "門市營運主管")));
                neat(&s, width);
                all(&s)
            };
            let on = seen(Status::Granted);
            let most = format!("最多花費 US${:.2}", score::ahead("門市營運主管") + 0.005);
            assert!(on.contains("結束後會自動評分") && on.contains(&most) && !on.contains("無法評分") && !on.contains("允許麥克風"), "{on}");
            for mic in [Status::Denied, Status::Restricted] {
                let off = seen(mic);
                assert!(off.contains("沒有開麥克風，結束後無法評分。") && !off.contains("自動評分") && !off.contains("允許麥克風後"), "{off}");
            }
            // Nobody has refused anything yet.
            let ask = seen(Status::NotDetermined);
            assert!(ask.contains("允許麥克風後才會評分") && !ask.contains("沒有開麥克風") && !ask.contains("無法評分"), "{ask}");
        }
        let seen = |mic| all(&Window::english(360.0, 900.0).settled(|ui| body(ui, "before", |ui| before(ui, mic, "Store manager"))));
        let (ask, off) = (seen(Status::NotDetermined).to_lowercase(), seen(Status::Denied).to_lowercase());
        assert!(!chinese(&ask) && ask.contains("microphone") && ask.contains("allow") && !ask.contains("is off"), "{ask}");
        assert!(!chinese(&off) && off.contains("microphone is off"), "{off}");
        // Where the practice is started; the button is there either way.
        crate::i18n::CHINESE_HERE.set(true);
        let mut st = State::new();
        st.for_test(vec![]);
        let page = all(&Window::new(360.0, 3000.0).settled(|ui| body(ui, "page", |ui| practicing(ui, &mut st))));
        assert!(["結束後會自動評分", "結束後無法評分", "允許麥克風後才會評分"].iter().any(|s| page.contains(s)), "{page}");
        assert!(page.contains(t("Practice")), "{page}");
    }

    /// A comment that can't be checked, a question without one that can, and one
    /// that wasn't answered are three things.
    #[test]
    fn what_has_no_evidence_says_so_and_shows_no_points() {
        const NONE: &str = "沒有可核對的原話，這項不計分";
        let mut s = score(4);
        // Two of the first question's, and all of the second's.
        for (i, k) in [(0, 0), (0, 2), (1, 0), (1, 1), (1, 2), (1, 3), (1, 4)] {
            s.items[i].marks[k] = (4, None);
        }
        s.items[1].points = None;
        let state = Now::Done(s.clone());
        for width in [360.0, 460.0] {
            let text = view(width, &state);
            assert_eq!(text.matches(NONE).count(), 7, "{text}");
            assert!(!text.contains("4/5"), "a mark that doesn't count isn't shown: {text}");
            assert_eq!(text.matches("3/5").count(), 13, "{text}");
            assert_eq!(text.matches("沒有回答，不計分").count(), 1, "only the last one: {text}");
            assert_eq!(text.matches("無法評分").count(), 1, "the second one: {text}");
            assert!(text.contains("答了 4／共 5 題"), "it was answered: {text}");
        }
        let text = english(&state);
        assert!(!text.contains(NONE) && !text.contains("4/5") && text.contains("Answered 4 of 5 questions"), "{text}");
        assert_eq!(text.matches("Not answered, not scored").count(), 1, "{text}");
        let ours: String = text.lines().filter(|l| !s.items.iter().any(|i| l.contains(&i.question) || l.contains(&i.gist) && !i.gist.is_empty() || i.marks.iter().flat_map(|m| &m.1).any(|n| l.contains(&n.text) || l.contains(&n.quote))) && !s.next.iter().any(|n| l.contains(n))).map(|l| format!("{l}\n")).collect();
        assert!(!chinese(&ours), "{ours}");
        // Not one that could be checked: that isn't silence.
        for i in &mut s.items[..4] {
            (i.points, i.marks) = (None, vec![(4, None); 5]);
        }
        s.total = None;
        let text = view(360.0, &Now::Done(s));
        assert!(!text.contains("沒有聽到回答") && !text.contains("滿分") && text.contains("無法評分"), "{text}");
    }

    fn page(w: &mut Window, st: &mut State, events: Vec<egui::Event>) -> Seen {
        let log = st.live.as_ref().unwrap().log().clone();
        w.frame(events, |ui| running(ui, st, &log))
    }

    fn words(who: Who, text: &str, start: f64) -> Line {
        Line { who, text: text.into(), start, end: start + 2.0 }
    }

    /// Why nothing is scored in a test: there is no key, or nobody is signed in.
    fn unscored() -> &'static str {
        t(if cfg!(service) { "You are signed out. Sign in to go on." } else { "There is no Claude API key, so it wasn't scored." })
    }

    /// The window after a practice of one question.
    fn after(lines: Vec<Line>) -> State {
        let mut st = State::new();
        st.for_test(vec![]);
        st.prefs = Prefs::default();
        st.live = Some(Interview::practiced_for_test(vec!["你怎麼排班？".into()], vec![0.0], lines));
        st
    }

    /// The page once `is` holds for it.
    fn once(w: &mut Window, st: &mut State, is: impl Fn(&str) -> bool) -> (Seen, String) {
        let t0 = Instant::now();
        loop {
            let seen = page(w, st, vec![]);
            let text = all(&seen);
            if is(&text) {
                return (page(w, st, vec![]), text);
            }
            assert!(t0.elapsed() < Duration::from_secs(20), "it didn't come: {text}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Paid twice for nothing; then another go, for which there is no key.
    #[test]
    #[cfg_attr(service, ignore = "only of a build with one's own key")]
    fn what_was_paid_stays_when_it_is_tried_again() {
        use crate::interview::score::tests::{Says, claude};
        let p = claude(&[Says("好的".into())]);
        let mut st = after(vec![words(Who::Them, "你怎麼排班？", 1.0), words(Who::Me, "我先看前四週的來客數再排人", 4.0)]);
        let log = st.live.as_ref().unwrap().log().clone();
        let over = || score::Over { agreed: Agreed::practice(), log: &log, job: "" };
        st.job.clear();
        st.score.step(over(), || p.setup(), Arc::new(|| {}));
        let mut w = Window::new(360.0, 9000.0);
        let (seen, text) = once(&mut w, &mut st, |t| t.contains("看不懂 Claude 的回覆"));
        assert!(text.contains("這次評分花費 US$0.02。"), "{text}");
        let most = dollars(&text, "最多再花 US$");
        assert!(most >= score::most(&over()) && most < score::most(&over()) + 0.02, "{most}");
        let button = seen.iter().find(|(_, g, _)| g.text() == t("Try Again")).unwrap().0.center();
        w.click(button, |ui| running(ui, &mut st, &log));
        let (_, text) = once(&mut w, &mut st, |t| t.contains("沒有 Claude API 金鑰，沒有評分。"));
        assert!(text.contains("這次評分花費 US$0.02。"), "it was paid all the same: {text}");
        st.again();
        assert_eq!(st.score.cost(), 0.0, "the next practice hasn't cost anything");
    }

    #[test]
    fn after_a_practice_there_is_nothing_that_helps_only_during_it() {
        let said = || vec![words(Who::Them, "你怎麼排班？", 1.0), words(Who::Me, "我先看前四週的來客數再排人", 4.0)];
        for english in [false, true] {
            let mut st = after(said());
            let mut w = if english { Window::english(360.0, 9000.0) } else { Window::new(360.0, 9000.0) };
            let (_, text) = once(&mut w, &mut st, |t| t.contains(unscored()));
            for gone in ["Claude 未啟用", "Claude 已停用", "建議回答", "符合問題的經歷卡會出現在這裡", "Claude is off", "Suggested answer", "The card that fits the question"] {
                assert!(!text.contains(gone), "{gone}: {text}");
            }
        }
    }

    /// It costs money, and there is nothing to say about silence.
    #[test]
    fn without_an_answer_no_review_is_offered() {
        for (mine, offered) in [(vec![], false), (vec![words(Who::Me, "嗯，好，下一題", 4.0)], false), (vec![words(Who::Me, "我先看前四週的來客數再排人", 4.0)], true)] {
            for english in [false, true] {
                let mut st = after([vec![words(Who::Them, "你怎麼排班？", 1.0)], mine.clone()].concat());
                let mut w = if english { Window::english(360.0, 9000.0) } else { Window::new(360.0, 9000.0) };
                let (_, text) = once(&mut w, &mut st, |t| [unscored(), "無法評分", "nothing to score"].iter().any(|s| t.contains(s)));
                assert_eq!(text.contains("檢討") || text.contains("每一題答得如何") || text.contains("Review") || text.contains("How did each answer go"), offered, "{mine:?}: {text}");
            }
        }
    }

    /// The window itself, as it is shown: in a test there is no key, so that is
    /// what a score comes to.
    #[test]
    fn the_window_scores_a_practice_and_nothing_of_it_is_left_for_a_real_one() {
        let lines = || vec![words(Who::Them, "你怎麼排班？", 1.0), words(Who::Me, "我先看前四週的來客數再排人", 4.0)];
        let mut st = State::new();
        st.for_test(vec![]);
        st.prefs = Prefs::default();
        st.live = Some(Interview::practiced_for_test(vec!["你怎麼排班？".into()], vec![0.0], lines()));
        let mut w = Window::new(360.0, 420.0);
        let why = unscored();
        let t0 = Instant::now();
        while !all(&page(&mut w, &mut st, vec![])).contains(why) {
            assert!(t0.elapsed() < Duration::from_secs(20), "it wasn't scored: {}", all(&page(&mut w, &mut st, vec![])));
            std::thread::sleep(Duration::from_millis(20));
        }
        // All of it can be reached, above the conversation.
        let mut reached = false;
        for _ in 0..40 {
            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -40.0), phase: egui::TouchPhase::Move, modifiers: Default::default() };
            let seen = page(&mut w, &mut st, vec![egui::Event::PointerMoved(egui::pos2(180.0, 60.0)), wheel]);
            reached |= seen.iter().any(|(r, g, clip)| g.text() == t("Try Again") && clip.contains_rect(*r));
        }
        assert!(reached, "the button");
        // The next practice has a score of its own: nothing was said in it.
        st.again();
        st.live = Some(Interview::practiced_for_test(vec!["你怎麼排班？".into()], vec![0.0], vec![]));
        for _ in 0..5 {
            page(&mut w, &mut st, vec![]);
        }
        let text = all(&page(&mut w, &mut st, vec![]));
        assert!(text.contains("沒有聽到回答，無法評分。") && !text.contains(why), "{text}");
        // A real one after it, with all consents and its text saved.
        st.again();
        let dir = std::env::temp_dir().join(format!("openwhy-score-view-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let real = Interview::slow_for_test(dir.clone());
        while real.log().phase != Phase::Listening {
            assert!(t0.elapsed() < Duration::from_secs(40), "{:?}", real.log().phase);
            std::thread::sleep(Duration::from_millis(10));
        }
        (real.log().lines, real.log().cloud) = (lines(), true);
        // While it goes on, a practice too, there is where the cards come.
        st.live = Some(real);
        let real = st.live.as_ref().unwrap();
        real.log().practice = Some(practice::Shown { questions: vec!["你怎麼排班？".into()], asked: vec![0.0], ..Default::default() });
        let during = all(&Window::new(360.0, 2000.0).settled(|ui| {
            let log = st.live.as_ref().unwrap().log().clone();
            running(ui, &mut st, &log)
        }));
        assert!(during.contains("符合問題的經歷卡會出現在這裡"), "{during}");
        let real = st.live.as_ref().unwrap();
        real.log().practice = None;
        real.stop();
        let mut over = 0;
        while over < 30 {
            assert!(t0.elapsed() < Duration::from_secs(60));
            over += st.live.as_ref().unwrap().is_over() as usize;
            let text = all(&page(&mut w, &mut st, vec![]));
            assert!(!text.contains("評分") && !text.contains("滿分"), "{text}");
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(st);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_saved_practice_shows_its_score_and_an_old_one_none() {
        let dir = std::env::temp_dir().join(format!("openwhy-score-saved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut v = serde_json::json!({"at": 1_700_000_000, "secs": 60, "title": "門市", "practice": true, "lines": [{"who": "Me", "text": "我先說結果", "start": 1.0, "end": 2.0}], "review": null});
        std::fs::write(dir.join("1-2-1.json"), v.to_string()).unwrap();
        (v["score"], v["at"]) = (serde_json::to_value(score(2)).unwrap(), 1_800_000_000.into());
        std::fs::write(dir.join("1-2-2.json"), v.to_string()).unwrap();
        let mut st = State::new();
        st.for_test(vec![]);
        (st.folder, st.past) = (dir.clone(), past::list(&dir));
        let mut open = |i| {
            st.looking = Some(Some(i));
            let seen = Window::new(360.0, 9000.0).settled(|ui| saved(ui, &mut st));
            neat(&seen, 360.0);
            all(&seen)
        };
        let (new, old) = (open(0), open(1));
        assert!(new.contains("76 分（滿分 100）") && new.contains("答了 2／共 5 題") && new.contains("評分的題數不多，分數僅供參考。") && new.contains("我先說結果"), "{new}");
        assert!(!new.contains("花費") && !new.contains(t("Try Again")), "{new}");
        assert!(old.contains("我先說結果") && !old.contains("評分") && !old.contains("滿分"), "{old}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
