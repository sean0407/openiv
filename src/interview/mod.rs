//! Help in an online interview, where the other side agreed to it: what they
//! say becomes text on this Mac, and the card that fits comes up.
//!
//! Nothing listens until an [`Interview`] starts, and it only starts with an
//! [`Agreed`], which only [`Consent::agreed`] makes.

pub mod account;
mod address;
pub mod batch;
pub mod budget;
pub mod cards;
pub mod claude;
pub mod coach;
pub mod ear;
pub mod facts;
#[cfg(test)]
pub(crate) mod fake;
pub mod import;
pub mod listen;
pub mod look;
pub mod memory;
pub mod once;
pub mod own;
pub mod pace;
pub mod past;
pub mod practice;
pub mod prefs;
pub mod review;
pub mod score;
pub mod secrets;
pub mod service;
pub mod terms;
pub mod vet;
pub mod voice;
pub mod yours;

/// For tests: whether work grows with the text and not with its square. Only
/// what this thread itself had of the processor counts, not how long it waited
/// for its turn, so a busy Mac changes nothing.
#[cfg(test)]
pub(crate) mod work {
    fn of(what: impl Fn()) -> f64 {
        let now = || {
            let mut t: libc::timespec = unsafe { std::mem::zeroed() };
            assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) }, 0);
            t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
        };
        let at = now();
        what();
        now() - at
    }

    /// `long` is sixteen times as much as `short`: about as much work as
    /// sixteen short ones, not as 256. They take turns and about as long as
    /// each other, so that slower cores hit both alike. The least of each
    /// counts, and what looks like too much is measured again.
    pub fn grows(name: &str, short: impl Fn(), long: impl Fn()) {
        let (mut a, mut b) = (f64::MAX, f64::MAX);
        for round in 1.. {
            a = a.min(of(|| (0..16).for_each(|_| short())));
            b = b.min(of(&long));
            if b < a * 2.0 + 0.0005 {
                return;
            }
            assert!(round < 12, "{name:?}: {a} {b}");
        }
    }

    /// The same for something said over and over, 5,000 and 80,000 letters.
    pub fn evenly(unit: &str, what: impl Fn(&str)) {
        let [short, long] = [5_000, 80_000].map(|n: usize| unit.repeat(n / unit.chars().count()));
        grows(unit, || what(&short), || what(&long));
    }
}

use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use cards::Card;
use listen::{RATE, Sound, SystemSound};
use own::Own;
use service::Kind;
use terms::Terms;

/// What the other side agreed to for this one interview, as the person says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Consent {
    /// They know about the AI, and the person checked with them.
    pub told: bool,
    /// Their words may be turned into text.
    pub transcript: bool,
    /// Help may show up while they talk.
    pub suggestions: bool,
    /// The conversation may go to an AI in the cloud.
    pub cloud: bool,
    /// So may pictures of what they show.
    pub screen: bool,
    /// The text may stay on this Mac after the interview.
    pub keep: bool,
}

/// A consent that is enough to listen.
#[derive(Clone, Copy, Debug)]
pub struct Agreed(Consent);

impl Consent {
    /// Without a transcript there is nothing to go by.
    pub fn agreed(self) -> Option<Agreed> {
        (self.told && self.transcript).then_some(Agreed(self))
    }
}

impl Agreed {
    /// Practice, with nobody on the other side.
    pub fn practice() -> Agreed {
        Agreed(Consent { told: true, transcript: true, suggestions: true, cloud: true, screen: false, keep: false })
    }

    pub fn suggestions(&self) -> bool {
        self.0.suggestions
    }

    /// What comes back is a suggestion, so that must be agreed to as well.
    pub fn cloud(&self) -> bool {
        self.0.cloud && self.0.suggestions
    }

    pub fn keep(&self) -> bool {
        self.0.keep
    }

    pub fn screen(&self) -> bool {
        self.cloud() && self.0.screen
    }
}

/// The language they speak. Apple's model for Chinese also hears English words
/// in between, but not whole English sentences.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum, serde::Serialize, serde::Deserialize)]
pub enum Lang {
    #[default]
    #[value(name = "zh-TW")]
    Chinese,
    #[value(name = "en-US")]
    English,
}

impl Lang {
    pub fn locale(self) -> &'static str {
        match self {
            Lang::Chinese => "zh-TW",
            Lang::English => "en-US",
        }
    }
}

/// What an interview goes by.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub cards: Vec<Card>,
    /// What the job asks for, if the person put it in.
    pub job: String,
    pub lang: Lang,
    /// The person's microphone too: its ID, or None for the Mac's choice.
    pub mic: Option<Option<String>>,
    /// How a practice's questions are said.
    pub say: voice::Say,
}

/// Where the sound comes from.
pub enum Source {
    /// What the Mac plays.
    System,
    /// An audio file, at the speed of talk (for tests and trials).
    File(PathBuf),
    /// And another file as the microphone.
    Both(PathBuf, PathBuf),
    /// Questions that macOS says; aloud, or only to the transcriber.
    Practice(Vec<String>, bool),
    /// Nothing, for a minute.
    #[cfg(test)]
    Silence,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Starting,
    /// Apple's speech model is on its way.
    Downloading,
    Listening,
    Stopping,
    /// Over; why, if the person didn't stop it.
    Ended(Option<String>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Who {
    #[default]
    Them,
    Me,
}

/// Text that won't change any more.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Line {
    pub who: Who,
    pub text: String,
    /// Seconds since the listening began.
    pub start: f64,
    pub end: f64,
}

/// The microphone's side.
#[derive(Clone, Debug, Default)]
pub struct Mine {
    /// It is meant to listen.
    pub on: bool,
    pub partial: String,
    /// Why it doesn't.
    pub problem: Option<String>,
    /// The transcriber whose unsettled words count, and one that is ready.
    ear: usize,
    ready: Option<usize>,
    /// When the sound of each began.
    bases: Vec<f64>,
}

/// A card that came up.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub card: Card,
    /// When, after `Listening` began.
    pub at: Duration,
}

#[derive(Clone, Debug, Default)]
pub struct Log {
    pub phase: Phase,
    /// When it began, in seconds since 1970: the same as `Past::at` of its saved
    /// text and `facts::Fact::at`.
    pub at: i64,
    pub lines: Vec<Line>,
    /// The words being said, which may still change.
    pub partial: String,
    pub shown: Option<Shown>,
    pub since: Option<Instant>,
    /// Sound arrived that isn't silence.
    pub heard_sound: bool,
    /// The last time it was as loud as talk.
    pub loud: Option<Instant>,
    /// When the sound would have begun, by when it was last that loud; None:
    /// with the listening.
    began: Option<Instant>,
    /// It is a noise that stays the same, and nobody's voice.
    steady: bool,
    /// The language it listens in, and the one it should.
    pub lang: Lang,
    pub want: Lang,
    /// Why the last change of language didn't work.
    pub lang_problem: Option<String>,
    /// Apple's model for the wanted language is on its way.
    pub fetching: bool,
    /// The transcriber whose words count, and the next one's state.
    ear: usize,
    next: Next,
    /// When this transcriber's sound began, and from when to when the last
    /// words were said, in seconds since the listening began.
    base: f64,
    said: Option<(f64, f64)>,
    /// The words are another transcriber's, for another language.
    foreign: bool,
    pub coach: coach::Shown,
    /// The text may go to an AI in the cloud.
    pub cloud: bool,
    /// Where its text is saved, once it is over.
    pub saved: Option<PathBuf>,
    pub not_saved: Option<String>,
    /// If this is one.
    pub practice: Option<practice::Shown>,
    pub look: look::Shown,
    pub mine: Mine,
    terms: Arc<Terms>,
}

/// A transcriber for another language, until it takes over.
#[derive(Clone, Debug, Default, PartialEq)]
enum Next {
    #[default]
    Waiting,
    Ready,
    Failed(String),
}

/// What the transcriber writes, a line each.
#[derive(serde::Deserialize)]
struct Event {
    r#type: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    start: f64,
    #[serde(default)]
    end: f64,
}

