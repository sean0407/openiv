//! Sound to words, by way of `interview-audio`, the part that the interviewers'
//! app has, too. This header is the agreement: what the App does today, what
//! the shared part does from now on, and what stays.
//!
//! Capture and recognition change in one go, never one of them alone. An
//! interview then has one `Session` of the shared part, begun by [`run`], which
//! takes the place of `mod::run`, `mod::feed`, `mod::change_language`,
//! `mod::Ear`, `own` and the stream in `listen`. `Log` and all that reads it
//! (`coach`, the window, `past`) stay as they are: what `run` does shows there.
//!
//! # What changes, one by one
//!
//! "Today" is what the App does now; "then" what it does with the shared part.
//! "Not worse" is what the checks in `ear/run_tests.rs` hold it to.
//!
//! ## What the shared part does
//!
//! **The sound.** Today one ScreenCaptureKit stream has both, and a microphone
//! that fails takes it down: it is started again without, and a moment is lost.
//! Then the two are apart, `Sides { theirs: Computer, mic }`. Not worse:
//! - No microphone wanted: `Mic::Off`. It isn't opened, looked at or asked for.
//!   Never `Call`, whose `None` is the Mac's own choice.
//! - What the files and `Silence` of the tests play comes from no device, also
//!   if the plan has a microphone.
//! - Nothing is captured before the model is there, however long it is fetched;
//!   the person can stop meanwhile. `Session` listens at once and gives up
//!   after 30 s without a sign of life, so [`run`] opens the engine first, and
//!   hands that same one to the session: it isn't loaded twice.
//! - Their side never waits for the model, nor fails for it, because the
//!   microphone's was quicker. `Engine::open` doesn't tell which side asks, and
//!   either may be the first. So with a microphone two are opened ahead, at the
//!   same time, and the session begins once both are ready: then it doesn't
//!   matter who gets which. If one of them fails for good, or says nothing for as
//!   long as `load_timeout`, the other is theirs: it begins with `Mic::Off`, and
//!   `mine.problem` says why. Without a microphone it is one, as before.
//!   - Failed is also one that was ready and ended while the other was waited
//!     for. None that has ended is ever handed out as ready: `Quick::open` looks
//!     once more, and opens another instead.
//!   - One that failed is tried once more as soon as the other is ready, as macOS
//!     may refuse to fetch the same model twice at once. Each is tried again only
//!     once. The second try has what is left of `load_timeout` since the other
//!     got ready; each `Downloading` starts that again, as always.
//!   - Saying nothing for `load_timeout`, counted from its last sign of life,
//!     only matters once the other is ready or has failed. If that time is over
//!     already when the other gets ready, it may have waited for the same model:
//!     then it counts as failed, and is tried once more. If it runs out after
//!     that, it isn't.
//!   - With none ready and none left to wait for, it ends at once, and nobody is
//!     tried again. The reason is one that an engine gave, if any did, and
//!     "took too long" only without one. So it is for the microphone: that of
//!     the second try, or else of the first.
//!
//! **Permission.** Today the first interview makes macOS ask for the screen, as
//! listing the displays does. The shared part never asks. Then `run` looks at
//! [`Desk::access`], asks once by [`Desk::ask`], as the person has just pressed
//! Start, and ends with [`NO_SYSTEM`]. Not worse: only for `Source::System`,
//! and no other text than one that `i18n` has in Chinese.
//!
//! **It can't begin.** Without a microphone, or if that can't be had either,
//! nothing is left when their sound can't be had, and `Session::start` fails. Its
//! error is text only: "nothing to listen to: " and then a [`Why`] for each side
//! as `{:?}` writes it, theirs first, with ", " between them. The person gets to
//! read what [`words`] says of the first, as if it were `Lost`, and never that
//! text: also with quotes or a comma in a `Failed`, and for `NoPermission` though
//! [`Desk::access`] says otherwise. Any other error stays as it is.
//!
//! **A microphone that goes away.** Today it is gone for good, and
//! `mine.problem` says so. Then the shared part takes the next one within 3 s,
//! and hears one that comes back; without any, or if it was chosen by name and
//! stays away, `Lost(Mine)`. Not worse: their side goes on without a gap, the
//! session isn't begun again, and `mine.problem` says why in words. In a
//! practice a slow microphone may be `Ready` and then `Lost`: that counts, too.
//!
//! **Their sound goes away.** Today that ends the interview. Then the shared
//! part tries again for up to 5 minutes (screen locked, asleep) and tells
//! nobody; `Lost(Theirs)` ends the interview with its reason, as does stopping
//! it in macOS's menu.
//!
//! **Echo.** Today `own::Gate`, by loudness, and then `mod::echo`, by words.
//! Then the shared part's in place of the gate. It lets the first 3 s through,
//! so `Log::own` with `mod::echo` stays, for what gets by. Not worse: in a
//! practice that is said aloud, the question never becomes the person's words.
//!
//! **How loud they are.** Today `feed` looks at each piece. Then `levels()`, at
//! least every 20 ms, also while no event comes. `loud`, `began`, `steady` and
//! `heard_sound` are worked out as in `feed`, of `Theirs` only. Not worse:
//! - `loud` is when it was said, not when `run` looked: `Instant::now()` less
//!   `now()` is the session's beginning, and that plus the level's end is it.
//! - A device that gives nothing while it is quiet gives no level either. So
//!   being quiet is that `loud` gets older, never a level that says so.
//! - The times of the levels may go back once: `loud` doesn't.
//!
//! **Practice.** Today `practice::ask` sends pieces of 20 ms into the capture's
//! queue. Then into a `Feeder`, `Sides { theirs: Fed, mic }`, as they are said:
//! small and on time, or the shared part's clock and its echo are off. After
//! the end `push` says `Over`, which is no failure. A voice that fails ends it.
//!
//! **Language.** Today the next transcriber takes over once it is ready, and all
//! lines stay, the unsettled words as one, too. Of theirs it hears the last line
//! once more, from 0.3 s before it, as that is why it was changed; if it ended
//! more than 10 s ago, only the last 2 s. So the last line is there in both
//! languages, and none before it. The microphone's hears the new language from
//! then on, while the old one still writes its last words. The shared part has
//! two ways:
//! - `set_lang`: the last 10 s are heard again, on both sides, and a sentence
//!   that isn't settled yet from its beginning, up to 30 s. The lines since then
//!   are "void". That is more than today: every line of those 10 s would be
//!   there twice, on the screen, in the saved text and for Claude.
//! - `set_lang_from_now`: all lines stay, nothing is heard again, and the words
//!   may stop for 4.5 s. The question that made the person change the language
//!   would get no answer.
//!
//! So it is `set_lang`, for now (one line in [`Real`]), and `run` leaves out what
//! today isn't heard again. No line is ever taken back, neither theirs nor the
//! person's.
//!
//! *Theirs.* With each `Lang(Theirs)` to another language the unsettled words
//! become a line, and then the last line of theirs counts, in whichever language
//! it is. Words of the new language are left out if their middle is more than
//! 0.3 s before its start and they end no later than 0.3 s after its start: two
//! engines don't quite agree where a sentence ends. All others are taken whole.
//! - They begin before that and go on into the last line: taken. A few words are
//!   then there twice, but none is missing.
//! - There is no line of theirs yet: nothing is left out. Nor is what the old
//!   language heard and never wrote, if it is after its last line.
//! - Unsettled words are treated alike: they may be left out at first and count
//!   once they go on. Words that are left out replace unsettled ones all the
//!   same, and are no words of the new language: `foreign` stays, `said` too.
//! - Changed again before the new one wrote anything that counts: the last line
//!   is still the same, and is heard once more. Afterwards it is the new one's.
//!   `Lang` for the language it is in (changed back in time) changes nothing.
//!
//! *The person's.* Today no line is there twice, and none is missing. So words
//! are left out if their middle is before the end of the person's last line and
//! they end no later than 0.5 s after it. If they go on for longer, there is
//! something new in them, as the unsettled words were taken off the screen to be
//! heard again: then they are taken whole.
//!
//! Not worse, too: `log.lang` changes with `Lang(Theirs)` and not before; the
//! words count as another language's (`foreign`) until new ones are there.
//! `LangFailed` doesn't say why, but `log.lang_problem` does today: the engine
//! that `run` hands over keeps the reason ([`Quick::why`]).
//!
//! One thing is worse, and only the shared part could change it: today a last
//! line of up to 30 s is heard again. So is one that they are still saying, but
//! one that is settled only if it began in the last 10 s: else it is there in the
//! old language only.
//!
//! **A transcriber that crashes.** Today theirs ends the interview and says why,
//! the person's own only that side. The same then. Neither starts it again.
//!
//! ## What the App still does
//!
//! - The silence that goes ahead (`pace::Ahead`), without which the last words
//!   come up to a second later, and the letters of one result that come one by
//!   one, put together. Both around the engine: [`Quick`].
//! - The right terms (`Terms::fix`), the cards, when a question is over
//!   (`pace`, `coach`), the saved text.
//! - The practice's voice (`voice`, helper/voice.swift). So openwhy-transcriber
//!   is still built and shipped, with `Helper` and `transcriber` in `mod`.
//! - Recording: `screen` and `mixer` have a stream of their own and know nothing
//!   of an interview. Both at once is two apps' worth of capture to macOS, as it
//!   is today.
//! - Nobody can pause an interview or say by hand who speaks: neither does the
//!   shared part.
//!
//! # Times
//!
//! All are seconds since the session began, for both sides, also after a change
//! of language: `Log::base` stays 0. `Log::since` is that beginning, set
//! together with `Phase::Listening` when the session has begun, not when the
//! model was ready.
//!
//! # The end
//!
//! `run` returns when it is stopped, the file is over or something ends it.
//! First the phase is `Stopping`; `stop()` gives the last words, which still
//! count; what is lost among them is no reason to show, nor is a `LangFailed`. A
//! `Lang` among them counts as ever, for either side: the words after it are
//! heard again. It takes 6 s at most, also with an engine that hangs, and leaves
//! no engine and no device behind.
//! An `Interview` that is dropped is one that is stopped.
//!
//! # For whoever builds it, in this order
//!
//! 1. [`Quick`]: `ear/tests.rs` is about it. All of it is on the way to the
//!    answer, and `Session` asks only every 20 ms. Letters wait for more of the
//!    same result (the same end) for 9 ms and not for the next look; ask the
//!    engine on a thread of its own if need be. Hand on what an engine says of
//!    itself, `load_timeout` and the like.
//! 2. [`words`] and [`Real`]. Never call `Real` with a device in a test.
//! 3. [`run`]: first with files, then `System`, the microphone, language,
//!    practice.
//! 4. `mod.rs`: `paid` calls `run` with an `Arc<dyn Engine>`; `start` and `batch`
//!    pass `interview_audio::engine::apple()`; `with` and `saving` wrap their
//!    path in `Script`. One of the scripts in its tests needs times in its line
//!    ("How do you", 0 to 1), as words that last no time are none to `Session`.
//!    The tests of `hand_over`, `Recent` and `Gate` go with what they test.
//! 5. `scripts/build-app.sh` copies interview-transcriber from target/release
//!    beside openwhy, and signs it before the whole. The shared part has the
//!    same license and holder: LICENSE-MIT and LICENSE-APACHE cover both. There
//!    is no NOTICE in either.
//! 6. The measurements (`#[ignore]`), with `heavy.py --alone` or nothing else
//!    running: no single question later than the slowest was and 0.05 s; the
//!    middle at most 0.02 s for the words, 0.05 s for the call. The revision in
//!    Cargo.toml only changes together with them.
//!
//! Somebody else has `i18n.rs`. It needs these in Chinese, or
//! `why_nothing_is_heard_is_there_in_both_languages` fails: [`NO_SYSTEM`],
//! 「OpenWhy 沒有權限聽這台 Mac 播放的聲音。請到「系統設定 > 隱私權與安全性 >
//! 螢幕與系統錄音」開啟，再重新打開 OpenWhy。」 and [`NO_DEVICE`],
//! 「找不到麥克風。請接上麥克風，或選另一支。」 [`NO_MIC`] is there. Still missing are
//! three why their sound can't be had, for
//! `why_their_sound_cant_be_had_is_there_in_both_languages`: what [`words`] says
//! of `NoDevice`, 「找不到螢幕，沒有螢幕就聽不到這台 Mac 播放的聲音。請接上或打開螢幕，再
//! 試一次。」; "macOS doesn't answer", 「macOS 沒有回應，請再試一次。」; and "the
//! devices take too long to open", 「開啟收音太久沒有回應，請再試一次。」
//!
//! Sound is never written to a file.
//!
//! # Only by hand
//!
//! No test can do these; each needs a person at a Mac, and none has been done:
//!
//! - A real call: they and the person apart, with headphones and without.
//! - Unplug the microphone, change it, take AirPods off and put them back, in
//!   the middle; also one that was chosen by name.
//! - Refuse and then allow the screen and the microphone; the first interview
//!   ever, where macOS asks. Whether it has to be opened again after that.
//! - Stop it from macOS's menu. Lock the screen; sleep and wake.
//! - Whether macOS gives sound or nothing while nothing plays, and that a
//!   question is over just as soon in both.
//! - A recording and an interview at the same time, and stop one of them.
//! - A practice aloud, without headphones: its first question, too.
//! - Change the language in the middle of a real question.
//! - The first start on a Mac without the speech model.
//! - The signed and notarized app: interview-transcriber is found and may run.
//! - An hour with real sound from a call.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use interview_audio::{Access, Device, Engine, Event, Feeder, Heard, Hearing, Input, Level, Mic, Refused, Session, Span, Speaker, Why, fed};

