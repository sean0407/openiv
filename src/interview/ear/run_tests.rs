//! What the header of `ear` promises of an interview's sound. No test here opens
//! a device, asks for a permission or needs a speech model: [`Stage`] has made-up
//! events and levels, and [`Muted`] a real session without a microphone, with
//! sound from the App only. `Real` alone never gets a device from here.
//!
//! None of this has to do with who answers: it is the same in a build for one's
//! own key and in one for the service, and runs in both.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use interview_audio::{Access, Device, Engine, Event, Heard, Hearing, Input, Level, Mic, Source as From, Speaker, Why};

use super::super::{Lang, Line, Log, Mine, Phase, Source, Who, practice, voice};
use super::tests::{Folder, Made, secs, sound, span, theirs, until, write_wav};
use super::{Desk, NO_DEVICE, NO_MIC, NO_SYSTEM, Real, Talk, run, words};

// ---- a desk with nothing on it

#[derive(Default)]
struct Play {
    /// What each session was to listen to, and in which language.
    begun: Vec<(String, interview_audio::Lang)>,
    /// When the last one began.
    zero: Option<Instant>,
    looked: Vec<Device>,
    asked: Vec<Device>,
    refused: bool,
    fails: Option<String>,
    /// How long it takes to begin.
    takes: Duration,
    events: VecDeque<Event>,
    levels: Vec<Level>,
    changes: Vec<interview_audio::Lang>,
    last: Vec<Event>,
    stopped: usize,
    gone: usize,
}

#[derive(Clone, Default)]
struct Stage(Arc<Mutex<Play>>);

/// What `input` would listen to.
fn listens(input: &Input) -> String {
    match input {
        Input::Call { mic } => format!("call, {mic:?}"),
        Input::Room { mic } => format!("room, {mic:?}"),
        Input::Samples { .. } => "samples".into(),
        Input::Sides { theirs, mic } => format!("{}, {mic:?}", if matches!(theirs, From::Computer) { "computer" } else { "fed" }),
    }
}

impl Stage {
    fn see<T>(&self, f: impl FnOnce(&mut Play) -> T) -> T {
        f(&mut self.0.lock().unwrap())
    }

    fn now(&self) -> f64 {
        self.see(|p| p.zero.map_or(0.0, |z| z.elapsed().as_secs_f64()))
    }

    fn say(&self, e: Event) {
        self.see(|p| p.events.push_back(e));
    }

    /// A side as loud as `peak` until now, for 20 ms.
    fn loud(&self, speaker: Speaker, peak: f32) -> f64 {
        let now = self.now();
        self.see(|p| p.levels.push(Level { speaker, span: span(now - 0.02, now), peak }));
        now
    }

    fn began(&self) -> Vec<String> {
        self.see(|p| p.begun.iter().map(|b| b.0.clone()).collect())
    }
}

impl Desk for Stage {
    fn access(&self, device: Device) -> Access {
        self.see(|p| {
            p.looked.push(device);
            if p.refused { Access::Denied } else { Access::Granted }
        })
    }

    fn ask(&self, device: Device) {
        self.see(|p| p.asked.push(device));
    }

    fn begin(&self, input: Input, lang: interview_audio::Lang, _: Arc<dyn Engine>) -> Result<Box<dyn Talk>> {
        let (takes, fails) = self.see(|p| {
            p.begun.push((listens(&input), lang));
            (p.takes, p.fails.clone())
        });
        std::thread::sleep(takes);
        if let Some(why) = fails {
            bail!("{why}");
        }
        self.see(|p| p.zero = Some(Instant::now()));
        Ok(Box::new(Acting(self.clone(), input)))
    }
}

