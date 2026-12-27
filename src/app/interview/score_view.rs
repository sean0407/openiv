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
//! - `Working`: the heading and one line.
//! - `Done`: the total, and right by it how many questions were answered. With
//!   fewer than half, that it is only a rough guide. The best and the weakest
//!   question, what to practice first, then each question with its points, what
//!   was said, the five marks, and below each comment the person's own words.
//!   Then what was left out, that it is for practice only, and the cost.
//!   With no answer at all: one line that says so, and no total.
//! - `Failed`: why, and a button to try again.
//!
//! Every text is wrapped, none cut short, and each has its place in `i18n`.

use egui::{Align, Color32, CornerRadius, Label, Layout, RichText, Sense, Ui, vec2};

use super::{GREEN, ORANGE, bullet, label};
use crate::app::theme::{self, BODY, SECONDARY};
use crate::app::widgets as w;
use crate::i18n::{t, tf};
use crate::interview::score::{self, Item, Score, State, Why};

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

/// Returns whether they want it to try again.
pub(super) fn show(ui: &mut Ui, state: &State, cost: Option<f64>) -> bool {
    let mut again = false;
    if *state != State::Idle {
        label(ui, "Score");
    }
    match state {
        State::Idle => return false,
        State::Working => text(ui, t("Scoring your answers…"), SECONDARY + 1.0, theme::accent()),
        State::Done(s) => done(ui, s),
        State::Failed(why) => {
            let why = match why {
                Why::NoKey => t("There is no Claude API key, so it wasn't scored.").into(),
                Why::Limit => t("The month's limit for Claude is in the way, so it wasn't scored.").into(),
                Why::Late => t("Scoring took too long and was stopped.").into(),
                Why::Unreadable => t("Claude's answer couldn't be read, so there is no score.").into(),
                Why::Refused(e) => tf("Claude didn't answer: {}", &[&t(e)]),
            };
            text(ui, why, SECONDARY + 1.0, ORANGE);
            again = ui.button(t("Try Again")).clicked();
        }
    }
    // One that failed may have cost something too.
    if *state != State::Working
        && let Some(c) = cost.filter(|c| *c > 0.0)
    {
        small(ui, tf("The score cost US${}.", &[&format!("{c:.2}")]));
    }
    ui.add_space(12.0);
    again
}

