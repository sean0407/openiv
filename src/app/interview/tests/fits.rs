//! The whole window at its smallest, page by page, in both languages, light and dark:
//! no text is cut off or lies on another, nothing runs out of its button, and all of it
//! can be scrolled to. With the longest texts that are likely.
//!
//! The pages that have such a check of their own are left to it: the notice's words
//! (`notice_view`), the list of facts (`facts_view`), a score (`score_view`), and the
//! choices of the six questions (`tests`).

use std::collections::{BTreeSet, HashMap};

use super::*;

/// The smallest window there is, and one as wide as it opens.
const SMALLEST: egui::Vec2 = vec2(360.0, 420.0);
const LOW: [egui::Vec2; 2] = [SMALLEST, vec2(460.0, 420.0)];
/// During an interview a window that isn't low looks different.
const ALL: [egui::Vec2; 4] = [SMALLEST, vec2(460.0, 420.0), vec2(360.0, 680.0), vec2(460.0, 680.0)];

const COMPANY: &str = "虛構國際精密倉儲物流自動化整合服務股份有限公司台灣分公司北區營運處資深門市營運主管";
const CORPORATION: &str = "The Fictional International Warehouse Automation and Integrated Logistics Services Corporation, Northern Operations Division";
/// Without a single place to break it.
const WORD: &str = "Rindfleischetikettierungsueberwachungsaufgabenuebertragungsgesetzentwurf";
const ADDRESS: &str = "https://jobs.example.com/careers/2026/warehouse-operations-manager/a-very-long-address-without-a-single-space?reference=0011223344556677";
const PATH: &str = "/Users/somebody/Library/Application Support/OpenWhy/interviews/1800000000-12345-1.json: No space left on device (os error 28)";
const QUESTION: &str = "如果倉庫的庫存和系統上的數字一直對不起來，而且每個人的說法都不一樣，你會怎麼找出原因，並且讓它以後不要再發生？";
const ANSWER: &str = "我把一年一次的大盤點改成每週盤一區、每區固定兩個人，帳料不符從 4% 降到 1.2%，之後三季都沒有再超過 1.5%。";

/// How a fault begins that is a text with "…" for its end.
const CUT: &str = "cut short: ";

/// What was seen of a page while it was scrolled through.
#[derive(Default)]
struct Found {
    /// Each line of each text, and whether it was once there as a whole.
    lines: HashMap<(String, usize), bool>,
    /// Each thing to click on: what it says, where it was, and whether it was once
    /// there as a whole.
    controls: HashMap<egui::Id, (String, egui::Rect, bool)>,
    faults: BTreeSet<String>,
}

fn short(text: &str) -> String {
    let first: String = text.chars().take(60).collect();
    if first.len() < text.len() { first + "[…]" } else { first }
}

impl Found {
    /// `fields`: what is in a field of one line, which scrolls by itself.
    fn look(&mut self, ctx: &egui::Context, size: egui::Vec2, seen: &[OnScreen], fields: &[&str]) {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        let shows = |s: &OnScreen| s.rect.intersect(s.clip).intersect(screen);
        let mut fault = |what: String| _ = self.faults.insert(what);
        for (i, s) in seen.iter().enumerate() {
            let text = s.text.text();
            if s.text.elided {
                fault(format!("{CUT}{}", short(text)));
            }
            let at = s.rect.min - s.text.mesh_bounds.min;
            let room = s.clip.intersect(screen).expand(1.0);
            for (n, row) in s.text.rows.iter().enumerate() {
                let ink = row.visuals.mesh_bounds.translate(row.pos.to_vec2() + at);
                if !ink.is_positive() {
                    continue;
                }
                let field = fields.contains(&text);
                if !field && (ink.left() < room.left() || ink.right() > room.right()) {
                    fault(format!("beyond the side, {:.0} to {:.0} in {:.0} to {:.0}: {}", ink.left(), ink.right(), room.left(), room.right(), short(text)));
                }
                let whole = field || room.contains_rect(ink);
                *self.lines.entry((text.to_string(), n)).or_default() |= whole;
            }
            for o in &seen[i + 1..] {
                let both = shows(s).intersect(shows(o));
                if both.width() > 1.0 && both.height() > 3.0 {
                    fault(format!("one on the other, {:.0} by {:.0}: {} / {}", both.width(), both.height(), short(text), short(o.text.text())));
                }
            }
        }
        // What can be clicked on, from the back to the front.
        let mut all: Vec<(egui::Order, usize, egui::WidgetRect)> = ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(l, all)| all.iter().enumerate().map(|(n, w)| (l.order, n, *w)).collect::<Vec<_>>()).collect());
        // Neither the bars beside a text, nor what moves the window.
        all.retain(|(_, _, w)| w.enabled && w.sense.senses_click() && w.rect.width() > 14.0 && w.rect.height() > 0.0 && !(w.sense.senses_drag() && w.rect.top() <= 0.0 && w.rect.width() >= size.x));
        all.sort_by_key(|(order, n, _)| (*order, *n));
        for (i, (_, _, w)) in all.iter().enumerate() {
            let grip = w.rect.width() >= size.x - 1.0 && w.rect.height() < 20.0;
            let says: Vec<String> = seen.iter().filter(|s| shows(s).intersect(w.interact_rect).is_positive()).map(|s| short(s.text.text())).collect();
            let says = if says.is_empty() { "something without words".to_string() } else { says.join(" | ") };
            // A field is seen line by line, in what scrolls around it.
            let field = egui::text_edit::TextEditState::load(ctx, w.id).is_some() && w.interact_rect.height() > 20.0;
            let whole = field || w.interact_rect.expand(1.0).contains_rect(w.rect.intersect(egui::Rect::everything_above(w.rect.top() + 100.0))) && screen.expand(1.0).contains_rect(w.interact_rect);
            let c = self.controls.entry(w.id).or_insert((says.clone(), w.rect, false));
            if whole && !c.2 {
                *c = (says.clone(), w.rect, true);
            }
            if w.rect.left() < -1.0 || w.rect.right() > size.x + 1.0 {
                self.faults.insert(format!("beyond the side, {:.0} to {:.0}: the button {says}", w.rect.left(), w.rect.right()));
            }
            if grip {
                continue;
            }
            for at in [w.rect.center(), w.rect.left_center() + vec2(4.0, 0.0), w.rect.right_center() - vec2(4.0, 0.0)] {
                if let Some((.., o)) = all[i + 1..].iter().rfind(|(.., o)| whole && o.interact_rect.contains(at) && !w.rect.expand(1.0).contains_rect(o.rect)) {
                    self.faults.insert(format!("something at {:?} is over the button at {:?}: {says}", o.rect, w.rect));
                }
            }
            for s in seen {
                let both = shows(s).intersect(w.interact_rect);
                if both.width() > 1.0 && both.height() > 3.0 && !w.rect.expand(1.0).contains_rect(s.rect) && !fields.contains(&s.text.text()) {
                    self.faults.insert(format!("runs out of its button or into it, {:?} and {:?}: {}", s.rect, w.rect, short(s.text.text())));
                }
            }
        }
    }

    /// All that is wrong with it; `must` has to be there.
    fn over(self, must: &[&str]) -> BTreeSet<String> {
        let mut faults = self.faults;
        for ((text, n), _) in self.lines.iter().filter(|(_, whole)| !**whole) {
            faults.insert(format!("line {} can't be scrolled to: {}", n + 1, short(text)));
        }
        for (says, rect, _) in self.controls.values().filter(|c| !c.2) {
            faults.insert(format!("can't be scrolled to, at {rect:?}: the button {says}"));
        }
        for m in must {
            if !self.lines.keys().any(|(text, _)| text.contains(m)) {
                faults.insert(format!("isn't there: {}", short(m)));
            }
        }
        faults
    }
}

fn wheel(x: f32, y: f32, by: f32) -> Vec<Vec<egui::Event>> {
    let turn = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, by), phase: egui::TouchPhase::Move, modifiers: Default::default() };
    vec![vec![egui::Event::PointerMoved(egui::pos2(x, y)), turn], vec![], vec![egui::Event::PointerGone]]
}