/// Keeps the input, so that who feeds it isn't told that it is over.
struct Acting(Stage, #[allow(dead_code)] Input);

// The input is only kept.
unsafe impl Send for Acting {}

impl Talk for Acting {
    fn next(&self, wait: Duration) -> Option<Event> {
        let until = Instant::now() + wait;
        loop {
            if let Some(e) = self.0.see(|p| p.events.pop_front()) {
                return Some(e);
            }
            if Instant::now() >= until {
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn levels(&self) -> Vec<Level> {
        self.0.see(|p| std::mem::take(&mut p.levels))
    }

    fn now(&self) -> f64 {
        self.0.now()
    }

    fn change(&self, lang: interview_audio::Lang) {
        self.0.see(|p| p.changes.push(lang));
    }

    fn stop(self: Box<Self>) -> Vec<Event> {
        self.0.see(|p| {
            p.stopped += 1;
            p.events.drain(..).chain(std::mem::take(&mut p.last)).chain([Event::Stopped]).collect()
        })
    }
}

impl Drop for Acting {
    fn drop(&mut self) {
        self.0.see(|p| p.gone += 1);
    }
}

/// A real session with what the App feeds it. A microphone that is wanted is
/// written down, and none is opened: what it would hear comes from the stage.
struct Muted(Stage);

struct Both {
    stage: Stage,
    real: Box<dyn Talk>,
}

impl Desk for Muted {
    fn access(&self, device: Device) -> Access {
        self.0.access(device)
    }

    fn ask(&self, device: Device) {
        self.0.ask(device);
    }

    fn begin(&self, input: Input, lang: interview_audio::Lang, engine: Arc<dyn Engine>) -> Result<Box<dyn Talk>> {
        self.0.see(|p| p.begun.push((listens(&input), lang)));
        let input = match input {
            Input::Sides { theirs: From::Fed(fed), .. } => Input::Sides { theirs: From::Fed(fed), mic: Mic::Off },
            Input::Samples { theirs, mine, realtime } => Input::Samples { theirs, mine, realtime },
            _ => bail!("a test listens to no device"),
        };
        let real = Real.begin(input, lang, engine)?;
        let now = real.now();
        self.0.see(|p| p.zero = Instant::now().checked_sub(Duration::from_secs_f64(now)));
        Ok(Box::new(Both { stage: self.0.clone(), real }))
    }
}

impl Talk for Both {
    fn next(&self, wait: Duration) -> Option<Event> {
        self.stage.see(|p| p.events.pop_front()).or_else(|| self.real.next(wait))
    }

    fn levels(&self) -> Vec<Level> {
        let all = self.real.levels();
        self.stage.see(|p| p.levels.extend(&all));
        all
    }

    fn now(&self) -> f64 {
        self.real.now()
    }

    fn change(&self, lang: interview_audio::Lang) {
        self.stage.see(|p| p.changes.push(lang));
        self.real.change(lang);
    }

    fn stop(self: Box<Self>) -> Vec<Event> {
        self.stage.see(|p| p.stopped += 1);
        self.real.stop()
    }
}

// ---- an interview

struct Going {
    log: Arc<Mutex<Log>>,
    stop: Arc<AtomicBool>,
    woken: Arc<Mutex<usize>>,
    end: Option<std::thread::JoinHandle<std::result::Result<(), String>>>,
}

impl Going {
    fn see<T>(&self, f: impl FnOnce(&mut Log) -> T) -> T {
        f(&mut self.log.lock().unwrap())
    }

    fn over(&self) -> bool {
        self.end.as_ref().unwrap().is_finished()
    }

    /// Why it ended.
    fn end(mut self) -> std::result::Result<(), String> {
        until("the end", || self.over());
        self.end.take().unwrap().join().expect("it doesn't crash")
    }

    fn stop(self) -> std::result::Result<(), String> {
        self.stop.store(true, SeqCst);
        self.end()
    }

    fn listens(&self) {
        until("it listens", || {
            assert!(!self.over(), "it is over before that");
            self.see(|l| l.phase == Phase::Listening)
        });
    }
}

/// Whatever a test comes to, nothing goes on after it.
impl Drop for Going {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
    }
}

fn begin(desk: impl Desk + 'static, engine: Arc<dyn Engine>, source: Source, mic: Option<Option<String>>) -> Going {
    let practice = match &source {
        Source::Practice(questions, _) => Some(practice::Shown { questions: questions.clone(), asked: vec![0.0], ..practice::Shown::default() }),
        _ => None,
    };
    let log = Arc::new(Mutex::new(Log { mine: Mine { on: mic.is_some(), ..Mine::default() }, practice, ..Log::default() }));
    let (stop, woken) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(0)));
    let (l, s, w) = (log.clone(), stop.clone(), woken.clone());
    let ready = matches!(source, Source::Practice(..)).then(|| {
        let on = r#"cp "${0%.sh}.wav" "$to"; echo "{\"type\":\"said\",\"n\":$n}""#;
        // Each has its own: another test may be running its.
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let program = voice::tests::script(&format!("ear{}.sh", COUNT.fetch_add(1, SeqCst)), &[], on);
        // A second of quiet, and a second of a question.
        write_wav(&program.with_extension("wav"), &sound(&[(0.0, 1000), (0.3, 1000)]).concat());
        let patience = Duration::from_secs(20);
        practice::preparing(voice::Teller::with(Ok(program), voice::Say::default(), Lang::Chinese, (patience, patience)), &log, &stop)
    });
    let end = std::thread::spawn(move || {
        let wake: super::Wake = Arc::new(move || *w.lock().unwrap() += 1);
        run(&desk, engine, source, ready, mic, None, &l, &s, &wake).map_err(|e| format!("{e:#}"))
    });
    Going { log, stop, woken, end: Some(end) }
}

/// One whose model is there.
fn model() -> Made {
    let made = Made::default();
    made.set(|m| m.says = vec![Heard::Ready]);
    made
}

/// An interview on a stage, that listens.
fn staged(mic: bool) -> (Stage, Going) {
    let stage = Stage::default();
    let going = begin(stage.clone(), model().engine(), Source::System, mic.then_some(None));
    going.listens();
    (stage, going)
}

fn partial(speaker: Speaker, text: &str, start: f64, end: f64) -> Event {
    Event::Partial { speaker, text: text.into(), span: span(start, end) }
}

fn settled(speaker: Speaker, text: &str, start: f64, end: f64) -> Event {
    Event::Final { speaker, text: text.into(), span: span(start, end) }
}

fn lines(log: &Log) -> Vec<(Who, String)> {
    log.lines.iter().map(|l: &Line| (l.who, l.text.clone())).collect()
}

fn line(who: Who, text: &str) -> (Who, String) {
    (who, text.into())
}

const THEM: Speaker = Speaker::Theirs;
const ME: Speaker = Speaker::Mine;

// ---- what it listens to

#[test]
fn without_a_microphone_none_is_touched() {
    for (mic, is) in [(None, "computer, Off"), (Some(None), "computer, Default"), (Some(Some("usb-1".to_string())), "computer, Id(\"usb-1\")")] {
        let stage = Stage::default();
        let off = mic.is_none();
        let going = begin(stage.clone(), model().engine(), Source::System, mic);
        going.listens();
        assert_eq!(stage.began(), [is]);
        if off {
            assert!(!stage.see(|p| p.looked.contains(&Device::Microphone)), "it doesn't even look");
        }
        assert!(stage.see(|p| p.asked.is_empty()), "nobody is asked for what is allowed");
        assert_eq!(going.see(|l| l.mine.problem.clone()), None);
        assert_eq!(going.stop(), Ok(()));
    }
}

/// `Both` has a file in the microphone's place, whatever the plan says.
#[test]
fn files_and_silence_open_no_device() {
    let folder = Folder::new();
    let wav = folder.0.join("a.wav");
    write_wav(&wav, &sound(&[(0.2, 400)]).concat());
    for source in [Source::Silence, Source::File(wav.clone()), Source::Both(wav.clone(), wav.clone())] {
        for mic in [None, Some(None)] {
            let stage = Stage::default();
            // No permission is needed for them either.
            stage.see(|p| p.refused = true);
            let source = match &source {
                Source::File(f) => Source::File(f.clone()),
                Source::Both(a, b) => Source::Both(a.clone(), b.clone()),
                _ => Source::Silence,
            };
            let going = begin(stage.clone(), model().engine(), source, mic);
            going.listens();
            let began = stage.began();
            assert!(["samples", "fed, Off"].contains(&began[0].as_str()), "{began:?}");
            assert!(stage.see(|p| p.asked.is_empty()));
            assert_eq!(going.stop(), Ok(()));
        }
    }
}

// ---- the model

/// However long it takes: `Session` gives up on one that says nothing for a while
/// (here 0.2 s), and keeps two minutes of sound at most.
#[test]
fn nothing_is_heard_before_the_model_is_there() {
    let (stage, made) = (Stage::default(), Made::default());
    made.set(|m| (m.says, m.patience) = (vec![Heard::Downloading], Some(Duration::from_millis(200))));
    let going = begin(stage.clone(), made.engine(), Source::System, Some(None));
    until("it says so", || going.see(|l| l.phase == Phase::Downloading));
    std::thread::sleep(Duration::from_millis(700));
    assert!(stage.began().is_empty(), "it listens while the model is on its way");
    assert!(!going.over() && going.see(|l| l.phase == Phase::Downloading && l.since.is_none()));
    made.set(|m| m.says = vec![Heard::Ready]);
    going.listens();
    assert_eq!(stage.began().len(), 1);
    assert_eq!(going.stop(), Ok(()));
}

#[test]
fn it_can_be_stopped_while_the_model_comes() {
    for opens in [Duration::ZERO, Duration::from_secs(5)] {
        let (stage, made) = (Stage::default(), Made::default());
        made.set(|m| (m.says, m.opens) = (vec![Heard::Downloading], opens));
        let going = begin(stage.clone(), made.engine(), Source::System, None);
        std::thread::sleep(Duration::from_millis(200));
        let t = Instant::now();
        assert_eq!(going.stop(), Ok(()));
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
        assert!(stage.began().is_empty());
    }
}

/// The reasons are the engine's own words, and nothing was listened to.
#[test]
fn without_a_model_it_ends_and_says_why() {
    let cases: [(fn(&mut super::tests::Model), &str); 4] = [
        (|m| m.says = vec![Heard::Failed(Why::NoModel)], "no speech model for zh-TW"),
        (|m| m.says = vec![Heard::Downloading, Heard::Failed(Why::Failed("offline".into()))], "offline"),
        (|m| m.refuses = Some("interview-transcriber is missing".into()), "interview-transcriber is missing"),
        (|m| m.crashes = true, "the transcriber"),
    ];
    for (does, why) in cases {
        let (stage, made) = (Stage::default(), Made::default());
        made.set(does);
        let end = begin(stage.clone(), made.engine(), Source::System, None).end();
        assert!(end.as_ref().is_err_and(|e| e.contains(why)), "{end:?}, not {why}");
        assert!(stage.began().is_empty());
    }
}

/// The real session gets the one that is ready; loading it anew takes seconds.
#[test]
fn the_model_is_loaded_once_and_let_go() {
    let made = model();
    let going = begin(Muted(Stage::default()), made.engine(), Source::Silence, None);
    going.listens();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(made.see(|m| m.opened.clone()), [theirs(Lang::Chinese)]);
    assert!(!going.over());
    assert_eq!(going.stop(), Ok(()));
    until("it is let go", || made.see(|m| m.dropped == m.opened.len()));
}

/// Each that is opened is one of its own. The first `good` are ready at once, and
/// what comes after them does as `then` says.
struct Nth {
    good: usize,
    then: Bad,
    opened: Arc<Mutex<usize>>,
}

#[derive(Clone, Copy, Debug)]
enum Bad {
    Never,
    Refuses,
    Fails,
}

struct One(Option<Heard>);

impl Engine for Nth {
    fn open(&self, _: interview_audio::Lang) -> Result<Box<dyn Hearing>> {
        let n = {
            let mut opened = self.opened.lock().unwrap();
            *opened += 1;
            *opened
        };
        Ok(Box::new(One(match self.then {
            _ if n <= self.good => Some(Heard::Ready),
            Bad::Never => None,
            Bad::Refuses => bail!("no room"),
            Bad::Fails => Some(Heard::Failed(Why::Failed("no room".into()))),
        })))
    }

    fn load_timeout(&self) -> Duration {
        Duration::from_millis(500)
    }
}

impl Hearing for One {
    fn push(&mut self, _: &[f32]) -> Result<()> {
        Ok(())
    }

    fn poll(&mut self) -> Vec<Heard> {
        self.0.take().into_iter().collect()
    }

    fn finish(self: Box<Self>) -> Vec<Heard> {
        vec![]
    }
}

/// A session of two sides opens the engine for both. This writes down how many
/// were opened before that, and whether each side's was ready at once.
struct Opens(Stage, Arc<Mutex<usize>>, Arc<Mutex<(usize, Vec<bool>)>>);

impl Desk for Opens {
    fn access(&self, device: Device) -> Access {
        self.0.access(device)
    }

    fn ask(&self, device: Device) {
        self.0.ask(device);
    }

    fn begin(&self, input: Input, lang: interview_audio::Lang, engine: Arc<dyn Engine>) -> Result<Box<dyn Talk>> {
        let before = *self.1.lock().unwrap();
        let both = [engine.open(lang), engine.open(lang)];
        *self.2.lock().unwrap() = (before, both.into_iter().map(|h| h.is_ok_and(|mut h| h.poll() == [Heard::Ready])).collect());
        self.0.begin(input, lang, engine)
    }
}

/// `open` doesn't tell which side it is for, and the microphone's may be the
/// first: so both have to be there before.
#[test]
fn their_side_never_waits_for_the_model() {
    let (stage, sides, opened) = (Stage::default(), Arc::<Mutex<(usize, Vec<bool>)>>::default(), Arc::<Mutex<usize>>::default());
    let engine = Arc::new(Nth { good: 2, then: Bad::Never, opened: opened.clone() });
    let going = begin(Opens(stage.clone(), opened.clone(), sides.clone()), engine, Source::System, Some(None));
    going.listens();
    assert_eq!(*sides.lock().unwrap(), (2, vec![true, true]), "one of them is still to be loaded, and that may be theirs");
    assert_eq!((stage.began(), *opened.lock().unwrap()), (vec!["computer, Default".into()], 2));
    assert_eq!(going.see(|l| l.mine.problem.clone()), None);
    assert_eq!(going.stop(), Ok(()));

    // Nobody else needs one.
    let (stage, opened) = (Stage::default(), Arc::<Mutex<usize>>::default());
    let going = begin(stage.clone(), Arc::new(Nth { good: 1, then: Bad::Never, opened: opened.clone() }), Source::System, None);
    going.listens();
    assert_eq!(*opened.lock().unwrap(), 1);
    assert_eq!(going.stop(), Ok(()));
}

/// If there is only one, it is theirs: without them there is no interview.
#[test]
fn a_model_that_fails_is_the_microphones() {
    for (then, why) in [(Bad::Refuses, "no room"), (Bad::Fails, "no room"), (Bad::Never, "the transcriber took too long to load")] {
        let stage = Stage::default();
        let going = begin(stage.clone(), Arc::new(Nth { good: 1, then, opened: Arc::default() }), Source::System, Some(None));
        going.listens();
        assert_eq!(stage.began(), ["computer, Off"], "{then:?}: it may be their side that fails");
        assert_eq!(going.see(|l| l.mine.problem.clone()).as_deref(), Some(why), "{then:?}");
        stage.say(settled(THEM, "請說", 0.1, 0.5));
        until("their words", || going.see(|l| l.lines.len() == 1));
        assert_eq!(going.stop(), Ok(()));
    }
    // And with none it ends.
    let stage = Stage::default();
    let end = begin(stage.clone(), Arc::new(Nth { good: 0, then: Bad::Refuses, opened: Arc::default() }), Source::System, Some(None)).end();
    assert!(end.as_ref().is_err_and(|e| e.contains("no room")), "{end:?}");
    assert!(stage.began().is_empty());
}

/// Engines whose strings a test holds, each its own: the first that is opened is 0.
#[derive(Clone, Default)]
struct Hands(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    opened: usize,
    says: Vec<VecDeque<Heard>>,
    patience: Duration,
}

struct Hand(Hands, usize);

impl Hands {
    fn new(patience: Duration) -> Hands {
        let hands = Hands::default();
        hands.0.lock().unwrap().patience = patience;
        hands
    }

    /// Also before it is opened.
    fn say(&self, which: usize, h: Heard) {
        let mut held = self.0.lock().unwrap();
        if held.says.len() <= which {
            held.says.resize_with(which + 1, VecDeque::new);
        }
        held.says[which].push_back(h);
    }

    fn opened(&self) -> usize {
        self.0.lock().unwrap().opened
    }

    /// That was heard, and whoever waits for it had time to see it.
    fn seen(&self, which: usize) {
        until("it is heard", || self.0.lock().unwrap().says[which].is_empty());
        std::thread::sleep(Duration::from_millis(60));
    }
}

impl Engine for Hands {
    fn open(&self, _: interview_audio::Lang) -> Result<Box<dyn Hearing>> {
        let mut held = self.0.lock().unwrap();
        held.opened += 1;
        Ok(Box::new(Hand(self.clone(), held.opened - 1)))
    }

    fn load_timeout(&self) -> Duration {
        self.0.lock().unwrap().patience
    }
}

impl Hearing for Hand {
    fn push(&mut self, _: &[f32]) -> Result<()> {
        Ok(())
    }

    fn poll(&mut self) -> Vec<Heard> {
        self.0.0.lock().unwrap().says.get_mut(self.1).and_then(|s| s.pop_front()).into_iter().collect()
    }

    fn finish(self: Box<Self>) -> Vec<Heard> {
        vec![]
    }
}

fn fails(why: &str) -> Heard {
    Heard::Failed(Why::Failed(why.into()))
}

/// Opens the engine for each side, and writes down what they say in a moment.
/// `ends`: this one ends just before that.
struct Sides {
    stage: Stage,
    hands: Hands,
    ends: Option<usize>,
    said: Arc<Mutex<Vec<Vec<Heard>>>>,
}

impl Sides {
    fn new(hands: &Hands, ends: Option<usize>) -> Sides {
        Sides { stage: Stage::default(), hands: hands.clone(), ends, said: Arc::default() }
    }
}

impl Desk for Sides {
    fn access(&self, device: Device) -> Access {
        self.stage.access(device)
    }

    fn ask(&self, device: Device) {
        self.stage.ask(device);
    }

    fn begin(&self, input: Input, lang: interview_audio::Lang, engine: Arc<dyn Engine>) -> Result<Box<dyn Talk>> {
        if let Some(which) = self.ends {
            self.hands.say(which, fails("gone"));
        }
        let many = if listens(&input).ends_with("Off") { 1 } else { 2 };
        let mut all: Vec<_> = (0..many).map(|_| (engine.open(lang).unwrap(), vec![])).collect();
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(100) || all.iter().any(|a| a.1.is_empty()) && t.elapsed() < Duration::from_secs(5) {
            all.iter_mut().for_each(|(h, said)| said.extend(h.poll()));
            std::thread::sleep(Duration::from_millis(2));
        }
        *self.said.lock().unwrap() = all.into_iter().map(|a| a.1).collect();
        self.stage.begin(input, lang, engine)
    }
}

/// Why it failed is known: nobody waits for ever for the other.
#[test]
fn one_that_fails_is_told_though_the_other_says_nothing() {
    for before in [vec![], vec![Heard::Downloading]] {
        let (stage, hands) = (Stage::default(), Hands::new(Duration::from_millis(500)));
        before.into_iter().for_each(|h| hands.say(1, h));
        hands.say(0, fails("no room"));
        let end = begin(stage.clone(), Arc::new(hands.clone()), Source::System, Some(None)).end();
        assert_eq!(end, Err("no room".into()));
        assert!(stage.began().is_empty());
        assert_eq!(hands.opened(), 2, "no other was ready");
    }
}

/// The first time on a Mac: both fetch the model, and macOS refuses one of them.
/// It takes longer than `load_timeout`, and each `Downloading` is a sign of life.
#[test]
fn one_that_was_refused_while_the_other_fetched_the_model_is_tried_again() {
    let hands = Hands::new(Duration::from_secs(2));
    let desk = Sides::new(&hands, None);
    let (stage, said) = (desk.stage.clone(), desk.said.clone());
    hands.say(0, Heard::Failed(Why::NoModel));
    hands.say(2, Heard::Ready);
    let going = begin(desk, Arc::new(hands.clone()), Source::System, Some(None));
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(2500) {
        hands.say(1, Heard::Downloading);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!going.over(), "it is still being fetched");
    assert_eq!((hands.opened(), stage.began().len()), (2, 0), "not before the other is ready");
    hands.say(1, Heard::Ready);
    going.listens();
    assert_eq!((stage.began(), hands.opened()), (vec!["computer, Default".into()], 3));
    assert_eq!(*said.lock().unwrap(), [[Heard::Ready], [Heard::Ready]]);
    assert_eq!(going.see(|l| l.mine.problem.clone()), None);
    assert_eq!(going.stop(), Ok(()));
}

/// The same, but it only waits, and says nothing of it.
#[test]
fn one_that_was_silent_while_the_other_fetched_the_model_is_tried_again() {
    let (stage, hands) = (Stage::default(), Hands::new(Duration::from_secs(1)));
    hands.say(0, Heard::Downloading);
    hands.say(2, Heard::Ready);
    let going = begin(stage.clone(), Arc::new(hands.clone()), Source::System, Some(None));
    until("both are opened", || hands.opened() == 2);
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!going.over() && stage.began().is_empty(), "neither is ready, and neither failed");
    hands.say(0, Heard::Ready);
    going.listens();
    assert_eq!((stage.began(), hands.opened()), (vec!["computer, Default".into()], 3));
    assert_eq!(going.stop(), Ok(()));
}

