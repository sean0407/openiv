//! What the header of `ear` promises. Everything without `#[ignore]` runs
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
use super::super::{Consent, Interview, Lang, Line, Log, Phase, Plan, Source};
use super::{Ear, Script};

// ---- an engine that does as it is told

type Does = Box<dyn FnMut(&mut Model, &[f32]) -> Result<()> + Send>;

/// One that a test holds the strings of.
#[derive(Default)]
struct Model {
    /// All that it was given.
    got: Vec<f32>,
    /// What it says next, and once it is to finish.
    says: Vec<Heard>,
    last: Vec<Heard>,
    opened: Vec<interview_audio::Lang>,
    dropped: usize,
    /// How long these take.
    opens: Duration,
    finishes: Duration,
    refuses: Option<String>,
    crashes: bool,
}

#[derive(Clone, Default)]
struct Made {
    model: Arc<Mutex<Model>>,
    /// Asked whenever it gets sound.
    does: Arc<Mutex<Option<Does>>>,
}

struct Own(Made);

impl Made {
    fn engine(&self) -> Arc<dyn Engine> {
        Arc::new(self.clone())
    }

    fn with(self, does: impl FnMut(&mut Model, &[f32]) -> Result<()> + Send + 'static) -> Made {
        *self.does.lock().unwrap() = Some(Box::new(does));
        self
    }

    fn set(&self, f: impl FnOnce(&mut Model)) {
        f(&mut self.model.lock().unwrap());
    }

    fn see<T>(&self, f: impl FnOnce(&Model) -> T) -> T {
        f(&self.model.lock().unwrap())
    }
}

impl Engine for Made {
    fn open(&self, lang: interview_audio::Lang) -> Result<Box<dyn Hearing>> {
        let opens = self.see(|m| m.opens);
        std::thread::sleep(opens);
        self.set(|m| m.opened.push(lang));
        if let Some(why) = self.see(|m| m.refuses.clone()) {
            bail!("{why}");
        }
        Ok(Box::new(Own(self.clone())))
    }
}

impl Hearing for Own {
    fn push(&mut self, samples: &[f32]) -> Result<()> {
        let mut m = self.0.model.lock().unwrap();
        m.got.extend(samples);
        match &mut *self.0.does.lock().unwrap() {
            Some(does) => does(&mut m, samples),
            None => Ok(()),
        }
    }

    fn poll(&mut self) -> Vec<Heard> {
        let mut m = self.0.model.lock().unwrap();
        if m.crashes {
            drop(m);
            panic!("a made-up crash");
        }
        std::mem::take(&mut m.says)
    }

    fn finish(self: Box<Self>) -> Vec<Heard> {
        let wait = self.0.see(|m| m.finishes);
        std::thread::sleep(wait);
        let mut m = self.0.model.lock().unwrap();
        let last = std::mem::take(&mut m.last);
        std::mem::take(&mut m.says).into_iter().chain(last).collect()
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        // Not poisoned by the crash.
        self.0.model.lock().unwrap_or_else(|e| e.into_inner()).dropped += 1;
    }
}

/// The lines, and when each came.
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<(Instant, serde_json::Value)>>>);

impl Lines {
    fn all(&self) -> Vec<serde_json::Value> {
        self.0.lock().unwrap().iter().map(|l| l.1.clone()).collect()
    }

    fn kinds(&self) -> Vec<String> {
        self.all().iter().map(|l| l["type"].as_str().unwrap().to_string()).collect()
    }
}

fn start(made: &Made, lang: Lang) -> (Ear, Lines) {
    let lines = Lines::default();
    let to = lines.0.clone();
    let ear = Ear::start(&made.engine(), 0, lang, move |l| to.lock().unwrap().push((Instant::now(), serde_json::from_str(l).expect("a line is JSON")))).unwrap();
    (ear, lines)
}