use super::cards::Card;
use super::listen::{RATE, Sound};
use super::{Lang, Log, Phase, Source, Wake, Who, pace, practice, read_file};

/// Why they aren't heard, or the person isn't. Keys of `i18n`.
pub(super) const NO_SYSTEM: &str = "OpenWhy may not listen to what this Mac plays. Allow it in System Settings > Privacy & Security > Screen & System Audio Recording, then open OpenWhy again.";
/// The same as in `app::interview`.
pub(super) const NO_MIC: &str = "OpenWhy may not use the microphone. Allow it in System Settings > Privacy & Security > Microphone.";
pub(super) const NO_DEVICE: &str = "No microphone was found. Connect one, or choose another.";

const CRASHED: &str = "the transcriber crashed";
const TOO_LONG: &str = "the transcriber took too long to load";

/// `why` for the person. Without a model: "no speech model for zh-TW", as
/// openwhy-transcriber says it.
pub(super) fn words(who: Who, why: &Why, lang: Lang) -> String {
    match (why, who) {
        (Why::NoPermission, Who::Them) => NO_SYSTEM.into(),
        (Why::NoPermission, Who::Me) => NO_MIC.into(),
        (Why::NoDevice, Who::Them) => "no display is connected".into(),
        (Why::NoDevice, Who::Me) => NO_DEVICE.into(),
        (Why::NoModel, _) => format!("no speech model for {}", lang.locale()),
        (Why::Failed(why), _) => why.clone(),
    }
}

