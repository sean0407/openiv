//! How the first sentence gets there sooner. From the end of a question to the
//! first sentence on the screen, at most 3 s in 18 of 20 questions; the card
//! that fits, 1 s.
//!
//! Most of the wait is Claude's own, and nothing here changes that. The rest
//! is spent on things that can happen earlier:
//!
//! **1. The transcriber gets silence ahead** ([`Ahead`]). It works through
//! sound in pieces of about a second, so the last words of a question come up
//! to a second after they were said. Once they have been quiet for 0.3 s, one
//! second of silence goes to it at once, and the piece is full.
//! - Quiet: no sample over 0.01, as for `Log::loud`, and none over a tenth of
//!   the loudest since they began to talk: a faint voice goes below 0.01 in
//!   the middle of a word. Silent: none over 0.001.
//! - Only after talk, and once each time they fall quiet. It never gets more
//!   than a second ahead of the sound, and never behind.
//! - Silence that comes once it had a second of it since the last talk isn't
//!   sent, until both are level again. Anything that isn't silent is always
//!   sent, all of it and in its order: a faint voice too. So are the short
//!   pauses between words, and after a pause in the middle of a question its
//!   end is no later than it would be without this.
//!   (With noise between the two in the background it never gets level, and
//!   then this helps only once.)
//! - Measured with Apple's transcriber and six sentences each, made by the
//!   Mac's voices, with their peak at -4, -25 and -35 dB, with pauses of 0.4
//!   and 0.7 s, and with noise: as many letters are wrong as without this
//!   (1.7 %; with "quiet" as 0.01 alone it was 2.8 to 3.4 % at -35 dB). The
//!   last words come after 0.3 instead of 0.7 s; after a pause of 0.4 s in the
//!   question 0.4 s, as without. One sentence in six gets cut in two at a
//!   pause of 0.4 s.
//! - The times in the log stay those of the sound itself, whatever the
//!   transcriber counts ([`Ahead::real`]). Each transcriber has its own.
//!
//! **2. A question is asked before it is certain that it is over.** So far it
//! was asked once they had been quiet for 0.9 s. That still decides what is
//! shown; but the call may already be under way by then.
//! - It goes out early when they have been quiet for 0.3 s, the words cover
//!   the talk (the last one's `end` isn't before the last loud sound), and
//!   what is new asks something. Not for more words about the last question,
//!   not with a picture that waits, and not while another call is under way.
//!   "講一次你失敗的經驗" asks too, though it has no question word: early or
//!   not.
//! - Nothing of it shows before the question counts as over: no answer, no
//!   "thinking", no trouble. What is on the screen stays. Then what has
//!   arrived shows at once, and it isn't asked again.
//! - Other letters in the meantime (not only punctuation): it is given up and
//!   never shows. The question is asked again when it is over, not early a
//!   second time. After ten that were given up, an interview has no more.
//! - One that was given up costs what any call that is cut short does, once,
//!   in the month's book, in this interview and in what several may cost
//!   together. It only goes out where there would be room for the question's
//!   own call after it, with 1000 letters more; if not, that isn't a
//!   limit reached, just no early call.
//! - Not while the language changes, until the new transcriber has written
//!   something: what is there is the old one's.
//! - One that failed: the question is asked when it is over, as if there had
//!   been none (or when the API said to come back, if that is later).
//! - It is the same request and is read by the same rules: only what the cards
//!   bear out, and what is missing on them is said.
//!
//! **3. A call without words comes first**, as soon as the interview may ask
//! Claude: `max_tokens` 0, not streamed, with the same model, effort, thinking
//! and system text as the questions, to the letter. The connection is open and
//! Anthropic has the cards in its cache when the first question comes.
//! - What was said isn't in it. What is secret on the cards is left out of it
//!   just as it is for the questions: both take the system text from the same
//!   place.
//! - Once more whenever there was no call for 4 minutes (the cache keeps for
//!   5), whether the last one worked or not. After five in a row
//!   without any new words it stops until there are some: the interview may
//!   have been left on, whatever else is to be heard there.
//! - It costs what it says it used. It needs room as an early call does.
//! - Questions never wait for it, and when it fails nobody is told: the
//!   question will say.
//!
//! Known limits, taken as they are:
//! - How loud a faint voice is, is a guess: a word that gets ten times fainter
//!   than the loudest for 0.3 s counts as quiet, and a noise above that keeps
//!   the silence from going ahead.
//! - An early call leaves room for a question with 1000 letters more. With a
//!   bigger picture in the meantime, or more letters, at the very edge of the
//!   limit there may be none left for the question.
//!
//! Secrets are masked where a request is made (`coach::request`), so in all three
//! kinds of call, early or not. "Other letters" is about what was heard, before
//! that: a word that comes late may take something out of what was said before it,
//! and that is no new question.

use std::time::{Duration, Instant};

use super::RATE;

/// What time it is, and waiting. A test has its own.
pub(super) trait Clock: Send + Sync {
    fn now(&self) -> Instant;
    fn nap(&self, long: Duration);
}

pub(super) struct Real;

impl Clock for Real {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn nap(&self, long: Duration) {
        std::thread::sleep(long);
    }
}

/// Between the sound and a transcriber: see above.
#[derive(Default)]
pub(super) struct Ahead {
    /// Samples of the sound so far, and how many more were sent.
    came: usize,
    lead: usize,
    /// For how long they have been quiet since they talked; None once that
    /// had its silence.
    quiet: Option<usize>,
    /// How loud they were since then.
    loudest: f32,
    /// Quiet that was sent since the last talk.
    rest: usize,
    /// Where the transcriber's time and the sound's part, in order.
    turns: Vec<Turn>,
}

/// From sample `theirs` of what was sent on, it is sample `real` of the sound;
/// the ones after it too, or they `go_on` from there.
struct Turn {
    theirs: usize,
    real: usize,
    go_on: bool,
}

/// A sample over this isn't silence, and one over that may be talk.
pub(super) const FAINT: f32 = 0.001;
pub(super) const TALK: f32 = 0.01;
/// Quiet for this long: they may be done. Then the silence goes ahead, and
/// the question goes out.
pub(super) const SOON: Duration = Duration::from_millis(300);
/// Samples of silence that go ahead.
const LEAD: usize = RATE as usize;
/// 20 ms, which are judged as a whole.
const FRAME: usize = RATE as usize / 50;

impl Ahead {
    /// What to send for the next piece of sound.
    pub fn pass(&mut self, sound: &[f32]) -> Vec<f32> {
        let mut out = Vec::with_capacity(sound.len());
        for f in sound.chunks(FRAME) {
            self.frame(f, &mut out);
        }
        out
    }

