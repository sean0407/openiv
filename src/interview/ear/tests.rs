//! What the header of `ear` promises of the engine, and of what is shipped; the
//! interview itself is in `run_tests`. Everything without `#[ignore]` runs
//! without a device, a speech model or the network. The rest needs Apple's speech
//! models and macOS's voices, on files made here: no microphone, nothing aloud.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use interview_audio::{Engine, Heard, Hearing, Span, Why};

use super::super::cards::Card;
use super::super::listen::RATE;
use super::super::yours::stand::Stand;
use super::super::{Consent, Interview, Lang, Phase, Plan, Source};
use super::{Quick, Script};

// ---- an engine that does as it is told

type Does = Box<dyn FnMut(&mut Model, &[f32]) -> Result<()> + Send>;
type Asked = Box<dyn FnMut() -> Vec<Heard> + Send>;

/// One that a test holds the strings of.
#[derive(Default)]
pub struct Model {
    /// All that it was given.
    pub got: Vec<f32>,
    /// What it says next, and once it is to finish.
    pub says: Vec<Heard>,
    pub last: Vec<Heard>,
    pub opened: Vec<interview_audio::Lang>,
    pub dropped: usize,
    /// How long these take.
    pub opens: Duration,
    pub finishes: Duration,
    pub refuses: Option<String>,
    pub crashes: bool,
    /// As an engine says it of itself.
    pub patience: Option<Duration>,
    /// It said `Ready`: each that is open is, too.
    ready: bool,
    /// Which of them got sound: if one did, the words are of that one.
    sounds: Vec<usize>,
}

#[derive(Clone, Default)]
pub struct Made {
    model: Arc<Mutex<Model>>,
    /// Asked whenever it gets sound.
    does: Arc<Mutex<Option<Does>>>,
    /// Asked for words whenever it is; what it `says` comes first.
    asked: Arc<Mutex<Option<Asked>>>,
}

struct Own {
    made: Made,
    id: usize,
    ready: bool,
}

impl Made {
    pub fn engine(&self) -> Arc<dyn Engine> {
        Arc::new(self.clone())
    }

    pub fn with(self, does: impl FnMut(&mut Model, &[f32]) -> Result<()> + Send + 'static) -> Made {
        *self.does.lock().unwrap() = Some(Box::new(does));
        self
    }

    fn when_asked(self, says: impl FnMut() -> Vec<Heard> + Send + 'static) -> Made {
        *self.asked.lock().unwrap() = Some(Box::new(says));
        self
    }

    pub fn set(&self, f: impl FnOnce(&mut Model)) {
        f(&mut self.model.lock().unwrap());
    }

    pub fn see<T>(&self, f: impl FnOnce(&Model) -> T) -> T {
        f(&self.model.lock().unwrap())
    }
}

impl Engine for Made {
    fn open(&self, lang: interview_audio::Lang) -> Result<Box<dyn Hearing>> {
        let opens = self.see(|m| m.opens);
        std::thread::sleep(opens);
        let id = {
            let mut m = self.model.lock().unwrap();
            m.opened.push(lang);
            m.opened.len()
        };
        if let Some(why) = self.see(|m| m.refuses.clone()) {
            bail!("{why}");
        }
        Ok(Box::new(Own { made: self.clone(), id, ready: false }))
    }

    fn load_timeout(&self) -> Duration {
        self.see(|m| m.patience).unwrap_or(Duration::from_secs(30))
    }

    fn words_stay(&self) -> bool {
        self.see(|m| m.patience.is_some())
    }
}

impl Hearing for Own {
    fn push(&mut self, samples: &[f32]) -> Result<()> {
        let mut m = self.made.model.lock().unwrap();
        m.got.extend(samples);
        if !m.sounds.contains(&self.id) {
            m.sounds.push(self.id);
        }
        match &mut *self.made.does.lock().unwrap() {
            Some(does) => does(&mut m, samples),
            None => Ok(()),
        }
    }

    fn poll(&mut self) -> Vec<Heard> {
        let mut m = self.made.model.lock().unwrap();
        if m.crashes {
            drop(m);
            panic!("a made-up crash");
        }
        if !m.sounds.is_empty() && !m.sounds.contains(&self.id) {
            return if m.ready && !std::mem::replace(&mut self.ready, true) { vec![Heard::Ready] } else { vec![] };
        }
        let mut says = std::mem::take(&mut m.says);
        m.ready |= says.contains(&Heard::Ready);
        if m.ready && !std::mem::replace(&mut self.ready, true) && !says.contains(&Heard::Ready) {
            says.insert(0, Heard::Ready);
        }
        drop(m);
        if let Some(asked) = &mut *self.made.asked.lock().unwrap() {
            says.extend(asked());
        }
        says
    }

    fn finish(self: Box<Self>) -> Vec<Heard> {
        let wait = self.made.see(|m| m.finishes);
        std::thread::sleep(wait);
        let mut m = self.made.model.lock().unwrap();
        let last = std::mem::take(&mut m.last);
        std::mem::take(&mut m.says).into_iter().chain(last).collect()
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        // Not poisoned by the crash.
        self.made.model.lock().unwrap_or_else(|e| e.into_inner()).dropped += 1;
    }
}

/// Uses the engine as a session does: one thread hands over sound and asks for
/// words, though a session asks less often.
struct Ear {
    hearing: Box<dyn Hearing>,
    heard: Vec<(Instant, Heard)>,
}

fn start(made: &Made, lang: Lang) -> Ear {
    Ear { hearing: Quick::new(made.engine()).open(theirs(lang)).unwrap(), heard: vec![] }
}

pub fn theirs(lang: Lang) -> interview_audio::Lang {
    if lang == Lang::Chinese { interview_audio::Lang::ZhTw } else { interview_audio::Lang::EnUs }
}