/// Only once; and then it is known why.
#[test]
fn one_that_fails_twice_is_the_microphones() {
    for (again, why) in [(Some("still no room"), "still no room"), (None, "no room")] {
        let (stage, hands) = (Stage::default(), Hands::new(Duration::from_secs(1)));
        hands.say(0, fails("no room"));
        hands.say(1, Heard::Ready);
        again.into_iter().for_each(|w| hands.say(2, fails(w)));
        hands.say(3, Heard::Ready);
        let going = begin(stage.clone(), Arc::new(hands.clone()), Source::System, Some(None));
        going.listens();
        assert_eq!((stage.began(), hands.opened()), (vec!["computer, Off".into()], 3));
        assert_eq!(going.see(|l| l.mine.problem.clone()).as_deref(), Some(why));
        assert_eq!(going.stop(), Ok(()));
    }
}

/// The interview waits no longer for the second try than it would have for the
/// first; and the person can stop it.
#[test]
fn the_second_try_has_only_the_time_that_is_left() {
    let (stage, hands) = (Stage::default(), Hands::new(Duration::from_secs(4)));
    hands.say(0, Heard::Ready);
    let going = begin(stage.clone(), Arc::new(hands.clone()), Source::System, Some(None));
    hands.seen(0);
    let t = Instant::now();
    std::thread::sleep(Duration::from_millis(2800));
    hands.say(1, fails("no room"));
    until("it is tried again", || hands.opened() == 3 || !stage.began().is_empty());
    assert_eq!(hands.opened(), 3, "it wasn't tried again");
    going.listens();
    assert!(t.elapsed() < Duration::from_secs(6), "{:?}", t.elapsed());
    assert_eq!(stage.began(), ["computer, Off"]);
    assert_eq!(going.stop(), Ok(()));

    let (stage, hands) = (Stage::default(), Hands::new(Duration::from_secs(30)));
    hands.say(0, Heard::Ready);
    hands.say(1, fails("no room"));
    let going = begin(stage.clone(), Arc::new(hands.clone()), Source::System, Some(None));
    until("it is tried again", || hands.opened() == 3);
    let t = Instant::now();
    assert_eq!(going.stop(), Ok(()));
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    assert!(stage.began().is_empty());
}

/// It was ready, and ended while the other was waited for: nobody gets that one.
#[test]
fn one_that_ended_after_it_was_ready_is_nobodys() {
    // What another in its place says, and what it then listens to.
    for (again, is) in [(Heard::Ready, "computer, Default"), (fails("gone, too"), "computer, Off")] {
        let hands = Hands::new(Duration::from_secs(10));
        let desk = Sides::new(&hands, None);
        let (stage, said) = (desk.stage.clone(), desk.said.clone());
        hands.say(0, Heard::Ready);
        hands.say(2, again);
        let going = begin(desk, Arc::new(hands.clone()), Source::System, Some(None));
        hands.seen(0);
        hands.say(0, fails("gone"));
        hands.seen(0);
        assert!(!going.over() && stage.began().is_empty(), "the other is still on its way");
        hands.say(1, Heard::Ready);
        going.listens();
        assert_eq!((stage.began(), hands.opened()), (vec![is.to_string()], 3));
        assert!(said.lock().unwrap().iter().all(|s| *s == [Heard::Ready]), "{said:?}");
        assert_eq!(going.see(|l| l.mine.problem.clone()).as_deref(), is.ends_with("Off").then_some("gone, too"));
        assert_eq!(going.stop(), Ok(()));
    }
    // The other fails, too: there is none.
    let (stage, hands) = (Stage::default(), Hands::new(Duration::from_secs(10)));
    hands.say(0, Heard::Ready);
    let going = begin(stage.clone(), Arc::new(hands.clone()), Source::System, Some(None));
    hands.seen(0);
    hands.say(0, fails("gone"));
    hands.seen(0);
    hands.say(1, fails("gone"));
    assert_eq!(going.end(), Err("gone".into()));
    assert!(stage.began().is_empty());
}