impl Log {
    /// A line of transcriber number `ear`.
    fn hear(&mut self, ear: usize, line: &str, cards: Option<&[Card]>) {
        if ear == self.ear {
            self.take(line, cards);
        } else if ear > self.ear
            && self.next == Next::Waiting
            && let Ok(e) = serde_json::from_str::<Event>(line)
        {
            match e.r#type.as_str() {
                "downloading" => self.fetching = true,
                "ready" => self.next = Next::Ready,
                "error" => self.next = Next::Failed(e.text),
                _ => {}
            }
        }
    }

    /// Transcriber `ear` takes over, `now` seconds in. Returns from when on it
    /// should hear the sound: the last words once more, if they are recent,
    /// or a moment, for words that weren't written down yet.
    /// What the other one made of them stays.
    fn hand_over(&mut self, ear: usize, now: f64) -> f64 {
        self.settle(now);
        let from = self.said.filter(|s| now - s.1 < AGAIN).map_or(now - UNWRITTEN, |s| (s.0 - 0.3).max(now - KEPT)).max(0.0);
        if from < now {
            // Give it a moment to write down the words before they count as
            // a whole question.
            self.loud = Some(Instant::now());
        }
        (self.ear, self.lang, self.base, self.said) = (ear, self.want, from, Some((from, now)));
        (self.next, self.fetching, self.lang_problem) = (Next::Waiting, false, None);
        self.foreign = true;
        from
    }

    /// The other language isn't to be had: go on in this one.
    fn stay(&mut self, why: Option<String>) {
        (self.want, self.next, self.fetching, self.lang_problem) = (self.lang, Next::Waiting, false, why);
    }

    /// Take in a line of the transcriber's. `cards` is None without consent to
    /// suggestions.
    fn take(&mut self, line: &str, cards: Option<&[Card]>) {
        let Ok(e) = serde_json::from_str::<Event>(line) else { return };
        match e.r#type.as_str() {
            "downloading" if self.phase == Phase::Starting => self.phase = Phase::Downloading,
            "ready" if matches!(self.phase, Phase::Starting | Phase::Downloading) => {
                self.phase = Phase::Listening;
                self.since = Some(Instant::now());
            }
            "partial" => {
                self.partial = self.terms.fix(&e.text);
                self.heard(e.start, e.end);
                self.suggest(cards);
            }
            "final" => {
                self.partial.clear();
                if !e.text.trim().is_empty() {
                    self.heard(e.start, e.end);
                    self.they_said(self.terms.fix(e.text.trim()), self.base + e.start, self.base + e.end);
                }
                self.suggest(cards);
            }
            "error" => self.end(Some(e.text)),
            _ => {}
        }
    }

    fn heard(&mut self, start: f64, end: f64) {
        self.said = Some((self.base + start, self.base + end));
        self.foreign = false;
    }

    /// Whether all the talk so far is in words, and in the language that is
    /// wanted.
    fn covered(&self) -> bool {
        if self.foreign || self.lang != self.want {
            return false;
        }
        let (Some(began), Some(said), Some(loud)) = (self.began.or(self.since), self.said, self.loud) else { return false };
        began + Duration::from_secs_f64(said.1.max(0.0)) >= loud
    }

    /// Words that were never settled are kept as they are.
    fn settle(&mut self, now: f64) {
        let rest = std::mem::take(&mut self.partial);
        if !rest.trim().is_empty() {
            let (start, end) = self.said.unwrap_or((now, now));
            self.they_said(rest.trim().into(), start, end);
        }
    }

    /// A line of theirs: after all their others, and before what the person
    /// said later.
    fn they_said(&mut self, text: String, start: f64, end: f64) {
        let last = self.lines.iter().rposition(|l| l.who == Who::Them).map_or(0, |i| i + 1);
        let at = last + self.lines[last..].iter().take_while(|l| l.start <= start).count();
        self.lines.insert(at, Line { who: Who::Them, text, start, end });
        // The microphone may have written it down first.
        let theirs: Vec<Line> = self.lines.iter().filter(|l| l.who == Who::Them).cloned().collect();
        self.lines.retain(|l| l.who == Who::Them || !echo(&theirs, l));
    }

    /// Transcriber `id` of the microphone may take over: it hears from `now`.
    fn own_ready(&mut self, id: usize, now: f64) -> bool {
        let m = &mut self.mine;
        if m.ready != Some(id) {
            return false;
        }
        m.ear = id;
        m.bases.resize(id + 1, now);
        m.bases[id] = now;
        // The other one still sends these, as a line.
        m.partial.clear();
        true
    }

    /// A line of the microphone's transcriber number `id`.
    fn own(&mut self, id: usize, line: &str) {
        let Ok(e) = serde_json::from_str::<Event>(line) else { return };
        match e.r#type.as_str() {
            "ready" => self.mine.ready = Some(id),
            "error" => self.mine.problem = Some(e.text),
            "partial" | "final" => {
                let Some(base) = self.mine.bases.get(id).copied() else { return };
                let text = self.terms.fix(e.text.trim());
                let new = Line { who: Who::Me, text, start: base + e.start, end: base + e.end };
                let mut theirs: Vec<Line> = self.lines.iter().filter(|l| l.who == Who::Them).cloned().collect();
                if let Some((start, end)) = self.said {
                    theirs.push(Line { text: self.partial.clone(), start, end, ..Line::default() });
                }
                let new = Some(new).filter(|l| !l.text.is_empty() && !echo(&theirs, l));
                if e.r#type == "final" {
                    if let Some(l) = new {
                        let at = self.lines.iter().rposition(|x| x.start <= l.start).map_or(0, |i| i + 1);
                        self.lines.insert(at, l);
                    }
                    if id == self.mine.ear {
                        self.mine.partial.clear();
                    }
                } else if id == self.mine.ear {
                    self.mine.partial = new.map(|l| l.text).unwrap_or_default();
                }
                self.tick_off();
            }
            _ => {}
        }
    }

    /// Mark the points that the person has made since they came up.
    fn tick_off(&mut self) {
        let Some(a) = &mut self.coach.answer else { return };
        let from = a.from.unwrap_or(0.0) - 1.0;
        let said = self.lines.iter().filter(|l| l.who == Who::Me && l.end > from).map(|l| l.text.as_str()).chain([self.mine.partial.as_str()]).collect::<Vec<_>>().join("\n");
        for p in &mut a.points {
            p.made |= cards::made(&said, &p.text);
        }
    }

    /// To save it.
    pub fn past(&self, title: String, at: i64) -> past::Past {
        let secs = self.lines.iter().map(|l| l.end).fold(0.0, f64::max) as u64;
        past::Past { at, secs, title, practice: self.practice.is_some(), lines: self.lines.clone(), review: None, score: None }
    }

    /// What both said lately, for Claude; without the microphone, only theirs.
    /// What is secret or private is still in it: that is out only when it is sent
    /// (`facts`, "What never leaves"), as this is looked at many times a second.
    fn talk(&self) -> String {
        if !self.mine.on {
            return self.text();
        }
        let name = |who| if who == Who::Them { "面試官" } else { "求職者" };
        let settled = self.lines.iter().map(|l| (l.who, l.text.as_str()));
        let open = [(Who::Me, self.mine.partial.as_str()), (Who::Them, self.partial.as_str())];
        settled.chain(open).filter(|l| !l.1.is_empty()).map(|(who, text)| format!("{}：{text}", name(who))).collect::<Vec<_>>().join("\n")
    }

    /// All that was said so far.
    fn text(&self) -> String {
        self.lines.iter().filter(|l| l.who == Who::Them).map(|l| l.text.as_str()).chain([self.partial.as_str()]).collect::<Vec<_>>().join("\n")
    }

    /// The card that fits stays until another one fits better.
    fn suggest(&mut self, cards: Option<&[Card]>) {
        let Some(cards) = cards else { return };
        // Enough text for `cards::best`, which looks at the end.
        let mut recent = self.partial.clone();
        for l in self.lines.iter().rev().filter(|l| l.who == Who::Them) {
            if recent.chars().count() > 1000 {
                break;
            }
            recent.insert(0, '\n');
            recent.insert_str(0, &l.text);
        }
        if let Some(i) = cards::best(cards, &recent)
            && self.shown.as_ref().is_none_or(|s| s.card != cards[i])
        {
            self.shown = Some(Shown { card: cards[i].clone(), at: self.since.map_or(Duration::ZERO, |s| s.elapsed()) });
        }
    }

    /// The first reason counts.
    fn end(&mut self, why: Option<String>) {
        if !matches!(self.phase, Phase::Ended(_)) {
            let now = self.since.map_or(0.0, |s| s.elapsed().as_secs_f64());
            self.settle(now);
            let rest = std::mem::take(&mut self.mine.partial);
            if !rest.is_empty() {
                self.lines.push(Line { who: Who::Me, text: rest, start: now, end: now });
            }
            self.phase = Phase::Ended(why);
        }
    }
}

/// Whether the microphone's `line` is what the loudspeakers said just then.
/// Saying the same before or after them doesn't count.
fn echo(theirs: &[Line], line: &Line) -> bool {
    let shared = |t: &Line| (t.end.min(line.end) - t.start.max(line.start)).max(0.0);
    let near: Vec<&Line> = theirs.iter().filter(|t| shared(t) > 0.0).collect();
    if near.iter().map(|t| shared(t)).sum::<f64>() < 0.5 * (line.end - line.start) {
        return false;
    }
    let text = near.iter().map(|t| t.text.as_str()).collect::<Vec<_>>().join("\n");
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let word = plain(&line.text);
    // A word or two that slipped through.
    cards::same(&line.text, &text) || (word.chars().count() <= 6 && plain(&text).contains(&word))
}

/// After a change of language, words said up to this many seconds ago are
/// heard once more: they are why it was changed.
const AGAIN: f64 = 10.0;
/// Words show up at most this many seconds after they are said.
const UNWRITTEN: f64 = 2.0;
/// Seconds of sound that are kept for that, in memory only.
const KEPT: f64 = 30.0;

/// The last seconds of sound.
#[derive(Default)]
struct Recent {
    samples: std::collections::VecDeque<f32>,
    /// All that ever came.
    total: usize,
}

impl Recent {
    fn add(&mut self, s: &[f32]) {
        self.samples.extend(s);
        self.total += s.len();
        let over = self.samples.len().saturating_sub((KEPT * RATE) as usize);
        self.samples.drain(..over);
    }

    fn secs(&self) -> f64 {
        self.total as f64 / RATE
    }

    /// The sound since `from`, as far as it is kept.
    fn since(&self, from: f64) -> Vec<f32> {
        let count = self.total.saturating_sub((from * RATE).round() as usize).min(self.samples.len());
        self.samples.range(self.samples.len() - count..).copied().collect()
    }
}

type Wake = Arc<dyn Fn() + Send + Sync>;

/// A running interview. Dropping it ends it.
pub struct Interview {
    log: Arc<Mutex<Log>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
    /// Nothing waits for it, but the self-test.
    coach: Option<std::thread::JoinHandle<()>>,
}

impl Interview {
    /// Start listening; `wake` is called whenever the log changes. It returns
    /// at once: `Phase` tells how it goes.
    pub fn start(agreed: Agreed, source: Source, plan: Plan, wake: Wake) -> Interview {
        let setup = coach::Setup::of(Kind::of(&source));
        if agreed.cloud() {
            service::warm(&setup, &plan.cards, &plan.job);
        }
        Interview::saving(transcriber(), setup, agreed, source, plan, wake, past::dir())
    }