fn none(faults: Vec<String>) {
    assert!(faults.is_empty(), "\n{}", faults.join("\n"));
}

/// Without the texts that end with "…": for a page that has a test of its own for them,
/// which says so in its name.
fn whole(faults: Vec<String>) -> Vec<String> {
    faults.into_iter().filter(|f| !f.contains(CUT)).collect()
}

/// How a page is looked at.
struct Page<'a> {
    name: &'a str,
    sizes: &'a [egui::Vec2],
    fields: &'a [&'a str],
    /// Has to show, whatever else does.
    must: &'a [&'a str],
}

impl Page<'_> {
    /// Everything that is wrong with the page, in every size, language and theme.
    fn faults(&self, st: &mut State) -> Vec<String> {
        self.faults_of(st, |ui, st| super::super::window(ui, st))
    }

    fn faults_of(&self, st: &mut State, mut draw: impl FnMut(&mut Ui, &mut State)) -> Vec<String> {
        let before = crate::i18n::CHINESE_HERE.get();
        let mut faults: std::collections::BTreeMap<String, BTreeSet<String>> = Default::default();
        for (size, english, dark) in self.sizes.iter().flat_map(|s| [(*s, false, false), (*s, false, true), (*s, true, false), (*s, true, true)]) {
            let ctx = window(dark);
            crate::i18n::CHINESE_HERE.set(!english);
            let mut found = Found::default();
            let mut look = |events: Vec<Vec<egui::Event>>, found: &mut Found| {
                let seen = screen_in(&ctx, size, dark, events, |ui| draw(ui, st));
                found.look(&ctx, size, &seen, self.fields);
                seen.iter().map(|s| (s.text.text().to_string(), s.rect)).collect::<Vec<_>>()
            };
            let mut last = look(vec![], &mut found);
            // The same places in the dark: it is enough to scroll in the light.
            let turns: &[(f32, f32)] = if dark { &[] } else { &[(0.62, 40.0), (0.2, 24.0), (0.35, 24.0), (0.45, 24.0), (0.95, 8.0)] };
            // Each part that scrolls has one of these heights; a low one goes slowly.
            for &(y, by) in turns {
                for way in [-1.0, 1.0] {
                    let mut same = 0;
                    for _ in 0..600 {
                        let now = look(wheel(size.x / 2.0, size.y * y, by * way), &mut found);
                        same = if now == last { same + 1 } else { 0 };
                        last = now;
                        if same == 2 {
                            break;
                        }
                    }
                    if y == 0.62 && way < 0.0 && self.sizes.len() < ALL.len() {
                        break;
                    }
                }
                // A page without an interview is one part, and what is in it takes the
                // wheel when it gets there.
                if self.sizes.len() < ALL.len() {
                    break;
                }
            }
            // In a window without an end all of it shows at once: nothing may be left out.
            let endless = vec2(size.x, 20_000.0);
            let all = screen_in(&ctx, endless, dark, vec![], |ui| draw(ui, st));
            if dark {
                found.look(&ctx, endless, &all, self.fields);
            }
            for s in &all {
                // A low window says the kind of the question and its parts in one line,
                // without a heading.
                let text = s.text.text();
                let in_one = size.y < 540.0 && text == t("What they want to know");
                if !in_one && !found.lines.keys().any(|(all, _)| all.contains(text)) {
                    found.faults.insert(format!("never comes: {}", short(s.text.text())));
                }
            }
            if dark {
                (found.lines, found.controls) = Default::default();
            }
            let must = if dark { &[] } else { self.must };
            for f in found.over(must) {
                faults.entry(f).or_default().insert(format!("{}x{} {} {}", size.x, size.y, if english { "en" } else { "zh" }, if dark { "dark" } else { "light" }));
            }
        }
        crate::i18n::CHINESE_HERE.set(before);
        faults.into_iter().map(|(f, at)| format!("{}: {f}\n      in {}", self.name, at.into_iter().collect::<Vec<_>>().join(", "))).collect()
    }

    fn fits(&self, st: &mut State) {
        none(self.faults(st));
    }

    /// The texts of the page that end with "…", with all of it in sight.
    fn cut(&self, st: &mut State) -> Vec<String> {
        let size = |s: &egui::Vec2| vec2(s.x, 9_000.0 + s.y);
        let tall: Vec<_> = self.sizes.iter().map(size).collect();
        Page { sizes: &tall, ..*self }.faults(st).into_iter().filter(|f| f.contains(CUT)).collect()
    }
}

/// Somebody with long cards, who has agreed. Nothing of it is written.
fn person() -> State {
    crate::notice::for_tests::agreed();
    let mut st = State::new();
    st.for_test(vec![card(COMPANY), card(&format!("{WORD} {CORPORATION}"))]);
    (st.locked, st.unsaved, st.problem, st.job_unsaved) = (false, false, None, false);
    // With a key of their own, also in a build for the service: the pages with an account
    // ask for one.
    st.backend = None;
    (st.prefs, st.lang, st.past, st.voices, st.finding) = (Prefs::default(), Lang::Chinese, Default::default(), vec![], None);
    (st.book, st.vet, st.job, st.has_key) = (Some(Book::default()), Vet::default(), String::new(), false);
    st.cards_file = std::env::temp_dir().join(format!("openwhy-fits-{}-{}", std::process::id(), memory::fresh())).join("cards.json");
    st
}

fn card(title: &str) -> Card {
    Card {
        title: title.into(),
        keywords: format!("庫存、盤點、{WORD}"),
        points: format!("{ANSWER}\n{CORPORATION}"),
        missing: vec![format!("這件事花了多久？{CORPORATION}"), WORD.into()],
        from: format!("Claude Code · {WORD}.md"),
    }
}

/// What the cards have in fields of one line.
fn in_fields() -> Vec<String> {
    let cards = person().cards;
    cards.iter().flat_map(|c| [c.title.clone(), c.keywords.clone()]).collect()
}

fn of(all: &[String]) -> Vec<&str> {
    all.iter().map(String::as_str).collect()
}

fn voice(name: &str, quality: u8) -> Voice {
    serde_json::from_value(serde_json::json!({"id": name, "name": name, "lang": "zh-TW", "quality": quality})).unwrap()
}

/// The checks themselves: each kind of fault is found, and a page without one has none.
#[test]
fn a_page_that_doesnt_fit_is_noticed() {
    let page = Page { name: "made up", sizes: &LOW, fields: &[], must: &[] };
    let faults = |draw: fn(&mut Ui)| page.faults_of(&mut person(), |ui, _| body(ui, "made up", |ui| (ui.add_space(20.0), draw(ui)).1)).join("\n");
    let long = |ui: &mut Ui| (0..30).for_each(|n| _ = ui.button(format!("Button {n}")));
    assert_eq!(faults(long), "");
    let is = |draw: fn(&mut Ui), what: &str| assert!(faults(draw).contains(what), "{what}: {}", faults(draw));
    is(|ui| _ = ui.add(Label::new(CORPORATION).truncate()), "cut short");
    is(|ui| _ = ui.add(Label::new(CORPORATION).extend()), "beyond the side");
    is(|ui| _ = ui.add(Button::new(CORPORATION).wrap_mode(egui::TextWrapMode::Extend)), "the button");
    is(|ui| [0.0, 6.0].iter().for_each(|y| _ = ui.put(egui::Rect::from_min_size(egui::pos2(20.0, 20.0 + y), vec2(80.0, 20.0)), Label::new("Words"))), "one on the other");
    is(|ui| [0.0, 12.0].iter().for_each(|x| _ = ui.put(egui::Rect::from_min_size(egui::pos2(20.0 + x, 20.0), vec2(80.0, 20.0)), Button::new("Words"))), "is over the button");
    is(|ui| {
        ui.set_max_height(60.0);
        ui.set_clip_rect(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 60.0)));
        (0..5).for_each(|n| _ = ui.button(format!("Button {n}")));
    }, "can't be scrolled to");
}