fn theirs(lang: Lang) -> interview_audio::Lang {
    if lang == Lang::Chinese { interview_audio::Lang::ZhTw } else { interview_audio::Lang::EnUs }
}

fn ours(lang: interview_audio::Lang) -> Lang {
    if lang == interview_audio::Lang::ZhTw { Lang::Chinese } else { Lang::English }
}

/// An engine, as fast as the App needs it: see the header.
pub(super) struct Quick {
    inner: Arc<dyn Engine>,
    /// Ready before the session began, which gets them.
    ready: Mutex<Vec<Put>>,
    failed: Failed,
}

/// Why each language failed.
type Failed = Arc<Mutex<Vec<(Lang, String)>>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The first reason counts, until it is opened anew.
fn fails(failed: &Failed, lang: Lang, why: String) {
    let mut all = lock(failed);
    if all.iter().all(|f| f.0 != lang) {
        all.push((lang, why));
    }
}

impl Quick {
    pub fn new(inner: Arc<dyn Engine>) -> Arc<Quick> {
        Arc::new(Quick { inner, ready: Mutex::default(), failed: Failed::default() })
    }

    /// Why this language couldn't be had, the last time.
    pub fn why(&self, lang: Lang) -> Option<String> {
        lock(&self.failed).iter().find(|f| f.0 == lang).map(|f| f.1.clone())
    }

    fn put(&self, lang: Lang) -> Result<Put> {
        lock(&self.failed).retain(|f| f.0 != lang);
        match self.inner.open(theirs(lang)) {
            Ok(h) => Ok(Put::new(h, lang, self.failed.clone())),
            Err(e) => {
                fails(&self.failed, lang, format!("{e:#}"));
                Err(e)
            }
        }
    }

    /// One who opens its language gets `put`, which was `Ready`.
    fn keep(&self, put: Put) {
        lock(&put.ear).told.push_front(Heard::Ready);
        lock(&self.ready).push(put);
    }

    /// One that no side took, as the microphone's isn't there.
    fn let_go(&self) {
        lock(&self.ready).clear();
    }
}

impl Engine for Quick {
    fn open(&self, lang: interview_audio::Lang) -> Result<Box<dyn Hearing>> {
        let next = || lock(&self.ready).pop_if(|p| theirs(p.lang) == lang);
        // It may have ended since it was ready.
        let ready = std::iter::from_fn(next).find(|p| !p.ended());
        Ok(Box::new(ready.map_or_else(|| self.put(ours(lang)), Ok)?))
    }

    fn load_timeout(&self) -> Duration {
        self.inner.load_timeout()
    }

    fn catch_up_timeout(&self) -> Duration {
        self.inner.catch_up_timeout()
    }