fn until(what: &str, mut is: impl FnMut() -> bool) {
    let t = Instant::now();
    while !is() {
        assert!(t.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn span(start: f64, end: f64) -> Span {
    Span { start, end }
}

/// Pieces of 20 ms: how loud, for how many ms. No two samples in a row alike.
fn sound(parts: &[(f32, u32)]) -> Vec<Vec<f32>> {
    let mut n = 0;
    let mut one = |loud: f32| {
        n += 1;
        loud * (0.9 + 0.1 * (n % 997) as f32 / 997.0) * if n % 2 == 0 { 1.0 } else { -1.0 }
    };
    parts.iter().flat_map(|(loud, ms)| (0..ms / 20).map(|_| *loud)).map(|loud| (0..960).map(|_| one(loud)).collect()).collect()
}

fn secs(samples: usize) -> f64 {
    samples as f64 / RATE
}

// ---- the same lines as before

#[test]
fn the_log_understands_what_it_writes() {
    let made = Made::default();
    made.set(|m| m.says = vec![Heard::Downloading, Heard::Ready, Heard::Partial("你怎麼處理".into(), span(0.0, 1.0)), Heard::Final("你怎麼處理幻覺？".into(), span(0.5, 2.0))]);
    let (_ear, lines) = start(&made, Lang::Chinese);
    until("four lines", || lines.all().len() == 4);
    let mut log = Log::default();
    let mut phases = vec![];
    for l in lines.all() {
        log.take(&l.to_string(), None);
        phases.push((log.phase.clone(), log.partial.clone()));
    }
    let on = |s: &str| (Phase::Listening, s.to_string());
    assert_eq!(phases, [(Phase::Downloading, String::new()), on(""), on("你怎麼處理"), on("")]);
    assert_eq!(log.lines, [Line { text: "你怎麼處理幻覺？".into(), start: 0.5, end: 2.0, ..Line::default() }]);
}

#[test]
fn it_opens_the_language_that_was_asked_for() {
    for (lang, is) in [(Lang::Chinese, interview_audio::Lang::ZhTw), (Lang::English, interview_audio::Lang::EnUs)] {
        let made = Made::default();
        let (ear, _) = start(&made, lang);
        until("opened", || made.see(|m| m.opened == [is]));
        assert_eq!((ear.id, ear.lang), (0, lang));
    }
}

// ---- as fast as before

/// The silence that goes ahead (`pace`), without which the last words of a
/// question come up to a second later.
#[test]
fn silence_goes_ahead_and_the_times_are_those_of_the_sound() {
    // Talk to 1.0, quiet to 1.5, talk to 2.5.
    let made = Made::default();
    let (ear, lines) = start(&made, Lang::Chinese);
    let mut given = 0;
    for p in sound(&[(0.2, 1000), (0.0, 280)]) {
        given += p.len();
        ear.send(&p).unwrap();
    }
    until("it has all of it", || made.see(|m| m.got.len()) >= given);
    assert_eq!(made.see(|m| m.got.len()), given, "not before they are quiet");
    for p in sound(&[(0.0, 220)]) {
        given += p.len();
        ear.send(&p).unwrap();
    }
    until("a second of silence", || secs(made.see(|m| m.got.len())) > secs(given) + 0.7);
    for p in sound(&[(0.3, 1000)]) {
        ear.send(&p).unwrap();
    }
    until("the second talk", || made.see(|m| m.got.iter().filter(|s| s.abs() > 0.25).count()) >= 48000);
    let begins = secs(made.see(|m| m.got.iter().position(|s| s.abs() > 0.25)).unwrap());
    assert!(begins > 2.0, "{begins}");
    made.set(|m| m.says = vec![Heard::Final("第二句".into(), span(begins, begins + 1.0))]);
    until("its words", || !lines.all().is_empty());
    let l = &lines.all()[0];
    let (a, b) = (l["start"].as_f64().unwrap(), l["end"].as_f64().unwrap());
    assert!((a - 1.5).abs() < 0.05 && (b - 2.5).abs() < 0.05, "{a} to {b}");
}

/// Two ears, as when the language changes: each has its own silence ahead, and
/// its times count from its first sample.
#[test]
fn each_ear_has_a_time_of_its_own() {
    let (one, other) = (Made::default(), Made::default());
    let (a, _) = start(&one, Lang::Chinese);
    for p in sound(&[(0.2, 1000), (0.0, 400)]) {
        a.send(&p).unwrap();
    }
    let (b, lines) = start(&other, Lang::English);
    for p in sound(&[(0.2, 1000)]) {
        b.send(&p).unwrap();
    }
    until("both have it", || secs(one.see(|m| m.got.len())) > 1.9 && secs(other.see(|m| m.got.len())) > 0.99);
    assert_eq!(other.see(|m| m.got.len()), 48000);
    other.set(|m| m.says = vec![Heard::Partial("So".into(), span(0.25, 1.0))]);
    until("its words", || !lines.all().is_empty());
    assert_eq!((lines.all()[0]["start"].as_f64(), lines.all()[0]["end"].as_f64()), (Some(0.25), Some(1.0)));
}

/// What is heard is there at once, but for the wait for the rest of it (below),
/// also while no sound comes.
#[test]
fn words_dont_wait() {
    for sounds in [false, true] {
        let made = Made::default();
        let (ear, lines) = start(&made, Lang::Chinese);
        until("opened", || made.see(|m| m.opened.len() == 1));
        let mut took = vec![];
        for i in 0..40 {
            if sounds {
                ear.send(&[0.1; 960]).unwrap();
            }
            let t = Instant::now();
            made.set(|m| m.says = vec![Heard::Partial(format!("{i}"), span(0.0, 0.1))]);
            until("a line", || lines.all().len() > i);
            took.push(lines.0.lock().unwrap()[i].0.saturating_duration_since(t));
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
#[test]
fn letters_of_one_result_come_together() {
    let made = Made::default();
    let (_ear, lines) = start(&made, Lang::Chinese);
    until("opened", || made.see(|m| m.opened.len() == 1));
    let said = ["你", "你對", "你對我"];
    for (n, end) in [1.0, 2.0].into_iter().enumerate() {
        for t in said {
            made.set(|m| m.says.push(Heard::Partial(t.into(), span(0.0, end))));
            std::thread::sleep(Duration::from_millis(5));
        }
        until("a line", || lines.all().len() > n);
    }
    std::thread::sleep(Duration::from_millis(40));
    let all: Vec<_> = lines.all().iter().map(|l| (l["text"].as_str().unwrap().to_string(), l["end"].as_f64().unwrap())).collect();
    assert_eq!(all, [("你對我".to_string(), 1.0), ("你對我".to_string(), 2.0)]);
}

// ---- nobody waits for it

/// The thread that hands over the sound also stops the capture.
#[test]
fn neither_starting_nor_sending_ever_waits() {
    let made = Made::default().with(|_, _| {
        std::thread::sleep(Duration::from_secs(1));
        Ok(())
    });
    made.set(|m| m.opens = Duration::from_millis(1500));
    let t = Instant::now();
    let (ear, _) = start(&made, Lang::Chinese);
    let mut longest = t.elapsed();
    // Ten seconds of sound wait, no more; and then it says so.
    let mut full = None;
    for i in 0..2000 {
        let t = Instant::now();
        let r = ear.send(&[0.1; 960]);
        longest = longest.max(t.elapsed());
        assert!(longest < Duration::from_millis(200), "it waited for {longest:?}");
        if let Err(e) = r {
            full = Some((i, e.to_string()));
            break;
        }
    }
    let (many, why) = full.expect("40 seconds waited for it and nobody was told");
    assert!((450..=600).contains(&many) && why == "the transcriber doesn't keep up", "{many}: {why}");
    let t = Instant::now();
    drop(ear);
    assert!(t.elapsed() < Duration::from_millis(500), "dropping took {:?}", t.elapsed());
}

/// All sound from before it was ready is heard, in its order.
#[test]
fn sound_that_comes_while_it_opens_is_kept() {
    let made = Made::default();
    made.set(|m| m.opens = Duration::from_millis(400));
    let (mut ear, _) = start(&made, Lang::Chinese);
    let all = sound(&[(0.2, 5000)]);
    for p in &all {
        ear.send(p).unwrap();
    }
    ear.finish().unwrap();
    assert!(made.see(|m| m.got == all.concat()));
}

// ---- when it goes wrong

/// The first reason counts, what was understood before still comes, and `check`
/// knows it too.
#[test]
fn a_failure_is_told_once_and_after_the_words() {
    let cases: [(Why, &str); 2] = [(Why::Failed("gone".into()), "gone"), (Why::NoModel, "no speech model for zh-TW")];
    for (why, text) in cases {
        let made = Made::default();
        let (mut ear, lines) = start(&made, Lang::Chinese);
        assert!(ear.check().is_ok());
        made.set(|m| m.says = vec![Heard::Ready, Heard::Final("好".into(), span(0.0, 0.5)), Heard::Failed(why.clone()), Heard::Failed(Why::Failed("later".into()))]);
        until("it says so", || lines.all().len() >= 3);
        until("check knows", || ear.check().is_err());
        assert_eq!(ear.check().unwrap_err().to_string(), text);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(lines.kinds(), ["ready", "final", "error"]);
        assert_eq!(lines.all()[2]["text"], text);
        assert!(ear.finish().is_err());
    }
}

#[test]
fn an_engine_that_doesnt_open_or_takes_no_sound_is_told() {
    let made = Made::default();
    made.set(|m| m.refuses = Some("interview-transcriber is missing".into()));
    let (mut ear, lines) = start(&made, Lang::Chinese);
    until("it doesn't open", || ear.check().is_err());
    assert_eq!((ear.check().unwrap_err().to_string().as_str(), lines.kinds()), ("interview-transcriber is missing", vec!["error".to_string()]));

    // It breaks on the way, with words that nobody has asked for yet.
    let made = Made::default().with(|m, _| {
        m.says.push(Heard::Final("最後一句".into(), span(0.0, 0.01)));
        bail!("the transcriber stopped")
    });
    let (mut ear, lines) = start(&made, Lang::Chinese);
    ear.send(&[0.1; 960]).unwrap();
    until("it takes no more", || ear.check().is_err());
    assert_eq!(lines.kinds(), ["final", "error"]);
}

#[test]
fn a_crash_ends_the_ear_and_not_the_app() {
    let made = Made::default();
    let (mut ear, lines) = start(&made, Lang::Chinese);
    made.set(|m| m.crashes = true);
    until("it is noticed", || ear.check().is_err());
    assert_eq!(lines.kinds(), ["error"]);
    assert!(ear.finish().is_err());
}

// ---- the end

#[test]
fn the_last_words_are_there_when_finish_returns() {
    let made = Made::default();
    made.set(|m| (m.finishes, m.last) = (Duration::from_millis(600), vec![Heard::Final("最後一句".into(), span(0.0, 1.0))]));
    let (mut ear, lines) = start(&made, Lang::Chinese);
    for p in sound(&[(0.2, 1000)]) {
        ear.send(&p).unwrap();
    }
    ear.finish().unwrap();
    assert_eq!(lines.all().last().unwrap()["text"], "最後一句");
    assert_eq!(made.see(|m| m.got.len()), 48000, "all of the sound comes before the end");
    drop(ear);
    until("it is let go", || made.see(|m| m.dropped == 1));
}

/// They stopped the interview, and the last words took too long: `finish` says
/// so, and whoever called it decides. An "error" line would be shown to them.
#[test]
fn what_fails_at_the_end_is_no_line() {
    let made = Made::default();
    made.set(|m| m.last = vec![Heard::Final("最後一句".into(), span(0.0, 1.0)), Heard::Failed(Why::Failed("too late".into()))]);
    let (mut ear, lines) = start(&made, Lang::Chinese);
    ear.send(&[0.1; 960]).unwrap();
    assert_eq!(ear.finish().unwrap_err().to_string(), "too late");
    drop(ear);
    assert_eq!(lines.kinds(), ["final"]);
}

#[test]
fn one_that_doesnt_end_is_left_behind() {
    let made = Made::default();
    made.set(|m| (m.finishes, m.last) = (Duration::from_secs(8), vec![Heard::Final("太晚".into(), span(0.0, 1.0))]));
    let (mut ear, lines) = start(&made, Lang::Chinese);
    let t = Instant::now();
    assert_eq!(ear.finish().unwrap_err().to_string(), "the transcriber didn't finish in time");
    drop(ear);
    let took = t.elapsed();
    assert!((Duration::from_millis(3900)..Duration::from_millis(5000)).contains(&took), "{took:?}");
    std::thread::sleep(Duration::from_millis(4500));
    assert!(lines.all().is_empty(), "nobody wants to hear from it any more");
}

/// As when they change back before the other language is ready.
#[test]
fn after_it_is_dropped_nothing_comes_and_nothing_stays() {
    let made = Made::default().with(|m, _| {
        m.says.push(Heard::Partial("還在說".into(), span(0.0, 0.01)));
        Ok(())
    });
    let (ear, lines) = start(&made, Lang::Chinese);
    for _ in 0..50 {
        ear.send(&[0.1; 960]).unwrap();
    }
    drop(ear);
    let many = lines.all().len();
    until("it is let go", || made.see(|m| m.dropped == 1));
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(lines.all().len(), many);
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
    let said = Arc::new(AtomicUsize::new(0));
    let (mut talking, mut from, mut at) = (0usize, 0usize, 0usize);
    let n = said.clone();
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
    let (mut ear, lines) = start(&made, Lang::Chinese);
    let ten = sound(&[(0.2, 2000), (0.0, 600), (0.0, 1400), (0.0, 6000)]);
    let mut early = 0.0;
    for i in 0..360 {
        for p in &ten {
            while let Err(e) = ear.send(p) {
                assert_eq!(e.to_string(), "the transcriber doesn't keep up");
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        if i == 60 {
            until("ten minutes", || lines.all().len() >= 60);
            early = memory().0;
        }
    }
    ear.finish().unwrap();
    let all = lines.all();
    assert_eq!(all.len(), 360);
    for (i, l) in all.iter().enumerate() {
        let (a, b) = (l["start"].as_f64().unwrap(), l["end"].as_f64().unwrap());
        assert_eq!(l["text"], format!("第{i}句"));
        assert!((a - i as f64 * 10.0).abs() < 0.05 && (b - i as f64 * 10.0 - 2.0).abs() < 0.05, "{i}: {a} to {b}");
    }
    let late = memory().0;
    assert!(late < early * 1.2 + 20.0, "{early:.0} MB after ten minutes, {late:.0} after an hour");
}

// ---- what is built and shipped

const SOURCE: &str = include_str!("../ear.rs");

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
    assert!(script.contains("release/openiv-transcriber\""));
    assert!(script.contains("cp LICENSE-MIT LICENSE-APACHE"));
}

/// The sound is never written down: neither the ear nor the capture has
/// anything to do with files.
#[test]
fn no_sound_goes_to_a_file() {
    let ear = SOURCE.split("#[cfg(test)]").next().unwrap();
    for (name, code) in [("ear.rs", ear), ("listen.rs", include_str!("../listen.rs"))] {
        for no in ["fs::", "File", "temp_dir", "OpenOptions"] {
            let found = code.lines().find(|l| !l.trim_start().starts_with("//") && l.contains(no));
            assert!(found.is_none(), "{name}: {found:?}");
        }
    }
}

/// The App has only this way to words: the old one is gone.
#[test]
fn an_interview_listens_with_it() {
    let code = include_str!("../mod.rs").split("#[cfg(test)]\nmod tests {").next().unwrap();
    assert!(code.contains("engine::apple()"), "nobody asks for Apple's");
    for old in ["struct Ear", "fn write(mut input: ChildStdin"] {
        assert!(!code.contains(old), "still there: {old}");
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

struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        static N: AtomicUsize = AtomicUsize::new(0);
        let at = std::env::temp_dir().join(format!("openiv-ear-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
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
fn as_the_app(setup: super::super::coach::Setup, source: Source, plan: Plan) -> Interview {
    let agreed = Consent { told: true, transcript: true, suggestions: true, cloud: true, ..Consent::default() }.agreed().unwrap();
    Interview::paid(super::super::transcriber(), setup, agreed, source, plan, Arc::new(|| {}), PathBuf::new(), None)
}

fn plan(lang: Lang) -> Plan {
    Plan { cards: vec![Card { title: "門市".into(), points: "班表提前兩週公布\n客訴兩天內回覆".into(), ..Card::default() }], lang, ..Plan::default() }
}

/// Seconds from the end of a question to its last words and to the call for an
/// answer, measured on 28 December 2026 with openiv-transcriber on an Apple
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

/// Everything that an ear with `engine` writes down of `sound`, as fast as it
/// takes it.
fn writes(engine: &Arc<dyn Engine>, lang: Lang, sound: &[f32]) -> Vec<serde_json::Value> {
    let lines = Lines::default();
    let to = lines.0.clone();
    let mut ear = Ear::start(engine, 0, lang, move |l| to.lock().unwrap().push((Instant::now(), serde_json::from_str(l).unwrap()))).unwrap();
    until("ready", || lines.kinds().contains(&"ready".into()));
    for p in sound.chunks(960) {
        while let Err(e) = ear.send(p) {
            assert_eq!(e.to_string(), "the transcriber doesn't keep up");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    ear.finish().unwrap();
    lines.all().into_iter().filter(|l| l["type"] == "final").collect()
}

/// openiv-transcriber still writes down what it always did, until the voice has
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
        let [a, b] = [&old, &new].map(|e| writes(e, *lang, &sound).into_iter().map(|l| (super::super::Terms::default().fix(l["text"].as_str().unwrap()).trim().to_string(), l["start"].as_f64().unwrap(), l["end"].as_f64().unwrap())).filter(|l| !l.0.is_empty()).collect::<Vec<_>>());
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
        let lines = [Lines::default(), Lines::default()];
        let ears: Vec<Ear> = (0..2)
            .map(|n| {
                let to = lines[n].0.clone();
                Ear::start(&engines[n], n, *lang, move |l| to.lock().unwrap().push((Instant::now(), serde_json::from_str(l).unwrap()))).unwrap()
            })
            .collect();
        until("both are ready", || lines.iter().all(|l| l.kinds().contains(&"ready".into())));
        let sound = [samples(&folder.says(i)), vec![0.0; 48000 * 3]].concat();
        let began = Instant::now();
        for (n, p) in sound.chunks(960).enumerate() {
            std::thread::sleep((began + Duration::from_millis(20) * n as u32).saturating_duration_since(Instant::now()));
            // Neither is always the first.
            for e in 0..2 {
                ears[(e + n) % 2].send(p).unwrap();
            }
        }
        // When all letters were there for the first time, and then stayed.
        let [old, new] = lines.map(|l| {
            let (mut done, mut had, mut at) = (String::new(), String::new(), None);
            for (t, l) in l.0.lock().unwrap().iter() {
                let text = l["text"].as_str().unwrap();
                let all: String = match l["type"].as_str() {
                    Some("final") => {
                        done += text;
                        done.clone()
                    }
                    Some("partial") => format!("{done}{text}"),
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

/// Minutes from OPENIV_TALK_MINUTES, or an hour: a question every few seconds at
/// the speed of talk, through a whole interview with a stand-in for Claude.
/// Nothing ends, no question is missing, and after ten minutes (a sixth of it,
/// if shorter) it takes at most a fifth more memory.
#[test]
#[ignore = "takes an hour, or OPENIV_TALK_MINUTES; needs Apple's speech model and macOS's voice"]
fn an_hour_of_questions() {
    let minutes: f64 = std::env::var("OPENIV_TALK_MINUTES").map_or(60.0, |m| m.parse().unwrap());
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
fn write_wav(at: &Path, sound: &[f32]) {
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