/// Or just before the session opens it.
#[test]
fn one_that_ended_isnt_handed_out() {
    for mic in [false, true] {
        let hands = Hands::new(Duration::from_secs(10));
        // One more than there are sides, in its place.
        (0..2 + mic as usize).for_each(|i| hands.say(i, Heard::Ready));
        let desk = Sides::new(&hands, Some(0));
        let said = desk.said.clone();
        let going = begin(desk, Arc::new(hands.clone()), Source::System, mic.then_some(None));
        going.listens();
        assert_eq!(*said.lock().unwrap(), vec![[Heard::Ready]; 1 + mic as usize], "a side got one that had ended");
        assert_eq!(going.stop(), Ok(()));
    }
}

// ---- when a question is over

/// `coach` acts 0.3 s after `loud`. That is when they were loud, and not when
/// somebody looked; a device that gives nothing from then on changes nothing.
#[test]
fn how_long_they_have_been_quiet_is_known_at_once() {
    let (stage, going) = staged(false);
    let mut late = vec![];
    for i in 0..30 {
        let (end, told) = (stage.loud(THEM, 0.2), Instant::now());
        let zero = stage.see(|p| p.zero.unwrap());
        let at = zero + Duration::from_secs_f64(end);
        until("it is known", || going.see(|l| l.loud.is_some_and(|l| l + Duration::from_millis(3) >= at)));
        late.push(told.elapsed());
        let loud = going.see(|l| l.loud.unwrap());
        assert!(loud <= at + Duration::from_millis(5), "{i}: later than it was, by {:?}", loud - at);
        std::thread::sleep(Duration::from_millis(7));
    }
    late.sort();
    assert!(late[15] < Duration::from_millis(20) && late[28] < Duration::from_millis(50), "it takes {:?}, and up to {:?}", late[15], late[28]);
    // Nothing comes any more: no level, no event.
    let last = going.see(|l| l.loud.unwrap());
    std::thread::sleep(Duration::from_millis(350));
    assert_eq!(going.see(|l| l.loud), Some(last));
    assert_eq!(going.stop(), Ok(()));
}

/// The early call only goes out once the words cover the talk.
#[test]
fn words_cover_the_talk_they_are_of() {
    let (stage, going) = staged(false);
    std::thread::sleep(Duration::from_millis(400));
    let end = stage.loud(THEM, 0.2);
    until("loud", || going.see(|l| l.loud.is_some()));
    stage.say(partial(THEM, "你怎麼", 0.0, end - 0.2));
    until("some words", || going.see(|l| l.partial == "你怎麼"));
    assert!(!going.see(|l| l.covered()), "0.2 s are missing");
    let t = Instant::now();
    stage.say(partial(THEM, "你怎麼處理幻覺", 0.0, end + 0.01));
    until("all words", || going.see(|l| l.partial == "你怎麼處理幻覺"));
    assert!(t.elapsed() < Duration::from_millis(50), "words wait for {:?}", t.elapsed());
    assert!(going.see(|l| l.covered()));
    assert_eq!(going.stop(), Ok(()));
}

#[test]
fn faint_sound_a_steady_noise_and_the_person_are_no_talk_of_theirs() {
    let (stage, going) = staged(true);
    stage.loud(ME, 0.5);
    std::thread::sleep(Duration::from_millis(80));
    assert!(going.see(|l| l.loud.is_none() && !l.heard_sound), "that was the person");
    stage.loud(THEM, 0.0005);
    std::thread::sleep(Duration::from_millis(80));
    assert!(going.see(|l| l.loud.is_none() && !l.heard_sound), "that is silence");
    stage.loud(THEM, 0.005);
    until("some sound", || going.see(|l| l.heard_sound));
    assert!(going.see(|l| l.loud.is_none()), "a call's background");
    let hum = |peaks: &dyn Fn(usize) -> f32| {
        for i in 0..30 {
            stage.loud(THEM, peaks(i));
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(50));
        going.see(|l| l.steady)
    };
    assert!(hum(&|_| 0.05), "always as loud: a noise");
    assert!(!hum(&|i| if i % 5 == 0 { 0.02 } else { 0.2 }), "that is a voice");
    assert_eq!(going.stop(), Ok(()));
}

/// The shared part says that the times of its levels may go back once.
#[test]
fn a_level_from_before_doesnt_take_the_time_back() {
    let (stage, going) = staged(false);
    std::thread::sleep(Duration::from_millis(500));
    stage.loud(THEM, 0.2);
    until("loud", || going.see(|l| l.loud.is_some()));
    let loud = going.see(|l| l.loud.unwrap());
    stage.see(|p| p.levels.push(Level { speaker: THEM, span: span(0.1, 0.12), peak: 0.2 }));
    std::thread::sleep(Duration::from_millis(100));
    assert!(going.see(|l| l.loud.unwrap()) + Duration::from_millis(5) >= loud);
    assert_eq!(going.stop(), Ok(()));
}

/// All of it with a real session: sound from 1 s to 2 s in the file, and words of
/// it, though the model waited and silence went ahead.
#[test]
fn the_times_are_those_of_the_sound() {
    let (folder, stage) = (Folder::new(), Stage::default());
    let wav = folder.0.join("a.wav");
    write_wav(&wav, &sound(&[(0.0, 1000), (0.2, 1000), (0.0, 1500), (0.3, 1000)]).concat());
    let made = Made::default().with(|m, _| {
        // It writes each once it has some silence after it, in its own time.
        for (loud, text) in [(0.15..0.22, "第一句"), (0.25..0.32, "第二句")] {
            let is = |s: &f32| loud.contains(&s.abs());
            if let Some(end) = m.got.iter().rposition(is).filter(|e| e + 19200 < m.got.len())
                && !m.last.iter().any(|h| matches!(h, Heard::Final(t, _) if t == text))
            {
                let h = Heard::Final(text.into(), span(secs(m.got.iter().position(is).unwrap()), secs(end)));
                m.last.push(h.clone());
                m.says.push(h);
            }
        }
        Ok(())
    });
    made.set(|m| (m.says, m.opens) = (vec![Heard::Ready], Duration::from_millis(500)));
    let going = begin(Muted(stage.clone()), made.engine(), Source::File(wav), None);
    until("both", || going.see(|l| l.lines.len() >= 2));
    let (lines, since, loud, zero) = going.see(|l| (l.lines.clone(), l.since.unwrap(), l.loud.unwrap(), stage.see(|p| p.zero.unwrap())));
    for (l, (start, end)) in lines.iter().zip([(1.0, 2.0), (3.5, 4.5)]) {
        assert!((l.start - start).abs() < 0.05 && (l.end - end).abs() < 0.05, "{l:?}");
    }
    let off = since.saturating_duration_since(zero).max(zero.saturating_duration_since(since));
    assert!(off < Duration::from_millis(60), "`since` is off by {off:?}");
    assert!((loud.duration_since(since).as_secs_f64() - 4.5).abs() < 0.08, "loud until {:?}", loud.duration_since(since));
    made.set(|m| m.last.clear());
    assert_eq!(going.stop(), Ok(()));
}

// ---- what goes away

#[test]
fn a_microphone_that_is_gone_leaves_their_side_alone() {
    for (why, text) in [(Why::NoPermission, NO_MIC), (Why::NoDevice, NO_DEVICE), (Why::Failed("the microphone doesn't start".into()), "the microphone doesn't start")] {
        let (stage, going) = staged(true);
        // In a practice it may be ready first.
        stage.say(Event::Ready(ME));
        stage.say(settled(ME, "我先說明一下", 0.1, 1.0));
        stage.say(settled(THEM, "請說", 1.1, 1.3));
        until("both", || going.see(|l| l.lines.len() == 2));
        assert_eq!(going.see(|l| l.mine.problem.clone()), None);
        stage.say(Event::Lost { speaker: ME, why });
        until("it says so", || going.see(|l| l.mine.problem.is_some()));
        assert_eq!(going.see(|l| l.mine.problem.clone()).as_deref(), Some(text));
        stage.say(settled(THEM, "你怎麼排班？", 2.0, 3.0));
        until("their words go on", || going.see(|l| l.lines.len() == 3));
        stage.loud(THEM, 0.2);
        until("and their sound", || going.see(|l| l.loud.is_some()));
        assert_eq!(stage.began().len(), 1, "beginning again would leave out what they say meanwhile");
        assert_eq!(going.see(|l| l.phase.clone()), Phase::Listening);
        assert_eq!(going.stop(), Ok(()));
    }
}

/// Another one takes its place, or it is back: nothing of that is an event, and
/// the person's words go on.
#[test]
fn a_microphone_that_comes_back_is_heard_again() {
    let (stage, going) = staged(true);
    stage.say(settled(ME, "我先說明一下", 0.1, 1.0));
    stage.say(settled(ME, "接著是第二點", 9.0, 10.0));
    until("both", || going.see(|l| l.lines.len() == 2));
    assert_eq!(going.see(|l| (lines(l), l.mine.problem.clone())), (vec![line(Who::Me, "我先說明一下"), line(Who::Me, "接著是第二點")], None));
    assert_eq!(going.stop(), Ok(()));
}

#[test]
fn when_their_sound_is_gone_it_ends_with_its_words() {
    // As when somebody ends it in macOS's menu.
    for mic in [false, true] {
        let (stage, going) = staged(mic);
        stage.say(settled(THEM, "最後一句", 0.1, 1.0));
        stage.say(Event::Lost { speaker: THEM, why: Why::Failed("The user stopped the stream".into()) });
        until("the end", || going.over());
        assert_eq!(going.see(|l| lines(l)), [line(Who::Them, "最後一句")]);
        assert_eq!(stage.see(|p| (p.stopped, p.gone)), (1, 1));
        assert_eq!(going.end(), Err("The user stopped the stream".into()));
    }
}