/// The page before an interview, with all that it may have to say.
#[test]
fn the_page_before_an_interview_fits() {
    let mut st = person();
    let old = Past { at: 1_700_000_000, secs: 3600, title: COMPANY.into(), ..Past::default() };
    st.past = (vec![("a".into(), old)], 2);
    st.job = format!("{COMPANY}\n{ADDRESS}\n{CORPORATION}\n密碼：Zx81kQ1p");
    st.page.problem = Some("The page couldn't be read. Copy the job's text and paste it here instead.".into());
    st.consent = Consent { told: true, transcript: true, suggestions: false, cloud: true, screen: true, keep: true };
    st.prefs.mic = true;
    st.problem = Some(PATH.into());
    st.key_problem = Some(PATH.into());
    st.key_again = AGAIN_HERE.map(|t| Some(t.into()));
    st.vet.findings = vec![finding(true, false)];
    let fields = in_fields();
    Page { name: "before", sizes: &LOW, fields: &of(&fields), must: &["US$", ANSWER] }.fits(&mut st);
}

/// As long as those of `moving::key_words`, in English and in Chinese.
const AGAIN_HERE: [&str; 2] = ["The key saved in version 9 doesn't come along. Please save it here again.", "存在前一版的金鑰不會帶過來，請在這裡再存一次。"];

fn finding(first: bool, two: bool) -> Finding {
    Finding {
        first,
        kind: "不一致".into(),
        quote: format!("{ANSWER}{WORD}"),
        other: if two { CORPORATION.into() } else { String::new() },
        at: Some(COMPANY.into()),
        other_at: two.then(|| format!("{WORD} {CORPORATION}")),
        why: format!("{QUESTION}{WORD}"),
        ask: format!("{QUESTION}{CORPORATION}"),
        done: Done::Open,
    }
}

/// What Claude reads on the screen is asked for too, once all of it is agreed to.
#[test]
fn the_page_before_an_interview_with_everything_agreed_fits() {
    let mut st = all_agreed();
    let fields = in_fields();
    none(whole(Page { name: "all agreed", sizes: &LOW, fields: &of(&fields), must: &[] }.faults(&mut st)));
}

/// The voices of a practice by their names, and that for none of them.
#[test]
fn the_name_of_a_voice_isnt_cut_short() {
    let mut faults = vec![];
    for (name, quality) in [("Meijia", 3), ("Siri Voice 2 (Traditional Chinese)", 2)] {
        for chosen in [false, true] {
            let mut st = all_agreed();
            st.voices = vec![voice(name, quality)];
            if chosen {
                *st.prefs.say.picked(st.lang) = Some(name.to_string());
            }
            faults.extend(Page { name, sizes: &LOW, fields: &[], must: &[] }.cut(&mut st));
        }
    }
    none(faults);
}

fn all_agreed() -> State {
    let mut st = person();
    st.consent = Consent { told: true, transcript: true, suggestions: true, cloud: true, screen: true, keep: true };
    st.way = Some(Way::Display(7));
    st.has_key = true;
    st.removing_key = true;
    st.voices = vec![voice("Meijia", 3)];
    st.book = None;
    st.page.reading = Some((ADDRESS.into(), channel().1));
    st
}

/// The account in place of the key: every state of it, and what is said then.
#[test]
fn the_account_fits_the_smallest_window() {
    let mut faults = vec![];
    for how in ["out", "waiting", "long", "none", "limit", "offline", "delete", "running", "unsure", "late", "untold"] {
        let mut st = person();
        st.cards.clear();
        st.backend = Some(Backend::nowhere());
        st.account.for_test(how);
        // Only the account: the rest of the page is the same as without one.
        let typed = "me@example.com";
        faults.extend(Page { name: how, sizes: &LOW, fields: &[typed], must: &[] }.faults_of(&mut st, |ui, st| body(ui, "claude", |ui| claude(ui, st))));
    }
    none(faults);
}

/// The same page as a whole, for somebody who is signed in and in the middle of deleting.
#[test]
fn the_page_with_an_account_fits() {
    let mut st = person();
    st.backend = Some(Backend::nowhere());
    st.account.for_test("long");
    st.account.shown.deleting = Some(String::new());
    let fields = in_fields();
    Page { name: "account", sizes: &LOW, fields: &of(&fields), must: &["somebody-with-a-rather-long-name@a-department.example.com"] }.fits(&mut st);
}

fn review() -> Review {
    let item = review::Item { question: format!("{QUESTION}{CORPORATION}"), good: vec![ANSWER.into(), WORD.into()], better: vec![format!("{QUESTION}{ANSWER}")], missed: vec![(ANSWER.into(), format!("{COMPANY} {WORD}"))] };
    Review { items: vec![item; 2], next: vec![QUESTION.into(), CORPORATION.into(), WORD.into()], dropped: 12, cut: true, private: 3 }
}

fn lines() -> Vec<Line> {
    [(Who::Them, QUESTION), (Who::Me, ANSWER), (Who::Them, CORPORATION), (Who::Me, WORD), (Who::Them, ADDRESS)].into_iter().enumerate().map(|(n, (who, text))| Line { who, text: text.into(), start: n as f64 * 9.0, end: n as f64 * 9.0 + 8.0 }).collect()
}

fn pasts() -> Vec<(std::path::PathBuf, Past)> {
    let one = |at, title: &str, practice| (std::path::PathBuf::from("none"), Past { at, secs: 7384, title: title.into(), practice, lines: lines(), review: Some(review()), score: None });
    vec![one(1_700_000_000, COMPANY, false), one(1_800_000_000, &format!("{WORD} {CORPORATION}"), true), one(1_800_000_000, "", true)]
}

/// The saved interviews, and one of them: with what the first click on Delete says.
#[test]
fn the_saved_interviews_fit() {
    let mut faults = vec![];
    for (name, looking, past) in [("saved", None, pasts()), ("saved, none", None, vec![]), ("one saved", Some(1), pasts())] {
        let mut st = person();
        (st.past, st.looking) = ((past, 3), Some(looking));
        (st.deleting, st.past_problem) = (true, Some(PATH.into()));
        faults.extend(Page { name, sizes: &LOW, fields: &[], must: &[PATH] }.faults(&mut st));
    }
    none(faults);
}

/// The text of a resume or a job, on its way in.
#[test]
fn the_import_page_fits() {
    let mut faults = vec![];
    for (name, to) in [("resume", Into::Cards), ("job", Into::Job)] {
        for backend in [false, true] {
            let mut st = person();
            st.backend = backend.then(Backend::nowhere);
            st.account.for_test("out");
            let text = [QUESTION, ANSWER, CORPORATION, WORD, ADDRESS].join("\n");
            st.import = Some(Importing { address: ADDRESS.into(), text, masked: Some(12), cut: true, problem: Some(PATH.into()), ..Importing::new(to) });
            faults.extend(Page { name, sizes: &LOW, fields: &[ADDRESS], must: &[PATH] }.faults(&mut st));
        }
    }
    none(faults);
}

/// An AI's memory with all there is to say about it. `then`: what else is so.
fn memory_page(then: impl FnOnce(&mut Importing)) -> State {
    let mut st = person();
    let mut m = Memory::new(vec![]);
    (m.show, m.copied, m.more, m.reveal, m.cut, m.lost) = (true, true, true, true, true, [3, 12]);
    let n = m.change();
    n.pasted.text = format!("{QUESTION}\n密碼：Zx81kQ1p\n{CORPORATION}\n金鑰 ghp_a1B2c3D4e5F6g7H8a1B2\n{WORD}");
    let mut i = Importing { memory: Some(m), problem: Some("Stopped. Nothing was sent.".into()), ..Importing::new(Into::Cards) };
    i.settle();
    then(&mut i);
    st.import = Some(i);
    st
}

/// What an AI remembers: pasted, and looked through.
#[test]
fn a_pasted_memory_fits() {
    let mut st = memory_page(|i| {
        i.memory.as_mut().unwrap().change().clean();
    });
    Page { name: "pasted", sizes: &LOW, fields: &[], must: &["Zx81kQ1p"] }.fits(&mut st);
    // While it is looked through.
    let (tx, done) = channel();
    let mut st = memory_page(|i| {
        let m = i.memory.as_mut().unwrap();
        m.scan = Some(Scan { version: m.version, read: None, done, _halt: Halt::default() });
    });
    Page { name: "looked through", sizes: &LOW, fields: &[], must: &[] }.fits(&mut st);
    drop(tx);
}