    /// One whose last words come a second after it was told to stop.
    #[cfg(test)]
    pub fn slow_for_test(keep_in: PathBuf) -> Interview {
        use std::os::unix::fs::PermissionsExt;
        let helper = std::env::temp_dir().join(format!("openwhy-slow-helper-{}", std::process::id()));
        std::fs::write(&helper, "#!/bin/sh\necho '{\"type\":\"ready\"}'; cat >/dev/null; sleep 1; echo '{\"type\":\"final\",\"text\":\"最後一句\",\"start\":0,\"end\":1}'\n").unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700)).unwrap();
        let agreed = Consent { told: true, transcript: true, keep: true, ..Consent::default() }.agreed().unwrap();
        Interview::saving(Ok(helper), coach::Setup::real(), agreed, Source::Silence, Plan::default(), Arc::new(|| {}), keep_in)
    }

    /// A practice that is over, with these questions, the times of their turns
    /// and what was said.
    #[cfg(test)]
    pub fn practiced_for_test(questions: Vec<String>, asked: Vec<f64>, lines: Vec<Line>) -> Interview {
        use std::os::unix::fs::PermissionsExt;
        let helper = std::env::temp_dir().join(format!("openwhy-practiced-{}", past::new_path(std::path::Path::new("")).display()));
        std::fs::write(&helper, "#!/bin/sh\necho '{\"type\":\"ready\"}'; cat >/dev/null\n").unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700)).unwrap();
        let iv = Interview::with(Ok(helper.clone()), coach::Setup::real(), Agreed::practice(), Source::Silence, Plan::default(), Arc::new(|| {}));
        let t = Instant::now();
        let wait = |what: &dyn Fn() -> bool| {
            while !what() {
                assert!(t.elapsed() < Duration::from_secs(20), "{:?}", iv.log().phase);
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        wait(&|| iv.log().phase == Phase::Listening);
        let _ = std::fs::remove_file(&helper);
        let shown = practice::Shown { at: asked.len() - 1, asked, questions, ..practice::Shown::default() };
        // As with a microphone, if they said something.
        iv.log().mine.on = lines.iter().any(|l| l.who == Who::Me);
        (iv.log().practice, iv.log().lines) = (Some(shown), lines);
        iv.stop();
        wait(&|| iv.is_over());
        iv
    }

    #[cfg(test)]
    fn with(helper: Result<PathBuf>, setup: coach::Setup, agreed: Agreed, source: Source, plan: Plan, wake: Wake) -> Interview {
        Interview::saving(helper, setup, agreed, source, plan, wake, std::env::temp_dir().join("openwhy-none"))
    }

    /// `keep_in`: the folder for its text, if that was agreed to.
    fn saving(helper: Result<PathBuf>, setup: coach::Setup, agreed: Agreed, source: Source, plan: Plan, wake: Wake, keep_in: PathBuf) -> Interview {
        Interview::paid(helper, setup, agreed, source, plan, wake, keep_in, None)
    }

    /// `purse`: what Claude may cost together with other interviews.
    #[allow(clippy::too_many_arguments)]
    fn paid(helper: Result<PathBuf>, setup: coach::Setup, agreed: Agreed, source: Source, plan: Plan, wake: Wake, keep_in: PathBuf, purse: Option<Arc<budget::Purse>>) -> Interview {
        let Plan { cards, job, lang, mic, say } = plan;
        let terms = Arc::new(Terms::new(&cards, &job));
        let mine = Mine { on: mic.is_some(), ..Mine::default() };
        let practice = match &source {
            Source::Practice(questions, aloud) => Some(practice::Shown { questions: questions.clone(), aloud: *aloud, say, asked: vec![0.0], ..practice::Shown::default() }),
            _ => None,
        };
        let look = look::Shown { on: agreed.screen(), ..look::Shown::default() };
        let title = past::title(&job);
        let log = Arc::new(Mutex::new(Log { at: past::now(), lang, want: lang, terms, mine, look, practice, cloud: agreed.cloud(), ..Log::default() }));
        let stop = Arc::new(AtomicBool::new(false));
        // By itself: it may wait for the network, or for the person to let it
        // read the key, and the interview doesn't.
        let coach = agreed.cloud().then(|| {
            let (cards, log, stop, wake) = (cards.clone(), log.clone(), stop.clone(), wake.clone());
            std::thread::spawn(move || coach::run(setup, cards, job, log, stop, wake, purse))
        });
        if agreed.screen() {
            let (log, stop, wake) = (log.clone(), stop.clone(), wake.clone());
            std::thread::spawn(move || look::watch(log, stop, wake));
        }
        let keeper = agreed.keep().then(|| {
            let (log, stop, path) = (log.clone(), stop.clone(), past::new_path(&keep_in));
            let (title, at) = (title.clone(), log.lock().unwrap().at);
            std::thread::spawn(move || keep(&log, &stop, path, title, at))
        });
        let cards = agreed.suggestions().then_some(cards);
        let worker = std::thread::spawn({
            let (log, stop) = (log.clone(), stop.clone());
            move || {
                let r = objc2::rc::autoreleasepool(|_| run(&helper?, source, mic, cards, &log, &stop, &wake));
                // For the coach too.
                stop.store(true, Ordering::SeqCst);
                log.lock().unwrap().end(r.err().map(|e| format!("{e:#}")));
                wake();
                // Its last file has the last words.
                if let Some(k) = keeper {
                    let _ = k.join();
                    wake();
                }
            }
        });
        Interview { log, stop, worker: Some(worker), coach }
    }

    pub fn log(&self) -> std::sync::MutexGuard<'_, Log> {
        self.log.lock().unwrap()
    }

    /// They speak `lang` now. Until that is ready it goes on as it is.
    pub fn speak(&self, lang: Lang) {
        self.log().want = lang;
    }

    /// The next question of a practice interview; after the last it ends.
    pub fn next(&self) {
        let mut l = self.log();
        let now = l.since.map_or(0.0, |s| s.elapsed().as_secs_f64());
        let Some(p) = &mut l.practice else { return };
        let last = p.at + 1 >= p.questions.len();
        if !last {
            p.at += 1;
            // The first one was skipped before it was said.
            if let [first] = &mut p.asked[..]
                && *first == 0.0
            {
                *first = now;
            }
            p.asked.push(now);
        }
        drop(l);
        if last {
            self.stop();
        }
    }

    /// They want suggestions again, for one more interview: see `coach::Offer`. Once.
    pub fn go_on(&self) {
        let mut l = self.log();
        if l.coach.offer == coach::Offer::Open {
            l.coach.offer = coach::Offer::Taken;
        }
    }

    /// Have Claude read what is on the screen there.
    pub fn look(&self, way: look::Way, wake: Wake) {
        look::take(&self.log, way, wake);
    }

    /// Read it whenever it changes, or no longer.
    pub fn watch(&self, way: Option<look::Way>) {
        let mut l = self.log();
        l.look.auto = way.filter(|_| l.look.on);
        // The last one's pictures are over with it.
        l.look.turn.0 += 1;
        if l.look.waiting.as_ref().is_some_and(|p| p.auto) {
            l.look.waiting = None;
        }
    }

    /// Another place is to be read: what was there before is over.
    pub fn moved(&self, way: Option<look::Way>) {
        let mut l = self.log();
        l.look.turn.1 += 1;
        l.look.waiting = None;
        let on = l.look.auto.is_some();
        drop(l);
        self.watch(way.filter(|_| on));
    }

    /// Stop listening. The last words still come in for a moment.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let mut log = self.log();
        if !matches!(log.phase, Phase::Ended(_)) {
            log.phase = Phase::Stopping;
        }
    }

    pub fn is_over(&self) -> bool {
        matches!(self.log().phase, Phase::Ended(_))
    }
}

/// Saves the text every few seconds, so a crash loses little, and once more
/// when it is over.
fn keep(log: &Mutex<Log>, stop: &AtomicBool, path: PathBuf, title: String, at: i64) {
    let (mut had, mut then) = (0, Instant::now());
    loop {
        std::thread::sleep(Duration::from_millis(100));
        let (over, p) = {
            let l = log.lock().unwrap();
            let over = stop.load(Ordering::SeqCst) && matches!(l.phase, Phase::Ended(_));
            if l.lines.len() == had && !over || !over && then.elapsed() < Duration::from_secs(10) {
                continue;
            }
            (over, l.past(title.clone(), at))
        };
        // Nothing was said: nothing to save.
        let r = if p.lines.is_empty() { Ok(()) } else { past::save(&path, &p) };
        (had, then) = (p.lines.len(), Instant::now());
        let mut l = log.lock().unwrap();
        l.not_saved = r.err().map(|e| format!("{e:#}"));
        if over {
            l.saved = (l.not_saved.is_none() && had > 0).then_some(path);
            return;
        }
    }
}

impl Drop for Interview {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

/// The transcriber: next to the app's program, or where the build put it.
fn transcriber() -> Result<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()).map(|p| p.with_file_name("openwhy-transcriber"));
    [beside, Some(PathBuf::from(env!("OPENWHY_TRANSCRIBER")))]
        .into_iter()
        .flatten()
        .find(|p| p.exists())
        .context("openwhy-transcriber is missing")
}

/// The app leaves SIGPIPE at its default (see main): without this, a helper
/// that dies would take the app and a recording with it.
fn no_sigpipe(input: &impl AsRawFd) -> std::io::Result<()> {
    // From sys/fcntl.h; the libc crate doesn't have it.
    const F_SETNOSIGPIPE: libc::c_int = 73;
    // SAFETY: a plain call on a file descriptor of ours.
    if unsafe { libc::fcntl(input.as_raw_fd(), F_SETNOSIGPIPE, 1) } == -1 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
}

/// Ends the transcriber whatever happens.
struct Helper(Child);