/// The shared part never makes macOS ask; today it does, at the first interview.
#[test]
fn without_permission_for_their_sound_macos_asks_and_it_says_why() {
    let stage = Stage::default();
    stage.see(|p| {
        p.refused = true;
        p.fails = Some("nothing to listen to: NoPermission".into());
    });
    let end = begin(stage.clone(), model().engine(), Source::System, None).end();
    assert_eq!(end, Err(NO_SYSTEM.into()));
    assert_eq!(stage.see(|p| p.asked.clone()), [Device::SystemSound]);

    // It was taken away in between, and the microphone is still there.
    let (stage, going) = staged(true);
    stage.say(Event::Lost { speaker: THEM, why: Why::NoPermission });
    assert_eq!(going.end(), Err(NO_SYSTEM.into()));
    drop(stage);

    // Something else is wrong.
    let stage = Stage::default();
    stage.see(|p| p.fails = Some("the devices take too long to open".into()));
    let end = begin(stage.clone(), model().engine(), Source::System, None).end();
    assert_eq!(end, Err("the devices take too long to open".into()));
    assert!(stage.see(|p| p.asked.is_empty()));
}

/// The shared part's error is text; a person reads the same as when it is lost
/// later. Theirs is the first.
#[test]
fn why_it_cant_begin_is_said_as_when_it_is_lost() {
    let quoted = Why::Failed("\"Display 1\", gone:\n無法擷取".into());
    let slow = Why::Failed("macOS doesn't answer".into());
    for why in [Why::NoDevice, Why::NoPermission, slow, quoted] {
        for (mic, others) in [(false, vec![]), (true, vec![Why::NoPermission]), (true, vec![Why::Failed("the microphone doesn't start".into())])] {
            let stage = Stage::default();
            let all: Vec<String> = [&why].into_iter().chain(&others).map(|w| format!("{w:?}")).collect();
            stage.see(|p| p.fails = Some(format!("nothing to listen to: {}", all.join(", "))));
            let end = begin(stage.clone(), model().engine(), Source::System, mic.then_some(None)).end();
            assert_eq!(end, Err(words(Who::Them, &why, Lang::Chinese)), "{all:?}");

            let (stage, going) = staged(mic);
            stage.say(Event::Lost { speaker: THEM, why: why.clone() });
            assert_eq!(going.end(), end, "two texts for the same");
        }
    }
}

#[test]
fn why_their_sound_cant_be_had_is_there_in_both_languages() {
    let slow = ["macOS doesn't answer", "the devices take too long to open"].map(|s| Why::Failed(s.into()));
    for why in [Why::NoDevice].into_iter().chain(slow) {
        let key = words(Who::Them, &why, Lang::Chinese);
        assert_eq!(crate::i18n::translate(false, &key), key);
        let zh = crate::i18n::translate(true, &key);
        assert!(zh.chars().any(|c| ('一'..='龥').contains(&c)), "not in Chinese: {key}");
    }
}

/// `i18n` has all that a person may get to read of this.
#[test]
fn why_nothing_is_heard_is_there_in_both_languages() {
    let app = include_str!("../../app/interview.rs");
    assert!(app.contains(&format!("const NO_MIC: &str = \"{NO_MIC}\"")), "two texts for the same");
    assert_eq!(words(Who::Them, &Why::NoPermission, Lang::Chinese), NO_SYSTEM);
    assert_eq!(words(Who::Me, &Why::NoPermission, Lang::Chinese), NO_MIC);
    assert_eq!(words(Who::Me, &Why::NoDevice, Lang::Chinese), NO_DEVICE);
    assert_eq!(words(Who::Me, &Why::NoModel, Lang::English), "no speech model for en-US");
    for (key, says) in [(NO_SYSTEM, "螢幕與系統錄音"), (NO_MIC, "麥克風"), (NO_DEVICE, "麥克風")] {
        assert_eq!(crate::i18n::translate(false, key), key);
        let zh = crate::i18n::translate(true, key);
        assert!(zh.contains(says), "not in Chinese: {key}");
    }
}

/// Theirs ends the interview, the App lives on; the real session, and an engine
/// that panics.
#[test]
fn a_transcriber_that_crashes_ends_the_interview_not_the_app() {
    let made = model();
    let going = begin(Muted(Stage::default()), made.engine(), Source::Silence, None);
    going.listens();
    made.set(|m| m.crashes = true);
    let end = going.end();
    assert!(end.as_ref().is_err_and(|e| !e.is_empty() && !e.contains("Failed(")), "{end:?}");
}

// ---- echo and practice

/// What gets past the shared part in its first seconds is still left out.
#[test]
fn their_words_from_the_loudspeakers_are_not_the_persons() {
    let (stage, going) = staged(true);
    stage.say(settled(THEM, "請談談你怎麼處理模型的幻覺", 0.2, 3.0));
    stage.say(settled(ME, "談談你怎麼處理模型的換覺", 0.4, 3.1));
    stage.say(settled(ME, "我會先建立評估集", 4.0, 6.0));
    until("the answer", || going.see(|l| l.lines.len() >= 2));
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(going.see(|l| lines(l)), [line(Who::Them, "請談談你怎麼處理模型的幻覺"), line(Who::Me, "我會先建立評估集")]);
    assert_eq!(going.stop(), Ok(()));
}

/// The question is theirs, when it is said, and as long as it takes; with a
/// microphone beside it, that isn't opened here.
#[test]
fn a_practices_question_is_theirs_and_on_time() {
    // To measure only: this never passes.
    use super::super::practice::{TRACE, Trace};
    let mut all: Vec<(f64, f64, String)> = vec![];
    for _ in 0..90 {
        *TRACE.lock().unwrap() = Trace { t0: Some(Instant::now()), longest: Default::default() };
        let (off, stood) = a_practices_question();
        let l = TRACE.lock().unwrap().longest.iter().map(|(k, (ms, at))| format!("{k} {ms:.0}@{at:.2}")).collect::<Vec<_>>().join(", ");
        all.push((off, stood, l));
    }
    all.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    let offs: Vec<String> = all.iter().map(|x| format!("{:.3}", x.0)).collect();
    let worst: Vec<String> = all.iter().take(6).chain(all.iter().rev().take(2)).map(|x| format!("off {:.3} stood {:.3}: {}", x.0, x.1, x.2)).collect();
    panic!("MEASURED offs {}\nMEASURED {}", offs.join(" "), worst.join("\nMEASURED "));
}

/// How many seconds after its time the question is heard, and the longest that
/// nothing ran meanwhile, as a thread sees it that has nothing to do with it.
fn a_practices_question() -> (f64, f64) {
    let over = Arc::new(AtomicBool::new(false));
    let watch = std::thread::spawn({
        let over = over.clone();
        move || {
            let (mut last, mut longest) = (Instant::now(), 0.0f64);
            while !over.load(SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
                longest = longest.max(last.elapsed().as_secs_f64());
                last = Instant::now();
            }
            longest
        }
    });
    let stage = Stage::default();
    let made = model().with(|m, _| {
        let loud = |s: &f32| s.abs() > 0.25;
        if m.last.is_empty() && m.got.iter().filter(|s| loud(s)).count() >= 47000 {
            let from = secs(m.got.iter().position(loud).unwrap());
            let h = Heard::Final("你怎麼排班".into(), span(from, from + 1.0));
            m.last.push(h.clone());
            m.says.push(h);
        }
        Ok(())
    });
    let going = begin(Muted(stage.clone()), made.engine(), Source::Practice(vec!["你怎麼排班？".into(), "還有呢？".into()], false), Some(None));
    going.listens();
    assert_eq!(stage.began(), ["fed, Default"]);
    until("the question", || going.see(|l| !l.lines.is_empty()));
    let (asked, l) = going.see(|l| (l.practice.as_ref().unwrap().asked[0], l.lines[0].clone()));
    over.store(true, SeqCst);
    let stood = watch.join().unwrap();
    // The loudspeakers in the microphone, and then the person.
    stage.say(settled(ME, "你怎麼排班", l.start + 0.1, l.end + 0.1));
    stage.say(settled(ME, "我提前兩週公布", l.end + 0.5, l.end + 1.0));
    until("the answer", || going.see(|l| l.lines.len() >= 2));
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(going.see(|l| lines(l)), [line(Who::Them, "你怎麼排班"), line(Who::Me, "我提前兩週公布")]);
    // Nobody's sound but the question's, though somebody plays the Mac's.
    assert!(!stage.see(|p| p.looked.contains(&Device::SystemSound) || !p.asked.is_empty()));
    made.set(|m| m.last.clear());
    assert_eq!(going.stop(), Ok(()), "that nobody takes the sound any more is no failure");
    // The second of quiet comes first.
    (l.start - asked - 1.0, stood)
}

#[test]
fn a_practice_without_a_microphone_goes_on() {
    let stage = Stage::default();
    let going = begin(stage.clone(), model().engine(), Source::Practice(vec!["第一題？".into()], false), None);
    going.listens();
    assert_eq!(stage.began(), ["fed, Off"]);
    until("it is said", || going.see(|l| l.practice.as_ref().unwrap().speaking));
    assert_eq!(going.stop(), Ok(()));
}

// ---- the language

#[test]
fn a_change_of_language_takes_no_line_back() {
    let (stage, going) = staged(true);
    stage.loud(THEM, 0.2);
    until("loud", || going.see(|l| l.loud.is_some()));
    stage.say(settled(THEM, "請自我介紹", 0.5, 2.0));
    stage.say(settled(ME, "我做過三年門市", 3.0, 5.0));
    stage.say(settled(THEM, "hao du yu", 6.0, 7.0));
    stage.say(partial(THEM, "ken nai", 8.0, 9.0));
    until("their words", || going.see(|l| l.partial == "ken nai"));
    going.see(|l| l.want = Lang::English);
    until("it is told", || stage.see(|p| p.changes == [interview_audio::Lang::EnUs]));
    stage.say(Event::Downloading);
    until("it is fetched", || going.see(|l| l.fetching));
    assert!(going.see(|l| l.lang == Lang::Chinese && !l.covered()), "it hasn't changed yet");
    // The old one goes on meanwhile.
    stage.say(partial(THEM, "ken nai de", 8.0, 9.5));
    until("still the old one", || going.see(|l| l.partial == "ken nai de"));
    for speaker in [THEM, ME] {
        stage.say(Event::Lang { speaker, lang: interview_audio::Lang::EnUs, from: 2.5 });
    }
    until("it has changed", || going.see(|l| l.lang == Lang::English));
    let old = [line(Who::Them, "請自我介紹"), line(Who::Me, "我做過三年門市"), line(Who::Them, "hao du yu"), line(Who::Them, "ken nai de")];
    going.see(|l| {
        assert_eq!((lines(l), l.partial.as_str(), l.fetching, l.want), (old.to_vec(), "", false, Lang::English));
        assert!(!l.covered(), "nobody has written it in English yet");
    });
    // The last seconds once more: theirs are why it was changed, and the person's
    // are there.
    stage.say(settled(ME, "I did three years", 3.0, 5.0));
    stage.say(settled(THEM, "How do you do it?", 6.0, 9.5));
    stage.say(settled(ME, "First, a plan", 11.0, 12.0));
    until("the new words", || going.see(|l| l.lines.iter().any(|l| l.text == "First, a plan")));
    let mut all = old.to_vec();
    all.extend([line(Who::Them, "How do you do it?"), line(Who::Me, "First, a plan")]);
    assert_eq!(going.see(|l| lines(l)), all);
    assert_eq!(stage.began().len(), 1);
    assert_eq!(going.stop(), Ok(()));
}