    fn frame(&mut self, f: &[f32], out: &mut Vec<f32>) {
        let peak = f.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        if peak > TALK || (self.quiet.is_some() && peak > self.loudest / 10.0) {
            (self.quiet, self.rest, self.loudest) = (Some(0), 0, self.loudest.max(peak));
        } else {
            self.quiet = self.quiet.map(|q| q + f.len());
        }
        // Silence that it has already.
        let had = if peak > FAINT || self.rest < LEAD { 0 } else { self.lead.min(f.len()) };
        if had > 0 {
            let theirs = self.came + self.lead;
            self.came += had;
            self.lead -= had;
            self.turns.pop_if(|t| t.theirs == theirs);
            self.turns.push(Turn { theirs, real: self.came, go_on: true });
        }
        out.extend(&f[had..]);
        self.came += f.len() - had;
        if self.quiet != Some(0) {
            self.rest += f.len() - had;
        }
        if self.quiet.is_some_and(|q| q as f64 >= SOON.as_secs_f64() * RATE) {
            (self.quiet, self.loudest) = (None, 0.0);
            let (theirs, more) = (self.came + self.lead, LEAD - self.lead);
            self.turns.push(Turn { theirs, real: self.came, go_on: false });
            self.turns.push(Turn { theirs: theirs + more, real: self.came, go_on: true });
            self.lead = LEAD;
            self.rest += more;
            out.resize(out.len() + more, 0.0);
        }
    }

    /// Where in the sound the transcriber's second `at` is, where words begin
    /// or `end`: those that end where silence wasn't sent end before it.
    pub fn real(&self, at: f64, end: bool) -> f64 {
        // It rounds.
        let near = if end { at - 0.001 } else { at + 0.001 };
        let Some(t) = self.turns.iter().rfind(|t| t.theirs as f64 / RATE <= near) else { return at };
        let since = if t.go_on { at - t.theirs as f64 / RATE } else { 0.0 };
        t.real as f64 / RATE + since
    }

    /// A line of the transcriber's, with the times of the sound.
    pub fn line(&self, line: &str) -> String {
        let Ok(mut e) = serde_json::from_str::<serde_json::Value>(line) else { return line.into() };
        for k in ["start", "end"] {
            if let Some(at) = e[k].as_f64() {
                e[k] = self.real(at, k == "end").into();
            }
        }
        e.to_string()
    }
}

/// Tells a steady noise from a voice, which is never as loud for long.
#[derive(Default)]
pub(super) struct Level {
    /// The peaks of the last frames, and their samples.
    peaks: std::collections::VecDeque<(f32, usize)>,
}

impl Level {
    /// Whether it has been over `TALK` and about as loud for 0.4 s.
    pub fn steady(&mut self, sound: &[f32]) -> bool {
        for f in sound.chunks(FRAME) {
            self.peaks.push_back((f.iter().fold(0.0f32, |m, v| m.max(v.abs())), f.len()));
        }
        // The Mac's pieces may be shorter than a frame.
        const LONG: usize = 20 * FRAME;
        let mut all: usize = self.peaks.iter().map(|p| p.1).sum();
        while let Some(p) = self.peaks.front()
            && all - p.1 >= LONG
        {
            all -= p.1;
            self.peaks.pop_front();
        }
        let (least, most) = self.peaks.iter().fold((f32::MAX, 0.0f32), |(a, b), p| (a.min(p.0), b.max(p.0)));
        all >= LONG && least > TALK && most < 2.0 * least
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Condvar, Mutex};

    use serde_json::{Value, json};

    use super::super::budget::{Book, Model, Purse};
    use super::super::cards::Card;
    use super::super::coach::{self, Ai, Setup, Shown};
    use super::super::yours::stand::Stand;
    use super::super::{Consent, Interview, Lang, Line, Log, Phase, Plan, RATE, Source, Who, secrets};
    use super::*;

    // ---- a clock that only moves when it is told to

    #[derive(Default)]
    struct Hands {
        now: Duration,
        /// Until when the one who waits has to; None: it is at work.
        wake: Option<Duration>,
        /// It may go around once, though no time went by.
        free: bool,
        /// Nobody moves it any more.
        over: bool,
    }

    struct Hand {
        from: Instant,
        hands: Mutex<Hands>,
        moved: Condvar,
    }

    impl Clock for Hand {
        fn now(&self) -> Instant {
            self.from + self.hands.lock().unwrap().now
        }