impl Helper {
    /// Its input is closed: it writes the last words and ends.
    fn finish(&mut self) -> Result<()> {
        let until = Instant::now() + Duration::from_secs(4);
        while Instant::now() < until {
            if let Some(s) = self.0.try_wait()? {
                if s.success() {
                    return Ok(());
                }
                bail!("the transcriber stopped ({s})");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        bail!("the transcriber didn't finish in time")
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A transcriber for one language, with its sound and its words.
pub(crate) struct Ear {
    id: usize,
    lang: Lang,
    helper: Option<Helper>,
    sound: Option<SyncSender<Vec<u8>>>,
    ahead: Arc<Mutex<pace::Ahead>>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Ear {
    /// `hear` gets each line it writes.
    fn start(program: &std::path::Path, id: usize, lang: Lang, mut hear: impl FnMut(&str) + Send + 'static) -> Result<Ear> {
        let mut child = Command::new(program)
            .arg(lang.locale())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("starting the transcriber")?;
        let input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let helper = Helper(child);
        no_sigpipe(&input).context("starting the transcriber")?;
        let ahead = Arc::new(Mutex::new(pace::Ahead::default()));
        let sent = ahead.clone();
        let reader = std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                // Its times are those of what it was sent.
                let line = sent.lock().unwrap().line(&line);
                hear(&line);
            }
        });
        // Writing waits when the transcriber does: not on the thread that
        // stops the capture. About ten seconds of sound.
        let (tx, rx) = sync_channel::<Vec<u8>>(512);
        let writer = std::thread::spawn(move || write(input, rx));
        Ok(Ear { id, lang, helper: Some(helper), sound: Some(tx), ahead, threads: vec![writer, reader] })
    }

    /// Why it stopped, if it did.
    fn check(&mut self) -> Result<()> {
        if let Some(h) = &mut self.helper
            && let Some(s) = h.0.try_wait()?
        {
            bail!("the transcriber stopped ({s})");
        }
        Ok(())
    }

    fn send(&self, sound: &[f32]) -> Result<()> {
        let bytes: Vec<u8> = self.ahead.lock().unwrap().pass(sound).iter().flat_map(|v| v.to_le_bytes()).collect();
        if bytes.is_empty() {
            return Ok(());
        }
        match self.sound.as_ref().map(|s| s.try_send(bytes)) {
            Some(Err(TrySendError::Full(_))) => bail!("the transcriber doesn't keep up"),
            Some(Err(TrySendError::Disconnected(_))) => bail!("the transcriber stopped"),
            _ => Ok(()),
        }
    }

    /// No more sound: wait for the last words.
    fn finish(&mut self) -> Result<()> {
        self.sound = None;
        self.helper.as_mut().map_or(Ok(()), Helper::finish)
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.sound = None;
        // This also ends a write that waits.
        self.helper = None;
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn run(program: &std::path::Path, source: Source, mic: Option<Option<String>>, cards: Option<Vec<Card>>, log: &Arc<Mutex<Log>>, stop: &Arc<AtomicBool>, wake: &Wake) -> Result<()> {
    let start = |id, lang| {
        let (cards, log, wake) = (cards.clone(), log.clone(), wake.clone());
        Ear::start(program, id, lang, move |line| {
            log.lock().unwrap().hear(id, line, cards.as_deref());
            wake();
        })
    };
    let lang = log.lock().unwrap().lang;
    let mut ear = start(0, lang)?;
    let start_own = |program: &std::path::Path, id, lang| {
        let (log, wake) = (log.clone(), wake.clone());
        Ear::start(program, id, lang, move |line| {
            log.lock().unwrap().own(id, line);
            wake();
        })
    };
    let mut own = mic.is_some().then(Own::new);
    let r = feed(source, mic, &mut ear, &start, &mut own, &|own, lang| own.step(program, lang, &start_own, log), log, stop, wake);
    // The capture is over, whatever the reason.
    {
        let mut log = log.lock().unwrap();
        log.stay(None);
        if !matches!(log.phase, Phase::Ended(_)) {
            log.phase = Phase::Stopping;
        }
    }
    wake();
    // Both at once: each may take a moment.
    let own = own.map(|o| std::thread::spawn(move || o.finish()));
    let finished = ear.finish();
    drop(ear);
    if let Some(o) = own {
        let _ = o.join();
    }
    // Stopped before it was ready: nothing went wrong.
    if stop.load(Ordering::SeqCst) { r } else { r.and(finished) }
}

/// Until `from` or the transcriber ends; then its input is closed.
fn write(mut input: ChildStdin, from: Receiver<Vec<u8>>) {
    while let Ok(b) = from.recv() {
        if input.write_all(&b).is_err() {
            return;
        }
    }
}

/// The wanted language, step by step: `next` is started, and takes over from
/// `ear` once it is ready. Whatever happens to it, `ear` goes on.
fn change_language(ear: &mut Ear, next: &mut Option<Ear>, start: &dyn Fn(usize, Lang) -> Result<Ear>, recent: &Recent, log: &Mutex<Log>, wake: &Wake) -> Result<()> {
    let (want, state) = {
        let log = log.lock().unwrap();
        (log.want, log.next.clone())
    };
    let Some(n) = next else {
        if want != ear.lang {
            {
                let mut log = log.lock().unwrap();
                (log.next, log.fetching, log.lang_problem) = (Next::Waiting, false, None);
            }
            match start(ear.id + 1, want) {
                Ok(n) => *next = Some(n),
                Err(e) => log.lock().unwrap().stay(Some(format!("{e:#}"))),
            }
            wake();
        }
        return Ok(());
    };
    if want != n.lang {
        // Changed back before it was ready.
        *next = None;
        log.lock().unwrap().stay(None);
    } else if let Next::Failed(why) = state {
        *next = None;
        log.lock().unwrap().stay(Some(why));
    } else if let Err(e) = n.check() {
        // All it wrote has been read then; it may have said why.
        *next = None;
        let mut log = log.lock().unwrap();
        let why = if let Next::Failed(why) = &log.next { why.clone() } else { format!("{e:#}") };
        log.stay(Some(why));
    } else if state == Next::Ready {
        let from = log.lock().unwrap().hand_over(n.id, recent.secs());
        // The other one ends here.
        *ear = next.take().unwrap();
        ear.send(&recent.since(from))?;
    } else {
        return Ok(());
    }
    wake();
    Ok(())
}

/// Sound from `source` to `ear` until it ends or is stopped.
#[allow(clippy::too_many_arguments)]
fn feed(source: Source, mic: Option<Option<String>>, ear: &mut Ear, start: &dyn Fn(usize, Lang) -> Result<Ear>, own: &mut Option<Own>, step: &dyn Fn(&mut Own, Lang) -> Result<()>, log: &Arc<Mutex<Log>>, stop: &Arc<AtomicBool>, wake: &Wake) -> Result<()> {
    // Meanwhile the first question is made.
    let mut ready = matches!(source, Source::Practice(..)).then(|| practice::prepare(log, ear.lang, stop));
    // Loading the model takes a moment, fetching it for the first time longer.
    loop {
        if stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        match &log.lock().unwrap().phase {
            Phase::Starting | Phase::Downloading => {}
            Phase::Listening => break,
            // It said why, or the person stopped it: don't begin to listen.
            Phase::Stopping | Phase::Ended(_) => return Ok(()),
        }
        ear.check()?;
        std::thread::sleep(Duration::from_millis(20));
    }
    // About ten seconds of sound.
    let (tx, rx) = sync_channel(512);
    let ours = matches!(source, Source::System);
    // The capture has the microphone in it, or is only that.
    let mut with_mic = mic.is_some() && (ours || matches!(source, Source::Practice(..)));
    let again = tx.clone();
    let mut _system = match source {
        Source::System => match SystemSound::start(tx.clone(), mic.clone()) {
            // Better their words alone than nothing.
            Err(e) if mic.is_some() => {
                let s = SystemSound::start(tx, None)?;
                log.lock().unwrap().mine.problem = Some(format!("{e:#}"));
                Some(s)
            }
            r => Some(r?),
        },
        Source::Practice(..) => {
            let (theirs, stop, to, ready) = (Arc::clone(log), stop.clone(), tx.clone(), ready.take().context("no practice")?);
            std::thread::spawn(move || {
                if let Err(e) = objc2::rc::autoreleasepool(|_| practice::ask(&theirs, ready, to.clone(), &stop)) {
                    let _ = to.send(Sound::Stopped(format!("{e:#}")));
                }
            });
            match mic.map(|m| SystemSound::microphone(tx, m)) {
                Some(Err(e)) => {
                    log.lock().unwrap().mine.problem = Some(format!("{e:#}"));
                    None
                }
                r => r.transpose()?,
            }
        }
        Source::File(path) => {
            let mut samples = read_file(&path)?;
            // The other side listens for a while after the last question.
            samples.extend(vec![0.0; RATE as usize * 6]);
            let stop = stop.clone();
            std::thread::spawn(move || play(samples, vec![], tx, &stop));
            None
        }
        Source::Both(path, mine) => {
            let (mut samples, mine) = (read_file(&path)?, read_file(&mine)?);
            samples.resize(samples.len().max(mine.len()) + RATE as usize * 6, 0.0);
            let stop = stop.clone();
            std::thread::spawn(move || play(samples, mine, tx, &stop));
            None
        }
        #[cfg(test)]
        Source::Silence => {
            let stop = stop.clone();
            std::thread::spawn(move || play(vec![0.0; RATE as usize * 60], vec![], tx, &stop));
            None
        }
    };
    let (mut recent, mut next, mut level) = (Recent::default(), None, pace::Level::default());
    while !stop.load(Ordering::SeqCst) {
        // Its last words may say why.
        if matches!(log.lock().unwrap().phase, Phase::Ended(_)) {
            return Ok(());
        }
        ear.check()?;
        change_language(ear, &mut next, start, &recent, log, wake)?;
        // The microphone's side never ends the interview.
        let without = |own: &mut Option<Own>, r: Result<()>| {
            if let Err(e) = r {
                *own = None;
                log.lock().unwrap().mine.problem.get_or_insert(format!("{e:#}"));
                wake();
            }
        };
        if let Some(o) = own {
            let r = step(o, ear.lang);
            without(own, r);
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Sound::Samples(s)) => {
                recent.add(&s);
                let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                log.lock().unwrap().steady = level.steady(&s);
                if peak > pace::FAINT {
                    let mut log = log.lock().unwrap();
                    log.heard_sound = true;
                    // Above a call's background noise.
                    if peak > pace::TALK {
                        let now = Instant::now();
                        (log.loud, log.began) = (Some(now), now.checked_sub(Duration::from_secs_f64(recent.secs())));
                    }
                }
                if let Some(o) = own {
                    o.gate.plays(&s);
                }
                ear.send(&s)?;
            }
            Ok(Sound::Mine(s)) => {
                if let Some(o) = own {
                    let r = o.hear(&s);
                    without(own, r);
                }
            }
            Ok(Sound::Stopped(why)) => bail!("{why}"),
            // Perhaps the microphone was unplugged: go on with their words.
            Ok(Sound::Lost(why)) if with_mic => {
                with_mic = false;
                without(own, Err(anyhow::anyhow!(why)));
                drop(_system.take());
                if ours {
                    _system = Some(SystemSound::start(again.clone(), None)?);
                }
            }
            Ok(Sound::Lost(why)) => bail!("{why}"),
            Ok(Sound::End) => break,
            Err(RecvTimeoutError::Timeout) => {}
            // Told to stop, the source may be the first to go.
            // (Only if nothing can be started again.)
            Err(RecvTimeoutError::Disconnected) if stop.load(Ordering::SeqCst) => break,
            Err(RecvTimeoutError::Disconnected) => bail!("the sound ended"),
        }
    }
    Ok(())
}

/// `samples`, and `mine` as the microphone's, in pieces of 20 ms, each when it
/// would be heard.
fn play(samples: Vec<f32>, mine: Vec<f32>, to: SyncSender<Sound>, stop: &AtomicBool) {
    let t0 = Instant::now();
    let mut mine = mine.chunks((RATE / 50.0) as usize);
    for (i, s) in samples.chunks((RATE / 50.0) as usize).enumerate() {
        std::thread::sleep((t0 + Duration::from_millis(20 * i as u64)).saturating_duration_since(Instant::now()));
        if stop.load(Ordering::SeqCst) || to.send(Sound::Samples(s.to_vec())).is_err() {
            return;
        }
        if let Some(m) = mine.next() {
            let _ = to.send(Sound::Mine(m.to_vec()));
        }
    }
    let _ = to.send(Sound::End);
}

/// An audio file as mono samples at `RATE`, by macOS's own converter.
fn read_file(path: &std::path::Path) -> Result<Vec<f32>> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let wav = std::env::temp_dir().join(format!("openwhy-{}-{}.wav", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let r = Command::new("/usr/bin/afconvert")
        .args(["-f", "WAVE", "-d", "LEF32@48000", "-c", "1"])
        .arg(path)
        .arg(&wav)
        .output()
        .context("afconvert")
        .and_then(|o| if o.status.success() { Ok(std::fs::read(&wav)?) } else { bail!("cannot read {}", path.display()) });
    let _ = std::fs::remove_file(&wav);
    let b = r?;
    // The chunks of a WAV file, up to the samples.
    let mut at = 12;
    while let Some(head) = b.get(at..at + 8) {
        let size = u32::from_le_bytes(head[4..8].try_into().unwrap()) as usize;
        if &head[..4] == b"data" {
            let data = &b[at + 8..(at + 8 + size).min(b.len())];
            return Ok(data.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect());
        }
        at += 8 + size + size % 2;
    }
    bail!("no sound in {}", path.display())
}

/// `openwhy interview-check FILE`: run a file through the whole path and print
/// what comes out, and when.
pub fn check(file: PathBuf, mic: Option<PathBuf>, cards: Vec<Card>, lang: Lang, switch: Option<f64>, cloud: bool) -> Result<()> {
    let agreed = Consent { told: true, transcript: true, suggestions: true, cloud, screen: false, keep: false }.agreed().unwrap();
    let plan = Plan { cards, job: cards::load_job(&cards::job_path()).unwrap_or_default(), lang, mic: mic.is_some().then_some(None), say: voice::Say::default() };
    let source = if let Some(m) = mic { Source::Both(file, m) } else { Source::File(file) };
    let iv = Interview::start(agreed, source, plan, Arc::new(|| {}));
    tell(iv, lang, switch, cloud, &mut std::io::stdout(), &|| false, &mut Marks::default()).map(|_| ())
}

/// When things were on the screen first.
#[derive(Default)]
struct Marks {
    /// The card that is there now.
    card: Option<Instant>,
    /// The last letters of what was said.
    words: Option<Instant>,
    /// The first sentence of each answer: of what to say, or that nothing is
    /// on the cards for it.
    first: Vec<Instant>,
    /// They were last heard.
    loud: Option<Instant>,
}

impl Marks {
    fn see(&mut self, was: (&Option<Shown>, &coach::Shown, usize), log: &Log) {
        let now = Instant::now();
        let title = |s: &Option<Shown>| s.as_ref().map(|s| s.card.title.clone());
        if title(was.0) != title(&log.shown) {
            self.card = log.shown.is_some().then_some(now);
        }
        if was.2 != coach::letters(&log.text()) {
            self.words = Some(now);
        }
        // An answer's own time tells it from the one before.
        let told = |s: &coach::Shown| s.answer.as_ref().filter(|a| !a.points.is_empty() || !a.gap.is_empty() || a.nothing).map(|a| (a.took, a.from));
        if told(&log.coach).is_some() && told(was.1) != told(&log.coach) {
            self.first.push(now);
        }
        self.loud = log.loud;
    }

    /// The seconds from the last that was heard of them to the card, the last
    /// words and the first sentence. Before it is less than 0.
    fn after(&self) -> [Option<f64>; 3] {
        let secs = |t: Instant| self.loud.map(|l| t.saturating_duration_since(l).as_secs_f64() - l.saturating_duration_since(t).as_secs_f64());
        // What answered only half of the question isn't it.
        let first = self.first.iter().find(|t| self.loud.is_some_and(|l| **t >= l)).or(self.first.last());
        [self.card.and_then(secs), self.words.and_then(secs), first.copied().and_then(secs)]
    }
}

/// Writes down what comes out of an interview, and when, until it is over;
/// before that if there is `enough`. Returns how Claude did.
fn tell(mut iv: Interview, lang: Lang, switch: Option<f64>, cloud: bool, to: &mut dyn Write, enough: &dyn Fn() -> bool, marks: &mut Marks) -> Result<coach::Ai> {
    let r = told(&iv, lang, switch, to, enough, marks);
    if r.is_err() {
        iv.stop();
    }
    // The cost of a call that was cut short.
    if let Some(c) = iv.coach.take() {
        let _ = c.join();
    }
    r?;
    let log = iv.log();
    if cloud {
        writeln!(to, "Claude: {:?} ${:.5}, ${:.2} this month", log.coach.ai, log.coach.cost, log.coach.month)?;
    }
    for l in &log.lines {
        writeln!(to, "{:6.2} s  {}{}", l.start, if l.who == Who::Me { "ME " } else { "" }, l.text)?;
    }
    if let Some(p) = &log.mine.problem {
        writeln!(to, "microphone: {p}")?;
    }
    match &log.phase {
        Phase::Ended(Some(why)) => bail!("{why}"),
        _ => Ok(log.coach.ai.clone()),
    }
}

fn told(iv: &Interview, lang: Lang, mut switch: Option<f64>, to: &mut dyn Write, enough: &dyn Fn() -> bool, marks: &mut Marks) -> Result<()> {
    let mut now = lang;
    let mut letters = 0;
    let mut last = None;
    let mut coach = coach::Shown::default();
    while !iv.is_over() {
        std::thread::sleep(Duration::from_millis(10));
        if enough() {
            iv.stop();
        }
        let log = iv.log();
        let at = log.since.map_or(0.0, |s| s.elapsed().as_secs_f64());
        marks.see((&last, &coach, letters), &log);
        letters = coach::letters(&log.text());
        if log.lang != now {
            now = log.lang;
            writeln!(to, "{at:6.2} s  now {now:?}")?;
        }
        if switch.is_some_and(|s| at >= s) {
            switch = None;
            drop(log);
            iv.speak(if lang == Lang::Chinese { Lang::English } else { Lang::Chinese });
            writeln!(to, "{at:6.2} s  switch")?;
            continue;
        }
        if log.shown != last {
            last = log.shown.clone();
            if let Some(s) = &last {
                writeln!(to, "{:6.2} s  card: {}", s.at.as_secs_f64(), s.card.title)?;
            }
        }
        if log.coach != coach {
            if log.coach.ai != coach.ai || log.coach.answer != coach.answer || log.coach.cost != coach.cost {
                writeln!(to, "Claude: {:?} ${:.5} {:?}", log.coach.ai, log.coach.cost, log.coach.answer)?;
            }
            coach = log.coach.clone();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> Card {
        Card { title: "RAG 客服系統".into(), keywords: "幻覺".into(), points: "準確率 92%".into(), ..Card::default() }
    }

    #[test]
    fn it_only_starts_when_they_know_and_agreed_to_the_transcript() {
        for bits in 0..64u8 {
            let on = |b: u8| bits & (1 << b) != 0;
            let c = Consent { told: on(0), transcript: on(1), suggestions: on(2), cloud: on(3), screen: on(4), keep: on(5) };
            let a = c.agreed();
            assert_eq!(a.is_some(), on(0) && on(1), "{c:?}");
            if let Some(a) = a {
                assert_eq!((a.suggestions(), a.cloud()), (on(2), on(2) && on(3)));
                assert_eq!((a.screen(), a.keep()), (on(2) && on(3) && on(4), on(5)));
            }
        }
        assert!(Consent::default().agreed().is_none(), "nothing is agreed to beforehand");
    }

    #[test]
    fn words_become_lines_and_bring_up_the_card() {
        let cards = [card()];
        let mut log = Log::default();
        log.take(r#"{"type":"ready"}"#, Some(&cards));
        assert_eq!(log.phase, Phase::Listening);
        log.take(r#"{"type":"partial","text":"你怎麼處理","start":0,"end":1}"#, Some(&cards));
        assert_eq!((log.partial.as_str(), &log.shown), ("你怎麼處理", &None));
        log.take(r#"{"type":"partial","text":"你怎麼處理幻覺","start":0,"end":2}"#, Some(&cards));
        assert_eq!(log.shown.as_ref().map(|s| &s.card), Some(&cards[0]));
        log.take(r#"{"type":"final","text":"你怎麼處理幻覺？ ","start":0.5,"end":2}"#, Some(&cards));
        assert_eq!((log.partial.as_str(), &log.lines), ("", &vec![Line { text: "你怎麼處理幻覺？".into(), start: 0.5, end: 2.0, ..Line::default() }]));
        let shown = log.shown.clone();
        log.take(r#"{"type":"final","text":"謝謝","start":3,"end":4}"#, Some(&cards));
        assert_eq!(log.shown, shown, "it stays");
        log.take("not json", Some(&cards));
        log.take(r#"{"type":"error","text":"gone"}"#, Some(&cards));
        log.end(None);
        assert_eq!(log.phase, Phase::Ended(Some("gone".into())), "the first reason counts");
    }

    #[test]
    fn both_sides_are_told_apart_and_the_loudspeakers_dont_count() {
        let mut log = Log { mine: Mine { on: true, ..Mine::default() }, ..Log::default() };
        let them = |log: &mut Log, text: &str, start: f64, end: f64| log.take(&format!(r#"{{"type":"final","text":"{text}","start":{start},"end":{end}}}"#), None);
        assert!(!log.own_ready(0, 0.0), "not yet");
        log.own(0, r#"{"type":"ready"}"#);
        assert!(log.own_ready(0, 1.0));
        them(&mut log, "請談談你怎麼處理模型的幻覺", 0.0, 4.0);
        // The loudspeakers, a little different and later.
        log.own(0, r#"{"type":"final","text":"談談你怎麼處理模型的換覺","start":0.2,"end":3.2}"#);
        assert_eq!(log.lines.len(), 1);
        log.coach.answer = Some(coach::Answer {
            points: ["錯誤率由 12% 降到 3%", "離線評估集 500 題"].map(|t| coach::Point { text: t.into(), source: String::new(), made: false, screen: false, idea: false, guess: false }).into(),
            from: Some(5.0),
            ..coach::Answer::default()
        });
        log.own(0, r#"{"type":"partial","text":"我們的錯誤率從 12% 降到了 3%","start":5,"end":8}"#);
        assert_eq!(log.coach.answer.as_ref().unwrap().points.iter().map(|p| p.made).collect::<Vec<_>>(), [true, false]);
        // The person is written down first, though they spoke earlier.
        log.own(0, r#"{"type":"final","text":"我們的錯誤率從 12% 降到了 3%","start":5,"end":8}"#);
        log.own(0, r#"{"type":"final","text":"那下一題請介紹成本優化","start":11.2,"end":13}"#);
        them(&mut log, "好的", 4.5, 5.0);
        them(&mut log, "那下一題請介紹成本優化", 12.0, 14.0);
        let who: Vec<(Who, &str)> = log.lines.iter().map(|l| (l.who, l.text.as_str())).collect();
        assert_eq!(who, [(Who::Them, "請談談你怎麼處理模型的幻覺"), (Who::Them, "好的"), (Who::Me, "我們的錯誤率從 12% 降到了 3%"), (Who::Them, "那下一題請介紹成本優化")]);
        assert_eq!(log.text().lines().count(), 3, "Claude is asked about their words only");
        assert!(log.talk().contains("求職者：我們的錯誤率"));
        // Saying their words back is an answer, before or after.
        them(&mut log, "Have you used Kubernetes before", 20.0, 22.0);
        log.own(0, r#"{"type":"final","text":"Yes I have used Kubernetes before","start":22.4,"end":25}"#);
        them(&mut log, "So you have used Kubernetes before", 26.0, 28.0);
        assert!(log.lines.iter().any(|l| l.text.starts_with("Yes")));
        let n = log.lines.len();
        log.own(0, r#"{"type":"final","text":"so you","start":26.2,"end":26.6}"#);
        assert_eq!(log.lines.len(), n, "a word that slipped through");
        // The next transcriber takes over in the middle of a sentence.
        log.own(0, r#"{"type":"partial","text":"I ran it for","start":30,"end":31}"#);
        log.own(1, r#"{"type":"ready"}"#);
        assert!(log.own_ready(1, 31.0) && log.mine.partial.is_empty());
        log.own(0, r#"{"type":"final","text":"I ran it for two years","start":30,"end":32}"#);
        assert_eq!(log.lines.iter().filter(|l| l.text.starts_with("I ran")).count(), 1);
        log.own(1, r#"{"type":"error","text":"gone"}"#);
        assert!(log.mine.problem.is_some() && log.phase == Phase::Starting, "the interview goes on");
    }

    #[test]
    fn no_card_without_consent_to_suggestions() {
        let mut log = Log::default();
        log.take(r#"{"type":"ready"}"#, None);
        log.take(r#"{"type":"final","text":"你怎麼處理幻覺"}"#, None);
        assert_eq!((log.lines.len(), &log.shown), (1, &None));
    }

    #[test]
    fn words_not_settled_at_the_end_are_kept() {
        let mut log = Log::default();
        log.take(r#"{"type":"partial","text":"最後一句"}"#, None);
        log.end(None);
        assert_eq!(log.lines[0].text, "最後一句");
        assert!(log.partial.is_empty());
    }

    #[test]
    fn the_last_seconds_of_sound_are_kept() {
        let mut r = Recent::default();
        for i in 0..40 {
            r.add(&vec![i as f32; RATE as usize]);
        }
        assert_eq!((r.secs(), r.samples.len()), (40.0, (KEPT * RATE) as usize));
        let from = r.since(38.0);
        assert_eq!((from.len(), from[0]), (2 * RATE as usize, 38.0));
        assert_eq!(r.since(0.0).len(), (KEPT * RATE) as usize, "no more than there is");
        assert!(r.since(40.0).is_empty() && r.since(50.0).is_empty());
    }

    #[test]
    fn words_of_another_language_dont_cover_the_talk() {
        let t = Instant::now();
        let mut log = Log { since: Some(t), loud: Some(t + Duration::from_secs(2)), ..Log::default() };
        log.take(r#"{"type":"partial","text":"hao du yu","start":0,"end":2}"#, None);
        assert!(log.covered());
        log.want = Lang::English;
        assert!(!log.covered(), "they will be heard again");
        log.hand_over(1, 2.5);
        log.loud = Some(t + Duration::from_secs(2));
        assert!(!log.covered(), "nobody has yet");
        log.hear(1, r#"{"type":"partial","text":"How do you","start":0.3,"end":2.3}"#, None);
        assert!(log.covered());
    }

    #[test]
    fn only_recent_words_are_heard_again() {
        let mut log = Log { want: Lang::English, ..Log::default() };
        log.take(r#"{"type":"partial","text":"hao du yu","start":4,"end":6}"#, None);
        assert_eq!(log.hand_over(1, 7.0), 3.7);
        assert_eq!((log.lang, log.lines[0].text.as_str(), log.partial.as_str()), (Lang::English, "hao du yu", ""), "nothing is lost");
        // Its own seconds begin there; the other one doesn't count any more.
        log.hear(0, r#"{"type":"partial","text":"late"}"#, None);
        log.hear(1, r#"{"type":"final","text":"How do you","start":0.3,"end":2.3}"#, None);
        assert_eq!((log.lines.len(), log.lines[1].start), (2, 4.0));
        log.want = Lang::Chinese;
        assert_eq!(log.hand_over(2, 60.0), 58.0, "long ago: only what may not be written down yet");
        // Changed back before it wrote anything: nothing is skipped.
        assert_eq!(log.hand_over(3, 63.0), 57.7);
        log.take(r#"{"type":"partial","text":"…","start":0,"end":59}"#, None);
        assert_eq!(log.hand_over(4, 120.0), 90.0, "as far as it is kept");
    }

    /// Two languages, `en` being the script for English.
    fn with_languages(en: &str) -> Interview {
        with_script(&format!(
            r#"if [ $1 = zh-TW ]; then echo '{{"type":"ready"}}'; echo '{{"type":"partial","text":"hao du yu","start":0,"end":1}}'; exec sleep 30; fi; {en}"#
        ))
    }

    fn wait(iv: &Interview, what: impl Fn(&Log) -> bool) -> Log {
        let t = Instant::now();
        while !what(&iv.log()) {
            assert!(t.elapsed() < Duration::from_secs(5), "{:?}", iv.log());
            std::thread::sleep(Duration::from_millis(10));
        }
        iv.log().clone()
    }

    #[test]
    fn the_language_changes_while_it_listens() {
        // It only answers once a second of sound is there: the old one.
        let iv = with_languages(r#"echo '{"type":"ready"}'; head -c 192000 >/dev/null; echo '{"type":"partial","text":"How do you"}'; exec sleep 30"#);
        std::thread::sleep(Duration::from_millis(1500));
        iv.speak(Lang::English);
        let log = wait(&iv, |l| l.partial == "How do you");
        assert_eq!((log.lang, log.want, &log.phase, &log.lang_problem), (Lang::English, Lang::English, &Phase::Listening, &None));
        assert_eq!(log.lines[0].text, "hao du yu");
        // And back.
        iv.speak(Lang::Chinese);
        assert_eq!(wait(&iv, |l| l.lang == Lang::Chinese).lines.len(), 2);
        iv.stop();
        assert_eq!(ends_within(&iv, 6), Phase::Ended(None));
    }

    #[test]
    fn without_the_other_language_it_goes_on() {
        for (en, why) in [(r#"echo '{"type":"downloading"}'; echo '{"type":"error","text":"offline"}'; exit 1"#, "offline"), ("exit 3", "the transcriber stopped (exit status: 3)")] {
            let iv = with_languages(en);
            iv.speak(Lang::English);
            let log = wait(&iv, |l| l.lang_problem.is_some());
            assert_eq!((log.lang, log.want, log.fetching, &log.phase), (Lang::Chinese, Lang::Chinese, false, &Phase::Listening));
            assert_eq!((log.partial.as_str(), log.lang_problem.as_deref()), ("hao du yu", Some(why)));
        }
        // Still on its way: changed back, or stopped.
        let iv = with_languages(r#"echo '{"type":"downloading"}'; exec sleep 30"#);
        iv.speak(Lang::English);
        wait(&iv, |l| l.fetching);
        iv.speak(Lang::Chinese);
        wait(&iv, |l| !l.fetching);
        iv.speak(Lang::English);
        wait(&iv, |l| l.fetching);
        iv.stop();
        assert!(matches!(ends_within(&iv, 6), Phase::Ended(_)));
    }

    fn with_script(script: &str) -> Interview {
        with_coach(script, Consent { told: true, transcript: true, ..Default::default() }, coach::Setup::real())
    }

    /// Start with a shell script for a transcriber.
    fn with_coach(script: &str, consent: Consent, setup: coach::Setup) -> Interview {
        use std::os::unix::fs::PermissionsExt;
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!("openwhy-helper-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let agreed = consent.agreed().unwrap();
        let iv = Interview::with(Ok(path.clone()), setup, agreed, Source::Silence, Plan { cards: vec![card()], ..Plan::default() }, Arc::new(|| {}));
        let t = Instant::now();
        while iv.log().since.is_none() && !iv.is_over() && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        // With more languages it is started again; macOS clears the folder.
        if !script.contains("$1") {
            let _ = std::fs::remove_file(&path);
        }
        iv
    }

    fn ends_within(iv: &Interview, secs: u64) -> Phase {
        let t = Instant::now();
        while !iv.is_over() && t.elapsed() < Duration::from_secs(secs) {
            std::thread::sleep(Duration::from_millis(10));
        }
        iv.log().phase.clone()
    }

    #[test]
    fn a_transcriber_that_dies_ends_the_interview_not_the_app() {
        // As main does. The test program is gone if a write raises it.
        unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
        for end in ["exit 0", "exit 3", "exec 0<&-; sleep 1; exit 1"] {
            let iv = with_script(&format!("echo '{{\"type\":\"ready\"}}'; sleep 0.1; {end}"));
            assert!(matches!(ends_within(&iv, 5), Phase::Ended(Some(_))), "{end}");
        }
        unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    }

    #[test]
    fn a_transcriber_with_an_error_ends_the_interview() {
        let iv = with_script(r#"echo '{"type":"ready"}'; echo '{"type":"error","text":"gone"}'; exec sleep 30"#);
        assert_eq!(ends_within(&iv, 2), Phase::Ended(Some("gone".into())));
        let t = Instant::now();
        drop(iv);
        assert!(t.elapsed() < Duration::from_secs(6), "it doesn't outlive the interview");
    }

    /// It takes nothing in, so its pipe is full in half a second.
    #[test]
    fn a_stuck_transcriber_can_be_stopped() {
        let iv = with_script(r#"echo '{"type":"ready"}'; exec sleep 30"#);
        std::thread::sleep(Duration::from_secs(1));
        iv.stop();
        assert!(matches!(ends_within(&iv, 6), Phase::Ended(_)));
    }

    const ALL: Consent = Consent { told: true, transcript: true, suggestions: true, cloud: true, screen: true, keep: false };
    const ASKS: &str = r#"echo '{"type":"ready"}'; echo '{"type":"partial","text":"你怎麼處理幻覺"}'; exec sleep 30"#;

    /// Answers every call with `reply`, and tells `tx` what was asked. Several
    /// replies, with a null between them, go one by one.
    fn serve(server: std::net::TcpListener, reply: String, tx: std::sync::mpsc::Sender<String>) {
        use std::io::Read;
        std::thread::spawn(move || {
            let mut i = 0;
            for s in server.incoming() {
                let reply = reply.split('\0').nth(i).or(reply.split('\0').last()).unwrap();
                let mut s = s.unwrap();
                let (mut got, mut b) = (vec![], [0; 4096]);
                // Up to the length that the head says.
                let sent = loop {
                    let n = s.read(&mut b).unwrap();
                    got.extend(&b[..n]);
                    let t = String::from_utf8_lossy(&got).into_owned();
                    let len = t.to_lowercase().split("content-length: ").nth(1).and_then(|l| l.split("\r\n").next()?.parse::<usize>().ok());
                    let head = got.windows(4).position(|w| w == b"\r\n\r\n");
                    if n == 0 || head.is_some_and(|h| got.len() >= h + 4 + len.unwrap_or(0)) {
                        break t;
                    }
                };
                // One that only warms up (see `pace`) is no question.
                if sent.contains(r#""max_tokens":0"#) {
                    let said = r#"{"type":"message","content":[],"stop_reason":"max_tokens","usage":{"input_tokens":0,"output_tokens":0}}"#;
                    let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{said}", said.len()).as_bytes());
                    continue;
                }
                i += 1;
                let _ = tx.send(sent);
                let _ = s.write_all(reply.as_bytes());
            }
        });
    }

    /// A stand-in for the API: gives `reply` to every call, and hands over
    /// what it was sent. And a setup that calls it, with a book of its own.
    fn api(limit: f64, reply: String) -> (std::sync::mpsc::Receiver<String>, coach::Setup) {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1/messages", server.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        serve(server, reply, tx);
        let book = std::env::temp_dir().join(format!("openwhy-api-{}-{}.json", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        budget::Book::update(&book, |b| b.limit = limit).unwrap();
        (rx, coach::Setup { url, book, key: Box::new(|| Ok(Some("sk-test".into()))), service: None })
    }

    fn stream(text: &str) -> String {
        let events = [
            serde_json::json!({"type": "message_start", "message": {"usage": {"input_tokens": 100, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 1000, "output_tokens": 1}}}),
            serde_json::json!({"type": "ping"}),
            serde_json::json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}}),
            serde_json::json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 50}}),
            serde_json::json!({"type": "message_stop"}),
        ];
        let body: String = events.iter().map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap())).collect();
        format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{body}")
    }

    fn until(iv: &Interview, what: impl Fn(&coach::Shown) -> bool) -> coach::Shown {
        let t = Instant::now();
        while !what(&iv.log().coach) {
            assert!(t.elapsed() < Duration::from_secs(10), "{:?}", iv.log().coach);
            std::thread::sleep(Duration::from_millis(10));
        }
        iv.log().coach.clone()
    }

    #[test]
    fn a_question_brings_points_from_the_cards() {
        let (sent, setup) = api(200.0, stream("Q: 處理幻覺\n- [1] 準確率 92%\n- [1] 準確率 99%"));
        let book = setup.book.clone();
        let iv = with_coach(ASKS, ALL, setup);
        let s = until(&iv, |s| s.cost > 0.0);
        let a = s.answer.unwrap();
        assert_eq!(a.points, [coach::Point { text: "準確率 92%".into(), source: "RAG 客服系統".into(), made: false, screen: false, idea: false, guess: false }]);
        assert_eq!(a.dropped, 1, "99% is on no card");
        assert!((s.cost - 0.0008).abs() < 1e-9, "{}", s.cost);
        assert!((budget::Book::load(&book).unwrap().spent() - 0.0008).abs() < 1e-9);
        let sent_first = sent.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(sent_first.contains("你怎麼處理幻覺"));
        // A build for the service never sends a key to Claude.
        assert_eq!(sent_first.contains("sk-test"), !cfg!(service));
        std::thread::sleep(Duration::from_secs(2));
        assert!(sent.try_recv().is_err(), "asked once");
        assert!(!std::fs::read_to_string(&book).unwrap().contains("sk-test"));
    }

    #[test]
    fn more_words_dont_take_the_answer_away() {
        let script = r#"echo '{"type":"ready"}'; echo '{"type":"final","text":"你怎麼處理幻覺？","start":0,"end":1}'; sleep 3; echo '{"type":"final","text":"我是說客服那一塊的部分","start":3,"end":4}'; exec sleep 30"#;
        // The second one only has a sentence that isn't on the card.
        for (second, left) in [("Q: 客服\n- [1] 準確率 99%", "幻覺"), ("Q: 客服\n- [1] 準確率 92% 的客服", "客服")] {
            let (sent, setup) = api(200.0, format!("{}\0{}", stream("Q: 幻覺\n- [1] 準確率 92%"), stream(second)));
            let iv = with_coach(script, ALL, setup);
            let first = until(&iv, |s| s.cost > 0.0);
            let s = until(&iv, |s| {
                assert!(s.answer.as_ref().is_some_and(|a| !a.points.is_empty()), "there is always something to read: {s:?}");
                s.cost > first.cost
            });
            assert_eq!(s.answer.unwrap().question, left);
            assert_eq!(sent.try_iter().count(), 2);
        }
    }

    const QUIET: &str = r#"echo '{"type":"ready"}'; exec sleep 30"#;

    fn question() -> look::Way {
        look::Way::File(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/screen/question.png"))
    }

    #[test]
    #[ignore = "needs Apple's speech model for Taiwan Mandarin"]
    fn practice_asks_one_question_after_the_other() {
        let (_sent, setup) = api(200.0, stream("NOQ"));
        let questions = vec!["請你介紹一下自己的工作經驗。".to_string(), "你怎麼安排工作的優先順序？".into()];
        let iv = Interview::with(transcriber(), setup, Agreed::practice(), Source::Practice(questions, false), Plan { cards: vec![card()], ..Plan::default() }, Arc::new(|| {}));
        let wait = |what: &str| {
            let t = Instant::now();
            while !iv.log().text().contains(what) {
                assert!(t.elapsed() < Duration::from_secs(15) && !iv.is_over(), "{what}: {:?}", iv.log());
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        wait("介紹");
        assert!(!iv.log().text().contains("順序"));
        iv.next();
        wait("順序");
        assert_eq!(iv.log().practice.as_ref().unwrap().at, 1);
        iv.next();
        assert_eq!(ends_within(&iv, 8), Phase::Ended(None));
    }

    #[test]
    fn the_text_is_saved_only_if_they_agreed() {
        let script = r#"echo '{"type":"ready"}'; echo '{"type":"final","text":"請自我介紹","start":0,"end":1}'; cat >/dev/null"#;
        use std::os::unix::fs::PermissionsExt;
        for keep in [true, false] {
            let helper = std::env::temp_dir().join(format!("openwhy-keep-helper-{keep}-{}", std::process::id()));
            std::fs::write(&helper, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700)).unwrap();
            let d = std::env::temp_dir().join(format!("openwhy-keep-{keep}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            let agreed = Consent { cloud: false, keep, ..ALL }.agreed().unwrap();
            let plan = Plan { cards: vec![card()], job: "護理師\n輪班".into(), ..Plan::default() };
            let iv = Interview::saving(Ok(helper), coach::Setup::real(), agreed, Source::Silence, plan, Arc::new(|| {}), d.clone());
            std::thread::sleep(Duration::from_millis(600));
            iv.stop();
            ends_within(&iv, 8);
            // Dropping it waits for the file: so does quitting.
            let log = iv.log.clone();
            drop(iv);
            let (all, _) = past::list(&d);
            assert_eq!(all.len(), keep as usize);
            assert_eq!(log.lock().unwrap().saved, all.first().map(|a| a.0.clone()));
            if let Some((f, p)) = all.first() {
                assert_eq!((p.title.as_str(), p.lines[0].text.as_str(), p.practice), ("護理師", "請自我介紹", false));
                let raw = std::fs::read_to_string(f).unwrap();
                assert!(!raw.contains("92%") && !raw.contains("輪班"), "neither the cards nor the job");
            }
        }
    }

    /// The network goes away and comes back.
    #[test]
    fn words_and_cards_go_on_without_the_network() {
        let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = gone.local_addr().unwrap();
        drop(gone);
        let (_sent, mut setup) = api(200.0, String::new());
        setup.url = format!("http://{at}/v1/messages");
        let script = r#"echo '{"type":"ready"}'; echo '{"type":"final","text":"你怎麼處理幻覺？","start":0,"end":1}'; sleep 4; echo '{"type":"final","text":"那成本怎麼控制？","start":4,"end":5}'; exec sleep 30"#;
        let iv = with_coach(script, ALL, setup);
        until(&iv, |s| matches!(s.ai, coach::Ai::Failed(_)));
        assert!(iv.log().shown.is_some() && iv.log().phase == Phase::Listening);
        let back = std::net::TcpListener::bind(at).unwrap();
        serve(back, stream("Q: 成本\n- [1] 準確率 92%"), std::sync::mpsc::channel().0);
        let a = until(&iv, |s| s.answer.as_ref().is_some_and(|a| !a.points.is_empty())).answer.unwrap();
        assert_eq!(a.points[0].text, "準確率 92%");
        until(&iv, |s| s.ai == coach::Ai::Ready);
        std::thread::sleep(Duration::from_secs(3));
        assert!(iv.log().text().contains("你怎麼處理幻覺") && iv.log().text().contains("成本") && !iv.is_over());
    }

    #[test]
    fn questions_and_a_review_come_line_by_line() {
        let done = |r: &dyn Fn() -> import::State| {
            let t = Instant::now();
            while r() == import::State::Working {
                assert!(t.elapsed() < Duration::from_secs(8));
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let (_sent, setup) = api(200.0, stream("題目如下\n- 請介紹自己的經驗\n- 你怎麼排班？\n- 為什麼想來"));
        let q = practice::questions(setup, &[card()], "護理師", Lang::Chinese, Arc::new(|| {}));
        done(&|| q.now().1);
        assert_eq!(q.now(), (["請介紹自己的經驗", "你怎麼排班？", "為什麼想來"].map(String::from).into(), import::State::Done(true)));
        let (_sent, setup) = api(0.0001, stream("Q: 甲"));
        let r = review::start(setup, &[], vec![card()], "", Arc::new(|| {}));
        done(&|| r.now().1);
        assert!(matches!(r.now().1, import::State::Failed(e) if e.contains("limit")), "the month's limit holds here too");
    }

    #[test]
    fn a_picture_of_the_screen_is_asked_about() {
        let (sent, setup) = api(200.0, stream("Q: 知識庫\n- [畫面] 3 秒內回答\n- [1] 準確率 92%\n- [1] 準確率 95%"));
        let iv = with_coach(QUIET, ALL, setup);
        until(&iv, |s| s.ai == coach::Ai::Ready);
        iv.look(question(), Arc::new(|| {}));
        let a = until(&iv, |s| s.cost > 0.0).answer.unwrap();
        assert_eq!(a.points.iter().map(|p| (p.text.as_str(), p.screen)).collect::<Vec<_>>(), [("3 秒內回答", true), ("準確率 92%", false)]);
        let body = sent.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(body.contains("image/jpeg") && body.contains("/9j/"));
        assert!(!iv.log().look.busy && iv.log().look.problem.is_none() && !iv.log().look.empty);
        iv.look(look::Way::File("/nowhere.png".into()), Arc::new(|| {}));
        std::thread::sleep(Duration::from_millis(500));
        assert!(iv.log().look.problem.is_some() && sent.try_recv().is_err());
    }

    /// Not even with the next question.
    #[test]
    fn a_watched_picture_is_gone_once_it_is_turned_off() {
        let (sent, setup) = api(200.0, stream("NOQ"));
        let script = r#"echo '{"type":"ready"}'; sleep 5; echo '{"type":"final","text":"你怎麼處理幻覺？","start":4,"end":5}'; exec sleep 30"#;
        let iv = with_coach(script, ALL, setup);
        iv.watch(Some(question()));
        std::thread::sleep(Duration::from_millis(3800));
        iv.watch(None);
        std::thread::sleep(Duration::from_millis(3500));
        let pictures: Vec<bool> = sent.try_iter().map(|b| b.contains("image/jpeg")).collect();
        assert_eq!(pictures, [true, false]);
    }

    /// A picture takes the place of a question that Claude is on; if it
    /// fails, the question still gets its answer.
    #[test]
    fn a_picture_of_another_place_is_gone() {
        let (sent, setup) = api(200.0, stream("NOQ"));
        let script = r#"echo '{"type":"ready"}'; sleep 3; echo '{"type":"final","text":"你怎麼處理幻覺？","start":2,"end":3}'; exec sleep 30"#;
        let iv = with_coach(script, ALL, setup);
        until(&iv, |s| s.ai == coach::Ai::Ready);
        iv.look(question(), Arc::new(|| {}));
        until(&iv, |s| s.cost > 0.0);
        iv.moved(Some(question()));
        std::thread::sleep(Duration::from_secs(4));
        let pictures: Vec<bool> = sent.try_iter().map(|b| b.contains("image/jpeg")).collect();
        assert_eq!(pictures, [true, false]);
    }

    #[test]
    fn a_failing_picture_doesnt_cost_the_question() {
        let (sent, setup) = api(200.0, "HTTP/1.1 529 Overloaded\r\nconnection: close\r\ncontent-length: 2\r\n\r\n{}".into());
        let script = r#"echo '{"type":"ready"}'; sleep 1; echo '{"type":"partial","text":"你怎麼處理幻覺"}'; exec sleep 30"#;
        let iv = with_coach(script, ALL, setup);
        std::thread::sleep(Duration::from_millis(1300));
        iv.look(question(), Arc::new(|| {}));
        std::thread::sleep(Duration::from_secs(8));
        let pictures: Vec<bool> = sent.try_iter().map(|b| b.contains("image/jpeg")).collect();
        assert_eq!(pictures, [true, true, false]);
    }

    #[test]
    fn it_stops_watching_when_claude_is_gone() {
        let (_sent, setup) = api(0.0001, stream("NOQ"));
        let iv = with_coach(ASKS, ALL, setup);
        iv.watch(Some(question()));
        until(&iv, |s| s.ai == coach::Ai::Limit);
        std::thread::sleep(Duration::from_millis(400));
        assert!(iv.log().look.auto.is_none());
    }

    #[test]
    fn a_picture_without_a_question_says_so() {
        let (_sent, setup) = api(200.0, stream("NOQ"));
        let iv = with_coach(QUIET, ALL, setup);
        until(&iv, |s| s.ai == coach::Ai::Ready);
        iv.look(question(), Arc::new(|| {}));
        until(&iv, |s| s.cost > 0.0);
        assert!(iv.log().look.empty);
    }

    #[test]
    fn a_picture_is_tried_once_more() {
        let (sent, setup) = api(200.0, "HTTP/1.1 529 Overloaded\r\nconnection: close\r\ncontent-length: 2\r\n\r\n{}".into());
        let iv = with_coach(QUIET, ALL, setup);
        until(&iv, |s| s.ai == coach::Ai::Ready);
        iv.look(question(), Arc::new(|| {}));
        std::thread::sleep(Duration::from_secs(6));
        assert_eq!(sent.try_iter().count(), 2);
    }

    /// Off by default; a picture that stays the same goes once.
    #[test]
    fn the_screen_is_only_watched_when_told() {
        let (sent, setup) = api(200.0, stream("NOQ"));
        let iv = with_coach(QUIET, ALL, setup);
        std::thread::sleep(Duration::from_secs(1));
        assert!(iv.log().look.auto.is_none() && sent.try_recv().is_err());
        iv.watch(Some(question()));
        std::thread::sleep(Duration::from_secs(7));
        assert_eq!(sent.try_iter().count(), 1);
        assert!(!iv.log().look.empty, "nobody asked for it");
    }

    /// The question mark comes once the words are settled.
    #[test]
    fn a_watched_picture_comes_after_the_question_before_it() {
        let (sent, setup) = api(200.0, stream("Q: 幻覺\n- [1] 準確率 92%"));
        let script = r#"echo '{"type":"ready"}'; echo '{"type":"partial","text":"你怎麼處理幻覺"}'; sleep 2; echo '{"type":"final","text":"你怎麼處理幻覺？","start":0,"end":2}'; exec sleep 30"#;
        let iv = with_coach(script, ALL, setup);
        iv.watch(Some(question()));
        std::thread::sleep(Duration::from_secs(6));
        let pictures: Vec<bool> = sent.try_iter().map(|b| b.contains("image/jpeg")).collect();
        assert_eq!(pictures.iter().filter(|p| **p).count(), 1, "{pictures:?}");
    }

    #[test]
    fn no_picture_without_consent_to_it() {
        for consent in [Consent { screen: false, ..ALL }, Consent { cloud: false, ..ALL }, Consent { suggestions: false, ..ALL }] {
            let (sent, setup) = api(200.0, stream("NOQ"));
            let iv = with_coach(QUIET, consent, setup);
            iv.look(question(), Arc::new(|| {}));
            iv.watch(Some(question()));
            std::thread::sleep(Duration::from_millis(1500));
            assert!(iv.log().look.auto.is_none() && iv.log().look.waiting.is_none() && !iv.log().look.busy);
            assert!(sent.try_recv().is_err());
        }
    }

    /// They ask, and go on about the company.
    #[test]
    fn talk_after_a_question_isnt_asked_about_over_and_over() {
        let (sent, setup) = api(200.0, stream("NOQ"));
        let script = r#"echo '{"type":"ready"}'; t=你怎麼處理幻覺; for i in 1 2 3 4 5 6; do echo "{\"type\":\"partial\",\"text\":\"$t\"}"; t="${t}我們公司做電商"; sleep 1.4; done; exec sleep 30"#;
        let iv = with_coach(script, ALL, setup);
        std::thread::sleep(Duration::from_secs(10));
        assert_eq!(sent.try_iter().count(), 3);
        drop(iv);
    }

    #[test]
    fn nothing_is_sent_without_consent_or_beyond_the_limit() {
        for (consent, limit, ai) in [
            (Consent { cloud: false, ..ALL }, 200.0, coach::Ai::Off),
            (Consent { suggestions: false, ..ALL }, 200.0, coach::Ai::Off),
            (ALL, 0.0001, coach::Ai::Limit),
        ] {
            let (sent, setup) = api(limit, stream("NOQ"));
            let iv = with_coach(ASKS, consent, setup);
            std::thread::sleep(Duration::from_secs(2));
            assert_eq!(iv.log().coach.ai, ai);
            assert!(sent.try_recv().is_err());
            assert_eq!(iv.log().partial, "你怎麼處理幻覺", "the text goes on");
        }
    }

    #[test]
    fn when_claude_fails_the_interview_goes_on() {
        let refuse = |status: &str| format!("HTTP/1.1 {status}\r\nconnection: close\r\ncontent-length: 2\r\n\r\n{{}}");
        // Once for a key that is wrong, twice when it may work the next time.
        for (reply, times) in [(refuse("401 Unauthorized"), 1), (refuse("529 Overloaded"), 2), (refuse("302 Found\r\nlocation: http://127.0.0.1:1/"), 1)] {
            let (sent, setup) = api(200.0, reply);
            let iv = with_coach(ASKS, ALL, setup);
            until(&iv, |s| if times == 1 { matches!(s.ai, coach::Ai::Stopped(_)) } else { matches!(s.ai, coach::Ai::Failed(_)) });
            std::thread::sleep(Duration::from_secs(4));
            assert_eq!(sent.try_iter().count(), times);
            let log = iv.log();
            assert_eq!((&log.phase, log.coach.cost, log.coach.thinking), (&Phase::Listening, 0.0, false));
            assert!(log.shown.is_some(), "the card is there without it");
        }
        // Nobody answers there.
        let (_, mut setup) = api(200.0, String::new());
        setup.url = "http://127.0.0.1:1/".into();
        let iv = with_coach(ASKS, ALL, setup);
        let s = until(&iv, |s| matches!(s.ai, coach::Ai::Failed(_)));
        assert_eq!((s.cost, iv.log().phase.clone()), (0.0, Phase::Listening));
    }

    #[test]
    fn an_answer_cut_short_counts_in_full() {
        let whole = stream("- [1] 準確率 92%\n");
        let (_sent, setup) = api(200.0, whole.split("event: message_delta").next().unwrap().into());
        let iv = with_coach(ASKS, ALL, setup);
        let s = until(&iv, |s| s.cost > 0.0);
        assert!((s.cost - (0.0002 + 0.0001 + 0.025)).abs() < 1e-9, "{}", s.cost);
        assert_eq!(s.answer.unwrap().points.len(), 1, "what is whole is shown");
    }

    /// The real path: what this Mac plays becomes text. Speaks aloud, and
    /// needs the screen recording permission.
    #[test]
    #[ignore = "speaks aloud; needs the screen recording permission"]
    fn it_hears_what_the_mac_plays() {
        let agreed = Consent { told: true, transcript: true, suggestions: true, cloud: false, screen: false, keep: false }.agreed().unwrap();
        let iv = Interview::start(agreed, Source::System, Plan { cards: vec![card()], ..Plan::default() }, Arc::new(|| {}));
        let until = |what: &dyn Fn(&Log) -> bool, secs| {
            let t = Instant::now();
            while !what(&iv.log()) && t.elapsed() < Duration::from_secs(secs) {
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        until(&|l| l.phase != Phase::Starting, 20);
        assert_eq!(iv.log().phase, Phase::Listening);
        std::thread::sleep(Duration::from_secs(1));
        Command::new("/usr/bin/say").args(["-v", "Meijia", "你怎麼處理模型的幻覺問題"]).status().unwrap();
        until(&|l| l.shown.is_some(), 5);
        iv.stop();
        until(&|l| matches!(l.phase, Phase::Ended(_)), 8);
        let log = iv.log().clone();
        println!("{log:?}");
        assert_eq!(log.phase, Phase::Ended(None));
        assert!(log.heard_sound);
        assert_eq!(log.shown.map(|s| s.card), Some(card()));
    }

    /// A file that isn't sound ends the interview with a reason, and stopping
    /// early ends it without one. Needs the speech model, like the app.
    #[test]
    #[ignore = "needs Apple's speech model for Taiwan Mandarin"]
    fn it_ends_by_itself_and_when_told() {
        let agreed = Consent { told: true, transcript: true, suggestions: true, cloud: false, screen: false, keep: false }.agreed().unwrap();
        let wait = |iv: &Interview| {
            let t = Instant::now();
            while !iv.is_over() && t.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(20));
            }
            iv.log().phase.clone()
        };
        let iv = Interview::start(agreed, Source::File("/etc/hosts".into()), Plan::default(), Arc::new(|| {}));
        assert!(matches!(wait(&iv), Phase::Ended(Some(_))));
        let iv = Interview::start(agreed, Source::File("/System/Library/Sounds/Glass.aiff".into()), Plan::default(), Arc::new(|| {}));
        iv.stop();
        assert_eq!(wait(&iv), Phase::Ended(None));
    }
}