#[test]
fn a_language_that_isnt_to_be_had_changes_nothing() {
    let (stage, going) = staged(false);
    stage.say(partial(THEM, "你怎麼", 0.0, 1.0));
    going.see(|l| l.want = Lang::English);
    until("it is told", || stage.see(|p| !p.changes.is_empty()));
    stage.say(Event::Downloading);
    until("it is fetched", || going.see(|l| l.fetching));
    // Changed back meanwhile.
    going.see(|l| l.want = Lang::Chinese);
    until("back", || stage.see(|p| p.changes.last() == Some(&interview_audio::Lang::ZhTw)) && going.see(|l| !l.fetching));
    stage.say(Event::Lang { speaker: THEM, lang: interview_audio::Lang::ZhTw, from: 1.5 });
    std::thread::sleep(Duration::from_millis(50));
    going.see(|l| assert_eq!((l.lang, l.want, l.partial.as_str(), &l.lang_problem, l.lines.len()), (Lang::Chinese, Lang::Chinese, "你怎麼", &None, 0)));
    // And again, which fails.
    going.see(|l| l.want = Lang::English);
    until("once more", || stage.see(|p| p.changes.len() == 3));
    stage.say(Event::LangFailed { speaker: THEM, lang: interview_audio::Lang::EnUs });
    until("it says so", || going.see(|l| l.lang_problem.is_some()));
    std::thread::sleep(Duration::from_millis(50));
    going.see(|l| assert_eq!((l.lang, l.want, l.fetching, l.partial.as_str(), &l.phase), (Lang::Chinese, Lang::Chinese, false, "你怎麼", &Phase::Listening)));
    assert_eq!(going.stop(), Ok(()));
}

/// Two languages, each with a model of its own.
struct ByLang(Made, Made);

impl Engine for ByLang {
    fn open(&self, lang: interview_audio::Lang) -> Result<Box<dyn Hearing>> {
        if lang == interview_audio::Lang::ZhTw { self.0.open(lang) } else { self.1.open(lang) }
    }
}

/// With the real session, whose `LangFailed` has no reason in it.
#[test]
fn why_a_language_failed_is_told() {
    let (zh, en) = (model(), Made::default());
    en.set(|m| m.says = vec![Heard::Downloading, Heard::Failed(Why::Failed("offline".into()))]);
    let going = begin(Muted(Stage::default()), Arc::new(ByLang(zh, en)), Source::Silence, None);
    going.listens();
    going.see(|l| l.want = Lang::English);
    until("it says so", || going.see(|l| l.lang_problem.is_some()));
    assert_eq!(going.see(|l| (l.lang_problem.clone(), l.want)), (Some("offline".into()), Lang::Chinese));
    assert_eq!(going.stop(), Ok(()));
}

/// With the real session: the question that made them change it is heard by the
/// new language, too. With `set_lang_from_now` it wouldn't be.
#[test]
fn the_question_before_the_change_is_heard_again() {
    let folder = Folder::new();
    let wav = folder.0.join("a.wav");
    write_wav(&wav, &sound(&[(0.0, 500), (0.2, 1500)]).concat());
    // Each writes its words once it has heard the question.
    let hears = |text: &'static str| {
        model().with(move |m, _| {
            let loud = |s: &f32| s.abs() > 0.1;
            if m.last.is_empty() && m.got.iter().filter(|s| loud(s)).count() >= 71000 {
                let from = secs(m.got.iter().position(loud).unwrap());
                let h = Heard::Final(text.into(), span(from, from + 1.5));
                m.last.push(h.clone());
                m.says.push(h);
            }
            Ok(())
        })
    };
    let (zh, en) = (hears("hao du yu"), hears("How do you do it?"));
    let going = begin(Muted(Stage::default()), Arc::new(ByLang(zh.clone(), en.clone())), Source::File(wav), None);
    until("the first", || going.see(|l| l.lines.len() == 1));
    going.see(|l| l.want = Lang::English);
    let t = Instant::now();
    until("it has changed", || going.see(|l| l.lang == Lang::English));
    until("the question in English", || {
        assert!(t.elapsed() < Duration::from_secs(4), "it was never heard: {:?}", going.see(|l| lines(l)));
        going.see(|l| l.lines.len() == 2)
    });
    going.see(|l| {
        assert_eq!(lines(l), [line(Who::Them, "hao du yu"), line(Who::Them, "How do you do it?")]);
        assert!(l.lines.iter().all(|l| (l.start - 0.5).abs() < 0.05 && (l.end - 2.0).abs() < 0.05), "{:?}", l.lines);
    });
    for e in [&zh, &en] {
        e.set(|m| m.last.clear());
    }
    assert_eq!(going.stop(), Ok(()));
}

/// A question they are still asking after 11 s: the new language has it whole, from
/// its beginning, and not only its last 10 seconds.
#[test]
fn a_long_question_is_heard_again_from_its_beginning() {
    let folder = Folder::new();
    let wav = folder.0.join("a.wav");
    write_wav(&wav, &sound(&[(0.0, 500), (0.2, 13000), (0.0, 6000)]).concat());
    let heard = |got: &[f32]| {
        let loud = |s: &f32| s.abs() > 0.1;
        got.iter().position(loud).map(|from| (secs(from), secs(got.iter().rposition(loud).unwrap() + 1)))
    };
    // The old one writes along and never settles it, the new one once it has all of it.
    let zh = model().with(move |m, _| {
        if let Some((from, to)) = heard(&m.got) {
            let text = if to - from > 11.0 { "hen chang de wen ti" } else { "hen chang" };
            m.says.push(Heard::Partial(text.into(), span(from, to)));
        }
        Ok(())
    });
    let en = model().with(move |m, _| {
        if let Some((from, to)) = heard(&m.got).filter(|_| m.last.is_empty()) {
            let all = to - from > 12.9;
            let text = if all { "A long question?" } else { "A long" };
            m.says.push(if all { Heard::Final(text.into(), span(from, to)) } else { Heard::Partial(text.into(), span(from, to)) });
            if all {
                m.last.push(Heard::Final(text.into(), span(from, to)));
            }
        }
        Ok(())
    });
    let going = begin(Muted(Stage::default()), Arc::new(ByLang(zh.clone(), en.clone())), Source::File(wav), None);
    until("they are at it", || going.see(|l| l.partial == "hen chang de wen ti"));
    going.see(|l| l.want = Lang::English);
    until("the question in English", || going.see(|l| l.lines.len() == 2));
    going.see(|l| {
        assert_eq!(lines(l), [line(Who::Them, "hen chang de wen ti"), line(Who::Them, "A long question?")]);
        assert!(l.lines.iter().all(|l| (l.start - 0.5).abs() < 0.05), "{:?}", l.lines);
    });
    for e in [&zh, &en] {
        e.set(|m| m.last.clear());
    }
    assert_eq!(going.stop(), Ok(()));
}

// ---- the last seconds, heard again

const EN: interview_audio::Lang = interview_audio::Lang::EnUs;
const ZH: interview_audio::Lang = interview_audio::Lang::ZhTw;

/// They have said `old`, the language changes, and the shared part has `new` of
/// the same seconds. The lines after that.
fn changed(old: &[Event], new: &[Event]) -> Vec<(Who, String)> {
    let (stage, going) = staged(true);
    old.iter().for_each(|e| stage.say(e.clone()));
    going.see(|l| l.want = Lang::English);
    until("it is told", || stage.see(|p| p.changes == [EN]));
    for speaker in [THEM, ME] {
        stage.say(Event::Lang { speaker, lang: EN, from: 0.0 });
    }
    new.iter().for_each(|e| stage.say(e.clone()));
    // What comes after it has been seen, too.
    stage.say(settled(THEM, "the end", 90.0, 91.0));
    until("all of it", || going.see(|l| l.lines.last().is_some_and(|l| l.text == "the end")));
    let mut all = going.see(|l| lines(l));
    all.pop();
    assert_eq!(going.stop(), Ok(()));
    all
}

