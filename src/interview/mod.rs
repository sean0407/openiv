//! Help in an online interview, where the other side agreed to it: what they
//! say becomes text on this Mac, and the card that fits comes up.
//!
//! Nothing listens until an [`Interview`] starts, and it only starts with an
//! [`Agreed`], which only [`Consent::agreed`] makes.

pub mod cards;
pub mod listen;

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

/// What the other side agreed to for this one interview, as the person says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Consent {
    /// They know about the AI, and the person checked with them.
    pub told: bool,
    /// Their words may be turned into text.
    pub transcript: bool,
    /// Help may show up while they talk.
    pub suggestions: bool,
    /// The conversation may go to an AI in the cloud. Nothing is sent yet;
    /// whatever does must ask `Agreed::cloud`.
    pub cloud: bool,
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
    pub fn suggestions(&self) -> bool {
        self.0.suggestions
    }

    // Nothing is sent yet.
    #[cfg_attr(not(test), expect(dead_code))]
    pub fn cloud(&self) -> bool {
        self.0.cloud
    }
}

/// Where the sound comes from.
pub enum Source {
    /// What the Mac plays.
    System,
    /// An audio file, at the speed of talk (for tests and trials).
    File(PathBuf),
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

/// Text that won't change any more.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// Seconds since the listening began.
    pub start: f64,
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
    pub lines: Vec<Line>,
    /// The words being said, which may still change.
    pub partial: String,
    pub shown: Option<Shown>,
    pub since: Option<Instant>,
    /// Sound arrived that isn't silence.
    pub heard_sound: bool,
}

/// What the transcriber writes, a line each.
#[derive(serde::Deserialize)]
struct Event {
    r#type: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    start: f64,
}

impl Log {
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
                self.partial = e.text;
                self.suggest(cards);
            }
            "final" => {
                self.partial.clear();
                if !e.text.trim().is_empty() {
                    self.lines.push(Line { text: e.text.trim().into(), start: e.start });
                }
                self.suggest(cards);
            }
            "error" => self.end(Some(e.text)),
            _ => {}
        }
    }

    /// The card that fits stays until another one fits better.
    fn suggest(&mut self, cards: Option<&[Card]>) {
        let Some(cards) = cards else { return };
        // Enough text for `cards::best`, which looks at the end.
        let mut recent = self.partial.clone();
        for l in self.lines.iter().rev() {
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
            // Words that were never settled are kept as they are.
            let rest = std::mem::take(&mut self.partial);
            if !rest.trim().is_empty() {
                self.lines.push(Line { text: rest.trim().into(), start: self.since.map_or(0.0, |s| s.elapsed().as_secs_f64()) });
            }
            self.phase = Phase::Ended(why);
        }
    }
}

type Wake = Arc<dyn Fn() + Send + Sync>;