/// The files to pick from, and what was read of two.
#[test]
fn the_files_of_a_memory_fit() {
    let (home, mut st) = files("fits");
    let faults = files_page().faults(&mut st);
    std::fs::remove_dir_all(home).unwrap();
    none(whole(faults));
}

/// Their names, whose they are and of when.
#[test]
fn the_names_of_a_memorys_files_arent_cut_short() {
    let (home, mut st) = files("cut");
    let faults = files_page().cut(&mut st);
    std::fs::remove_dir_all(home).unwrap();
    none(faults);
}

fn files_page() -> Page<'static> {
    Page { name: "files", sizes: &LOW, fields: &[], must: &[] }
}

fn files(name: &str) -> (std::path::PathBuf, State) {
    let (home, files) = memories(&format!("files-{name}"), 9);
    let mut st = person();
    let mut i = Importing { memory: Some(Memory::new(files.clone())), ..Importing::new(Into::Cards) };
    i.take_notes(memory::read_in(&home.canonicalize().unwrap(), &files[..2], import::ROOM));
    i.settle();
    let m = i.memory.as_mut().unwrap();
    m.picked = (0..4).collect();
    m.change().failed = vec![format!("{WORD}.md"), CORPORATION.into()];
    m.change().left = vec![format!("{WORD}.md"), COMPANY.into()];
    i.settle();
    st.import = Some(i);
    (home, st)
}

/// The last page before it goes.
#[test]
fn the_page_with_all_that_goes_fits() {
    // By itself: not only while another test's person has.
    crate::notice::for_tests::agreed();
    let mut st = last_page(&[QUESTION, ANSWER, CORPORATION, WORD, ADDRESS].join("\n"));
    st.import.as_mut().unwrap().problem = Some("Stopped. Nothing was sent.".into());
    Page { name: "goes", sizes: &LOW, fields: &[], must: &[WORD, ADDRESS] }.fits(&mut st);
}

/// Drafts: to decide, decided, and why there are no more.
#[test]
fn the_drafts_fit() {
    none(whole(drafts(|p, st| p.faults(st))));
}

/// What was added and what was left out, by its title.
#[test]
fn the_titles_of_decided_drafts_arent_cut_short() {
    none(drafts(|p, st| p.cut(st)));
}

fn drafts(look: impl Fn(&Page, &mut State) -> Vec<String>) -> Vec<String> {
    let mut faults = vec![];
    let draft = |title: &str| import::Draft { card: Card { from: String::new(), ..card(title) }, quotes: vec![format!("{ANSWER}{WORD}"), CORPORATION.into()] };
    for (name, state) in [("drafts, working", import::State::Working), ("drafts, cut", import::State::Done(false)), ("drafts, failed", import::State::Failed("The service can't be reached. Check the network and try again.".into()))] {
        for all in [false, true] {
            let mut st = person();
            st.cards.clear();
            let mut i = Importing { memory: Some(Memory { parts: vec![(format!("Claude Code · {WORD}.md"), ANSWER.into())], ..Memory::new(vec![]) }), ..Importing::new(Into::Cards) };
            i.drafts = Some(Organizer::with_found(import::Found { drafts: vec![draft(COMPANY), draft(&format!("{WORD} {CORPORATION}")), draft("")], dropped: 12, state: state.clone() }));
            i.done = if all { (0..3).map(|n| (n, n != 1)).collect() } else { HashMap::new() };
            st.import = Some(i);
            faults.extend(look(&Page { name, sizes: &LOW, fields: &[], must: &[] }, &mut st));
        }
    }
    faults
}

/// The check of the cards: what to settle, what the job asks for, and what is settled.
#[test]
fn the_check_of_the_material_fits() {
    none(whole(check().faults(&mut checked())));
}

/// What was said to a finding, with the words it is about.
#[test]
fn what_is_settled_isnt_cut_short() {
    none(check().cut(&mut checked()));
}

fn check() -> Page<'static> {
    Page { name: "check", sizes: &LOW, fields: &[], must: &[PATH] }
}

fn checked() -> State {
    let mut st = person();
    let settled = |done| Finding { done, ..finding(false, false) };
    let need = |shown| vet::Need { need: format!("{CORPORATION} {WORD}"), have: ANSWER.into(), shown };
    st.vet = Vet { findings: vec![finding(true, false), finding(true, true), finding(false, false), settled(Done::Added), settled(Done::Skipped)], needs: vec![need(true), need(false)], dropped: 12, at: 1_800_000_000, ..Vet::default() };
    st.cards.push(Card { title: String::new(), points: "很多".into(), ..Card::default() });
    st.problem = Some(PATH.into());
    let mut c = Checking::new(&format!("{ANSWER}\n{CORPORATION}\n{WORD}"));
    (c.show, c.deleting, c.problem) = (true, true, Some("Claude didn't answer: The service can't be reached. Check the network and try again.".into()));
    st.checking = Some(c);
    st
}

/// A log like this one but for these fields: some are nobody else's.
macro_rules! log {
    ($like:expr; $($field:ident: $value:expr),*) => {{
        let mut l: Log = $like;
        $(l.$field = $value;)*
        l
    }};
}

/// One that is on, or over, and shows this.
fn with(st: &mut State, log: Log) {
    let live = Interview::practiced_for_test(vec!["你怎麼排班？".into()], vec![0.0], vec![]);
    *live.log() = log;
    st.live = Some(live);
}

/// It began, and its clock stands still: "0:00".
fn soon() -> Option<Instant> {
    Instant::now().checked_add(Duration::from_secs(3600))
}

/// Claude's answer with all that can be about it.
fn answered() -> Shown {
    let mut c = mixed(4);
    let a = c.answer.as_mut().unwrap();
    (a.question, a.parts) = ("你怎麼處理庫存誤差？".into(), "能不能找到原因".into());
    a.points[1].text = format!("{ANSWER}{WORD}");
    a.points[2].screen = true;
    a.points[3].made = true;
    a.quotes[0].text = format!("{ON_CARD}\n{CORPORATION}\n{WORD}");
    (a.gap, a.dropped, a.opening) = (format!("{COMPANY} {WORD}"), 3, true);
    (c.warn, c.private, c.cost, c.month) = (true, true, 1.234, 199.99);
    c
}

/// While it listens. The last words are always there, whatever else is.
#[test]
fn an_interview_under_way_fits() {
    let mut faults = vec![];
    let mut st = person();
    st.consent = Consent { told: true, transcript: true, suggestions: true, cloud: true, screen: true, keep: true };
    let on = || log!(Log::default(); phase: Phase::Listening, since: soon(), lines: lines(), partial: CORPORATION.into(), coach: answered(), cloud: true);
    let shown = || Some(crate::interview::Shown { card: card(&format!("{COMPANY} {WORD}")), at: Duration::from_secs(9) });
    let stopped = |why: &str, offer| Shown { ai: Ai::Stopped(why.into()), free: true, offer, ..Shown::default() };
    use crate::interview::service::Trouble as Service;
    for (name, log) in [
        ("answer", on()),
        ("own card", log!(on(); coach: Shown::default(), shown: shown())),
        ("no connection", log!(on(); coach: Shown { ai: Ai::Failed(Service::NoConnection.text().into()), free: true, ..Shown::default() }, shown: shown())),
        ("signed out", log!(on(); coach: stopped(Service::SignedOut.text(), coach::Offer::No))),
        ("one more", log!(on(); coach: stopped(Service::Conflict.text(), coach::Offer::Open))),
        ("one more, waiting", log!(on(); coach: stopped(Service::Conflict.text(), coach::Offer::Taken))),
        ("limit", log!(on(); coach: Shown { ai: Ai::Limit, ..Shown::default() })),
        ("starting", Log::default()),
        ("stopping", log!(on(); phase: Phase::Stopping)),
        ("quiet", log!(Log::default(); phase: Phase::Listening, since: Instant::now().checked_sub(QUIET * 2))),
    ] {
        with(&mut st, log);
        faults.extend(Page { name, sizes: &ALL, fields: &[], must: &[] }.faults(&mut st));
    }
    none(faults);
}