    fn load_buffer(&self) -> Duration {
        self.inner.load_buffer()
    }

    fn words_stay(&self) -> bool {
        self.inner.words_stay()
    }
}

/// Letters of one result come some 6 ms apart: after so long without another it
/// is all there.
const LETTERS: Duration = Duration::from_millis(9);
/// How often an engine is asked. Not only when the session does: how old the
/// letters are has to be known.
const ASK: Duration = Duration::from_millis(2);
/// What a `Hearing` takes at once.
const MOST: usize = RATE as usize * 10;

/// A `Hearing` with silence ahead, and with its letters put together.
struct Put {
    lang: Lang,
    ear: Arc<Mutex<Ear>>,
    failed: Failed,
}

struct Ear {
    /// None once it is over.
    inner: Option<Box<dyn Hearing>>,
    ahead: pace::Ahead,
    /// The last words, and since when they wait for more letters.
    letters: Option<(Instant, Heard)>,
    /// To be told.
    told: VecDeque<Heard>,
}

impl Ear {
    fn look(&mut self) {
        let Some(inner) = &mut self.inner else { return };
        // Not when it answers: that may be late, and the next letter in time.
        let asked = Instant::now();
        let heard = catch_unwind(AssertUnwindSafe(|| inner.poll())).unwrap_or_else(|_| {
            self.inner = None;
            vec![Heard::Failed(Why::Failed(CRASHED.into()))]
        });
        self.hear(heard);
        if self.letters.as_ref().is_some_and(|l| asked.saturating_duration_since(l.0) >= LETTERS) {
            self.tell();
        }
    }

    fn hear(&mut self, heard: Vec<Heard>) {
        for mut h in heard {
            if let Heard::Partial(_, s) | Heard::Final(_, s) = &mut h {
                // Its times are those of what it was sent.
                (s.start, s.end) = (self.ahead.real(s.start, false), self.ahead.real(s.end, true));
            }
            match (&h, &self.letters) {
                (Heard::Partial(_, s), Some((_, Heard::Partial(_, last)))) if s.end == last.end => {}
                _ => self.tell(),
            }
            if matches!(h, Heard::Partial(..)) {
                self.letters = Some((Instant::now(), h));
            } else {
                self.told.push_back(h);
            }
        }
    }

    /// The letters that wait.
    fn tell(&mut self) {
        self.told.extend(self.letters.take().map(|l| l.1));
    }
}

impl Put {
    fn new(inner: Box<dyn Hearing>, lang: Lang, failed: Failed) -> Put {
        let ear = Arc::new(Mutex::new(Ear { inner: Some(inner), ahead: pace::Ahead::default(), letters: None, told: VecDeque::new() }));
        let its = ear.clone();
        std::thread::spawn(move || {
            loop {
                {
                    let mut ear = lock(&its);
                    ear.look();
                    if ear.inner.is_none() {
                        return;
                    }
                }
                std::thread::sleep(ASK);
            }
        });
        Put { lang, ear, failed }
    }

    fn ended(&self) -> bool {
        let mut ear = lock(&self.ear);
        ear.look();
        ear.told.iter().any(|h| matches!(h, Heard::Failed(_)))
    }
}

impl Hearing for Put {
    fn push(&mut self, samples: &[f32]) -> Result<()> {
        let mut ear = lock(&self.ear);
        let sound = ear.ahead.pass(samples);
        for s in sound.chunks(MOST) {
            let r = ear.inner.as_mut().context(CRASHED).and_then(|i| i.push(s));
            if let Err(e) = r {
                fails(&self.failed, self.lang, format!("{e:#}"));
                return Err(e);
            }
        }
        Ok(())
    }

    /// Nothing together with `Ready`: a session leaves out words that come with it.
    fn poll(&mut self) -> Vec<Heard> {
        let mut ear = lock(&self.ear);
        ear.look();
        let some = ear.told.iter().position(|h| *h == Heard::Ready).map_or(ear.told.len(), |i| i + 1);
        let heard: Vec<Heard> = ear.told.drain(..some).collect();
        if let Some(why) = heard.iter().find_map(|h| if let Heard::Failed(why) = h { Some(why) } else { None }) {
            fails(&self.failed, self.lang, words(Who::Them, why, self.lang));
        }
        heard
    }

    fn finish(self: Box<Self>) -> Vec<Heard> {
        // Not while it is locked: it may take seconds.
        let inner = lock(&self.ear).inner.take();
        let heard = inner.map(|i| i.finish()).unwrap_or_default();
        let mut ear = lock(&self.ear);
        ear.hear(heard);
        ear.tell();
        ear.told.drain(..).collect()
    }
}

impl Drop for Put {
    fn drop(&mut self) {
        lock(&self.ear).inner = None;
    }
}

/// Where a session is had: the computer's, or a test's.
pub(super) trait Desk: Send + Sync {
    /// Only looks.
    fn access(&self, device: Device) -> Access;
    /// macOS asks the person.
    fn ask(&self, device: Device);
    fn begin(&self, input: Input, lang: interview_audio::Lang, engine: Arc<dyn Engine>) -> Result<Box<dyn Talk>>;
}

/// A session that has begun; `Session` says what each does.
pub(super) trait Talk: Send {
    /// The next event, if one comes that soon.
    fn next(&self, wait: Duration) -> Option<Event>;
    fn levels(&self) -> Vec<Level>;
    fn now(&self) -> f64;
    fn change(&self, lang: interview_audio::Lang);
    fn stop(self: Box<Self>) -> Vec<Event>;
}

/// The shared part, as it is. With a device it really listens, and `ask` really
/// asks: not in a test.
pub(super) struct Real;

impl Desk for Real {
    fn access(&self, device: Device) -> Access {
        interview_audio::access(device)
    }

    fn ask(&self, device: Device) {
        interview_audio::ask(device);
    }

    fn begin(&self, input: Input, lang: interview_audio::Lang, engine: Arc<dyn Engine>) -> Result<Box<dyn Talk>> {
        Ok(Box::new(Session::start(input, lang, engine)?))
    }
}