/// A running interview. Dropping it ends it.
pub struct Interview {
    log: Arc<Mutex<Log>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Interview {
    /// Start listening; `wake` is called whenever the log changes. It returns
    /// at once: `Phase` tells how it goes.
    pub fn start(agreed: Agreed, source: Source, cards: Vec<Card>, locale: &str, wake: Wake) -> Interview {
        Interview::with(transcriber(), agreed, source, cards, locale, wake)
    }

    fn with(helper: Result<PathBuf>, agreed: Agreed, source: Source, cards: Vec<Card>, locale: &str, wake: Wake) -> Interview {
        let log = Arc::new(Mutex::new(Log::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let locale = locale.to_string();
        let cards = agreed.suggestions().then_some(cards);
        let worker = std::thread::spawn({
            let (log, stop) = (log.clone(), stop.clone());
            move || {
                let r = objc2::rc::autoreleasepool(|_| run(&helper?, source, cards, &locale, &log, &stop, &wake));
                log.lock().unwrap().end(r.err().map(|e| format!("{e:#}")));
                wake();
            }
        });
        Interview { log, stop, worker: Some(worker) }
    }

    pub fn log(&self) -> std::sync::MutexGuard<'_, Log> {
        self.log.lock().unwrap()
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
    let beside = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()).map(|p| p.with_file_name("openiv-transcriber"));
    [beside, Some(PathBuf::from(env!("OPENIV_TRANSCRIBER")))]
        .into_iter()
        .flatten()
        .find(|p| p.exists())
        .context("openiv-transcriber is missing")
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

fn run(program: &std::path::Path, source: Source, cards: Option<Vec<Card>>, locale: &str, log: &Arc<Mutex<Log>>, stop: &Arc<AtomicBool>, wake: &Wake) -> Result<()> {
    let mut child = Command::new(program)
        .arg(locale)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("starting the transcriber")?;
    let input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let mut helper = Helper(child);
    // The app leaves SIGPIPE at its default (see main): without this, a
    // transcriber that dies would take the app and a recording with it.
    // From sys/fcntl.h; the libc crate doesn't have it.
    const F_SETNOSIGPIPE: libc::c_int = 73;
    // SAFETY: a plain call on a file descriptor of ours.
    if unsafe { libc::fcntl(input.as_raw_fd(), F_SETNOSIGPIPE, 1) } == -1 {
        return Err(std::io::Error::last_os_error()).context("starting the transcriber");
    }
    let reader = std::thread::spawn({
        let (log, wake) = (log.clone(), wake.clone());
        move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                log.lock().unwrap().take(&line, cards.as_deref());
                wake();
            }
        }
    });
    // Writing waits when the transcriber does: not on the thread that stops
    // the capture. About ten seconds of sound.
    let (tx, rx) = sync_channel::<Vec<u8>>(512);
    let writer = std::thread::spawn(move || write(input, rx));
    let r = feed(source, &tx, log, stop, &mut helper);
    drop(tx);
    // The capture is over, whatever the reason.
    {
        let mut log = log.lock().unwrap();
        if !matches!(log.phase, Phase::Ended(_)) {
            log.phase = Phase::Stopping;
        }
    }
    wake();
    let finished = helper.finish();
    // This also ends a write that waits.
    drop(helper);
    let _ = writer.join();
    let _ = reader.join();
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

/// Sound from `source` to the transcriber until it ends or is stopped.
fn feed(source: Source, input: &SyncSender<Vec<u8>>, log: &Mutex<Log>, stop: &Arc<AtomicBool>, helper: &mut Helper) -> Result<()> {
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
        if let Some(s) = helper.0.try_wait()? {
            bail!("the transcriber stopped ({s})");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // About ten seconds of sound.
    let (tx, rx) = sync_channel(512);
    let _system = match source {
        Source::System => Some(SystemSound::start(tx)?),
        Source::File(path) => {
            let samples = read_file(&path)?;
            let stop = stop.clone();
            std::thread::spawn(move || play(samples, tx, &stop));
            None
        }
        #[cfg(test)]
        Source::Silence => {
            let stop = stop.clone();
            std::thread::spawn(move || play(vec![0.0; RATE as usize * 60], tx, &stop));
            None
        }
    };
    while !stop.load(Ordering::SeqCst) {
        // Its last words may say why.
        if matches!(log.lock().unwrap().phase, Phase::Ended(_)) {
            return Ok(());
        }
        if let Some(s) = helper.0.try_wait()? {
            bail!("the transcriber stopped ({s})");
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Sound::Samples(s)) => {
                if s.iter().any(|v| v.abs() > 0.001) {
                    log.lock().unwrap().heard_sound = true;
                }
                let bytes: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
                match input.try_send(bytes) {
                    Ok(()) => {}
                    Err(TrySendError::Full(_)) => bail!("the transcriber doesn't keep up"),
                    Err(TrySendError::Disconnected(_)) => bail!("the transcriber stopped"),
                }
            }
            Ok(Sound::Lost(why)) => bail!("{why}"),
            Ok(Sound::End) => break,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => bail!("the sound ended"),
        }
    }
    Ok(())
}

/// `samples` in pieces of 20 ms, each when it would be heard.
fn play(samples: Vec<f32>, to: SyncSender<Sound>, stop: &AtomicBool) {
    let t0 = Instant::now();
    for (i, s) in samples.chunks((RATE / 50.0) as usize).enumerate() {
        std::thread::sleep((t0 + Duration::from_millis(20 * i as u64)).saturating_duration_since(Instant::now()));
        if stop.load(Ordering::SeqCst) || to.send(Sound::Samples(s.to_vec())).is_err() {
            return;
        }
    }
    let _ = to.send(Sound::End);
}

/// An audio file as mono samples at `RATE`, by macOS's own converter.
fn read_file(path: &std::path::Path) -> Result<Vec<f32>> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let wav = std::env::temp_dir().join(format!("openiv-{}-{}.wav", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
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

/// `openiv interview-check FILE`: run a file through the whole path and print
/// what comes out, and when.
pub fn check(file: PathBuf, cards: Vec<Card>, locale: &str) -> Result<()> {
    let agreed = Consent { told: true, transcript: true, suggestions: true, cloud: false }.agreed().unwrap();
    let iv = Interview::start(agreed, Source::File(file), cards, locale, Arc::new(|| {}));
    let mut last = None;
    while !iv.is_over() {
        std::thread::sleep(Duration::from_millis(10));
        let log = iv.log();
        if log.shown != last {
            last = log.shown.clone();
            if let Some(s) = &last {
                println!("{:6.2} s  card: {}", s.at.as_secs_f64(), s.card.title);
            }
        }
    }
    let log = iv.log();
    for l in &log.lines {
        println!("{:6.2} s  {}", l.start, l.text);
    }
    match &log.phase {
        Phase::Ended(Some(why)) => bail!("{why}"),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> Card {
        Card { title: "RAG 客服系統".into(), keywords: "幻覺".into(), points: "準確率 92%".into() }
    }

    #[test]
    fn it_only_starts_when_they_know_and_agreed_to_the_transcript() {
        for bits in 0..16u8 {
            let on = |b: u8| bits & (1 << b) != 0;
            let c = Consent { told: on(0), transcript: on(1), suggestions: on(2), cloud: on(3) };
            let a = c.agreed();
            assert_eq!(a.is_some(), on(0) && on(1), "{c:?}");
            if let Some(a) = a {
                assert_eq!((a.suggestions(), a.cloud()), (on(2), on(3)));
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
        assert_eq!((log.partial.as_str(), &log.lines), ("", &vec![Line { text: "你怎麼處理幻覺？".into(), start: 0.5 }]));
        let shown = log.shown.clone();
        log.take(r#"{"type":"final","text":"謝謝","start":3,"end":4}"#, Some(&cards));
        assert_eq!(log.shown, shown, "it stays");
        log.take("not json", Some(&cards));
        log.take(r#"{"type":"error","text":"gone"}"#, Some(&cards));
        log.end(None);
        assert_eq!(log.phase, Phase::Ended(Some("gone".into())), "the first reason counts");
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

    /// Start with a shell script for a transcriber.
    fn with_script(script: &str) -> Interview {
        use std::os::unix::fs::PermissionsExt;
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!("openiv-helper-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let agreed = Consent { told: true, transcript: true, ..Default::default() }.agreed().unwrap();
        let iv = Interview::with(Ok(path.clone()), agreed, Source::Silence, vec![], "zh-TW", Arc::new(|| {}));
        let t = Instant::now();
        while iv.log().since.is_none() && !iv.is_over() && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = std::fs::remove_file(&path);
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

    /// The real path: what this Mac plays becomes text. Speaks aloud, and
    /// needs the screen recording permission.
    #[test]
    #[ignore = "speaks aloud; needs the screen recording permission"]
    fn it_hears_what_the_mac_plays() {
        let agreed = Consent { told: true, transcript: true, suggestions: true, cloud: false }.agreed().unwrap();
        let iv = Interview::start(agreed, Source::System, vec![card()], "zh-TW", Arc::new(|| {}));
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
        let agreed = Consent { told: true, transcript: true, suggestions: true, cloud: false }.agreed().unwrap();
        let wait = |iv: &Interview| {
            let t = Instant::now();
            while !iv.is_over() && t.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(20));
            }
            iv.log().phase.clone()
        };
        let iv = Interview::start(agreed, Source::File("/etc/hosts".into()), vec![], "zh-TW", Arc::new(|| {}));
        assert!(matches!(wait(&iv), Phase::Ended(Some(_))));
        let iv = Interview::start(agreed, Source::File("/System/Library/Sounds/Glass.aiff".into()), vec![], "zh-TW", Arc::new(|| {}));
        iv.stop();
        assert_eq!(wait(&iv), Phase::Ended(None));
    }
}