/// What the toolbar says beside "End" and "New Interview" leaves them their place.
#[test]
fn the_toolbar_has_room_for_what_it_says_and_its_button() {
    let mut faults = vec![];
    let mut st = person();
    for (name, phase) in [("downloading", Phase::Downloading), ("stopping", Phase::Stopping), ("ended", Phase::Ended(None)), ("stopped by a problem", Phase::Ended(Some(PATH.into())))] {
        with(&mut st, log!(Log::default(); phase: phase));
        // The page below has a test of its own.
        let toolbar = |f: &String| f.contains("button") || ["Downloading", "Stopp", "Ended", "End", "New Interview"].iter().any(|t| f.contains(t));
        faults.extend(Page { name, sizes: &ALL, fields: &[], must: &[] }.faults(&mut st).into_iter().filter(toolbar));
    }
    none(faults);
}

/// Both sides' words with their names, and why one of them isn't heard, or not in
/// another language.
#[test]
fn an_interview_with_the_microphone_fits() {
    none(both_sides(&HEARD, |p, st| p.faults(st)));
}

/// The words still have the room for a line of theirs, below one that says why.
#[test]
fn the_conversation_has_room_below_a_problem() {
    let mut faults = both_sides(&HEARD, room);
    assert!(faults.is_empty(), "without one: {faults:?}");
    faults = both_sides(&UNHEARD, room);
    none(faults);
}

/// Where the last words show less than one line.
fn room(page: &Page, st: &mut State) -> Vec<String> {
    let mut faults = vec![];
    for size in page.sizes {
        let seen = screen(*size, false, vec![], |ui| super::super::window(ui, st));
        let last = seen.iter().rfind(|s| s.text.text().ends_with(WORD)).expect("the last words");
        let (room, row) = (last.clip.height(), last.text.rows.last().unwrap().rect().height());
        if room < row {
            faults.push(format!("{}, {}x{}: {room:.1} for lines of {row:.1}", page.name, size.x, size.y));
        }
    }
    faults
}

/// The reasons are there in full, not only for who points at them.
#[test]
fn why_nothing_is_heard_isnt_cut_short() {
    none(both_sides(&UNHEARD, |p, st| p.cut(st)));
}

/// A name, why the language stays, and why the microphone isn't heard.
type Said = (&'static str, Option<&'static str>, Option<&'static str>);
const HEARD: [Said; 1] = [("microphone", None, None)];
const UNHEARD: [Said; 2] = [
    ("no microphone", None, Some("OpenWhy may not use the microphone. Allow it in System Settings > Privacy & Security > Microphone.")),
    ("other language", Some("Apple's speech recognition for this language isn't ready yet. Try again in a minute."), None),
];

fn both_sides(all: &[Said], look: impl Fn(&Page, &mut State) -> Vec<String>) -> Vec<String> {
    let mut faults = vec![];
    for &(name, lang, mine) in all {
        let mut st = person();
        with(&mut st, log!(Log::default(); phase: Phase::Listening, since: soon(), lines: lines(), lang_problem: lang.map(str::to_string)));
        {
            let mut log = st.live.as_ref().unwrap().log();
            (log.mine.on, log.mine.partial, log.mine.problem) = (true, WORD.into(), mine.map(str::to_string));
        }
        faults.extend(look(&Page { name, sizes: &ALL, fields: &[], must: &[] }, &mut st));
    }
    faults
}

/// The strip that reads the screen, above the answer.
#[test]
fn reading_the_screen_fits() {
    none(whole(reading(|p, st| p.faults(st))));
}

/// What is read, as it was chosen, or that nothing is.
#[test]
fn what_is_read_off_the_screen_isnt_cut_short() {
    none(reading(|p, st| p.cut(st)));
}

fn reading(look: impl Fn(&Page, &mut State) -> Vec<String>) -> Vec<String> {
    let mut faults = vec![];
    for (name, busy, auto, problem, empty) in [("screen", false, false, None, false), ("screen, watching", true, true, Some(PATH), false), ("screen, nothing", false, true, None, true)] {
        for free in [false, true] {
            let mut st = person();
            st.consent = Consent { told: true, transcript: true, suggestions: true, cloud: true, screen: true, keep: false };
            let way = Way::Display(7);
            st.way = auto.then(|| way.clone());
            let read = look::Shown { on: true, busy, auto: auto.then_some(way), problem: problem.map(str::to_string), empty, ..Default::default() };
            with(&mut st, log!(Log::default(); phase: Phase::Listening, since: soon(), lines: lines(), look: read, coach: Shown { free, ..answered() }));
            faults.extend(look(&Page { name, sizes: &ALL, fields: &[], must: &[] }, &mut st));
        }
    }
    faults
}

/// The question of a practice, with a voice that had to step in for another one.
#[test]
fn a_practice_under_way_fits() {
    let mut faults = vec![];
    for (name, at) in [("practice", 0), ("practice, last", 1)] {
        let mut st = person();
        let changed = Some(voice::Changed { from: Some(voice("A Very Long Name of a Voice", 3)), to: Some(voice("Meijia", 1)) });
        let practice = practice::Shown { questions: vec![format!("{QUESTION}{CORPORATION}"), WORD.repeat(4)], at, asked: vec![0.0; at + 1], changed, ..Default::default() };
        with(&mut st, log!(Log::default(); phase: Phase::Listening, since: soon(), lines: lines(), practice: Some(practice), coach: answered()));
        faults.extend(Page { name, sizes: &ALL, fields: &[], must: &[] }.faults(&mut st));
    }
    none(faults);
}

/// Once it is over: kept or not, what went wrong, and the offer of a review.
#[test]
fn an_interview_that_is_over_fits() {
    let mut faults = vec![];
    for (name, saved, not_saved) in [("over", Some("none".into()), None), ("over, not saved", None, Some(PATH.to_string()))] {
        for practiced in [false, true] {
            let mut st = person();
            st.consent = Consent { told: true, transcript: true, suggestions: true, cloud: true, screen: true, keep: true };
            (st.deleting, st.past_problem) = (true, Some(PATH.into()));
            let practice = practiced.then(|| practice::Shown { questions: vec![QUESTION.into()], asked: vec![0.0], ..Default::default() });
            with(&mut st, log!(Log::default(); phase: Phase::Ended(Some(PATH.into())), at: 1_800_000_000, lines: lines(), cloud: true, saved: saved.clone(), not_saved: not_saved.clone(), practice: practice, coach: answered()));
            faults.extend(Page { name, sizes: &ALL, fields: &[], must: &[] }.faults(&mut st));
        }
    }
    // The toolbar has a test of its own.
    faults.retain(|f| !f.contains("Stopped by a problem"));
    none(faults);
}

/// Marking a part of the screen: the picture, before it is there, and without it.
#[test]
fn marking_a_part_of_the_screen_fits() {
    let mut faults = vec![];
    for (name, problem) in [("marking", None), ("marking, failed", Some(PATH.to_string()))] {
        let mut st = person();
        let way = Way::Display(7);
        let read = look::Shown { on: true, auto: Some(way), ..Default::default() };
        with(&mut st, log!(Log::default(); phase: Phase::Listening, look: read));
        st.marking = Some(Marking { display: 7, reading: None, picture: None, problem, area: Some([egui::pos2(0.1, 0.1), egui::pos2(0.9, 0.9)]) });
        faults.extend(Page { name, sizes: &LOW, fields: &[], must: &[] }.faults(&mut st));
    }
    none(faults);
}

/// The score of a practice and its review, as the whole window shows them later.
#[test]
fn a_saved_practice_with_a_score_fits() {
    let note = |n: u8| (n, Some(score::Note { text: format!("{QUESTION}{WORD}"), quote: ANSWER.into() }));
    let item = |n: usize| score::Item { question: format!("{n}. {QUESTION}{CORPORATION}"), points: Some(80), gist: ANSWER.into(), marks: (1..=5).map(note).collect(), part: true, ..Default::default() };
    let none_said = score::Item { question: WORD.repeat(2), ..Default::default() };
    let score = score::Score { items: vec![item(1), none_said, item(3)], total: Some(80), next: vec![QUESTION.into(), CORPORATION.into(), WORD.into()], dropped: 12, cut: true };
    let mut st = person();
    let mut all = pasts();
    all[1].1.score = Some(score);
    (st.past, st.looking) = ((all, 0), Some(Some(1)));
    Page { name: "score", sizes: &LOW, fields: &[], must: &[QUESTION] }.fits(&mut st);
}

/// What was remembered of the interviews: the row for it, and the list.
#[test]
fn the_facts_fit_as_the_window_shows_them() {
    use crate::interview::facts::tests::{Home, fact};
    let home = Home::new();
    let one = |n, text: &str| crate::interview::facts::Fact { said: format!("{ANSWER}{WORD}"), ..fact(n, text) };
    let all = [one(1, &format!("{ANSWER}{WORD}")), one(2, CORPORATION), one(3, COMPANY)];
    home.put(serde_json::json!({"version": 1, "facts": all}).to_string());
    for open in [false, true] {
        let mut st = person();
        st.facts = facts_view::Desk::new(home.store());
        st.facts.refresh();
        st.facts.open = open;
        let fields = in_fields();
        Page { name: "facts", sizes: &LOW, fields: &of(&fields), must: if open { &[CORPORATION, COMPANY] } else { &[] } }.fits(&mut st);
    }
}

/// The strip for who hasn't agreed to the notice takes its room from any page.
#[test]
fn the_pages_fit_below_the_strip_about_the_notice() {
    let _alone = crate::notice::for_tests::alone();
    let mut st = person();
    st.cards.clear();
    st.notice = None;
    let there: Vec<String> = screen(SMALLEST, false, vec![], |ui| super::super::window(ui, &mut st)).iter().map(|s| s.text.text().to_string()).collect();
    assert!(there.iter().any(|t| t == "閱讀並同意…"), "no strip: {there:?}");
    none(Page { name: "strip", sizes: &LOW, fields: &[], must: &[] }.faults(&mut st));
}

/// Who agreed on this Mac before there was an account.
#[test]
fn the_warning_that_something_was_left_behind_fits() {
    none(Page { name: "left behind", sizes: &LOW, fields: &[], must: &[] }.faults_of(&mut person(), |ui, _| body(ui, "claude", |ui| warning(ui, t(notice::LEFT_BEHIND)))));
}

/// The menus: opened, they stay in the window, and what they offer is there in full.
#[test]
fn an_open_menu_stays_in_the_window() {
    let before = crate::i18n::CHINESE_HERE.get();
    let mut faults = BTreeSet::new();
    for (size, english) in LOW.iter().flat_map(|s| [(*s, false), (*s, true)]) {
        crate::i18n::CHINESE_HERE.set(!english);
        let mut st = person();
        st.voices = vec![voice("Meijia", 3), voice("Siri Voice 2 (Traditional Chinese)", 2)];
        let menus: [(&str, &mut dyn FnMut(&mut Ui)); 1] = [("voices", &mut |ui| body(ui, "voices", |ui| voicing(ui, &mut st)))];
        for (name, draw) in menus {
            let ctx = window(false);
            screen_in(&ctx, size, false, vec![], &mut *draw);
            // The box is the widest thing that can be clicked on.
            let at = ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, all)| all.iter().filter(|w| w.sense.senses_click() && w.rect.height() < 40.0).map(|w| w.rect).collect::<Vec<_>>()).max_by(|a, b| a.width().total_cmp(&b.width()))).unwrap().center();
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let shut = screen_in(&ctx, size, false, vec![], &mut *draw).len();
            let open = screen_in(&ctx, size, false, vec![vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![], vec![]], &mut *draw);
            assert!(open.len() > shut, "{name}: it doesn't open");
            for s in &open[shut..] {
                if s.text.elided || !egui::Rect::from_min_size(egui::Pos2::ZERO, size).contains_rect(s.rect) {
                    faults.insert(format!("{name}, {} wide: {} at {:?}", size.x, s.text.text(), s.rect));
                }
            }
        }
    }
    crate::i18n::CHINESE_HERE.set(before);
    none(faults.into_iter().collect());
}