/// Today only the last line is heard again; the shared part hears 10 seconds or more.
#[test]
fn only_the_last_line_of_theirs_is_there_in_both_languages() {
    let a = settled(THEM, "請自我介紹", 1.0, 3.0);
    let b = settled(THEM, "hao du yu", 3.2, 6.0);
    let (old_a, old_b) = (line(Who::Them, "請自我介紹"), line(Who::Them, "hao du yu"));
    let both = [a.clone(), b.clone()];
    // What the new one makes of it, and which of that counts.
    type Said<'a> = (&'a str, f64, f64, bool);
    let cases: [(&str, &[Said]); 6] = [
        ("the same sentences", &[("Introduce yourself", 1.0, 3.0, false), ("How do you do it?", 3.2, 6.0, true)]),
        ("they end elsewhere", &[("Introduce yourself", 0.9, 3.4, false), ("How do you do it?", 3.4, 6.1, true)]),
        ("all of it is one", &[("Introduce yourself, how do you do it?", 1.0, 6.0, true)]),
        ("one goes on into the last", &[("Introduce yourself, how", 1.0, 4.2, true), ("do you do it?", 4.3, 6.0, true)]),
        ("a word right before it", &[("Introduce yourself", 1.0, 2.8, false), ("So", 2.95, 3.15, true), ("How do you do it?", 3.2, 6.0, true)]),
        ("more sentences", &[("Introduce", 1.0, 1.8, false), ("yourself", 1.9, 2.9, false), ("How do you", 3.2, 4.0, true), ("do it?", 4.1, 6.0, true)]),
    ];
    for (what, said) in cases {
        let new: Vec<Event> = said.iter().map(|s| settled(THEM, s.0, s.1, s.2)).collect();
        let mut all = vec![old_a.clone(), old_b.clone()];
        all.extend(said.iter().filter(|s| s.3).map(|s| line(Who::Them, s.0)));
        assert_eq!(changed(&both, &new), all, "{what}");
        // It is the same if the last one wasn't settled yet.
        let open = [a.clone(), partial(THEM, "hao du yu", 3.2, 6.0)];
        assert_eq!(changed(&open, &new), all, "{what}, while it is said");
    }
}

/// Nothing that was said is missing.
#[test]
fn what_no_line_of_theirs_has_is_heard_whenever_it_was() {
    let new = |text: &str, start, end| settled(THEM, text, start, end);
    // The old language wrote nothing at all.
    let all = changed(&[], &[new("Hello", 0.2, 0.9), new("How are you?", 1.0, 2.0)]);
    assert_eq!(all, [line(Who::Them, "Hello"), line(Who::Them, "How are you?")]);
    // Only the person did, later than that.
    let all = changed(&[settled(ME, "我做過三年門市", 5.0, 8.0)], &[new("How are you?", 1.0, 2.0)]);
    assert!(all.contains(&line(Who::Them, "How are you?")), "{all:?}");
    // It wrote something long ago, and nothing since.
    let all = changed(&[new("請自我介紹", 1.0, 3.0)], &[new("Go on", 31.0, 32.0), new("How do you do it?", 33.0, 35.0)]);
    assert_eq!(all, [line(Who::Them, "請自我介紹"), line(Who::Them, "Go on"), line(Who::Them, "How do you do it?")]);
}

/// Unsettled words: they are left out until they go on into the last line.
#[test]
fn unsettled_words_from_before_the_last_line_arent_shown() {
    let (stage, going) = staged(false);
    stage.say(settled(THEM, "請自我介紹", 1.0, 3.0));
    stage.say(settled(THEM, "hao du yu", 3.2, 6.0));
    until("both", || going.see(|l| l.lines.len() == 2));
    going.see(|l| l.want = Lang::English);
    stage.say(Event::Lang { speaker: THEM, lang: EN, from: 0.0 });
    until("it has changed", || going.see(|l| l.lang == Lang::English));
    let woken = || *going.woken.lock().unwrap();
    let seen = |e: Event| {
        let before = woken();
        stage.say(e);
        until("it is seen", || woken() > before);
        going.see(|l| (l.partial.clone(), l.foreign, l.lines.len()))
    };
    assert_eq!(seen(partial(THEM, "Introduce", 1.0, 2.0)), ("".into(), true, 2), "that is there already");
    assert_eq!(seen(partial(THEM, "Introduce yourself, how do", 1.0, 4.6)), ("Introduce yourself, how do".into(), false, 2));
    // It thinks better of it.
    assert_eq!(seen(settled(THEM, "Introduce yourself", 1.0, 3.0)).0, "", "what it took back is still shown");
    assert_eq!(seen(partial(THEM, "How do you", 3.2, 5.0)), ("How do you".into(), false, 2));
    assert_eq!(going.stop(), Ok(()));
    assert!(stage.see(|p| p.stopped == 1));
}

/// Changed again before the new one wrote anything: the last line is still the
/// same, and nothing before it is there a third time.
#[test]
fn after_two_quick_changes_the_last_line_is_still_heard_again() {
    for wrote in [false, true] {
        let (stage, going) = staged(false);
        stage.say(settled(THEM, "請自我介紹", 1.0, 3.0));
        stage.say(settled(THEM, "你怎麼排班？", 3.2, 6.0));
        until("both", || going.see(|l| l.lines.len() == 2));
        for (lang, to) in [(Lang::English, EN), (Lang::Chinese, ZH)] {
            going.see(|l| l.want = lang);
            until("it is told", || stage.see(|p| p.changes.last() == Some(&to)));
            stage.say(Event::Lang { speaker: THEM, lang: to, from: 0.0 });
            if wrote && to == EN {
                stage.say(settled(THEM, "Introduce yourself", 1.0, 3.0));
            }
            until("it has changed", || going.see(|l| l.lang == lang));
        }
        stage.say(settled(THEM, "自我介紹", 1.0, 3.0));
        stage.say(settled(THEM, "你怎麼排班", 3.2, 6.0));
        stage.say(settled(THEM, "請說", 7.0, 8.0));
        until("the end", || going.see(|l| l.lines.last().is_some_and(|l| l.text == "請說")));
        let all = ["請自我介紹", "你怎麼排班？", "你怎麼排班", "請說"].map(|t| line(Who::Them, t));
        assert_eq!(going.see(|l| lines(l)), all, "{wrote}");
        assert_eq!(going.stop(), Ok(()));
    }
}

/// Each change goes by the last line there is by then, in whichever language.
#[test]
fn a_change_back_later_goes_by_the_new_last_line() {
    let (stage, going) = staged(false);
    stage.say(settled(THEM, "hao du yu", 1.0, 3.0));
    until("the first", || going.see(|l| l.lines.len() == 1));
    let changes: [(Lang, interview_audio::Lang, [(&str, f64, f64); 2]); 2] = [
        (Lang::English, EN, [("How do you do it?", 1.0, 3.0), ("ni ne", 5.0, 6.0)]),
        (Lang::Chinese, ZH, [("好讀語", 1.0, 3.0), ("你呢？", 5.0, 6.0)]),
    ];
    for (lang, to, said) in changes {
        going.see(|l| l.want = lang);
        until("it is told", || stage.see(|p| p.changes.last() == Some(&to)));
        stage.say(Event::Lang { speaker: THEM, lang: to, from: 0.0 });
        said.map(|(text, start, end)| settled(THEM, text, start, end)).into_iter().for_each(|e| stage.say(e));
        until("the last", || going.see(|l| l.lines.last().is_some_and(|l| l.text == said[1].0)));
    }
    assert_eq!(going.see(|l| lines(l)), ["hao du yu", "How do you do it?", "ni ne", "你呢？"].map(|t| line(Who::Them, t)));
    assert_eq!(going.stop(), Ok(()));
}

/// The person's: none twice, and none missing.
#[test]
fn what_the_person_said_is_there_once() {
    let old = [settled(ME, "我做過三年門市", 1.0, 6.0), partial(ME, "zhe ge", 6.2, 8.0)];
    let first = line(Who::Me, "我做過三年門市");
    let me = |text: &str, start, end| settled(ME, text, start, end);
    assert_eq!(changed(&old, &[me("I did three years", 1.0, 5.9), me("and a schedule", 6.2, 8.0)]), [first.clone(), line(Who::Me, "and a schedule")]);
    assert_eq!(changed(&old, &[me("I did three years", 0.9, 6.3), me("Yes", 6.35, 6.45)]), [first.clone(), line(Who::Me, "Yes")]);
    // The unsettled words were taken off the screen: nobody else has them.
    let all = "I did three years and a schedule";
    assert_eq!(changed(&old, &[me(all, 1.0, 8.0)]), [first, line(Who::Me, all)]);
}

/// Sentences told apart by how loud they are, as `sound` makes them: this writes
/// each down as it hears it, `Final` once 0.2 s without it have gone by. One may
/// be of several, and then goes on until the last. For Chinese, and for English.
struct Reads(Vec<Sentence>, Vec<Sentence>);