impl Talk for Session {
    fn next(&self, wait: Duration) -> Option<Event> {
        self.events().recv_timeout(wait).ok()
    }

    fn levels(&self) -> Vec<Level> {
        Session::levels(self)
    }

    fn now(&self) -> f64 {
        Session::now(self)
    }

    fn change(&self, lang: interview_audio::Lang) {
        self.set_lang(lang);
    }

    fn stop(self: Box<Self>) -> Vec<Event> {
        Session::stop(*self)
    }
}

/// How often `run` looks at how loud they are, and whether it is to stop.
const LOOK: Duration = Duration::from_millis(10);
/// Two engines don't quite agree where a sentence of theirs begins and ends.
const ELSEWHERE: f64 = 0.3;
/// Words of the person's that go on for longer than their last line have
/// something new in them.
const LONGER: f64 = 0.5;
/// The other side listens for a while after the last question of a file.
const AFTER: usize = RATE as usize * 6;

/// An interview's sound, from the model to the last words, into `log`. An error
/// is why it ended, if the person didn't stop it. `mic` as in `Plan`; `ready`
/// are the questions of a practice, by `practice::prepare`, and None otherwise.
#[allow(clippy::too_many_arguments)]
pub(super) fn run(desk: &dyn Desk, engine: Arc<dyn Engine>, source: Source, ready: Option<practice::Ready>, mic: Option<Option<String>>, cards: Option<Vec<Card>>, log: &Arc<Mutex<Log>>, stop: &Arc<AtomicBool>, wake: &Wake) -> Result<()> {
    let system = matches!(source, Source::System);
    if system && desk.access(Device::SystemSound) != Access::Granted {
        desk.ask(Device::SystemSound);
        bail!(NO_SYSTEM);
    }
    let (lang, stopped) = (log.lock().unwrap().lang, || stop.load(Ordering::SeqCst));
    let quick = Quick::new(engine);
    let two = mic.is_some() && matches!(source, Source::System | Source::Practice(..) | Source::Both(..));
    let Some(without) = load(&quick, lang, two, log, stop, wake)? else { return Ok(()) };
    let mic = mic.filter(|_| without.is_none());
    if without.is_some() {
        log.lock().unwrap().mine.problem = without;
    }
    let (input, play) = inputs(source, ready, mic, stop)?;
    let talk = match desk.begin(input, theirs(lang), quick.clone()) {
        Ok(t) => t,
        // Nothing went wrong.
        Err(_) if stopped() => return Ok(()),
        Err(e) => match nothing(&e.to_string()) {
            Some(why) => bail!(words(Who::Them, &why, lang)),
            None if system && desk.access(Device::SystemSound) != Access::Granted => bail!(NO_SYSTEM),
            None => return Err(e),
        },
    };
    let mut l = Listening { quick: &quick, cards: cards.as_deref(), log, wake, told: lang, mine: lang, back: false, unheard: None, last: None, again: 0.0 };
    let r = l.listen(&*talk, play, stop);
    {
        let mut log = log.lock().unwrap();
        log.stay(None);
        if !matches!(log.phase, Phase::Ended(_)) {
            log.phase = Phase::Stopping;
        }
    }
    wake();
    // What is lost by now is nobody's business.
    for e in talk.stop() {
        match e {
            Event::Partial { speaker, text, span } => l.words(speaker, false, &text, span),
            Event::Final { speaker, text, span } => l.words(speaker, true, &text, span),
            Event::Lang { speaker, lang, .. } => l.changed(speaker, ours(lang)),
            _ => {}
        }
    }
    // It may have changed just then.
    log.lock().unwrap().stay(None);
    wake();
    r
}

/// Why their sound can't be had, if `Session::start` says so in `error`: the
/// first `Why` in it, as `{:?}` writes it.
fn nothing(error: &str) -> Option<Why> {
    let why = error.strip_prefix("nothing to listen to: ")?;
    if let Some(text) = why.strip_prefix("Failed(\"") {
        return unquoted(text).map(Why::Failed);
    }
    [Why::NoPermission, Why::NoDevice, Why::NoModel].into_iter().find(|w| why.split(", ").next() == Some(&format!("{w:?}")))
}

/// What `{:?}` made of a text, from after the first quote to the last.
fn unquoted(text: &str) -> Option<String> {
    let (mut out, mut from) = (String::new(), text.chars());
    loop {
        match from.next()? {
            '"' => return Some(out),
            '\\' => out.push(match from.next()? {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '0' => '\0',
                'u' => {
                    let hex: String = from.by_ref().skip(1).take_while(|c| *c != '}').collect();
                    char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?
                }
                c => c,
            }),
            c => out.push(c),
        }
    }
}

/// An engine that is opened ahead.
struct Coming {
    is: Stage,
    /// When it last gave a sign of life. The last is that it is ready.
    alive: Instant,
    /// It isn't tried again.
    last: bool,
    /// What an engine said why it failed, the last time.
    why: Option<Why>,
}

enum Stage {
    Opening(Receiver<Result<Put>>),
    /// Whether it is ready.
    Open(Put, bool),
    Failed,
}

fn open(quick: &Arc<Quick>, lang: Lang) -> Stage {
    let (to, opened) = channel();
    let q = quick.clone();
    // It may take long, and is let go there if nobody waits any more.
    std::thread::spawn(move || drop(to.send(q.put(lang))));
    Stage::Opening(opened)
}

impl Coming {
    fn is_ready(&self) -> bool {
        matches!(self.is, Stage::Open(_, true))
    }

    fn has_failed(&self) -> bool {
        matches!(self.is, Stage::Failed)
    }

    fn fails(&mut self, why: Why) -> Stage {
        self.why = Some(why);
        Stage::Failed
    }