/// What the low panel says, in English and in Chinese: the microphone, the language, and
/// the two sides of the button beside them.
const NO_EAR: [&str; 2] = ["Your microphone isn't heard", "聽不到你的麥克風"];
const NO_LANGUAGE: [&str; 2] = ["The language didn't change", "語言沒有切換"];
const WHY: [&str; 2] = ["Why?", "原因"];
const HIDE: [&str; 2] = ["Hide", "收起"];

/// An interview with the conversation below, and what is wrong with it.
struct Talk {
    ctx: egui::Context,
    size: egui::Vec2,
    zh: usize,
    st: State,
    seen: Vec<OnScreen>,
}

/// Why something isn't so, as the App has it.
fn reasons() -> [&'static str; 2] {
    [UNHEARD[0].2.unwrap(), UNHEARD[1].1.unwrap()]
}

/// The microphone isn't heard, and the language didn't change.
const BOTH: [bool; 2] = [true, true];
const PROBLEMS: [[bool; 2]; 3] = [[true, false], [false, true], BOTH];

impl Talk {
    fn new(size: egui::Vec2, zh: usize, problems: [bool; 2]) -> Talk {
        let (ctx, mut st) = (window(false), person());
        crate::i18n::CHINESE_HERE.set(zh == 1);
        st.consent = Consent { told: true, transcript: true, suggestions: true, cloud: true, screen: true, keep: true };
        with(&mut st, log!(Log::default(); phase: Phase::Listening, since: soon(), lines: lines(), cloud: true));
        let mut talk = Talk { ctx, size, zh, st, seen: vec![] };
        talk.change(|l| (l.mine.on, l.mine.partial) = (true, WORD.into()));
        talk.wrong(problems);
        talk
    }

    fn change(&mut self, by: impl FnOnce(&mut Log)) {
        by(&mut self.st.live.as_ref().unwrap().log());
        self.look(vec![vec![], vec![]]);
    }

    fn wrong(&mut self, [mic, lang]: [bool; 2]) {
        let [no_mic, no_lang] = reasons();
        self.change(|l| (l.mine.problem, l.lang_problem) = (mic.then(|| no_mic.into()), lang.then(|| no_lang.into())));
    }

    fn look(&mut self, events: Vec<Vec<egui::Event>>) {
        self.seen = screen_in(&self.ctx, self.size, false, events, |ui| super::super::window(ui, &mut self.st));
    }