type Sentence = (Vec<f32>, &'static str);

struct Reading {
    all: Vec<Known>,
    got: usize,
    says: Vec<Heard>,
}

struct Known {
    louds: Vec<f32>,
    text: &'static str,
    /// From when to when it was heard, in samples, and whether its last part was.
    heard: Option<(usize, usize)>,
    last: bool,
    settled: bool,
}

impl Engine for Reads {
    fn open(&self, lang: interview_audio::Lang) -> Result<Box<dyn Hearing>> {
        let all = if lang == ZH { &self.0 } else { &self.1 };
        let all = all.iter().map(|(louds, text)| Known { louds: louds.clone(), text, heard: None, last: false, settled: false }).collect();
        Ok(Box::new(Reading { all, got: 0, says: vec![Heard::Ready] }))
    }
}

impl Hearing for Reading {
    fn push(&mut self, samples: &[f32]) -> Result<()> {
        // In small steps, however much comes at once.
        for s in samples.chunks(960) {
            let (from, loud) = (self.got, s.iter().fold(0.0f32, |m, v| m.max(v.abs())));
            self.got += s.len();
            for k in self.all.iter_mut().filter(|k| !k.settled) {
                if let Some(i) = k.louds.iter().position(|l| (l * 0.89..l * 1.01).contains(&loud)) {
                    let start = k.heard.map_or(from, |h| h.0);
                    (k.heard, k.last) = (Some((start, self.got)), i + 1 == k.louds.len());
                    self.says.push(Heard::Partial(k.text.into(), span(secs(start), secs(self.got))));
                } else if let Some((start, end)) = k.heard
                    && k.last
                    && self.got - end > 9600
                {
                    k.settled = true;
                    self.says.push(Heard::Final(k.text.into(), span(secs(start), secs(end))));
                }
            }
        }
        Ok(())
    }

    fn poll(&mut self) -> Vec<Heard> {
        std::mem::take(&mut self.says)
    }

    fn finish(mut self: Box<Self>) -> Vec<Heard> {
        self.poll()
    }
}

/// The real session, which really hears all of it again: there and back.
#[test]
fn with_a_real_session_only_the_last_line_comes_again() {
    let folder = Folder::new();
    let wav = folder.0.join("a.wav");
    write_wav(&wav, &sound(&[(0.0, 200), (0.1, 700), (0.0, 400), (0.2, 700), (0.0, 400), (0.4, 1000), (0.0, 14000)]).concat());
    let all = |texts: [&'static str; 3]| vec![(vec![0.1], texts[0]), (vec![0.2], texts[1]), (vec![0.4], texts[2])];
    let engine = Arc::new(Reads(all(["請自我介紹", "好", "你怎麼排班？"]), all(["Introduce yourself", "Good", "How do you plan?"])));
    let going = begin(Muted(Stage::default()), engine, Source::File(wav), None);
    until("all three", || going.see(|l| l.lines.len() == 3));
    let mut now: Vec<_> = ["請自我介紹", "好", "你怎麼排班？"].map(|t| line(Who::Them, t)).to_vec();
    for (lang, last) in [(Lang::English, "How do you plan?"), (Lang::Chinese, "你怎麼排班？")] {
        going.see(|l| l.want = lang);
        until("it has changed", || going.see(|l| l.lang == lang));
        // It is the last that the new one writes.
        until("the last line", || going.see(|l| l.lines.last().is_some_and(|l| l.text == last) && l.lines.len() > now.len()));
        now.push(line(Who::Them, last));
        assert_eq!(going.see(|l| lines(l)), now, "to {lang:?}");
    }
    // What Claude and the saved text get is made of these.
    assert_eq!(going.see(|l| (l.text().matches("請自我介紹").count(), l.past("".into(), 0).lines.len())), (1, 5));
    assert_eq!(going.stop(), Ok(()));
}

/// The same, while they are still in the middle of the question.
#[test]
fn with_a_real_session_a_question_under_way_comes_whole() {
    let folder = Folder::new();
    let wav = folder.0.join("a.wav");
    write_wav(&wav, &sound(&[(0.0, 200), (0.1, 700), (0.0, 500), (0.4, 4000), (0.0, 14000)]).concat());
    let engine = Arc::new(Reads(vec![(vec![0.1], "請自我介紹"), (vec![0.4], "hao du yu")], vec![(vec![0.1], "Introduce yourself"), (vec![0.4], "How do you do it?")]));
    let going = begin(Muted(Stage::default()), engine, Source::File(wav), None);
    until("the question begins", || going.see(|l| l.partial == "hao du yu"));
    going.see(|l| l.want = Lang::English);
    until("all of it", || going.see(|l| l.lines.last().is_some_and(|l| l.text == "How do you do it?")));
    assert_eq!(going.see(|l| lines(l)), ["請自我介紹", "hao du yu", "How do you do it?"].map(|t| line(Who::Them, t)));
    let l = going.see(|l| l.lines[2].clone());
    assert!((l.start - 1.4).abs() < 0.1 && (l.end - 5.4).abs() < 0.1, "{l:?}");
    assert_eq!(going.stop(), Ok(()));
}

/// The person is in the middle of an answer, and the new language makes one
/// sentence of what the old one had settled and what it hadn't.
#[test]
fn with_a_real_session_no_word_of_the_persons_is_lost() {
    let folder = Folder::new();
    let (them, me) = (folder.0.join("a.wav"), folder.0.join("b.wav"));
    write_wav(&them, &sound(&[(0.0, 20000)]).concat());
    write_wav(&me, &sound(&[(0.0, 200), (0.2, 3000), (0.0, 400), (0.4, 2000), (0.0, 14000)]).concat());
    let engine = Arc::new(Reads(vec![(vec![0.2], "我做過三年門市"), (vec![0.4], "zhe ge")], vec![(vec![0.2, 0.4], "I did three years and a schedule")]));
    let going = begin(Muted(Stage::default()), engine, Source::Both(them, me), Some(None));
    until("the rest begins", || going.see(|l| l.mine.partial == "zhe ge"));
    going.see(|l| l.want = Lang::English);
    // On a machine that is very slow the old one has settled it meanwhile.
    let t = Instant::now();
    let there = |l: &Log| l.lines.iter().any(|l| l.text == "zhe ge" || l.text == "I did three years and a schedule");
    until("the rest of the answer", || {
        assert!(t.elapsed() < Duration::from_secs(15), "nobody has it: {:?}", going.see(|l| lines(l)));
        going.see(|l| there(l))
    });
    assert_eq!(going.see(|l| l.lines[0].text.clone()), "我做過三年門市");
    assert_eq!(going.stop(), Ok(()));
}

// ---- the end

/// The new language takes over just then: its `Lang` is among the last events, and
/// means what it always does.
#[test]
fn a_change_among_the_last_words_counts() {
    let (stage, going) = staged(true);
    stage.say(settled(THEM, "請自我介紹", 1.0, 2.0));
    stage.say(settled(ME, "我做過三年門市", 2.5, 5.0));
    stage.say(partial(THEM, "hao du yu", 6.0, 7.0));
    until("their words", || going.see(|l| l.partial == "hao du yu"));
    going.see(|l| l.want = Lang::English);
    until("it is told", || stage.see(|p| p.changes == [EN]));
    stage.see(|p| {
        p.last = [THEM, ME].map(|speaker| Event::Lang { speaker, lang: EN, from: 0.5 }).to_vec();
        p.last.extend([
            settled(THEM, "Introduce yourself", 1.0, 2.0),
            settled(ME, "I did three years", 2.5, 5.0),
            settled(THEM, "How do you do it?", 6.0, 8.0),
            settled(ME, "First, a plan", 9.0, 10.0),
        ]);
    });
    let log = going.log.clone();
    assert_eq!(going.stop(), Ok(()));
    let log = log.lock().unwrap();
    let all = [line(Who::Them, "請自我介紹"), line(Who::Me, "我做過三年門市"), line(Who::Them, "hao du yu"), line(Who::Them, "How do you do it?"), line(Who::Me, "First, a plan")];
    assert_eq!((lines(&log), &log.phase, log.lang), (all.to_vec(), &Phase::Stopping, Lang::English));
}

/// One that fails just then is no reason to show, and changes nothing.
#[test]
fn a_language_that_fails_at_the_end_is_nobodys_business() {
    let (stage, going) = staged(true);
    going.see(|l| l.want = Lang::English);
    until("it is told", || stage.see(|p| p.changes == [EN]));
    stage.see(|p| p.last = vec![Event::LangFailed { speaker: THEM, lang: EN }, Event::LangFailed { speaker: ME, lang: EN }, settled(THEM, "最後一句", 1.0, 2.0)]);
    let log = going.log.clone();
    assert_eq!(going.stop(), Ok(()));
    let log = log.lock().unwrap();
    assert_eq!((lines(&log), &log.lang_problem, &log.mine.problem, log.lang), (vec![line(Who::Them, "最後一句")], &None, &None, Lang::Chinese));
}

/// What was said last still counts, what goes wrong now is nobody's business, and
/// nothing is left.
#[test]
fn stopping_brings_the_last_words_and_leaves_nothing() {
    for wrong in [false, true] {
        let (stage, going) = staged(true);
        stage.say(partial(THEM, "最後", 1.0, 1.5));
        until("words", || going.see(|l| l.partial == "最後"));
        stage.see(|p| {
            p.last = vec![settled(THEM, "最後一句", 1.0, 2.0), settled(ME, "謝謝", 2.5, 3.0)];
            if wrong {
                p.last.extend([THEM, ME].map(|speaker| Event::Lost { speaker, why: Why::Failed("too late".into()) }));
            }
        });
        let (log, woken) = (going.log.clone(), going.woken.clone());
        let before = *woken.lock().unwrap();
        assert_eq!(going.stop(), Ok(()));
        let log = log.lock().unwrap();
        assert_eq!((lines(&log), log.partial.as_str(), &log.phase), (vec![line(Who::Them, "最後一句"), line(Who::Me, "謝謝")], "", &Phase::Stopping));
        assert_eq!(stage.see(|p| (p.begun.len(), p.stopped, p.gone)), (1, 1, 1));
        assert!(*woken.lock().unwrap() > before, "the window is told");
    }
}

/// macOS takes a while to open a device, and they stop it meanwhile.
#[test]
fn stopped_while_it_begins_nothing_is_left_either() {
    let stage = Stage::default();
    stage.see(|p| p.takes = Duration::from_millis(1200));
    let going = begin(stage.clone(), model().engine(), Source::System, Some(None));
    until("it begins", || !stage.began().is_empty());
    let t = Instant::now();
    assert_eq!(going.stop(), Ok(()));
    assert!(t.elapsed() < Duration::from_secs(2));
    until("it is let go", || stage.see(|p| p.gone == 1));
}

/// The real session and an engine that hangs at the end.
#[test]
fn an_engine_that_hangs_doesnt_hold_up_the_end() {
    let made = model();
    made.set(|m| m.finishes = Duration::from_secs(9));
    let going = begin(Muted(Stage::default()), made.engine(), Source::Silence, None);
    going.listens();
    std::thread::sleep(Duration::from_millis(200));
    let t = Instant::now();
    assert_eq!(going.stop(), Ok(()));
    assert!(t.elapsed() < Duration::from_secs(6), "{:?}", t.elapsed());
}

/// A file ends the interview by itself, and nothing went wrong.
#[test]
fn the_end_of_a_file_is_the_end() {
    let (folder, made) = (Folder::new(), model());
    let wav = folder.0.join("a.wav");
    write_wav(&wav, &sound(&[(0.2, 500)]).concat());
    let t = Instant::now();
    let going = begin(Muted(Stage::default()), made.engine(), Source::File(wav), None);
    assert_eq!(going.end(), Ok(()));
    // Six seconds more are heard after it.
    assert!((6.0..9.0).contains(&t.elapsed().as_secs_f64()), "{:?}", t.elapsed());
    assert!(made.see(|m| m.got.iter().filter(|s| s.abs() > 0.1).count()) >= 23900);
}