    /// One step further. Whether it is being fetched.
    fn look(&mut self) -> bool {
        let mut fetched = false;
        self.is = match std::mem::replace(&mut self.is, Stage::Failed) {
            Stage::Opening(opened) => match opened.try_recv() {
                Ok(Ok(put)) => Stage::Open(put, false),
                Ok(Err(e)) => self.fails(Why::Failed(format!("{e:#}"))),
                Err(TryRecvError::Empty) => Stage::Opening(opened),
                Err(TryRecvError::Disconnected) => self.fails(Why::Failed(CRASHED.into())),
            },
            Stage::Open(mut put, mut ready) => {
                let mut end = None;
                for h in put.poll() {
                    match h {
                        Heard::Downloading => (fetched, self.alive) = (true, Instant::now()),
                        Heard::Ready => (ready, self.alive) = (true, Instant::now()),
                        // Also after it was ready.
                        Heard::Failed(why) => end = Some(why),
                        // It got no sound yet.
                        Heard::Partial(..) | Heard::Final(..) => {}
                    }
                }
                match end {
                    Some(why) => self.fails(why),
                    None => Stage::Open(put, ready),
                }
            }
            Stage::Failed => Stage::Failed,
        };
        fetched
    }
}

/// Opens the engine, or `two` of them, and waits until they are ready, however
/// long they are fetched: nothing is listened to meanwhile. None if the person
/// stopped it, and otherwise why there is none for the microphone, if it failed.
fn load(quick: &Arc<Quick>, lang: Lang, two: bool, log: &Mutex<Log>, stop: &AtomicBool, wake: &Wake) -> Result<Option<Option<String>>> {
    let new = |_| Coming { is: open(quick, lang), alive: Instant::now(), last: false, why: None };
    let mut all: Vec<Coming> = (0..=two as usize).map(new).collect();
    while !stop.load(Ordering::SeqCst) {
        for c in &mut all {
            if c.look() {
                let mut log = log.lock().unwrap();
                if log.phase == Phase::Starting {
                    log.phase = Phase::Downloading;
                }
                drop(log);
                wake();
            }
        }
        give_up_or_try_again(&mut all, quick, lang);
        if all.iter().all(|c| c.is_ready() || c.has_failed()) {
            let failed = all.iter().any(Coming::has_failed);
            let why = all.iter().filter(|c| c.has_failed()).find_map(|c| c.why.clone()).unwrap_or(Why::Failed(TOO_LONG.into()));
            if !all.iter().any(Coming::is_ready) {
                bail!(words(Who::Them, &why, lang));
            }
            for c in all {
                if let Stage::Open(put, true) = c.is {
                    quick.keep(put);
                }
            }
            return Ok(Some(failed.then(|| words(Who::Me, &why, lang))));
        }
        std::thread::sleep(LOOK);
    }
    Ok(None)
}

/// One that says nothing for too long has failed, once it is known what became of
/// the other. One that failed is tried once more when the other is ready, unless
/// the interview has waited for it since then.
fn give_up_or_try_again(all: &mut [Coming], quick: &Arc<Quick>, lang: Lang) {
    let ready = all.iter().find(|c| c.is_ready()).map(|c| c.alive);
    let known = ready.is_some() || all.iter().any(Coming::has_failed);
    for c in all.iter_mut().filter(|c| !c.is_ready()) {
        let until = c.alive + quick.load_timeout();
        if known && !c.has_failed() && Instant::now() >= until {
            c.is = Stage::Failed;
            c.last |= ready.is_some_and(|ready| ready < until);
        }
        if let Some(ready) = ready
            && c.has_failed()
            && !c.last
        {
            // It has only what is left of the time.
            (c.is, c.alive, c.last) = (open(quick, lang), ready, true);
        }
    }
}

/// What the App has to do for the sound itself.
#[derive(Default)]
struct Play {
    /// The questions, and where they are said.
    practice: Option<(Feeder, practice::Ready)>,
    /// Seconds after which it is over.
    long: Option<f64>,
}

fn inputs(source: Source, ready: Option<practice::Ready>, mic: Option<Option<String>>, stop: &Arc<AtomicBool>) -> Result<(Input, Play)> {
    let with = mic.is_some();
    let mic = match mic {
        None => Mic::Off,
        Some(None) => Mic::Default,
        Some(Some(id)) => Mic::Id(id),
    };
    Ok(match source {
        Source::System => (Input::Sides { theirs: interview_audio::Source::Computer, mic }, Play::default()),
        Source::Practice(..) => {
            let (feeder, theirs) = fed();
            (Input::Sides { theirs: interview_audio::Source::Fed(theirs), mic }, Play { practice: Some((feeder, ready.context("no practice")?)), long: None })
        }
        Source::File(path) => {
            let mut samples = read_file(&path)?;
            samples.extend(vec![0.0; AFTER]);
            played(samples, stop)
        }
        Source::Both(path, mine) => {
            let (mut theirs, mine) = (read_file(&path)?, read_file(&mine)?);
            theirs.resize(theirs.len().max(mine.len()) + AFTER, 0.0);
            if !with {
                return Ok(played(theirs, stop));
            }
            let long = Some(theirs.len() as f64 / RATE);
            (Input::Samples { theirs, mine, realtime: true }, Play { practice: None, long })
        }
        #[cfg(test)]
        Source::Silence => played(vec![0.0; RATE as usize * 60], stop),
    })
}