    /// Where the conversation begins: the line that can be dragged is there.
    fn top(&self) -> f32 {
        let wide = |w: &&egui::WidgetRect| w.sense.senses_drag() && w.rect.height() == 14.0 && w.rect.width() >= self.size.x - 1.0;
        self.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, all)| all.iter()).find(wide).map(|w| w.rect.top() + 5.0)).expect("the divider")
    }

    /// The height of the conversation, as if dragged there.
    fn high(&mut self, height: f32) {
        self.st.prefs.talk = Some(0.5);
        self.look(vec![vec![], vec![]]);
        let tall = (self.size.y - self.top()) * 2.0;
        self.st.prefs.talk = Some(height / tall);
        self.look(vec![vec![], vec![]]);
        assert!((self.size.y - self.top() - height).abs() < 0.1, "{} high instead of {height}", self.size.y - self.top());
    }

    /// The rows of a text that are there as a whole, of how many.
    fn rows(&self, s: &OnScreen) -> Vec<bool> {
        let room = s.clip.intersect(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)).expand(0.5);
        let at = s.rect.min - s.text.mesh_bounds.min;
        s.text.rows.iter().map(|r| r.visuals.mesh_bounds.translate(r.pos.to_vec2() + at)).filter(|ink| ink.is_positive()).map(|ink| room.contains_rect(ink)).collect()
    }

    /// Where it says just this, whole.
    fn says(&self, what: &str) -> Option<egui::Rect> {
        self.seen.iter().find(|s| s.text.text() == what && !s.text.elided && self.rows(s).iter().all(|r| *r)).map(|s| s.rect)
    }

    /// Something of a text with this is in sight.
    fn shows(&self, what: &str) -> bool {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, self.size);
        self.seen.iter().any(|s| s.text.text().contains(what) && s.rect.intersect(s.clip).intersect(screen).is_positive())
    }

    /// The last line of the last words is there as a whole.
    fn last_words(&self) -> bool {
        self.seen.iter().any(|s| s.text.text().ends_with(WORD) && self.rows(s).last() == Some(&true))
    }

    /// Whether what says this can be clicked on, all of it; then it is.
    fn click(&mut self, what: &str) -> bool {
        let Some(at) = self.says(what).map(|r| r.center()) else { return false };
        let hit = |w: &egui::WidgetRect| w.enabled && w.sense.senses_click() && w.interact_rect.contains(at) && w.interact_rect.expand(0.5).contains_rect(w.rect);
        if !self.ctx.viewport(|v| v.prev_pass.widgets.layers().any(|(_, all)| all.iter().any(hit))) {
            return false;
        }
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.look(vec![vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![egui::Event::PointerGone], vec![]]);
        true
    }

    /// Everything wrong with the panel while each part of it is scrolled to its ends;
    /// all of `must` can be read.
    fn read(&mut self, must: &[&str]) -> BTreeSet<String> {
        let mut found = Found::default();
        found.look(&self.ctx, self.size, &self.seen, &[]);
        let mut y = self.top() + 14.0;
        while y < self.size.y - 4.0 {
            for by in [6.0, -6.0] {
                let mut same = 0;
                for _ in 0..200 {
                    let before: Vec<_> = self.seen.iter().map(|s| s.rect).collect();
                    self.look(wheel(60.0, y, by));
                    found.look(&self.ctx, self.size, &self.seen, &[]);
                    same = if self.seen.iter().map(|s| s.rect).eq(before) { same + 1 } else { 0 };
                    if same == 2 {
                        break;
                    }
                }
            }
            y += 12.0;
        }
        found.over(must)
    }

    fn name(&self) -> String {
        let l = self.st.live.as_ref().unwrap().log();
        let changes = if l.fetching { ", downloading" } else if l.want != l.lang { ", changing" } else { "" };
        format!("{}x{} {}, microphone {}, language {}{changes}", self.size.x, self.size.y, ["en", "zh"][self.zh], l.mine.problem.is_none(), l.lang_problem.is_none())
    }
}

/// Every window, language and set of problems; and the first of them while the language
/// changes or is on its way. (A change takes away what was wrong with the one before.)
fn talks(sizes: &[egui::Vec2], mut check: impl FnMut(&mut Talk) -> Vec<String>) {
    let before = crate::i18n::CHINESE_HERE.get();
    let mut faults = vec![];
    for (size, zh) in sizes.iter().flat_map(|s| [(*s, 0), (*s, 1)]) {
        for (problems, changes) in PROBLEMS.iter().map(|p| (*p, None)).chain([([true, false], Some(false)), ([true, false], Some(true))]) {
            let mut talk = Talk::new(size, zh, problems);
            if let Some(fetching) = changes {
                talk.change(|l| (l.want, l.fetching) = (if l.lang == Lang::Chinese { Lang::English } else { Lang::Chinese }, fetching));
            }
            let name = talk.name();
            faults.extend(check(&mut talk).into_iter().map(|f| format!("{name}: {f}")));
        }
    }
    crate::i18n::CHINESE_HERE.set(before);
    none(faults);
}

/// What is wrong now: the short lines for it, and why, the microphone first.
fn wrong_now(talk: &Talk) -> Vec<(&'static str, String)> {
    let l = talk.st.live.as_ref().unwrap().log();
    let why = [&l.mine.problem, &l.lang_problem];
    [NO_EAR, NO_LANGUAGE].iter().zip(why).filter_map(|(s, w)| Some((s[talk.zh], t(w.as_ref()?).to_string()))).collect()
}

/// While the language changes something says so, in whatever words.
fn tells_the_change(talk: &Talk) -> Vec<String> {
    let l = talk.st.live.as_ref().unwrap().log();
    let of = if l.want == l.lang { return vec![] } else if l.fetching { ["ownloading", "下載"] } else { ["hanging", "切換"] }[talk.zh];
    let there = talk.seen.iter().any(|s| s.text.text().contains(of) && s.text.text() != NO_LANGUAGE[talk.zh] && talk.says(s.text.text()).is_some());
    if there { vec![] } else { vec![format!("nothing says \"{of}\" as a whole")] }
}

/// In a low panel each problem has a short line, whole, without scrolling or pointing at
/// it: the microphone's first.
#[test]
fn a_low_panel_names_each_problem() {
    talks(&LOW, |talk| {
        let mut faults = tells_the_change(talk);
        let mut last = egui::Pos2::ZERO;
        for (line, _) in wrong_now(talk) {
            match talk.says(line) {
                None => faults.push(format!("\"{line}\" isn't there as a whole")),
                Some(r) if r.top() < last.y - 3.0 || r.top() < last.y + 3.0 && r.left() < last.x => faults.push(format!("\"{line}\" comes first")),
                Some(r) => last = r.min,
            }
        }
        faults
    });
}

/// "Why?" puts the reasons in the place of the words, "Hide" the words back; and so does
/// the end of the problems.
#[test]
fn a_low_panel_says_why_in_the_place_of_the_words() {
    talks(&LOW, |talk| {
        let ([open, shut], mut faults) = ([WHY[talk.zh], HIDE[talk.zh]], vec![]);
        let why: Vec<String> = wrong_now(talk).into_iter().map(|w| w.1).collect();
        if !talk.click(open) {
            return vec![format!("no \"{open}\" to click on")];
        }
        faults.extend(tells_the_change(talk));
        if talk.shows(WORD) {
            faults.push("the words are still there".into());
        }
        faults.extend(talk.read(&of(&why)));
        if !talk.click(shut) {
            faults.push(format!("no \"{shut}\" to click on"));
            return faults;
        }
        if !talk.last_words() || talk.says(open).is_none() {
            faults.push(format!("after \"{shut}\" it isn't as before"));
        }
        talk.click(open);
        talk.wrong([false, false]);
        if !talk.last_words() || talk.says(open).is_some() || talk.says(shut).is_some() {
            faults.push("the problem is gone, and the words aren't back".into());
        }
        faults
    });
}

/// Beside all of that a line of the last words stays, and the switch of the language.
#[test]
fn a_low_panel_keeps_the_last_words_and_the_switch() {
    talks(&LOW, |talk| {
        let mut faults = vec![];
        if !talk.last_words() {
            faults.push("no whole line of the last words".to_string());
        }
        faults.extend(talk.read(&[QUESTION, ANSWER, CORPORATION, WORD, ADDRESS]));
        for (lang, name) in [(Lang::English, ["English", "英文"]), (Lang::Chinese, ["Chinese", "中文"])] {
            let clicked = talk.click(name[talk.zh]);
            if !clicked || talk.st.live.as_ref().unwrap().log().want != lang {
                faults.push(format!("\"{}\" can't be chosen", name[talk.zh]));
            }
        }
        faults
    });
}