impl Ear {
    fn send(&mut self, sound: &[f32]) {
        self.hearing.push(sound).unwrap();
    }

    fn all(&mut self) -> Vec<Heard> {
        self.look();
        self.heard.iter().map(|h| h.1.clone()).collect()
    }

    fn look(&mut self) {
        let new = self.hearing.poll();
        self.heard.extend(new.into_iter().map(|h| (Instant::now(), h)));
    }

    fn finish(mut self) -> Vec<Heard> {
        let mut all = self.all();
        all.extend(self.hearing.finish());
        all
    }
}

/// The time of words, and the words.
fn said(h: &Heard) -> (&str, f64, f64) {
    match h {
        Heard::Partial(t, s) | Heard::Final(t, s) => (t, s.start, s.end),
        h => panic!("no words: {h:?}"),
    }
}

pub fn until(what: &str, mut is: impl FnMut() -> bool) {
    let t = Instant::now();
    while !is() {
        assert!(t.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub fn span(start: f64, end: f64) -> Span {
    Span { start, end }
}

/// Pieces of 20 ms: how loud, for how many ms. No two samples in a row alike.
pub fn sound(parts: &[(f32, u32)]) -> Vec<Vec<f32>> {
    let mut n = 0;
    let mut one = |loud: f32| {
        n += 1;
        loud * (0.9 + 0.1 * (n % 997) as f32 / 997.0) * if n % 2 == 0 { 1.0 } else { -1.0 }
    };
    parts.iter().flat_map(|(loud, ms)| (0..ms / 20).map(|_| *loud)).map(|loud| (0..960).map(|_| one(loud)).collect()).collect()
}

pub fn secs(samples: usize) -> f64 {
    samples as f64 / RATE
}

// ---- it is still that engine

#[test]
fn it_opens_the_language_that_was_asked_for_and_lets_go_of_it() {
    for (lang, is) in [(Lang::Chinese, interview_audio::Lang::ZhTw), (Lang::English, interview_audio::Lang::EnUs)] {
        let made = Made::default();
        let mut ear = start(&made, lang);
        assert!(made.see(|m| m.opened == [is]));
        made.set(|m| m.says = vec![Heard::Downloading, Heard::Ready]);
        until("both", || ear.all() == [Heard::Downloading, Heard::Ready]);
        drop(ear);
        until("it is let go", || made.see(|m| m.dropped == 1));
    }
}

/// `Session` asks the engine it is given, not the one inside.
#[test]
fn what_an_engine_says_of_itself_is_handed_on() {
    for patience in [None, Some(Duration::from_millis(1234))] {
        let made = Made::default();
        made.set(|m| m.patience = patience);
        let (inner, quick) = (made.engine(), Quick::new(made.engine()));
        assert_eq!((quick.load_timeout(), quick.catch_up_timeout(), quick.load_buffer(), quick.words_stay()), (inner.load_timeout(), inner.catch_up_timeout(), inner.load_buffer(), inner.words_stay()));
        assert_eq!(quick.words_stay(), patience.is_some());
    }
}

/// `LangFailed` comes without it.
#[test]
fn it_keeps_why_a_language_failed() {
    let made = Made::default();
    let quick = Quick::new(made.engine());
    assert_eq!(quick.why(Lang::English), None);
    let mut h = quick.open(theirs(Lang::English)).unwrap();
    made.set(|m| m.says = vec![Heard::Failed(Why::Failed("offline".into()))]);
    until("it fails", || h.poll().iter().any(|h| matches!(h, Heard::Failed(_))));
    assert_eq!((quick.why(Lang::English).as_deref(), quick.why(Lang::Chinese)), (Some("offline"), None));
    // Or it doesn't open at all; the last time counts.
    made.set(|m| m.refuses = Some("interview-transcriber is missing".into()));
    assert!(quick.open(theirs(Lang::English)).is_err());
    assert_eq!(quick.why(Lang::English).as_deref(), Some("interview-transcriber is missing"));
    made.set(|m| m.refuses = None);
    // It still asks the same model, and would take the next one's words.
    drop(h);
    let mut h = quick.open(theirs(Lang::Chinese)).unwrap();
    made.set(|m| m.says = vec![Heard::Failed(Why::NoModel)]);
    until("it fails", || h.poll().iter().any(|h| matches!(h, Heard::Failed(_))));
    assert_eq!(quick.why(Lang::Chinese).as_deref(), Some("no speech model for zh-TW"));
}

// ---- as fast as before

/// The silence that goes ahead (`pace`), without which the last words of a
/// question come up to a second later.
#[test]
fn silence_goes_ahead_and_the_times_are_those_of_the_sound() {
    // Talk to 1.0, quiet to 1.5, talk to 2.5.
    let made = Made::default();
    let mut ear = start(&made, Lang::Chinese);
    let mut given = 0;
    for p in sound(&[(0.2, 1000), (0.0, 280)]) {
        given += p.len();
        ear.send(&p);
    }
    until("it has all of it", || made.see(|m| m.got.len()) >= given);
    assert_eq!(made.see(|m| m.got.len()), given, "not before they are quiet");
    for p in sound(&[(0.0, 220)]) {
        given += p.len();
        ear.send(&p);
    }
    until("a second of silence", || secs(made.see(|m| m.got.len())) > secs(given) + 0.7);
    for p in sound(&[(0.3, 1000)]) {
        ear.send(&p);
    }
    until("the second talk", || made.see(|m| m.got.iter().filter(|s| s.abs() > 0.25).count()) >= 48000);
    let begins = secs(made.see(|m| m.got.iter().position(|s| s.abs() > 0.25)).unwrap());
    assert!(begins > 2.0, "{begins}");
    made.set(|m| m.says = vec![Heard::Final("第二句".into(), span(begins, begins + 1.0))]);
    until("its words", || !ear.all().is_empty());
    let all = ear.all();
    let (_, a, b) = said(&all[0]);
    assert!((a - 1.5).abs() < 0.05 && (b - 2.5).abs() < 0.05, "{a} to {b}");
}

/// The two sides, or two languages: each has its own silence ahead, and its times
/// count from its first sample.
#[test]
fn each_has_a_time_of_its_own() {
    let (one, other) = (Made::default(), Made::default());
    let (mut a, mut b) = (start(&one, Lang::Chinese), start(&other, Lang::English));
    for p in sound(&[(0.2, 1000), (0.0, 400)]) {
        a.send(&p);
    }
    for p in sound(&[(0.2, 1000)]) {
        b.send(&p);
    }
    until("both have it", || secs(one.see(|m| m.got.len())) > 1.9 && secs(other.see(|m| m.got.len())) > 0.99);
    assert_eq!(other.see(|m| m.got.len()), 48000);
    other.set(|m| m.says = vec![Heard::Partial("So".into(), span(0.25, 1.0))]);
    until("its words", || !b.all().is_empty());
    assert_eq!(b.all(), [Heard::Partial("So".into(), span(0.25, 1.0))]);
}

/// A session hands over up to 10 seconds at once when the language changes.
#[test]
fn a_big_piece_is_as_good_as_many_small_ones() {
    let parts = sound(&[(0.2, 1000), (0.0, 600), (0.3, 1000), (0.0, 1000)]);
    let [many, one] = [parts.clone(), vec![parts.concat()]].map(|pieces| {
        let made = Made::default();
        let mut ear = start(&made, Lang::Chinese);
        pieces.iter().for_each(|p| ear.send(p));
        ear.finish();
        made.see(|m| m.got.clone())
    });
    assert!(many.len() > 48000 * 4 && many == one, "{} and {}", many.len(), one.len());
}

/// What is heard is there at once, but for the wait for the rest of it (below),
/// also while no sound comes.
#[test]
fn words_dont_wait() {
    for sounds in [false, true] {
        let made = Made::default();
        let mut ear = start(&made, Lang::Chinese);
        let mut took = vec![];
        for i in 0..40 {
            if sounds {
                ear.send(&[0.1; 960]);
            }
            let t = Instant::now();
            made.set(|m| m.says = vec![Heard::Partial(format!("{i}"), span(0.0, 0.1))]);
            until("a line", || ear.all().len() > i);
            took.push(ear.heard[i].0.saturating_duration_since(t));
            std::thread::sleep(Duration::from_millis(7));
        }
        took.sort();
        assert!(took[20] < Duration::from_millis(25), "with sound: {sounds}, half take longer than {:?}", took[20]);
    }
}

/// Apple's model writes one result letter by letter, some 6 ms apart, all with
/// the same end. If `coach` looks in between, it asks early about "有什麼看",
/// takes that back for "有什麼看法", and asks 0.6 s later: seen in each round
/// with this ear, though never in the three before it.
///
/// The engine itself keeps the time: a letter is there for whoever asks from 6 ms
/// after the one before. So it doesn't matter how late this thread runs, or the
/// one that asks: whoever asks 9 ms after a letter gets the next one.
#[test]
fn letters_of_one_result_come_together() {
    #[derive(Clone, Copy)]
    enum Comes {
        /// 6 ms after the one before.
        Soon,
        /// The same, but whoever asks for it is held up beyond the 9 ms.
        SoonAskedLate,
        /// When the one before can't be waiting any more.
        Later,
    }
    use Comes::*;
    let (soon, wait) = (Duration::from_millis(6), Duration::from_millis(9));
    let plan = [("你", 1.0, Soon), ("你對", 1.0, Soon), ("你對我", 1.0, SoonAskedLate), ("你對我們", 1.0, Later), ("你", 2.0, Soon), ("你對", 2.0, SoonAskedLate), ("你對我", 2.0, Soon)];
    let mut left = plan.into_iter();
    let mut next = left.next();
    // When the last letter was given, when it was asked for the first time after
    // that, and how often since the last letter's 9 ms were over for sure.
    let (mut given, mut again, mut over) = (None::<Instant>, None::<Instant>, 0);
    let made = Made::default().when_asked(move || {
        let Some((text, end, comes)) = next else { return vec![] };
        let now = Instant::now();
        if let Some(given) = given {
            // By then the ear has noted the letter.
            let noted = *again.get_or_insert(now);
            over += (now >= noted + wait) as usize;
            match comes {
                Soon if now < given + soon => return vec![],
                // In the first of these it sees that they are over, at the latest in
                // the second it lets go of the letter.
                Later if over < 3 => return vec![],
                SoonAskedLate => std::thread::sleep((given + wait + Duration::from_millis(3)).saturating_duration_since(now)),
                _ => {}
            }
        }
        (given, again, over) = (Some(Instant::now()), None, 0);
        next = left.next();
        vec![Heard::Partial(text.into(), span(0.0, end))]
    });
    let mut ear = start(&made, Lang::Chinese);
    until("the last line", || ear.all().last().is_some_and(|h| said(h) == ("你對我", 0.0, 2.0)));
    assert_eq!(ear.all(), [("你對我", 1.0), ("你對我們", 1.0), ("你對我", 2.0)].map(|(t, end)| Heard::Partial(t.into(), span(0.0, end))));
}

/// An engine that is held up while it says "nothing yet": the 9 ms are over when it
/// has said so, but the next letter was there in time. So what counts is when it
/// was asked, not when it answered.
#[test]
fn a_slow_answer_doesnt_make_the_letters_late() {
    let begun = Instant::now();
    loop {
        let held = Arc::new(AtomicUsize::new(0));
        let (told, mut given, mut over) = (held.clone(), None::<Instant>, false);
        let made = Made::default().when_asked(move || {
            let now = Instant::now();
            let letters = match given {
                _ if over => return vec![],
                None => "你",
                Some(given) if now < given + Duration::from_millis(6) && told.swap(1, SeqCst) == 0 => {
                    std::thread::sleep((given + Duration::from_millis(12)).saturating_duration_since(now));
                    return vec![];
                }
                Some(_) => "你對",
            };
            over = given.is_some();
            given = Some(Instant::now());
            vec![Heard::Partial(letters.into(), span(0.0, 1.0))]
        });
        let mut ear = start(&made, Lang::Chinese);
        until("both letters", || ear.all().last().is_some_and(|h| said(h).0 == "你對"));
        assert_eq!(ear.all(), [Heard::Partial("你對".into(), span(0.0, 1.0))]);
        // On a busy machine it may be asked only when the next letter is there.
        if held.load(SeqCst) == 1 {
            return;
        }
        assert!(begun.elapsed() < Duration::from_secs(20), "never asked in time");
    }
}

/// Words that wait for more letters come before what ends them, and none is lost.
#[test]
fn waiting_letters_come_before_what_follows() {
    let words = Heard::Partial("最後".into(), span(0.0, 1.0));
    for next in [Heard::Final("最後一句".into(), span(0.0, 1.5)), Heard::Failed(Why::Failed("gone".into()))] {
        for at_the_end in [false, true] {
            let made = Made::default();
            let mut ear = start(&made, Lang::Chinese);
            for p in sound(&[(0.2, 2000)]) {
                ear.send(&p);
            }
            let both = vec![words.clone(), next.clone()];
            if at_the_end {
                made.set(|m| m.last = both.clone());
                assert_eq!(ear.finish(), both);
            } else {
                made.set(|m| m.says = both.clone());
                until("both", || ear.all().len() >= 2);
                assert_eq!(ear.all(), both);
            }
            assert_eq!(made.see(|m| m.got.len()), 96000, "all of the sound comes before the end");
        }
    }
}

/// What it understood until then comes first, and then why.
#[test]
fn one_that_takes_no_sound_says_so() {
    let made = Made::default().with(|m, _| {
        m.says.push(Heard::Final("最後一句".into(), span(0.0, 0.01)));
        bail!("the transcriber stopped")
    });
    let quick = Quick::new(made.engine());
    let mut h = quick.open(theirs(Lang::Chinese)).unwrap();
    let mut why = h.push(&[0.1; 960]).err().map(|e| e.to_string());
    let mut all = vec![];
    until("its words and why", || {
        all.extend(h.poll());
        if let Some(Heard::Failed(Why::Failed(w))) = all.iter().find(|h| matches!(h, Heard::Failed(_))) {
            why.get_or_insert(w.clone());
        }
        why.is_some() && !all.is_empty()
    });
    assert_eq!((said(&all[0]).0, why.as_deref()), ("最後一句", Some("the transcriber stopped")));
}

// ---- long

/// This program's memory and that of the ones it started, in MB.
fn memory() -> (f64, f64) {
    let out = std::process::Command::new("/bin/ps").args(["-axo", "pid=,ppid=,rss="]).output().unwrap();
    let me = std::process::id() as f64;
    let rows: Vec<Vec<f64>> = String::from_utf8_lossy(&out.stdout).lines().map(|l| l.split_whitespace().filter_map(|n| n.parse().ok()).collect()).collect();
    let sum = |i: usize| rows.iter().filter(|r| r.len() == 3 && r[i] == me).map(|r| r[2] / 1024.0).sum::<f64>();
    (sum(0), sum(1))
}

/// An hour in a moment: a sentence every ten seconds, 360 of them, each once, in
/// order and with its time, though two seconds of silence went ahead in each.
#[test]
fn an_hour_is_all_there() {
    let written = Arc::new(AtomicUsize::new(0));
    let (mut talking, mut from, mut at) = (0usize, 0usize, 0usize);
    let n = written.clone();
    // It writes a sentence once half a second of silence follows some talk.
    let made = Made::default().with(move |m, s| {
        m.got.clear();
        for f in s.chunks(960) {
            if f[0].abs() > 0.05 {
                if talking == 0 {
                    from = at;
                }
                talking = at + f.len();
            } else if talking > 0 && at >= talking + 24000 {
                m.says.push(Heard::Final(format!("第{}句", n.fetch_add(1, SeqCst)), span(secs(from), secs(talking))));
                talking = 0;
            }
            at += f.len();
        }
        Ok(())
    });
    let mut ear = start(&made, Lang::Chinese);
    let ten = sound(&[(0.2, 2000), (0.0, 600), (0.0, 1400), (0.0, 6000)]);
    let mut early = 0.0;
    for i in 0..360 {
        for p in &ten {
            ear.send(p);
            ear.look();
        }
        if i == 60 {
            until("ten minutes", || ear.all().len() >= 60);
            early = memory().0;
        }
    }
    let all = ear.finish();
    assert_eq!(all.len(), 360);
    for (i, l) in all.iter().enumerate() {
        let (text, a, b) = said(l);
        assert_eq!(text, format!("第{i}句"));
        assert!((a - i as f64 * 10.0).abs() < 0.05 && (b - i as f64 * 10.0 - 2.0).abs() < 0.05, "{i}: {a} to {b}");
    }
    let late = memory().0;
    assert!(late < early * 1.2 + 20.0, "{early:.0} MB after ten minutes, {late:.0} after an hour");
}

// ---- what is built and shipped

#[test]
fn one_revision_and_no_folder() {
    let toml = include_str!("../../../Cargo.toml");
    let line = toml.lines().find(|l| l.starts_with("interview-audio")).expect("the dependency");
    let rev = line.split("rev = \"").nth(1).and_then(|r| r.split('"').next()).expect("a revision");
    assert!(rev.len() == 40 && rev.chars().all(|c| c.is_ascii_hexdigit()), "{line}");
    assert!(line.contains("git = \"https://") && !line.contains("path") && !line.contains("branch"), "{line}");
    assert!(include_str!("../../../Cargo.lock").contains(&format!("interview-audio?rev={rev}#{rev}")), "Cargo.lock has another one");
    assert!(!toml.contains("[patch"), "a patch would take its place");
}

#[test]
fn the_app_takes_the_new_program_along_signed_and_the_licenses() {
    let script = include_str!("../../../scripts/build-app.sh");
    let lines: Vec<&str> = script.lines().map(str::trim).collect();
    let copies = lines.iter().any(|l| l.starts_with("cp ") && l.contains("release/interview-transcriber\"") && l.contains("Contents/MacOS/"));
    let signs = lines.iter().position(|l| l.starts_with("sign ") && l.contains("Contents/MacOS/interview-transcriber"));
    let whole = lines.iter().position(|l| l.starts_with("sign --identifier \"$ID\" "));
    assert!(copies, "it isn't copied");
    assert!(signs.is_some() && signs < whole, "each signature seals what it contains");
    // The practice's voice is still in this one.
    assert!(script.contains("release/openwhy-transcriber\""));
    assert!(script.contains("cp LICENSE-MIT LICENSE-APACHE"));
}

/// The files here as they are built, without tests and comments. One that is gone
/// has nothing in it.
fn code(name: &str) -> String {
    let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(name);
    let all = std::fs::read_to_string(at).unwrap_or_default();
    let code = all.split("#[cfg(test)]\nmod tests").next().unwrap();
    let code = if name == "interview/ear.rs" { code.split("#[cfg(test)]").next().unwrap() } else { code };
    code.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

/// The sound is never written down: what has it has nothing to do with files.
#[test]
fn no_sound_goes_to_a_file() {
    assert!(code("interview/ear.rs").contains("fn run("));
    for name in ["interview/ear.rs", "interview/listen.rs", "interview/own.rs", "interview/pace.rs"] {
        for no in ["fs::", "File::", "temp_dir", "OpenOptions", ".wav"] {
            let code = code(name);
            let found = code.lines().find(|l| l.contains(no));
            assert!(found.is_none(), "{name}: {found:?}");
        }
    }
}

/// The App has only this way to words: the old one is gone, and nobody listens
/// to the Mac beside it.
#[test]
fn an_interview_listens_with_it() {
    let code_of = code;
    let code = code_of("interview/mod.rs");
    assert!(code.contains("engine::apple()"), "nobody asks for Apple's");
    assert!(code.contains("ear::run(") && code.contains("ear::Real"), "it isn't used");
    for old in ["struct Ear", "fn write(mut input: ChildStdin", "fn feed(", "fn change_language(", "SystemSound"] {
        assert!(!code.contains(old), "still there: {old}");
    }
    assert!(!code_of("interview/listen.rs").contains("SCStream::") && !code_of("interview/own.rs").contains("struct Gate"));
}

/// A recording has a stream of its own: neither knows of the other.
#[test]
fn a_recording_has_nothing_to_do_with_it() {
    for name in ["screen.rs", "mixer.rs", "record.rs"] {
        let code = code(name);
        assert!(!code.is_empty() && !code.contains("interview_audio") && !code.contains("interview::"), "{name}");
    }
    let ear = code("interview/ear.rs");
    for no in ["crate::screen", "crate::mixer", "crate::record"] {
        assert!(!ear.contains(no), "{no}");
    }
}

// ---- with Apple's model

/// Questions as they come in interviews, in both languages.
const ASKED: [(Lang, &str); 12] = [
    (Lang::Chinese, "你怎麼處理模型的幻覺問題？"),
    (Lang::Chinese, "請說明你如何排定門市的班表？"),
    (Lang::Chinese, "你遇過最難溝通的客戶是誰，後來怎麼解決？"),
    (Lang::Chinese, "為什麼想離開現在的公司？"),
    (Lang::Chinese, "如果新人連續三天遲到，你會怎麼做？"),
    (Lang::Chinese, "你在上一個專案負責哪些部分？"),
    (Lang::Chinese, "你怎麼決定先做哪一件事？"),
    (Lang::Chinese, "你對我們的產品有什麼看法？"),
    (Lang::English, "How do you handle a customer who is angry?"),
    (Lang::English, "What was the hardest project you worked on last year?"),
    (Lang::English, "Why do you want to leave your current company?"),
    (Lang::English, "How would you explain a delay to your manager?"),
];

pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Folder {
        static N: AtomicUsize = AtomicUsize::new(0);
        let at = std::env::temp_dir().join(format!("openwhy-ear-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
        std::fs::create_dir_all(&at).unwrap();
        Folder(at)
    }

    /// macOS's voice, into a file.
    fn says(&self, i: usize) -> PathBuf {
        let (lang, text) = ASKED[i % ASKED.len()];
        let at = self.0.join(format!("{}.aiff", i % ASKED.len()));
        if !at.exists() {
            let voice = if lang == Lang::Chinese { "Meijia" } else { "Samantha" };
            assert!(std::process::Command::new("/usr/bin/say").args(["-v", voice, "-o"]).arg(&at).arg(text).status().unwrap().success());
        }
        at
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn samples(at: &Path) -> Vec<f32> {
    super::super::read_file(at).unwrap()
}

/// Its program is looked for beside this one, which a test isn't.
fn apple() -> Arc<dyn Engine> {
    let me = std::env::current_exe().unwrap().canonicalize().unwrap();
    let beside = me.with_file_name("interview-transcriber");
    if !beside.exists() {
        let built = me.ancestors().skip(2).map(|d| d.join("interview-transcriber")).find(|p| p.is_file()).expect("interview-audio is built");
        std::fs::copy(built, beside).unwrap();
    }
    interview_audio::engine::apple()
}

/// As the App starts one: `paid` with what `start` gives it. Once that is an
/// engine, this only compiles with `apple()`; the measurements stay as they are.
pub fn as_the_app(setup: super::super::coach::Setup, source: Source, plan: Plan) -> Interview {
    let agreed = Consent { told: true, transcript: true, suggestions: true, cloud: true, ..Consent::default() }.agreed().unwrap();
    Interview::paid(apple(), setup, agreed, source, plan, Arc::new(|| {}), PathBuf::new(), None)
}

fn plan(lang: Lang) -> Plan {
    Plan { cards: vec![Card { title: "門市".into(), points: "班表提前兩週公布\n客訴兩天內回覆".into(), ..Card::default() }], lang, ..Plan::default() }
}

/// Seconds from the end of a question to its last words and to the call for an
/// answer, measured on 28 December 2026 with openwhy-transcriber on an Apple
/// M-series Mac: the middle and the slowest of the twelve.
/// Of three rounds; their middles were 0.313 to 0.318 and 0.342 to 0.346.
const BEFORE: [(f64, f64); 2] = [(0.318, 0.333), (0.345, 0.390)];
/// How much later the middle may be, and any single question than the slowest was.
/// `coach` looks every 50 ms, so a call may be one look later by chance; more than
/// that is slower, for however few questions. Agreed for now, not for good.
const LATER: [(f64, f64); 2] = [(0.02, 0.05), (0.05, 0.05)];

/// Alone on the Mac: `heavy.py --alone`.
#[test]
#[ignore = "needs Apple's speech models and macOS's voices, and a Mac with nothing else to do; three minutes"]
fn from_the_end_of_a_question_to_the_call() {
    let folder = Folder::new();
    let mut took = [vec![], vec![]];
    for (i, (lang, text)) in ASKED.iter().enumerate() {
        let stand = Stand::new(&["Q: 門市\n- [1] 班表提前兩週公布\n"]);
        let iv = as_the_app(stand.setup()(), Source::File(folder.says(i)), plan(*lang));
        let (mut calls, mut words, mut had, mut seen) = (None, None, 0, String::new());
        until("the question is over", || {
            let (asked, now) = (stand.asked().len(), Instant::now());
            let log = iv.log();
            assert!(!matches!(log.phase, Phase::Ended(Some(_))), "{:?}", log.phase);
            if asked > had {
                (calls, had) = (Some(now), asked);
            }
            let said: String = log.text().chars().filter(|c| c.is_alphanumeric()).collect();
            if said != seen {
                (words, seen) = (Some(now), said);
            }
            log.loud.is_some_and(|l| l.elapsed() > Duration::from_secs(4))
        });
        let loud = iv.log().loud.unwrap();
        let since = |t: Option<Instant>| t.unwrap_or_else(|| panic!("nothing for {text}: {seen}")).saturating_duration_since(loud).as_secs_f64();
        let (w, c) = (since(words), since(calls));
        println!("{w:.3}\t{c:.3}\t{had}\t{seen}");
        took[0].push(w);
        took[1].push(c);
        iv.stop();
    }
    let mut slower = vec![];
    for (((name, all), before), later) in ["last words", "call"].iter().zip(&mut took).zip(BEFORE).zip(LATER) {
        for (took, (_, text)) in all.iter().zip(ASKED) {
            if *took > before.1 + later.1 {
                slower.push(format!("{name}: {took:.3} s for {text}"));
            }
        }
        all.sort_by(f64::total_cmp);
        let (middle, most) = ((all[5] + all[6]) / 2.0, all[11]);
        println!("{name}: middle {middle:.3} s, slowest {most:.3} s; before {:.3} and {:.3}", before.0, before.1);
        if middle > before.0 + later.0 {
            slower.push(format!("{name}: {middle:.3} s in the middle"));
        }
    }
    assert!(slower.is_empty(), "slower than before: {slower:#?}");
}

/// Everything that `engine` writes down of `sound`, as fast as it takes it: the
/// words, and when.
fn writes(engine: &Arc<dyn Engine>, lang: Lang, sound: &[f32]) -> Vec<(String, f64, f64)> {
    let mut ear = Ear { hearing: Quick::new(engine.clone()).open(theirs(lang)).unwrap(), heard: vec![] };
    until("ready", || ear.all().contains(&Heard::Ready));
    for p in sound.chunks(960) {
        while ear.hearing.push(p).is_err() {
            std::thread::sleep(Duration::from_millis(5));
        }
        ear.look();
    }
    let terms = super::super::Terms::default();
    ear.finish().iter().filter(|h| matches!(h, Heard::Final(..))).map(|h| said(h)).map(|(t, a, b)| (terms.fix(t).trim().to_string(), a, b)).filter(|l| !l.0.is_empty()).collect()
}

/// openwhy-transcriber still writes down what it always did, until the voice has
/// a program of its own.
#[test]
#[ignore = "needs Apple's speech models and macOS's voices"]
fn the_same_words_at_the_same_times_as_before() {
    let folder = Folder::new();
    let old: Arc<dyn Engine> = Arc::new(Script(super::super::transcriber().unwrap()));
    let new = apple();
    for (i, (lang, text)) in ASKED.iter().enumerate() {
        // Twice, with a pause that gets silence ahead.
        let one = samples(&folder.says(i));
        let sound = [&one[..], &[0.0; 72000], &one, &[0.0; 96000]].concat();
        let [a, b] = [&old, &new].map(|e| writes(e, *lang, &sound));
        println!("{b:?}");
        assert!(!a.is_empty(), "{text}");
        assert_eq!(a.iter().map(|l| &l.0).collect::<Vec<_>>(), b.iter().map(|l| &l.0).collect::<Vec<_>>(), "{text}");
        assert!(a.iter().zip(&b).all(|(a, b)| (a.1 - b.1).abs() < 0.05 && (a.2 - b.2).abs() < 0.05), "{a:?} {b:?}");
    }
}

/// The same sound at the same moment to both, at the speed of talk: the last
/// words of a question are there as soon as they were. This compares better than
/// two measurements on two days.
#[test]
#[ignore = "needs Apple's speech models and macOS's voices; two minutes"]
fn the_last_words_as_soon_as_before() {
    let folder = Folder::new();
    let engines: [Arc<dyn Engine>; 2] = [Arc::new(Script(super::super::transcriber().unwrap())), apple()];
    let mut later = vec![];
    for (i, (lang, text)) in ASKED.iter().enumerate() {
        let mut ears = engines.each_ref().map(|e| Ear { hearing: Quick::new(e.clone()).open(theirs(*lang)).unwrap(), heard: vec![] });
        until("both are ready", || ears.iter_mut().all(|e| e.all().contains(&Heard::Ready)));
        let sound = [samples(&folder.says(i)), vec![0.0; 48000 * 3]].concat();
        let began = Instant::now();
        for (n, p) in sound.chunks(960).enumerate() {
            let next = began + Duration::from_millis(20) * n as u32;
            while Instant::now() < next {
                ears.iter_mut().for_each(Ear::look);
                std::thread::sleep(Duration::from_millis(1));
            }
            // Neither is always the first.
            for e in 0..2 {
                ears[(e + n) % 2].send(p);
            }
        }
        // When all letters were there for the first time, and then stayed.
        let [old, new] = ears.map(|ear| {
            let (mut done, mut had, mut at) = (String::new(), String::new(), None);
            for (t, h) in &ear.heard {
                let all: String = match h {
                    Heard::Final(text, _) => {
                        done += text;
                        done.clone()
                    }
                    Heard::Partial(text, _) => format!("{done}{text}"),
                    _ => continue,
                };
                let all: String = all.chars().filter(|c| c.is_alphanumeric()).collect();
                if all != had {
                    (had, at) = (all, Some(*t));
                }
            }
            at.unwrap_or_else(|| panic!("nothing for {text}")).duration_since(began).as_secs_f64()
        });
        println!("{old:.3}\t{new:.3}\t{:+.3}\t{text}", new - old);
        later.push(new - old);
    }
    later.sort_by(f64::total_cmp);
    let middle = (later[5] + later[6]) / 2.0;
    println!("middle {middle:+.3} s, most {:+.3} s", later[11]);
    assert!(middle < 0.03 && later[10] < 0.15, "it is slower than before");
}

/// How much later two may be ready than one, in the middle: with a microphone an
/// interview only begins once both are.
const BOTH: f64 = 0.3;

/// Seconds until so many engines are ready that are opened at the same moment, and
/// how many MB each program called `name` has then. Its model may be in memory of
/// macOS's own, which doesn't count here.
fn opens(engine: &Arc<dyn Engine>, lang: Lang, many: usize, name: &str) -> (f64, Vec<f64>) {
    let together = Arc::new(std::sync::Barrier::new(many));
    let all: Vec<_> = (0..many)
        .map(|_| {
            let (engine, together) = (engine.clone(), together.clone());
            std::thread::spawn(move || -> Result<(f64, Box<dyn Hearing>)> {
                together.wait();
                let t = Instant::now();
                let mut hearing = engine.open(theirs(lang))?;
                while t.elapsed() < Duration::from_secs(30) {
                    for h in hearing.poll() {
                        match h {
                            Heard::Ready => return Ok((t.elapsed().as_secs_f64(), hearing)),
                            Heard::Failed(why) => bail!("{why:?}"),
                            Heard::Downloading => bail!("the model has to be there before"),
                            _ => {}
                        }
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                bail!("not ready after 30 s")
            })
        })
        .collect();
    let all: Vec<_> = all.into_iter().map(|t| t.join().unwrap().unwrap_or_else(|e| panic!("one of {many} for {lang:?} never got ready: {e:#}"))).collect();
    let took = all.iter().map(|a| a.0).fold(0.0, f64::max);
    let mb = programs(name);
    drop(all);
    until("the programs are gone", || programs(name).is_empty());
    (took, mb)
}

/// The memory of each program of that name that this one started, in MB.
fn programs(name: &str) -> Vec<f64> {
    let out = std::process::Command::new("/bin/ps").args(["-axo", "ppid=,rss=,comm="]).output().unwrap();
    let me = std::process::id().to_string();
    let its = |l: &str| {
        let mut parts = l.split_whitespace();
        let (parent, kb) = (parts.next()?, parts.next()?.parse::<f64>().ok()?);
        (parent == me && l.ends_with(name)).then_some(kb / 1024.0)
    };
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| its(l.trim_end())).collect()
}

/// The middle and the most.
fn middle(all: &[f64]) -> (f64, f64) {
    let mut all = all.to_vec();
    all.sort_by(f64::total_cmp);
    let n = all.len();
    ((all[(n - 1) / 2] + all[n / 2]) / 2.0, all[n - 1])
}

/// One and two of them in turn, neither always the first, ten times; and once
/// before that, which is told but doesn't count. Prints it, and returns how much
/// later two are ready.
fn one_and_two(engine: &Arc<dyn Engine>, lang: Lang, name: &str) -> f64 {
    let (mut took, mut mb) = ([vec![], vec![]], vec![]);
    for round in 0..=10 {
        let mut now = [0.0; 2];
        for i in [round % 2, 1 - round % 2] {
            let (secs, each) = opens(engine, lang, i + 1, name);
            assert_eq!(each.len(), i + 1, "programs called {name}");
            now[i] = secs;
            if round > 0 {
                took[i].push(secs);
                if i == 1 {
                    mb.push(each);
                }
            }
        }
        let what = if round == 0 { "first round, doesn't count".into() } else { format!("round {round}") };
        println!("{lang:?}, {what}: one {:.3} s, two {:.3} s", now[0], now[1]);
    }
    let [one, two] = [&took[0], &took[1]].map(|t| middle(t));
    let later = two.0 - one.0;
    println!("{lang:?}: one: middle {:.3} s, slowest {:.3} s; two: middle {:.3} s, slowest {:.3} s; two are later by {later:+.3} s in the middle, {:+.3} s at the slowest", one.0, one.1, two.0, two.1, two.1 - one.1);
    let sums: Vec<f64> = mb.iter().map(|m| m.iter().sum()).collect();
    let [a, b] = [0, 1].map(|i| middle(&mb.iter().map(|m| m[i]).collect::<Vec<_>>()).0);
    println!("{lang:?}: MB of the two programs: middle {a:.0} and {b:.0}, together {:.0}, at most {:.0}", middle(&sums).0, middle(&sums).1);
    later
}

/// Alone on the Mac: `heavy.py --alone`. After a restart macOS has to load the model
/// for the first time: that shows in the first round, if somebody restarts it.
#[test]
#[ignore = "needs Apple's speech models, and a Mac with nothing else to do; two minutes"]
fn how_long_two_take_to_be_ready() {
    let engine = apple();
    let later = [Lang::Chinese, Lang::English].map(|lang| (lang, one_and_two(&engine, lang, "interview-transcriber")));
    assert!(later.iter().all(|l| l.1 <= BOTH), "two take over {BOTH} s longer than one: {later:.3?}");
}

/// Minutes from OPENWHY_TALK_MINUTES, or an hour: a question every few seconds at
/// the speed of talk, through a whole interview with a stand-in for Claude.
/// Nothing ends, no question is missing, and after ten minutes (a sixth of it,
/// if shorter) it takes at most a fifth more memory.
#[test]
#[ignore = "takes an hour, or OPENWHY_TALK_MINUTES; needs Apple's speech model and macOS's voice"]
fn an_hour_of_questions() {
    let minutes: f64 = std::env::var("OPENWHY_TALK_MINUTES").map_or(60.0, |m| m.parse().unwrap());
    let folder = Folder::new();
    // Chinese only: it stays in one language.
    let talk: Vec<Vec<f32>> = (0..8).map(|i| samples(&folder.says(i))).collect();
    let (mut sound, mut begins) = (vec![0.0f32; 48000], vec![]);
    while secs(sound.len()) < minutes * 60.0 {
        begins.push(secs(sound.len()));
        let n = begins.len();
        sound.extend(&talk[(n - 1) % 8]);
        sound.extend(vec![0.0; 48000 * [2, 4, 3, 7][n % 4]]);
    }
    let wav = folder.0.join("talk.wav");
    write_wav(&wav, &sound);
    let long = secs(sound.len());
    drop(sound);
    let stand = Stand::new(&["Q: 門市\n- [1] 班表提前兩週公布\n"]);
    let iv = as_the_app(stand.setup()(), Source::File(wav), plan(Lang::Chinese));
    until("it listens", || iv.log().phase == Phase::Listening);
    let (t, mut early, mut told) = (Instant::now(), None, 0);
    while !iv.is_over() {
        std::thread::sleep(Duration::from_millis(200));
        let at = t.elapsed().as_secs_f64();
        if early.is_none() && at > (minutes * 10.0).min(600.0) {
            early = Some(memory());
        }
        if at as usize / 60 > told {
            told = at as usize / 60;
            println!("{told} min: {:?} MB, {} lines, {} calls", memory(), iv.log().lines.len(), stand.asked().len());
        }
        if at > long + 1.0 {
            break;
        }
    }
    let (early, late) = (early.expect("it was too short"), memory());
    assert!(!iv.is_over(), "{:?}", iv.log().phase);
    iv.stop();
    until("it is over", || iv.is_over());
    let log = iv.log();
    assert_eq!(log.phase, Phase::Ended(None));
    let missing: Vec<f64> = begins.iter().copied().filter(|b| !log.lines.iter().any(|l| l.start < b + 2.0 && l.end > b + 0.5)).collect();
    println!("{} questions, {} missing; MB {early:?} and then {late:?}", begins.len(), missing.len());
    assert!(missing.is_empty(), "nothing at {missing:?}");
    assert!(late.0 < early.0 * 1.2 && late.1 < early.1 * 1.2, "MB {early:?}, then {late:?}");
}

/// 16 bits, mono, at `RATE`.
pub fn write_wav(at: &Path, sound: &[f32]) {
    let data: Vec<u8> = sound.iter().flat_map(|s| ((s * 32767.0) as i16).to_le_bytes()).collect();
    let mut all = b"RIFF".to_vec();
    all.extend((36 + data.len() as u32).to_le_bytes());
    all.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    all.extend((RATE as u32).to_le_bytes());
    all.extend((RATE as u32 * 2).to_le_bytes());
    all.extend(b"\x02\0\x10\0data");
    all.extend((data.len() as u32).to_le_bytes());
    all.extend(data);
    std::fs::write(at, all).unwrap();
}