fn done(ui: &mut Ui, s: &Score) {
    let (n, of) = (s.items.iter().filter(|i| i.points.is_some()).count(), s.items.len());
    let Some(total) = s.total else {
        w::card(ui, |ui| text(ui, t("No answer was heard, so there is nothing to score."), BODY, theme::pal(ui).text));
        return;
    };
    w::card(ui, |ui| {
        let p = theme::pal(ui);
        ui.add(Label::new(RichText::new(tf("{} out of 100", &[&total])).font(theme::semibold(BODY + 6.0)).color(p.text)).wrap());
        text(ui, tf("Answered {} of {} questions", &[&n, &of]), BODY, p.text);
        if n * 2 < of {
            text(ui, t("Few questions were answered, so the score is only a rough guide."), SECONDARY + 1.0, ORANGE);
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
                bullet(ui, |ui| text(ui, next, BODY, p.text));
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
    if item.points.is_none() {
        small(ui, t("Not answered, not scored"));
    }
    if !item.gist.is_empty() {
        text(ui, &item.gist, BODY, p.text);
    }
    for (name, (mark, note)) in aspects().into_iter().zip(&item.marks) {
        w::divider(ui);
        points(ui, RichText::new(name).font(theme::semibold(SECONDARY + 1.0)).color(p.text), *mark as u32, 5, |ui| {
            // From right to left.
            for i in (1..=5).rev() {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 4.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(2), if i <= *mark { theme::accent() } else { p.secondary.gamma_multiply(0.3) });
            }
        });
        if let Some(note) = note {
            text(ui, &note.text, BODY, p.text);
            small(ui, tf("You said: “{}”", &[&note.quote]));
        }
    }
}

/// Before a practice: that it will be scored and what that costs at most; or,
/// without the microphone (`mic`), that it can't be. It holds nothing up.
pub(super) fn before(ui: &mut Ui, mic: bool, job: &str) {
    if mic {
        let most = format!("{:.2}", score::ahead(job) + 0.005);
        text(ui, tf("When it ends it is scored by itself: the questions, your answers and the job go to Claude. That costs at most US${}.", &[&most]), SECONDARY, theme::pal(ui).secondary);
    } else {
        text(ui, t("The microphone is off, so it can't be scored when it ends."), SECONDARY + 1.0, ORANGE);
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::{before, show};
    use crate::interview::score::{self, ASPECTS, Item, Note, Score, Why};
    use score::State as Now;

    /// For `i18n`, word for word. (Try Again, Practice next and Claude didn't
    /// answer: {} are there.)
    const TEXTS: [(&str, &str); 26] = [
        ("Score", "評分"),
        ("Scoring your answers…", "正在評分…"),
        ("{} out of 100", "{} 分（滿分 100）"),
        ("Answered {} of {} questions", "答了 {}／共 {} 題"),
        ("Few questions were answered, so the score is only a rough guide.", "回答的題數不多，分數僅供參考"),
        ("Best: question {}", "最好：第 {} 題"),
        ("Weakest: question {}", "最弱：第 {} 題"),
        ("Question {}", "第 {} 題"),
        ("To the point", "切題"),
        ("Specific", "具體"),
        ("Structure", "結構"),
        ("Results", "成果"),
        ("Fits the job", "職位相關"),
        ("You said: “{}”", "你說的：「{}」"),
        ("Not answered, not scored", "沒有回答，不計分"),
        ("No answer was heard, so there is nothing to score.", "沒有聽到回答，無法評分。"),
        ("An answer was very long, so only its beginning was scored.", "有回答太長，只評了前段。"),
        ("{} remarks were left out: they had no basis or weren't fair.", "略過 {} 則沒有根據或不合適的評語。"),
        ("For practice only. It isn't what an interviewer would say.", "只供練習參考，不代表面試官的評價。"),
        ("The score cost US${}.", "這次評分花費 US${}。"),
        ("There is no Claude API key, so it wasn't scored.", "沒有 Claude API 金鑰，沒有評分。"),
        ("The month's limit for Claude is in the way, so it wasn't scored.", "會超過本月的 Claude 費用上限，沒有評分。"),
        ("Scoring took too long and was stopped.", "評分太久，已經停止。"),
        ("Claude's answer couldn't be read, so there is no score.", "看不懂 Claude 的回覆，沒有評分。"),
        ("When it ends it is scored by itself: the questions, your answers and the job go to Claude. That costs at most US${}.", "結束後會自動評分：題目、你的回答和職缺會送給 Claude，最多花費 US${}。"),
        ("The microphone is off, so it can't be scored when it ends.", "沒有開麥克風，結束後無法評分"),
    ];

    const COST: &str = "這次評分花費 US$0.03。";

    type Seen = Vec<(egui::Rect, Arc<egui::Galley>, egui::Rect)>;

    fn texts(s: &egui::Shape, clip: egui::Rect, out: &mut Seen) {
        match s {
            egui::Shape::Text(t) => out.push((t.visual_bounding_rect(), t.galley.clone(), clip)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, clip, out)),
            _ => {}
        }
    }

    /// A window in Chinese, frame by frame.
    struct Window {
        ctx: egui::Context,
        size: egui::Vec2,
        time: f64,
    }

    impl Window {
        fn new(width: f32, height: f32) -> Window {
            crate::i18n::CHINESE_HERE.set(true);
            let ctx = egui::Context::default();
            theme::install_fonts(&ctx);
            Window { ctx, size: vec2(width, height), time: 0.0 }
        }

        fn frame(&mut self, events: Vec<egui::Event>, add: impl FnMut(&mut Ui)) -> Seen {
            self.time += 0.3;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)), time: Some(self.time), events, ..Default::default() };
            let mut out = self.ctx.run_ui(input, add);
            out.textures_delta.clear();
            let mut found = vec![];
            out.shapes.iter().for_each(|s| texts(&s.shape, s.clip_rect, &mut found));
            found.retain(|(_, g, _)| !g.text().trim().is_empty());
            found
        }

        fn settled(&mut self, mut add: impl FnMut(&mut Ui)) -> Seen {
            for _ in 0..3 {
                self.frame(vec![], &mut add);
            }
            self.frame(vec![], add)
        }
    }

    fn all(seen: &Seen) -> String {
        seen.iter().map(|(_, g, _)| g.text().to_string() + "\n").collect()
    }

    /// Nothing sticks out, is squeezed or cut short, lies on something else, or
    /// is still in English.
    fn neat(seen: &Seen, width: f32) {
        for (i, (r, g, _)) in seen.iter().enumerate() {
            let text = g.text();
            assert!(r.left() >= 16.0 - 1.0 && r.right() <= width - 16.0 + 1.0, "sticks out at {r:?}: {text}");
            assert!(g.rows.len() < 3 || text.chars().count() / g.rows.len() >= 8, "squeezed into {} rows: {text}", g.rows.len());
            assert!(!g.elided, "cut short: {text}");
            let english = text.replace("Claude API", "").replace("Claude", "").replace("US$", "");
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
            Item { question: question(i), points: Some(points[i]), gist: "先說明庫存為什麼對不起來，再說怎麼請各班一起找出原因，最後改了交班的做法。".into(), marks: ASPECTS.iter().map(|a| (3, Some(note(a)))).collect() }
        } else {
            Item { question: question(i), ..Item::default() }
        });
        let total = (answered > 0).then(|| points[..answered.max(1)].iter().sum::<u32>() / answered.max(1) as u32);
        let next = if answered > 0 { vec!["每一題都先用一句話講出結論，再說明情況、做法和結果，最後補上一個可以比較的數字。".to_string(); 3] } else { vec![] };
        Score { items: items.collect(), total, next, dropped: 2, cut: true }
    }

    fn view(width: f32, state: &Now) -> String {
        let seen = Window::new(width, 9000.0).settled(|ui| body(ui, "score", |ui| assert!(!show(ui, state, Some(0.03)))));
        neat(&seen, width);
        all(&seen)
    }

    #[test]
    fn while_it_scores_it_says_so() {
        for width in [360.0, 460.0] {
            let text = view(width, &Now::Working);
            assert!(text.contains("評分\n") && text.contains("正在評分…"), "{text}");
            assert!(!text.contains("滿分") && !text.contains("花費") && !text.contains("重試") && !text.contains("再試一次"), "{text}");
            assert_eq!(view(width, &Now::Idle), "", "and before that nothing");
        }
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
                assert_eq!(text.contains("回答的題數不多，分數僅供參考"), few, "{answered}: {text}");
                assert_eq!(text.matches("沒有回答，不計分").count(), 5 - answered);
                assert_eq!(text.contains("最好：") && text.contains("最弱："), answered > 1, "{text}");
                let seen = Window::new(width, 9000.0).settled(|ui| body(ui, "score", |ui| _ = show(ui, &state, Some(0.03))));
                let at = |what: &str| seen.iter().find(|(_, g, _)| g.text().contains(what)).unwrap_or_else(|| panic!("no {what}")).0;
                assert!((at("滿分 100").center().y - at(&count).center().y).abs() < 40.0, "right by it");
            }
            // No answer: no total, no zero.
            let text = view(width, &Now::Done(Score { dropped: 0, cut: false, ..score(0) }));
            assert!(text.contains("沒有聽到回答，無法評分。") && !text.contains("滿分") && !text.contains("0 分"), "{text}");
        }
    }

    /// The smallest window: with the wheel to the very end.
    #[test]
    fn it_scrolls_to_the_end_in_the_smallest_window() {
        for size in [(360.0, 420.0), (460.0, 420.0), (360.0, 680.0)] {
            let state = Now::Done(score(5));
            let mut w = Window::new(size.0, size.1);
            let mut add = |ui: &mut Ui| body(ui, "score", |ui| _ = show(ui, &state, Some(0.03)));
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
            }
            let mut w = Window::new(360.0, 420.0);
            let mut again = 0;
            let mut add = |ui: &mut Ui| body(ui, "score", |ui| again += show(ui, &state, Some(0.0)) as usize);
            let seen = w.settled(&mut add);
            let pos = seen.iter().find(|(_, g, _)| g.text() == t("Try Again")).unwrap().0.center();
            let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            for e in [egui::Event::PointerMoved(pos), button(true), button(false)] {
                w.frame(vec![e], &mut add);
            }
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
            let (on, off) = (seen(true), seen(false));
            let most = format!("最多花費 US${:.2}", score::ahead("門市營運主管") + 0.005);
            assert!(on.contains("結束後會自動評分") && on.contains(&most) && !on.contains("無法評分"), "{on}");
            assert!(off.contains("沒有開麥克風，結束後無法評分") && !off.contains("自動評分"), "{off}");
        }
        // Where the practice is started; the button is there either way.
        let mut st = State::new();
        st.for_test(vec![]);
        let page = all(&Window::new(360.0, 3000.0).settled(|ui| body(ui, "page", |ui| practicing(ui, &mut st))));
        assert!(page.contains("結束後會自動評分") || page.contains("結束後無法評分"), "{page}");
        assert!(page.contains(t("Practice")), "{page}");
    }

    /// The window itself, as it is shown: in a test there is no key, so that is
    /// what a score comes to.
    #[test]
    fn the_window_scores_a_practice_and_nothing_of_it_is_left_for_a_real_one() {
        const NO_KEY: &str = "沒有 Claude API 金鑰，沒有評分。";
        let words = |who, text: &str, start| Line { who, text: text.into(), start, end: start + 2.0 };
        let lines = || vec![words(Who::Them, "你怎麼排班？", 1.0), words(Who::Me, "我先看前四週的來客數再排人", 4.0)];
        let mut st = State::new();
        st.for_test(vec![]);
        st.prefs = Prefs::default();
        st.live = Some(Interview::practiced_for_test(vec!["你怎麼排班？".into()], vec![0.0], lines()));
        let mut w = Window::new(360.0, 420.0);
        fn page(w: &mut Window, st: &mut State, events: Vec<egui::Event>) -> Seen {
            let log = st.live.as_ref().unwrap().log().clone();
            w.frame(events, |ui| running(ui, st, &log))
        }
        let t0 = Instant::now();
        while !all(&page(&mut w, &mut st, vec![])).contains(NO_KEY) {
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
        assert!(text.contains("沒有聽到回答，無法評分。") && !text.contains(NO_KEY), "{text}");
        // A real one after it, with all consents and its text saved.
        st.again();
        let dir = std::env::temp_dir().join(format!("openiv-score-view-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let real = Interview::slow_for_test(dir.clone());
        while real.log().phase != Phase::Listening {
            assert!(t0.elapsed() < Duration::from_secs(40), "{:?}", real.log().phase);
            std::thread::sleep(Duration::from_millis(10));
        }
        (real.log().lines, real.log().cloud) = (lines(), true);
        real.stop();
        st.live = Some(real);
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
        let dir = std::env::temp_dir().join(format!("openiv-score-saved-{}", std::process::id()));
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
        assert!(new.contains("76 分（滿分 100）") && new.contains("答了 2／共 5 題") && new.contains("回答的題數不多，分數僅供參考") && new.contains("我先說結果"), "{new}");
        assert!(!new.contains("花費") && !new.contains(t("Try Again")), "{new}");
        assert!(old.contains("我先說結果") && !old.contains("評分") && !old.contains("滿分"), "{old}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_text_has_its_chinese() {
        for (en, zh) in TEXTS {
            assert_eq!(crate::i18n::translate(true, en), zh);
        }
    }
}