/// The answer stays where it is, whatever happens below it.
#[test]
fn problems_dont_move_the_answer() {
    let before = crate::i18n::CHINESE_HERE.get();
    let mut faults = vec![];
    for (size, zh) in LOW.iter().flat_map(|s| [(*s, 0), (*s, 1)]) {
        let mut talk = Talk::new(size, zh, [false, false]);
        talk.change(|l| l.coach = answered());
        let above = |talk: &Talk| -> Vec<(String, [i32; 4], [i32; 4])> {
            let of = |r: egui::Rect| [r.left(), r.top(), r.right(), r.bottom()].map(|v| (v * 2.0).round() as i32);
            talk.seen.iter().filter(|s| s.clip.bottom() <= talk.top() + 1.0).map(|s| (s.text.text().to_string(), of(s.rect), of(s.clip))).collect()
        };
        let (was, top) = (above(&talk), talk.top());
        assert!(was.iter().any(|(text, ..)| text == "你怎麼處理庫存誤差？"), "{was:?}");
        for problems in PROBLEMS {
            talk.wrong(problems);
            for open in [false, true] {
                let name = format!("{}, {}", talk.name(), if open { "open" } else { "closed" });
                if open && !talk.click(WHY[zh]) {
                    faults.push(format!("{name}: no \"{}\" to click on", WHY[zh]));
                } else if above(&talk) != was || talk.top() != top {
                    faults.push(format!("{name}: the answer isn't where it was; it ended at {top}, now at {}", talk.top()));
                }
            }
            talk.click(HIDE[zh]);
        }
    }
    crate::i18n::CHINESE_HERE.set(before);
    none(faults);
}

/// From 140 on there is room for the reasons themselves, above the words.
#[test]
fn a_taller_panel_gives_the_reasons_at_once() {
    // None: as high as it is by itself.
    reasons_or_lines(&[(LOW[0], Some(141.0)), (LOW[1], Some(141.0)), (ALL[2], None), (ALL[3], None)]);
}

/// Just below that there are the short lines.
#[test]
fn a_panel_of_139_is_still_a_low_one() {
    reasons_or_lines(&LOW.map(|size| (size, Some(139.0))));
}

fn reasons_or_lines(panels: &[(egui::Vec2, Option<f32>)]) {
    for &(size, height) in panels {
        talks(&[size], |talk| {
            if let Some(h) = height {
                talk.high(h);
            }
            let (now, mut faults) = (wrong_now(talk), tells_the_change(talk));
            let high = talk.size.y - talk.top();
            if !talk.last_words() {
                faults.push("no whole line of the last words".into());
            }
            if high < 140.0 {
                for (line, why) in now {
                    if talk.says(line).is_none() || talk.shows(&why) {
                        faults.push(format!("instead of the short line \"{line}\" there is the reason, or neither"));
                    }
                }
            } else {
                // In one text or in two.
                let all = talk.seen.iter().map(|s| s.text.text()).collect::<Vec<_>>().join("\n");
                let at: Vec<Option<usize>> = now.iter().map(|(_, why)| all.find(why.as_str())).collect();
                if at.contains(&None) || !at.is_sorted() {
                    faults.push("a reason is missing, or the microphone's isn't the first".into());
                }
                if talk.says(WHY[talk.zh]).is_some() {
                    faults.push("a button for what is there".into());
                }
                let must: Vec<&str> = now.iter().map(|(_, why)| why.as_str()).chain([QUESTION, ANSWER, CORPORATION, WORD, ADDRESS]).collect();
                faults.extend(talk.read(&must));
            }
            faults.into_iter().map(|f| format!("{high:.0} high: {f}")).collect()
        });
    }
}

/// Two windows of one app whose titles differ at the end: which one is read can be seen
/// without pointing at it, and the answer keeps its room.
#[test]
fn a_long_window_title_can_be_told_from_another() {
    let before = crate::i18n::CHINESE_HERE.get();
    let mut faults = vec![];
    for (size, zh) in LOW.iter().flat_map(|s| [(*s, 0), (*s, 1)]) {
        let label = |end: &str| format!("Meeting — {COMPANY} {end}");
        let mut looks = vec![];
        let mut room = vec![];
        for title in ["Meeting — A".to_string(), label("一"), label("二")] {
            let mut talk = Talk::new(size, zh, [false, false]);
            talk.st.way = Some(Way::Window(7, title));
            talk.change(|l| (l.look.on, l.coach) = (true, answered()));
            // What is painted, not what the text would be.
            let painted = |s: &OnScreen| s.text.rows.iter().map(|r| r.glyphs.iter().map(|g| g.chr).collect::<String>()).collect::<String>();
            looks.push(talk.seen.iter().filter(|s| talk.rows(s).iter().all(|r| *r)).map(painted).collect::<Vec<_>>());
            let q = talk.seen.iter().find(|s| s.text.text() == "你怎麼處理庫存誤差？").expect("the question");
            room.push(q.clip.height());
        }
        let name = format!("{}x{} {}", size.x, size.y, ["en", "zh"][zh]);
        if looks[1] == looks[2] {
            faults.push(format!("{name}: they look the same"));
        }
        // Two lines more at most.
        if room[1] < room[0] - 32.0 {
            faults.push(format!("{name}: the answer has {:.0} instead of {:.0}", room[1], room[0]));
        }
    }
    crate::i18n::CHINESE_HERE.set(before);
    none(faults);
}

/// A problem that comes back is only named: its reasons were open for the one before.
#[test]
fn a_problem_that_comes_back_doesnt_open_by_itself() {
    talks(&LOW, |talk| {
        if !talk.click(WHY[talk.zh]) || talk.shows(WORD) {
            return vec!["the reasons don't open".into()];
        }
        let wrong = {
            let l = talk.st.live.as_ref().unwrap().log();
            [l.mine.problem.is_some(), l.lang_problem.is_some()]
        };
        talk.wrong([false, false]);
        talk.wrong(wrong);
        closed(talk)
    });
}

/// Nor do they stay open behind a panel that was made taller and low again.
#[test]
fn reasons_are_closed_after_the_panel_was_taller() {
    talks(&LOW, |talk| {
        if !talk.click(WHY[talk.zh]) || talk.shows(WORD) {
            return vec!["the reasons don't open".into()];
        }
        talk.high(141.0);
        talk.high(139.0);
        closed(talk)
    });
}

/// What isn't as in a low panel whose problems are only named.
fn closed(talk: &Talk) -> Vec<String> {
    let mut faults = vec![];
    if !talk.last_words() {
        faults.push("the last words aren't there".into());
    }
    if talk.says(WHY[talk.zh]).is_none() || talk.says(HIDE[talk.zh]).is_some() {
        faults.push(format!("no \"{}\", or \"{}\"", WHY[talk.zh], HIDE[talk.zh]));
    }
    faults
}

/// The texts that are there as a whole, as painted, with the picker at such a title.
fn painted(talk: &mut Talk, title: &str) -> Vec<String> {
    talk.st.way = Some(Way::Window(7, title.into()));
    talk.look(vec![vec![], vec![]]);
    let glyphs = |s: &OnScreen| s.text.rows.iter().flat_map(|r| r.glyphs.iter().map(|g| g.chr)).collect::<String>();
    talk.seen.iter().filter(|s| talk.rows(s).iter().all(|r| *r)).map(glyphs).collect()
}

/// Titles that differ at the end can be told apart, however long they are: `page`
/// comes to one with the picker, in a window this high.
fn told_apart(height: f32, page: impl Fn(&mut Talk)) {
    let before = crate::i18n::CHINESE_HERE.get();
    let mut faults = vec![];
    for (width, zh) in [(360.0, 0), (360.0, 1), (460.0, 0), (460.0, 1)] {
        let mut talk = Talk::new(vec2(width, height), zh, [false, false]);
        page(&mut talk);
        // The second is too long for two lines, by far.
        for times in [1, 6] {
            let title = |end: &str| format!("Meeting — {}{end}", COMPANY.repeat(times));
            let (one, other) = (painted(&mut talk, &title("一")), painted(&mut talk, &title("二")));
            assert!(one.iter().any(|s| s.starts_with("Meeting")), "no picker: {one:?}");
            if one == other {
                faults.push(format!("{width} wide, {}: {} letters look the same", ["en", "zh"][zh], title("一").chars().count()));
            }
        }
    }
    crate::i18n::CHINESE_HERE.set(before);
    none(faults);
}

#[test]
fn a_title_too_long_for_two_lines_keeps_its_end() {
    told_apart(420.0, |talk| talk.change(|l| l.look.on = true));
}

/// All of the page before an interview is in sight.
#[test]
fn the_page_before_an_interview_keeps_the_end_of_a_title() {
    told_apart(9_000.0, |talk| talk.st.live = None);
}