/// `samples` as theirs, with no device. They go ahead as far as the session
/// takes them.
fn played(samples: Vec<f32>, stop: &Arc<AtomicBool>) -> (Input, Play) {
    let (feeder, theirs) = fed();
    let (stop, long) = (stop.clone(), Some(samples.len() as f64 / RATE));
    std::thread::spawn(move || {
        for s in samples.chunks(RATE as usize / 10) {
            while let Err(why) = feeder.push(s) {
                if why == Refused::Over || stop.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    });
    (Input::Sides { theirs: interview_audio::Source::Fed(theirs), mic: Mic::Off }, Play { practice: None, long })
}

/// Has the questions said, and hands over their sound.
fn asking(ready: practice::Ready, log: &Arc<Mutex<Log>>, stop: &Arc<AtomicBool>) -> Receiver<Sound> {
    let (to, said) = sync_channel(512);
    let (log, stop) = (log.clone(), stop.clone());
    std::thread::spawn(move || {
        if let Err(e) = objc2::rc::autoreleasepool(|_| practice::ask(&log, ready, to.clone(), &stop)) {
            let _ = to.send(Sound::Stopped(format!("{e:#}")));
        }
    });
    said
}

struct Listening<'a> {
    quick: &'a Quick,
    cards: Option<&'a [Card]>,
    log: &'a Arc<Mutex<Log>>,
    wake: &'a Wake,
    /// The language that the session was told last, and the microphone's.
    told: Lang,
    mine: Lang,
    /// It was told to stay in its language, and hasn't answered yet.
    back: bool,
    /// One that the microphone's side couldn't change to.
    unheard: Option<Lang>,
    /// Where their last line begins, in the languages before: only from there on
    /// they are heard again.
    last: Option<f64>,
    /// Up to there the person's words are written down, in the language before.
    again: f64,
}

impl Listening<'_> {
    /// Until it is stopped, over, or their side is lost.
    fn listen(&mut self, talk: &dyn Talk, mut play: Play, stop: &Arc<AtomicBool>) -> Result<()> {
        if stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        let now = Instant::now();
        let since = now.checked_sub(Duration::from_secs_f64(talk.now().max(0.0))).unwrap_or(now);
        {
            let mut log = self.log.lock().unwrap();
            if matches!(log.phase, Phase::Starting | Phase::Downloading) {
                (log.phase, log.since) = (Phase::Listening, Some(since));
            }
            log.mine.ready = Some(0);
            log.own_ready(0, 0.0);
        }
        (self.wake)();
        #[cfg(test)]
        let mut handed = 0;
        let asked = play.practice.take().map(|(feeder, ready)| {
            // What comes now is heard now, and not where the sound would begin.
            let quiet = (talk.now().max(0.0) * RATE) as usize;
            let _ = feeder.push(&vec![0.0; quiet]);
            #[cfg(test)]
            (handed = quiet);
            (feeder, asking(ready, self.log, stop))
        });
        let mut steady = pace::Level::default();
        while !stop.load(Ordering::SeqCst) && play.long.is_none_or(|l| talk.now() < l) {
            self.language(talk);
            let mut next = talk.next(LOOK);
            // First how loud they were: words may not cover all of it yet.
            self.levels(talk.levels(), since, &mut steady);
            if let Some((feeder, said)) = &asked {
                for s in said.try_iter() {
                    match s {
                        // That nobody takes it any more is no failure.
                        Sound::Samples(s) => {
                            #[cfg(test)]
                            if let Some(p) = &mut self.log.lock().unwrap().practice {
                                p.late = p.late.max(talk.now() - handed as f64 / RATE);
                                handed += s.len();
                            }
                            drop(feeder.push(&s));
                        }
                        Sound::Stopped(why) => bail!(why),
                    }
                }
            }
            while let Some(e) = next {
                self.hear(talk, e)?;
                (self.wake)();
                next = talk.next(Duration::ZERO);
            }
        }
        Ok(())
    }

    /// Tells the session when another one is wanted. After a change back it has to
    /// have seen that: else it goes on with the one it was loading, and doesn't
    /// say again that it is fetched.
    fn language(&mut self, talk: &dyn Talk) {
        let mut log = self.log.lock().unwrap();
        if log.want == self.told || self.back {
            return;
        }
        (self.told, self.back) = (log.want, log.want == log.lang);
        (log.fetching, log.lang_problem) = (false, None);
        drop(log);
        talk.change(theirs(self.told));
        (self.wake)();
    }

    fn levels(&self, levels: Vec<Level>, since: Instant, steady: &mut pace::Level) {
        for l in levels.iter().filter(|l| l.speaker == Speaker::Theirs) {
            let mut log = self.log.lock().unwrap();
            log.steady = steady.peak(l.peak, ((l.span.end - l.span.start) * RATE).round() as usize);
            log.heard_sound |= l.peak > pace::FAINT;
            // Above a call's background noise.
            if l.peak > pace::TALK {
                let at = since + Duration::from_secs_f64(l.span.end.max(0.0));
                (log.loud, log.began) = (Some(log.loud.map_or(at, |loud| loud.max(at))), Some(since));
            }
        }
    }

    fn hear(&mut self, talk: &dyn Talk, e: Event) -> Result<()> {
        match e {
            Event::Partial { speaker, text, span } => self.words(speaker, false, &text, span),
            Event::Final { speaker, text, span } => self.words(speaker, true, &text, span),
            Event::Downloading => {
                let mut log = self.log.lock().unwrap();
                log.fetching = log.want != log.lang;
            }
            Event::Lang { speaker, lang, .. } => self.changed(speaker, ours(lang)),
            Event::LangFailed { speaker: Speaker::Mine, lang } => {
                self.unheard = Some(ours(lang));
                self.without(&mut self.log.lock().unwrap());
            }
            Event::LangFailed { lang, .. } => {
                let mut log = self.log.lock().unwrap();
                if ours(lang) == log.want {
                    log.stay(Some(self.quick.why(ours(lang)).unwrap_or_else(|| TOO_LONG.into())));
                    (self.told, self.back) = (log.lang, true);
                    drop(log);
                    // The microphone's side stays with theirs.
                    talk.change(theirs(self.told));
                }
            }
            Event::Lost { speaker: Speaker::Mine, why } => {
                self.quick.let_go();
                self.log.lock().unwrap().mine.problem = Some(words(Who::Me, &why, self.mine));
            }
            Event::Lost { why, .. } => bail!(words(Who::Them, &why, self.log.lock().unwrap().lang)),
            Event::Ready(_) | Event::Stopped => {}
        }
        Ok(())
    }

    /// A side is in `lang` from now on, and hears the last seconds again.
    fn changed(&mut self, speaker: Speaker, lang: Lang) {
        let mut log = self.log.lock().unwrap();
        if speaker == Speaker::Mine {
            if lang != self.mine {
                log.mine.partial.clear();
                self.mine = lang;
                self.again = log.lines.iter().rfind(|l| l.who == Who::Me).map_or(0.0, |l| l.end);
            }
            return;
        }
        self.back = false;
        if lang != log.lang {
            log.hand_over(lang);
            self.last = log.lines.iter().rfind(|l| l.who == Who::Them).map(|l| l.start);
            self.without(&mut log);
        }
    }

    /// They changed the language, and the microphone's side couldn't.
    fn without(&self, log: &mut Log) {
        if self.unheard == Some(log.lang) {
            log.mine.problem = Some(self.quick.why(log.lang).unwrap_or_else(|| TOO_LONG.into()));
        }
    }

    /// What is there already in the language before counts as no text: it only
    /// takes the place of unsettled words.
    fn words(&self, speaker: Speaker, settled: bool, text: &str, span: Span) {
        let (middle, mut log) = ((span.start + span.end) / 2.0, self.log.lock().unwrap());
        if speaker != Speaker::Mine {
            let old = self.last.is_some_and(|last| middle < last - ELSEWHERE && span.end <= last + ELSEWHERE);
            log.they(settled, if old { "" } else { text }, span.start, span.end, self.cards);
        } else {
            let old = middle < self.again && span.end <= self.again + LONGER;
            log.me(0, settled, if old { "" } else { text }, span.start, span.end);
        }
    }
}