        fn nap(&self, long: Duration) {
            let mut h = self.hands.lock().unwrap();
            let wake = h.now + long;
            h.wake = Some(wake);
            self.moved.notify_all();
            while h.now < wake && !h.free && !h.over {
                h = self.moved.wait(h).unwrap();
            }
            (h.wake, h.free) = (None, false);
            if h.over {
                drop(h);
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    impl Hand {
        /// Until the other one waits again.
        fn settled(&self) -> std::sync::MutexGuard<'_, Hands> {
            let busy = |h: &mut Hands| (h.free || h.wake.is_none_or(|w| w <= h.now)) && !h.over;
            let (h, late) = self.moved.wait_timeout_while(self.hands.lock().unwrap(), Duration::from_secs(20), busy).unwrap();
            assert!(!late.timed_out(), "it doesn't wait by its clock");
            h
        }

        fn forward(&self, ms: u64) {
            let to = self.settled().now + Duration::from_millis(ms);
            loop {
                let mut h = self.settled();
                match h.wake {
                    Some(w) if w <= to && !h.over => h.now = w,
                    _ => {
                        h.now = to;
                        return;
                    }
                }
                self.moved.notify_all();
            }
        }

        fn around(&self) {
            self.settled().free = true;
            self.moved.notify_all();
            drop(self.settled());
        }
    }

    // ---- an interview by that clock

    struct Scene {
        s: Stand,
        clock: Arc<Hand>,
        log: Arc<Mutex<Log>>,
        stop: Arc<AtomicBool>,
        run: Option<std::thread::JoinHandle<()>>,
        /// What was said before this.
        lines: String,
        book: PathBuf,
    }

    const ASK: &str = "你怎麼處理幻覺";
    const GOOD: &str = "Q: 幻覺\n- [1] 準確率 92%\n";
    const OTHER: &str = "Q: 成本\n- [1] 費用下降四成\n";
    /// What the stand-in's calls cost: one to the end, and one cut short.
    const WHOLE: f64 = 0.003;
    const CUT: f64 = 0.027;

    fn cards() -> Vec<Card> {
        vec![Card { title: "RAG 客服".into(), points: "準確率 92%\n費用下降四成".into(), ..Card::default() }]
    }

    fn scene(s: Stand) -> Scene {
        with(s, |_| {}, None)
    }

    fn with(s: Stand, book: impl FnOnce(&mut Book), purse: Option<Arc<Purse>>) -> Scene {
        let setup: Setup = s.setup()();
        let path = setup.book.clone();
        Book::update(&path, book).unwrap();
        let from = Instant::now();
        let clock = Arc::new(Hand { from, hands: Mutex::default(), moved: Condvar::new() });
        let log = Arc::new(Mutex::new(Log { phase: Phase::Listening, since: Some(from), cloud: true, ..Log::default() }));
        let stop = Arc::new(AtomicBool::new(false));
        let (c, l, st) = (clock.clone(), log.clone(), stop.clone());
        let run = std::thread::spawn(move || {
            coach::run_by(c.clone(), setup, cards(), String::new(), l, st, Arc::new(|| {}), purse);
            c.hands.lock().unwrap().over = true;
            c.moved.notify_all();
        });
        let scene = Scene { s, clock, log, stop, run: Some(run), lines: String::new(), book: path };
        scene.shortly("it is ready", |s| s.shown().ai != Ai::Off);
        scene
    }

    impl Drop for Scene {
        fn drop(&mut self) {
            self.end();
        }
    }

    impl Scene {
        fn shown(&self) -> Shown {
            self.log.lock().unwrap().coach.clone()
        }

        /// The question that is answered on the screen.
        fn answers(&self) -> String {
            self.shown().answer.filter(|a| !a.points.is_empty()).map(|a| a.question).unwrap_or_default()
        }

        fn asked(&self) -> usize {
            self.s.asked().len()
        }

        fn spent(&self) -> f64 {
            Book::load(&self.book).unwrap().spent()
        }

        /// They talk for this long.
        fn talk(&self, ms: u64) {
            for _ in 0..ms / 50 {
                self.log.lock().unwrap().loud = Some(self.clock.now());
                self.clock.forward(50);
            }
            self.log.lock().unwrap().loud = Some(self.clock.now());
        }

        fn quiet(&self, ms: u64) {
            self.clock.forward(ms);
        }

        /// The transcriber writes this. It is `behind` the sound by so much.
        fn words(&self, text: &str, behind: u64) {
            let now = self.clock.hands.lock().unwrap().now;
            let end = now.saturating_sub(Duration::from_millis(behind)).as_secs_f64();
            let line = json!({"type": "partial", "text": format!("{}{text}", self.lines), "start": 0, "end": end});
            self.log.lock().unwrap().take(&line.to_string(), None);
        }

        /// A question of which all words are there 0.1 s after they stopped.
        fn question(&self, text: &str) {
            self.talk(1500);
            self.quiet(100);
            self.words(text, 0);
        }

        /// While the clock stands still.
        fn shortly(&self, what: &str, is: impl Fn(&Scene) -> bool) {
            let t = Instant::now();
            while !is(self) {
                assert!(t.elapsed() < Duration::from_secs(8), "never: {what}. Asked {}, warmed {}, {:?}", self.asked(), self.s.warmed().len(), self.shown());
                self.clock.around();
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        /// Not for a while, though the clock stands still.
        fn not(&self, what: &str, is: impl Fn(&Scene) -> bool) {
            for _ in 0..40 {
                assert!(!is(self), "{what}. Asked {}, warmed {}, {:?}", self.asked(), self.s.warmed().len(), self.shown());
                self.clock.around();
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        fn end(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Ok(mut h) = self.clock.hands.lock() {
                h.over = true;
            }
            self.clock.moved.notify_all();
            if let Some(r) = self.run.take() {
                let _ = r.join();
            }
        }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// What a question's call could cost at most here.
    fn worst() -> f64 {
        let purse = Arc::new(Purse::new(0.000_001));
        let s = with(Stand::new(&[GOOD]), |_| {}, Some(purse.clone()));
        s.question(ASK);
        s.quiet(1000);
        s.shortly("there is no room", |_| purse.refused().is_some());
        assert_eq!(s.asked(), 0);
        purse.refused().unwrap()
    }

    // ---- 2: before it is certain

    #[test]
    fn early_the_call_goes_out_when_the_words_are_there() {
        let s = scene(Stand::new(&[GOOD]));
        s.question(ASK);
        assert_eq!(s.asked(), 0);
        // 0.45 s after the last sound, and not 0.9.
        s.quiet(350);
        s.shortly("asked early", |s| s.asked() == 1);
        assert!(s.s.asked()[0]["messages"].to_string().contains(ASK));
    }

    #[test]
    fn early_nothing_shows_before_the_question_is_over() {
        let s = scene(Stand::new(&[GOOD]));
        s.question(ASK);
        s.quiet(350);
        // All of it is here, and paid.
        s.shortly("the call is over", |s| s.shown().cost > 0.0);
        s.quiet(350);
        s.not("it shows before they are done", |s| s.shown().answer.is_some() || s.shown().thinking);
        s.quiet(200);
        s.shortly("it shows", |s| s.answers() == "幻覺");
        let took = s.shown().answer.unwrap().took.unwrap();
        assert!(took <= Duration::from_millis(1050), "{took:?}");
        // Settled words aren't new ones.
        s.words("你怎麼處理幻覺？", 0);
        s.quiet(3000);
        s.not("asked again", |s| s.asked() != 1);
        assert!(near(s.shown().cost, WHOLE) && near(s.spent(), WHOLE), "{}", s.spent());
    }

    #[test]
    fn early_the_first_sentence_doesnt_wait_for_the_second() {
        let s = scene(Stand::slow(GOOD, "- [1] 費用下降四成\n", ""));
        s.question(ASK);
        s.quiet(350);
        s.shortly("asked early", |s| s.asked() == 1);
        s.not("it shows before they are done", |s| s.shown().answer.is_some() || s.shown().thinking);
        s.quiet(550);
        s.shortly("the first sentence", |s| s.answers() == "幻覺" && s.shown().thinking);
        s.s.go();
        s.shortly("the second", |s| s.shown().answer.unwrap().points.len() == 2 && !s.shown().thinking);
        assert_eq!(s.asked(), 1);
    }

    #[test]
    fn early_it_is_given_up_when_they_go_on() {
        let purse = Arc::new(Purse::new(10.0));
        let s = with(Stand::new(&[GOOD, OTHER]), |_| {}, Some(purse.clone()));
        s.question(ASK);
        s.quiet(350);
        s.shortly("asked early", |s| s.asked() == 1);
        // It may be whole by then, or not: it was asked about half of it.
        s.talk(600);
        s.quiet(100);
        s.words("你怎麼處理幻覺和成本的問題", 0);
        s.quiet(500);
        s.not("early a second time, or the first one shows", |s| s.asked() != 1 || s.shown().answer.is_some());
        s.quiet(400);
        s.shortly("asked when it is over", |s| s.asked() == 2);
        assert!(s.s.asked()[1]["messages"].to_string().contains("成本的問題"));
        s.shortly("the answer to all of it", |s| {
            assert_ne!(s.answers(), "幻覺");
            s.answers() == "成本" && !s.shown().thinking
        });
        let cost = s.shown().cost;
        assert!([WHOLE, CUT, worst()].iter().any(|c| near(cost, c + WHOLE)), "each is paid once: {cost}");
        assert!(near(s.spent(), cost) && near(purse.spent(), cost), "{} {}", s.spent(), purse.spent());
        s.quiet(5000);
        s.not("asked again", |s| s.asked() != 2);
    }

    #[test]
    fn early_one_under_way_is_paid_when_it_is_given_up() {
        let s = scene(Stand::slow(GOOD, "", OTHER));
        s.question(ASK);
        s.quiet(350);
        s.shortly("asked early", |s| s.asked() == 1);
        // So that it knows what went in.
        std::thread::sleep(Duration::from_millis(100));
        s.not("it shows", |s| s.shown().answer.is_some());
        s.words("你怎麼處理幻覺和成本的問題", 0);
        s.quiet(50);
        s.shortly("it is given up", |s| s.shown().cost > 0.0);
        assert!(near(s.shown().cost, CUT) && near(s.spent(), CUT), "{}", s.shown().cost);
        s.s.go();
        s.quiet(1500);
        s.shortly("the answer", |s| s.answers() == "成本" && !s.shown().thinking);
        assert!(near(s.shown().cost, CUT + WHOLE) && near(s.spent(), CUT + WHOLE), "{}", s.shown().cost);
    }

    #[test]
    fn early_only_for_all_the_words_of_a_question() {
        // The words don't cover the talk yet.
        let s = scene(Stand::new(&[GOOD]));
        s.talk(1500);
        s.words(ASK, 500);
        s.quiet(700);
        s.not("asked without the last words", |s| s.asked() != 0);
        // They never may: then it is as it was.
        s.quiet(250);
        s.shortly("asked when it is over", |s| s.asked() == 1);
        drop(s);
        // It asks nothing, or they are still talking.
        let s = scene(Stand::new(&[GOOD]));
        s.question("我們公司做電商已經十年了");
        s.quiet(700);
        s.not("nothing was asked", |s| s.asked() != 0);
        s.words("我們公司做電商已經十年了，你怎麼處理幻覺", 0);
        for _ in 0..5 {
            s.talk(100);
        }
        s.not("while they talk", |s| s.asked() != 0);
    }

    #[test]
    fn a_question_may_ask_for_one_time() {
        for q in ["講一次你工作上失敗的經驗", "說一個你解決衝突的例子", "談一次你帶人的經驗"] {
            let s = scene(Stand::new(&[GOOD]));
            s.question(q);
            s.quiet(1000);
            s.shortly("asked", |s| s.asked() == 1);
        }
    }

    #[test]
    fn early_words_after_a_question_wait_until_they_are_done() {
        let s = scene(Stand::new(&[GOOD, "Q: 客服\n- [1] 費用下降四成\n"]));
        s.question(ASK);
        s.quiet(1000);
        s.shortly("the answer", |s| s.answers() == "幻覺" && !s.shown().thinking);
        s.talk(1000);
        s.quiet(100);
        s.words("你怎麼處理幻覺。我是說客服那一塊的部分", 0);
        s.quiet(600);
        s.not("more words went out early", |s| s.asked() != 1);
        s.quiet(300);
        s.shortly("asked with them", |s| s.asked() == 2);
    }

    #[test]
    fn early_the_old_answer_stays_until_the_next_question_is_over() {
        let s = scene(Stand::new(&[GOOD, OTHER]));
        s.question(ASK);
        s.quiet(1000);
        s.shortly("the first answer", |s| s.answers() == "幻覺" && !s.shown().thinking);
        s.talk(1000);
        s.quiet(100);
        s.words("你怎麼處理幻覺？那成本怎麼降下來", 0);
        s.quiet(350);
        s.shortly("the next goes out early", |s| s.asked() == 2);
        s.not("it takes the old one's place too soon", |s| s.answers() != "幻覺" || s.shown().thinking);
        s.quiet(600);
        s.shortly("the next answer", |s| s.answers() == "成本");
        assert_eq!(s.asked(), 2);
    }

    #[test]
    fn early_never_cuts_off_the_answer_before_it() {
        let s = scene(Stand::slow(GOOD, "- [1] 費用下降四成\n", OTHER));
        s.question(ASK);
        s.quiet(1000);
        s.shortly("the first sentence", |s| s.answers() == "幻覺");
        s.talk(1000);
        s.quiet(100);
        s.words("你怎麼處理幻覺？那成本怎麼降下來", 0);
        s.quiet(600);
        s.not("another call beside it", |s| s.asked() != 1 || !s.shown().thinking);
        s.s.go();
        s.shortly("all of the first", |s| s.shown().answer.unwrap().points.len() == 2);
        s.quiet(400);
        s.shortly("the next answer", |s| s.answers() == "成本");
    }

    #[test]
    fn early_the_rules_for_an_answer_are_the_same() {
        // Made up, borne out, and what is missing.
        let reply = "Q: 幻覺\n- [1] 準確率 99%\n- [1] 準確率 92%\n- 我帶過十人團隊\n? 卡上沒寫用了哪個模型\n";
        let run = |behind: u64| {
            let s = scene(Stand::new(&[reply]));
            s.talk(1500);
            s.quiet(100);
            s.words(ASK, behind);
            s.quiet(350);
            if behind == 0 {
                s.shortly("asked early", |s| s.asked() == 1);
            }
            s.quiet(550);
            s.shortly("the answer", |s| s.shown().cost > 0.0 && !s.answers().is_empty());
            let body = s.s.asked().remove(0);
            (coach::Answer { took: None, from: None, ..s.shown().answer.unwrap() }, body)
        };
        let ((early, asked), (late, as_ever)) = (run(0), run(900));
        assert_eq!(early, late);
        assert_eq!(asked, as_ever, "and so is what is asked");
        assert_eq!((early.points.len(), early.dropped), (1, 2), "{early:?}");
        assert!(early.gap.contains("哪個模型") && early.points[0].text.contains("92%"));
    }

    #[test]
    fn early_a_failure_is_nobodys_business() {
        let s = scene(Stand::new(&["HTTP 529", GOOD]));
        s.question(ASK);
        s.quiet(350);
        s.shortly("asked early", |s| s.asked() == 1);
        s.not("it says so", |s| s.shown().ai != Ai::Ready);
        s.quiet(300);
        s.not("it says so", |s| s.shown().ai != Ai::Ready);
        // It waits a little before it asks an API that is overloaded.
        s.quiet(5000);
        s.shortly("the answer", |s| s.answers() == "幻覺");
        assert_eq!((s.asked(), s.shown().ai), (2, Ai::Ready));
        assert!(near(s.spent(), WHOLE), "{}", s.spent());
    }

    #[test]
    fn early_stopping_ends_it_unseen() {
        let mut s = scene(Stand::slow(GOOD, "", ""));
        s.question(ASK);
        s.quiet(350);
        s.shortly("asked early", |s| s.asked() == 1);
        std::thread::sleep(Duration::from_millis(100));
        s.not("it shows", |s| s.shown().answer.is_some());
        s.end();
        let shown = s.shown();
        assert!(shown.answer.is_none() && !shown.thinking && shown.ai == Ai::Ready, "{shown:?}");
        assert!(near(shown.cost, CUT) && near(s.spent(), CUT), "paid, and in the book: {}", s.spent());
        assert_eq!(s.asked(), 1);
    }

    #[test]
    fn extra_calls_need_room_for_the_question_after_them() {
        let worst = worst();
        // For one: that is the question's own. By the purse, and by the month.
        for month in [false, true] {
            let purse = Arc::new(Purse::new(if month { 100.0 } else { worst * 1.2 }));
            let s = with(Stand::new(&[GOOD]), |b| b.limit = if month { worst * 1.2 } else { 200.0 }, Some(purse.clone()));
            s.question(ASK);
            s.quiet(700);
            s.not("an extra call took the room", |s| s.asked() + s.s.warmed().len() != 0);
            assert_eq!((purse.refused(), s.shown().ai), (None, Ai::Ready), "that is no limit reached");
            s.quiet(250);
            s.shortly("the question has its room", |s| s.answers() == "幻覺" && s.shown().cost > 0.0);
            assert_eq!(s.asked(), 1);
        }
        // For both: there it goes out early.
        let s = with(Stand::new(&[GOOD]), |b| b.limit = worst * 2.2, None);
        s.question(ASK);
        s.quiet(350);
        s.shortly("asked early", |s| s.asked() == 1);
        // For none: the limit, but not before the question is over.
        let s = with(Stand::new(&[GOOD]), |b| b.limit = worst * 0.8, None);
        s.question(ASK);
        s.quiet(700);
        s.not("it says so early", |s| s.shown().ai != Ai::Ready);
        s.quiet(250);
        s.shortly("the limit", |s| s.shown().ai == Ai::Limit);
        assert_eq!(s.asked() + s.s.warmed().len(), 0);
    }

    #[test]
    fn early_only_with_room_for_a_question_that_gets_longer() {
        let s = with(Stand::new(&[GOOD]), |b| b.limit = worst() * 2.02, None);
        s.question(ASK);
        s.quiet(700);
        s.not("it took the room", |s| s.asked() != 0);
        s.words(&format!("{ASK}，{}", "還有我們的客服每天都會遇到的問題".repeat(80)), 0);
        s.quiet(1000);
        s.shortly("the answer", |s| s.answers() == "幻覺");
        assert_eq!(s.shown().ai, Ai::Ready);
    }

    #[test]
    fn early_what_arrived_counts_when_it_is_given_up() {
        let s = scene(Stand::new(&[GOOD, OTHER]));
        s.shortly("warmed up", |s| s.s.warmed().len() == 1);
        s.question(ASK);
        s.quiet(200);
        s.shortly("asked early", |s| s.asked() == 1);
        // All of it comes while nobody looks.
        std::thread::sleep(Duration::from_millis(500));
        s.words("你怎麼處理幻覺和成本的問題", 0);
        s.quiet(50);
        s.shortly("it is given up", |s| s.shown().cost > 0.0);
        assert!(near(s.spent(), WHOLE), "{}", s.spent());
    }

    #[test]
    fn a_question_mark_is_enough_in_a_steady_noise() {
        for steady in [true, false] {
            let s = scene(Stand::new(&[GOOD]));
            s.log.lock().unwrap().steady = steady;
            s.talk(1500);
            s.words("你怎麼處理幻覺？", 0);
            s.talk(600);
            if steady {
                s.shortly("asked", |s| s.asked() == 1);
            } else {
                s.not("they talk", |s| s.asked() != 0);
            }
        }
    }

    #[test]
    fn a_steady_noise_isnt_a_voice() {
        let steady = |parts: &[(f32, u32)]| {
            let mut l = Level::default();
            sound(parts).iter().fold(false, |_, p| l.steady(p))
        };
        assert!(steady(&[(0.2, 500), (0.03, 400)]));
        assert!(!steady(&[(0.03, 300)]), "too soon");
        let mut l = Level::default();
        assert!(!(0..39).any(|_| l.steady(&[0.03; FRAME / 2])) && l.steady(&[0.03; FRAME / 2]), "in shorter pieces");
        assert!(!steady(&[(0.005, 900)]), "that is quiet");
        assert!(!steady(&[(0.03, 900), (0.0, 20)]));
        assert!(!steady(&[(0.2, 100), (0.05, 60), (0.3, 100), (0.08, 60), (0.2, 100)]), "a voice");
    }

    #[test]
    fn early_ten_in_vain_are_enough() {
        let mut s = scene(Stand::new(&[GOOD]));
        let mut asked = 0;
        for n in 0..13 {
            let half = "你怎麼處理幻覺的問題";
            s.question(half);
            s.quiet(350);
            if n < 10 {
                asked += 1;
                s.shortly("asked early", |s| s.asked() == asked);
            } else {
                s.not("one too many", |s| s.asked() != asked);
            }
            let all = format!("{half}還有成本的問題。");
            s.words(&all, 0);
            s.quiet(1500);
            asked += 1;
            s.shortly("asked when it is over", |s| s.asked() == asked && !s.shown().thinking);
            s.lines += &all;
        }
        assert!(s.spent() <= 10.0 * 1.1 * worst() + 13.0 * WHOLE, "{}", s.spent());
    }

    // ---- with secrets in what was said

    fn line(who: Who, text: &str) -> Line {
        Line { who, text: text.into(), ..Line::default() }
    }

    /// These were said before the question.
    fn said(s: &Scene, lines: &[(Who, &str)]) {
        let mut l = s.log.lock().unwrap();
        l.mine.on = true;
        l.lines.extend(lines.iter().map(|(w, t)| line(*w, t)));
    }

    #[test]
    fn secrets_are_in_none_of_the_calls_and_all_begin_the_same() {
        let s = scene(Stand::new(&[GOOD, OTHER]));
        said(&s, &[(Who::Them, "WiFi 密碼是 maple9lake"), (Who::Me, "我的密碼是 sunflower2024")]);
        s.shortly("warmed up", |s| s.s.warmed().len() == 1);
        s.question(ASK);
        s.quiet(350);
        s.shortly("asked early", |s| s.asked() == 1);
        s.not("it shows before they are done", |s| s.shown().private);
        s.quiet(600);
        s.shortly("the answer", |s| s.answers() == "幻覺" && !s.shown().thinking);
        assert!(s.shown().private, "it is said that something didn't go");
        // One whose last words come too late to ask early.
        s.talk(1500);
        s.words("你怎麼處理幻覺？那成本怎麼降下來", 900);
        s.quiet(400);
        s.not("early", |s| s.asked() != 1);
        s.quiet(900);
        s.shortly("the next answer", |s| s.answers() == "成本" && !s.shown().thinking);
        assert!(!s.shown().private, "once");
        // And the one without words after them.
        s.quiet(245_000);
        s.shortly("once more", |s| s.s.warmed().len() == 2);
        let (warm, asked) = (s.s.warmed(), s.s.asked());
        assert_eq!(asked.len(), 2);
        for body in warm.iter().chain(&asked) {
            let all = body.to_string();
            assert!(!all.contains("sunflower") && !all.contains("maple9"), "{}", body["messages"]);
            for part in ["model", "system", "output_config", "thinking", "tools"] {
                assert_eq!(body[part].to_string(), warm[0][part].to_string(), "{part}: the cache is for another beginning");
            }
        }
        assert!(asked.iter().all(|b| b["messages"].to_string().contains(secrets::GONE)), "{}", asked[0]["messages"]);
    }

    #[test]
    fn what_is_taken_out_later_is_no_new_question() {
        let s = scene(Stand::new(&[GOOD, OTHER]));
        said(&s, &[(Who::Them, "海邊的房子")]);
        s.question(ASK);
        s.quiet(350);
        s.shortly("asked early", |s| s.asked() == 1);
        assert!(s.s.asked()[0]["messages"].to_string().contains("海邊的房子"));
        // The other transcriber is behind: now that line is a password.
        s.log.lock().unwrap().lines.insert(0, line(Who::Me, "你們的 WiFi 密碼是"));
        assert_eq!(secrets::talk(&[(Who::Me, "你們的 WiFi 密碼是"), (Who::Them, "海邊的房子")])[1], secrets::GONE);
        s.quiet(600);
        s.shortly("the answer", |s| s.answers() == "幻覺" && !s.shown().thinking);
        s.quiet(5000);
        s.not("asked again", |s| s.asked() != 1);
        assert!(near(s.spent(), WHOLE), "{}", s.spent());
    }

    #[test]
    fn every_call_is_paid_once_whatever_comes_between() {
        let stand = Stand::new(&[GOOD, OTHER]);
        stand.warms(json!({"input_tokens": 10, "cache_creation_input_tokens": 4000, "cache_read_input_tokens": 0, "output_tokens": 0}), None);
        let (purse, warm) = (Arc::new(Purse::new(10.0)), 0.01002);
        let s = with(stand, |_| {}, Some(purse.clone()));
        let paid = |what: &str, dollars: f64| {
            s.shortly(what, |s| near(s.shown().cost, dollars) && !s.shown().thinking);
            assert!(near(s.spent(), dollars) && near(purse.spent(), dollars) && near(s.shown().month, dollars), "{what}: {} {}", s.spent(), purse.spent());
        };
        paid("the one without words", warm);
        said(&s, &[(Who::Me, "我的密碼是 sunflower2024")]);
        s.question(ASK);
        s.quiet(350);
        s.shortly("asked early", |s| s.asked() == 1);
        // All of it is here when they go on, and in another language from now on.
        std::thread::sleep(Duration::from_millis(500));
        s.log.lock().unwrap().want = Lang::English;
        s.words("你怎麼處理幻覺和成本的問題", 0);
        s.quiet(50);
        paid("the one that was given up", warm + WHOLE);
        s.quiet(1500);
        s.shortly("asked when it is over", |s| s.asked() == 2);
        paid("the question", warm + 2.0 * WHOLE);
        // The new transcriber is there.
        s.log.lock().unwrap().lang = Lang::English;
        s.quiet(9000);
        s.question("你怎麼處理幻覺和成本的問題？那你為什麼想來我們公司");
        s.quiet(350);
        s.shortly("asked early", |s| s.asked() == 3);
        s.quiet(600);
        paid("the last one", warm + 3.0 * WHOLE);
        s.quiet(9000);
        s.not("another call", |s| s.asked() + s.s.warmed().len() != 4);
        paid("nothing more", warm + 3.0 * WHOLE);
    }

    // ---- 3: a call without words

    #[test]
    fn warm_the_first_call_has_no_words_and_the_same_beginning() {
        for model in [Model::Sonnet, Model::Haiku] {
            let s = with(Stand::new(&[GOOD]), |b| b.model = model, None);
            s.shortly("warmed up", |s| s.s.warmed().len() == 1);
            assert_eq!(s.asked(), 0);
            s.question(ASK);
            s.quiet(1000);
            s.shortly("the answer", |s| s.answers() == "幻覺");
            let (w, q) = (s.s.warmed().remove(0), s.s.asked().remove(0));
            for part in ["model", "system", "output_config", "thinking", "tools"] {
                assert_eq!(w[part].to_string(), q[part].to_string(), "{part}");
            }
            assert_eq!(w["max_tokens"], 0);
            assert!(w["stream"] != true, "the API takes no stream without an answer");
            assert_eq!(q["system"].as_array().unwrap().last().unwrap()["cache_control"]["type"], "ephemeral");
            let said = &w["messages"];
            assert!(said.as_array().is_some_and(|m| m.len() == 1 && m[0]["role"] == "user"), "{said}");
            assert!(!said.to_string().contains("cache_control"), "that would be another beginning");
        }
    }

    #[test]
    fn warm_the_connection_is_there_for_the_question() {
        let s = scene(Stand::new(&[GOOD]));
        s.shortly("warmed up", |s| s.s.warmed().len() == 1);
        std::thread::sleep(Duration::from_millis(100));
        s.question(ASK);
        s.quiet(1000);
        s.shortly("the answer", |s| s.answers() == "幻覺");
        assert_eq!(s.s.met(), 1, "one connection for both");
    }

    #[test]
    fn warm_it_is_paid_once_as_it_says() {
        let stand = Stand::new(&[GOOD]);
        stand.warms(json!({"input_tokens": 10, "cache_creation_input_tokens": 4000, "cache_read_input_tokens": 0, "output_tokens": 0}), None);
        let purse = Arc::new(Purse::new(10.0));
        let s = with(stand, |_| {}, Some(purse.clone()));
        let warm = 0.01002;
        s.shortly("it is in the book", |s| near(s.spent(), warm));
        s.shortly("and everywhere else", |s| near(s.shown().cost, warm) && near(purse.spent(), warm) && near(s.shown().month, warm));
        s.question(ASK);
        s.quiet(1000);
        s.shortly("the answer", |s| s.answers() == "幻覺" && !s.shown().thinking);
        assert!(near(s.spent(), warm + WHOLE) && near(purse.spent(), warm + WHOLE) && near(s.shown().cost, warm + WHOLE), "{}", s.spent());
    }

    #[test]
    fn warm_again_after_four_minutes_without_a_call() {
        let s = scene(Stand::new(&[GOOD]));
        s.shortly("warmed up", |s| s.s.warmed().len() == 1);
        s.quiet(230_000);
        s.not("too soon", |s| s.s.warmed().len() != 1);
        s.quiet(15_000);
        s.shortly("once more", |s| s.s.warmed().len() == 2);
        // A question keeps it warm as well.
        s.quiet(200_000);
        s.question(ASK);
        s.quiet(1000);
        s.shortly("the answer", |s| s.answers() == "幻覺" && !s.shown().thinking);
        s.quiet(200_000);
        s.not("a question did that", |s| s.s.warmed().len() != 2);
        s.quiet(50_000);
        s.shortly("once more", |s| s.s.warmed().len() == 3);
        assert_eq!(s.asked(), 1);
    }

    #[test]
    fn warm_a_failure_is_silent_and_not_tried_at_once() {
        for status in [529, 400] {
            let stand = Stand::new(&[GOOD]);
            stand.warms(Value::Null, Some(status));
            let s = scene(stand);
            s.shortly("tried", |s| s.s.warmed().len() == 1);
            s.quiet(20_000);
            s.not("tried again, or it says so", |s| s.s.warmed().len() != 1 || s.shown().ai != Ai::Ready);
            s.question(ASK);
            s.quiet(1000);
            s.shortly("the answer", |s| s.answers() == "幻覺" && !s.shown().thinking);
            assert!(near(s.spent(), WHOLE), "what was refused costs nothing: {}", s.spent());
            s.quiet(245_000);
            s.shortly("later", |s| s.s.warmed().len() == 2);
        }
    }

    #[test]
    fn warm_it_stops_when_nobody_talks_any_more() {
        let s = scene(Stand::new(&[GOOD]));
        for n in 1..=5 {
            s.shortly("warmed up", |s| s.s.warmed().len() == n);
            s.quiet(241_000);
        }
        s.quiet(1_000_000);
        s.not("somebody forgot it", |s| s.s.warmed().len() != 5);
        s.words("好的我們繼續", 0);
        s.shortly("they are back", |s| s.s.warmed().len() == 6);
    }

    #[test]
    fn warm_a_keyboard_or_a_door_is_nobody() {
        let s = scene(Stand::new(&[GOOD]));
        // Now and then something is loud, and never the same.
        for n in 1..=5 {
            s.shortly("warmed up", |s| s.s.warmed().len() == n);
            for _ in 0..4 {
                s.talk(100);
                s.quiet(60_200);
            }
        }
        for _ in 0..20 {
            s.talk(100);
            s.quiet(60_000);
        }
        s.not("somebody forgot it", |s| s.s.warmed().len() != 5);
        s.words("好的我們繼續", 0);
        s.shortly("they are back", |s| s.s.warmed().len() == 6);
    }

    #[test]
    fn warm_no_question_waits_for_it() {
        let stand = Stand::new(&[GOOD]);
        stand.warms(Value::Null, Some(0));
        let mut s = scene(stand);
        s.shortly("it hangs", |s| s.s.warmed().len() == 1);
        s.question(ASK);
        s.quiet(350);
        s.shortly("asked early all the same", |s| s.asked() == 1);
        s.quiet(600);
        s.shortly("the answer", |s| s.answers() == "幻覺" && !s.shown().thinking);
        s.end();
        // Nobody knows what the other one did cost: at most what it could.
        assert!(s.spent() > WHOLE + 0.001 && s.spent() < 0.1 && near(s.spent(), s.shown().cost), "{} {}", s.spent(), s.shown().cost);
    }

    #[test]
    fn warm_nothing_goes_out_that_wasnt_agreed_to() {
        for (suggestions, cloud, cards, warmed) in [(true, false, cards(), 0), (false, true, cards(), 0), (true, true, vec![], 0), (true, true, cards(), 1)] {
            let s = Stand::new(&[GOOD]);
            let agreed = Consent { told: true, transcript: true, suggestions, cloud, ..Default::default() }.agreed().unwrap();
            let helper = Helper::new("echo '{\"type\":\"ready\"}'; exec cat >/dev/null");
            let iv = Interview::with(Ok(helper.0.clone()), s.setup()(), agreed, Source::Silence, Plan { cards, ..Plan::default() }, Arc::new(|| {}));
            if warmed > 0 {
                super::super::yours::stand::until("warmed up", || s.warmed().len() == 1);
            } else {
                std::thread::sleep(Duration::from_millis(700));
            }
            iv.stop();
            assert_eq!((s.warmed().len(), s.asked().len()), (warmed, 0), "suggestions {suggestions}, cloud {cloud}");
        }
    }

    // ---- 1: silence ahead

    const PIECE: usize = (RATE / 50.0) as usize;

    /// As it comes from the Mac, in pieces of 20 ms: how loud, for how long.
    fn sound(parts: &[(f32, u32)]) -> Vec<Vec<f32>> {
        let mut n = 0;
        let mut piece = |loud: f32| {
            let one = |_| {
                n += 1;
                // No two in a row alike, so that their order shows.
                loud * (0.9 + 0.1 * (n % 997) as f32 / 997.0) * if n % 2 == 0 { 1.0 } else { -1.0 }
            };
            (0..PIECE).map(one).collect()
        };
        parts.iter().flat_map(|(loud, ms)| (0..ms / 20).map(|_| *loud)).map(&mut piece).collect()
    }

    fn secs(samples: usize) -> f64 {
        samples as f64 / RATE
    }

    #[test]
    fn ahead_the_transcriber_gets_a_second_of_silence_at_once() {
        let (mut a, mut given, mut got) = (Ahead::default(), 0, vec![]);
        for p in sound(&[(0.2, 1000), (0.0, 280)]) {
            given += p.len();
            got.extend(a.pass(&p));
            assert_eq!(got.len(), given, "not before they are quiet");
        }
        for p in sound(&[(0.0, 60)]) {
            given += p.len();
            got.extend(a.pass(&p));
        }
        let ahead = secs(got.len()) - secs(given);
        assert!((0.93..=1.001).contains(&ahead), "{ahead}");
        assert!(got[RATE as usize..].iter().all(|s| *s == 0.0));
        // Then it waits until the sound is there too.
        for p in sound(&[(0.0, 3000)]) {
            given += p.len();
            got.extend(a.pass(&p));
            let ahead = secs(got.len()) - secs(given);
            assert!((0.0..=1.001).contains(&ahead), "{ahead}");
        }
        assert_eq!(got.len(), given, "level again, and only once");
    }

    #[test]
    fn ahead_no_talk_is_lost_however_faint() {
        // Voices, one of them faint, pauses of all lengths, and a room's noise.
        let parts = [(0.2, 700), (0.0, 400), (0.3, 500), (0.0, 200), (0.2, 300), (0.0, 340), (0.005, 600), (0.2, 100), (0.003, 900), (0.0, 1500), (0.2, 600), (0.0, 700), (0.1, 60), (0.0, 2500)];
        let (mut a, mut given, mut got) = (Ahead::default(), vec![], vec![]);
        for p in sound(&parts) {
            given.extend(p.iter().copied());
            got.extend(a.pass(&p));
            let ahead = secs(got.len()) - secs(given.len());
            assert!((-1e-9..=1.001).contains(&ahead), "{ahead}");
        }
        let heard = |s: &[f32]| s.iter().copied().filter(|s| s.abs() > 0.001).collect::<Vec<_>>();
        assert!(heard(&given) == heard(&got), "{} of {}", heard(&got).len(), heard(&given).len());
        assert_eq!(given.len(), got.len(), "level in the end");
    }

    #[test]
    fn ahead_nothing_goes_into_a_faint_voice() {
        // In the middle of a word it is under 0.01 for a while.
        let mut a = Ahead::default();
        for p in sound(&[(0.018, 400), (0.006, 500), (0.018, 400)]) {
            assert!(a.pass(&p) == p);
        }
        // It is over all the same, once it is.
        assert!(sound(&[(0.0, 400)]).iter().map(|p| a.pass(p).len()).sum::<usize>() > RATE as usize);
    }

    #[test]
    fn ahead_short_pauses_stay_and_the_end_comes_no_later() {
        // A pause in the question, and then a short one between words.
        let mut a = Ahead::default();
        let send = |a: &mut Ahead, parts: &[(f32, u32)]| sound(parts).iter().flat_map(|p| a.pass(p)).collect::<Vec<_>>();
        send(&mut a, &[(0.2, 1000), (0.0, 400)]);
        assert_eq!(send(&mut a, &[(0.2, 300), (0.0, 100), (0.2, 300)]).len(), (0.7 * RATE) as usize, "the pause is there");
        // The silence it needs for the last words is there after a second.
        assert!(send(&mut a, &[(0.0, 1000)]).len() >= RATE as usize - 1);
    }

    #[test]
    fn ahead_only_after_talk() {
        for parts in [&[(0.0, 3000)][..], &[(0.004, 3000)], &[(0.02, 3000)], &[(0.2, 500), (0.0, 200), (0.2, 500), (0.0, 260), (0.2, 500)]] {
            let mut a = Ahead::default();
            for p in sound(parts) {
                assert!(a.pass(&p) == p, "{parts:?}");
            }
        }
    }

    #[test]
    fn ahead_times_stay_those_of_the_sound() {
        // Talk to 1.0, quiet to 1.5, talk to 2.5, quiet. The transcriber has
        // the second talk from 2.3 on: 0.3 s of quiet, and one ahead.
        let (mut a, mut got) = (Ahead::default(), vec![]);
        for p in sound(&[(0.2, 1000), (0.0, 500), (0.3, 1000), (0.0, 200)]) {
            got.extend(a.pass(&p));
        }
        let begins = secs(got.iter().position(|s| s.abs() > 0.25).unwrap());
        for (theirs, real) in [(0.4, 0.4), (1.0, 1.0), (begins, 1.5), (begins + 0.5, 2.0), (begins + 1.0, 2.5)] {
            // Where silence wasn't sent, words end before and begin after it.
            let is = a.real(theirs, theirs == 1.0 || theirs > begins);
            assert!((is - real).abs() < 0.05, "{theirs}: {is}, not {real}");
        }
        assert!((2.2..=2.4).contains(&begins), "{begins}");
        // In what it got ahead there was only quiet, and time doesn't go back.
        let all: Vec<f64> = (0..=36).map(|n| a.real(n as f64 / 10.0, true)).collect();
        assert!(all.windows(2).all(|w| w[0] <= w[1] + 1e-9), "{all:?}");
        assert!((0.95..=1.55).contains(&a.real(1.8, true)), "{}", a.real(1.8, true));
    }

    /// A program in the transcriber's place, or another file for a test.
    struct Helper(PathBuf);

    impl Helper {
        fn new(script: &str) -> Helper {
            use std::os::unix::fs::PermissionsExt;
            static N: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!("openwhy-pace-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
            std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
            Helper(path)
        }
    }

    impl Drop for Helper {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn wav(parts: &[(f32, u32)]) -> Helper {
        let at = Helper::new("");
        let samples: Vec<u8> = sound(parts).concat().iter().flat_map(|s| ((s * 32767.0) as i16).to_le_bytes()).collect();
        let (rate, size) = (RATE as u32, samples.len() as u32);
        let mut all = b"RIFF".to_vec();
        all.extend((36 + size).to_le_bytes());
        all.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        all.extend(rate.to_le_bytes());
        all.extend((rate * 2).to_le_bytes());
        all.extend(b"\x02\0\x10\0data");
        all.extend(size.to_le_bytes());
        all.extend(samples);
        std::fs::write(&at.0, all).unwrap();
        at
    }

    /// The transcriber writes `line` once it has had `secs` of sound.
    fn after(secs: f64, line: &str) -> Helper {
        let bytes = (secs * RATE) as usize * 4;
        Helper::new(&format!("echo '{{\"type\":\"ready\"}}'; head -c {bytes} >/dev/null; echo '{line}'; exec cat >/dev/null"))
    }

    /// The interview once something was written, and how long they had been
    /// quiet then.
    fn hears(helper: &Helper, sound: &Helper) -> (Interview, Duration) {
        let s = Stand::new(&[GOOD]);
        let agreed = Consent { told: true, transcript: true, suggestions: true, ..Default::default() }.agreed().unwrap();
        let iv = Interview::with(Ok(helper.0.clone()), s.setup()(), agreed, Source::File(sound.0.clone()), Plan::default(), Arc::new(|| {}));
        let t = Instant::now();
        loop {
            let quiet = {
                let l = iv.log();
                (!l.partial.is_empty() || !l.lines.is_empty()).then(|| l.loud.map_or(Duration::ZERO, |t| t.elapsed()))
            };
            if let Some(quiet) = quiet {
                return (iv, quiet);
            }
            assert!(t.elapsed() < Duration::from_secs(20), "it wrote nothing");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_steady_noise_is_noted_as_it_comes_in() {
        let (h, noise) = (Helper::new("echo '{\"type\":\"ready\"}'; exec cat >/dev/null"), wav(&[(0.03, 2000), (0.0, 500)]));
        let agreed = Consent { told: true, transcript: true, ..Default::default() }.agreed().unwrap();
        let iv = Interview::with(Ok(h.0.clone()), Stand::new(&[GOOD]).setup()(), agreed, Source::File(noise.0.clone()), Plan::default(), Arc::new(|| {}));
        for steady in [true, false] {
            let t = Instant::now();
            while iv.log().steady != steady {
                assert!(t.elapsed() < Duration::from_secs(20), "never {steady}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn ahead_the_words_come_before_the_sound_would_be_there() {
        // It needs 1.2 s of quiet, and that much time can't have gone by. A
        // busy Mac may be late; that it is early can't be by chance.
        let (h, s) = (after(2.2, r#"{"type":"partial","text":"你好","start":0,"end":2}"#), wav(&[(0.2, 1000), (0.0, 2000)]));
        assert!((0..5).any(|_| hears(&h, &s).1 < Duration::from_millis(1000)), "it only ever got the sound as it came");
    }

    #[test]
    fn ahead_the_log_has_the_times_of_the_sound() {
        let h = after(3.35, r#"{"type":"final","text":"第二句","start":2.3,"end":3.3}"#);
        let s = wav(&[(0.2, 1000), (0.0, 500), (0.3, 1000), (0.0, 2000)]);
        let (iv, _) = hears(&h, &s);
        let l = iv.log().lines[0].clone();
        assert!((l.start - 1.5).abs() < 0.1 && (l.end - 2.5).abs() < 0.1, "{l:?}");
    }
}