#[cfg(test)]
pub(super) use stand_in::Script;

/// A program in the transcriber's place, for tests: gets the sound as
/// openwhy-transcriber does and writes the same lines, JSON.
#[cfg(test)]
mod stand_in {
    use std::io::{BufRead, BufReader, Write};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use anyhow::{Context, Result, bail};
    use interview_audio::{Engine, Heard, Hearing, Lang, Span, Why};

    pub struct Script(pub PathBuf);

    struct Program {
        child: Arc<Mutex<Child>>,
        sound: Option<Sender<Vec<f32>>>,
        heard: Arc<Mutex<Vec<Heard>>>,
        /// Whether it got any sound. Before that it has no words, whatever the script
        /// says, as no engine has: a session takes words of nothing for none, and
        /// they are gone once the language changes.
        fed: bool,
        gone: Receiver<()>,
    }

    impl Engine for Script {
        fn open(&self, lang: Lang) -> Result<Box<dyn Hearing>> {
            let locale = if lang == Lang::ZhTw { "zh-TW" } else { "en-US" };
            let mut child = Command::new(&self.0).arg(locale).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().context("starting the transcriber")?;
            let (mut input, output) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
            // One of the tests has SIGPIPE as the app has it.
            super::super::no_sigpipe(&input)?;
            let (child, heard) = (Arc::new(Mutex::new(child)), Arc::<Mutex<Vec<Heard>>>::default());
            let (sound, from) = channel::<Vec<f32>>();
            std::thread::spawn(move || {
                while let Ok(s) = from.recv() {
                    let bytes: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
                    if input.write_all(&bytes).is_err() {
                        break;
                    }
                }
            });
            let (working, gone) = channel();
            let (c, h) = (child.clone(), heard.clone());
            std::thread::spawn(move || {
                for line in BufReader::new(output).lines().map_while(std::io::Result::ok) {
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
                    let text = v["text"].as_str().unwrap_or("").to_string();
                    let span = Span { start: v["start"].as_f64().unwrap_or(0.0), end: v["end"].as_f64().unwrap_or(0.0) };
                    let one = match v["type"].as_str() {
                        Some("downloading") => Heard::Downloading,
                        Some("ready") => Heard::Ready,
                        Some("partial") => Heard::Partial(text, span),
                        Some("final") => Heard::Final(text, span),
                        Some("error") => Heard::Failed(Why::Failed(text)),
                        _ => continue,
                    };
                    h.lock().unwrap().push(one);
                }
                let status = loop {
                    if let Some(s) = c.lock().unwrap().try_wait().unwrap() {
                        break s;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                };
                h.lock().unwrap().push(Heard::Failed(Why::Failed(format!("the transcriber stopped ({status})"))));
                drop(working);
            });
            Ok(Box::new(Program { child, sound: Some(sound), heard, fed: false, gone }))
        }
    }

    impl Hearing for Program {
        fn push(&mut self, samples: &[f32]) -> Result<()> {
            self.fed |= !samples.is_empty();
            if self.sound.as_ref().is_none_or(|s| s.send(samples.to_vec()).is_err()) {
                // Why is among what it said, in a moment.
                let _ = self.gone.recv_timeout(Duration::from_secs(1));
                if self.child.lock().unwrap().try_wait()?.is_some() {
                    return Ok(());
                }
                bail!("the transcriber stopped");
            }
            Ok(())
        }

        fn poll(&mut self) -> Vec<Heard> {
            let mut heard = self.heard.lock().unwrap();
            let words = heard.iter().position(|h| !self.fed && matches!(h, Heard::Partial(..) | Heard::Final(..)));
            let some = words.unwrap_or(heard.len());
            heard.drain(..some).collect()
        }

        fn finish(mut self: Box<Self>) -> Vec<Heard> {
            self.sound = None;
            let t = Instant::now();
            let late = self.gone.recv_timeout(Duration::from_secs(4)) == Err(std::sync::mpsc::RecvTimeoutError::Timeout);
            let mut heard = std::mem::take(&mut *self.heard.lock().unwrap());
            if late {
                heard.push(Heard::Failed(Why::Failed("the transcriber didn't finish in time".into())));
            } else if self.child.lock().unwrap().try_wait().ok().flatten().is_some_and(|s| s.success()) {
                // It ended because its input did.
                heard.pop();
            }
            debug_assert!(t.elapsed() < Duration::from_secs(6));
            heard
        }
    }

    impl Drop for Program {
        fn drop(&mut self) {
            let _ = self.child.lock().unwrap().kill();
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod run_tests;
