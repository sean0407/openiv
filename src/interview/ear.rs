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
//!
//! **Permission.** Today the first interview makes macOS ask for the screen, as
//! listing the displays does. The shared part never asks. Then `run` looks at
//! [`Desk::access`], asks once by [`Desk::ask`], as the person has just pressed
//! Start, and ends with [`NO_SYSTEM`]. Not worse: only for `Source::System`,
//! and no other text than one that `i18n` has in Chinese.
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
//! **Language.** Today the next transcriber takes over once it is ready; old
//! lines stay, and their last words (10 s) are heard once more, as they are why
//! it was changed. The microphone hears the new language from then on. The
//! shared part has two ways:
//! - `set_lang`: the last 10 s are heard again, and the lines since then are
//!   "void". The App keeps those all the same, which is what it does today.
//! - `set_lang_from_now`: all lines stay, nothing is heard again, and the words
//!   may stop for 4.5 s. The question that made the person change the language
//!   would get no answer.
//!
//! So it is `set_lang`, for now; to change that is one line in [`Real`], and one
//! check goes. Not worse: no line of theirs or the person's is taken back; the
//! person's aren't there twice; `log.lang` changes with `Lang(Theirs)` and not
//! before; the words count as another language's (`foreign`) until new ones are
//! there. `LangFailed` doesn't say why, but `log.lang_problem` does today: the
//! engine that `run` hands over keeps the reason ([`Quick::why`]).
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
//! count; what is lost among them is no reason to show. It takes 6 s at most,
//! also with an engine that hangs, and leaves no engine and no device behind.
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
//! 「找不到麥克風。請接上麥克風，或選另一支。」 [`NO_MIC`] is there.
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

// Until it is built, and wired in `mod`.
#![allow(dead_code, unused_variables)]

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use interview_audio::{Access, Device, Engine, Event, Hearing, Input, Level, Why};

use super::cards::Card;
use super::{Lang, Log, Source, Wake, Who, practice};

/// Why they aren't heard, or the person isn't. Keys of `i18n`.
pub(super) const NO_SYSTEM: &str = "OpenWhy may not listen to what this Mac plays. Allow it in System Settings > Privacy & Security > Screen & System Audio Recording, then open OpenWhy again.";
/// The same as in `app::interview`.
pub(super) const NO_MIC: &str = "OpenWhy may not use the microphone. Allow it in System Settings > Privacy & Security > Microphone.";
pub(super) const NO_DEVICE: &str = "No microphone was found. Connect one, or choose another.";

/// `why` for the person. Without a model: "no speech model for zh-TW", as
/// openwhy-transcriber says it.
pub(super) fn words(who: Who, why: &Why, lang: Lang) -> String {
    todo!("C4c")
}

/// An engine, as fast as the App needs it: see the header.
pub(super) struct Quick {
    inner: Arc<dyn Engine>,
}

impl Quick {
    pub fn new(inner: Arc<dyn Engine>) -> Arc<Quick> {
        Arc::new(Quick { inner })
    }

    /// Why this language couldn't be had, the last time.
    pub fn why(&self, lang: Lang) -> Option<String> {
        todo!("C4c")
    }
}

impl Engine for Quick {
    fn open(&self, lang: interview_audio::Lang) -> Result<Box<dyn Hearing>> {
        todo!("C4c")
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
        todo!("C4c")
    }

    fn ask(&self, device: Device) {
        todo!("C4c")
    }

    fn begin(&self, input: Input, lang: interview_audio::Lang, engine: Arc<dyn Engine>) -> Result<Box<dyn Talk>> {
        todo!("C4c")
    }
}

/// An interview's sound, from the model to the last words, into `log`. An error
/// is why it ended, if the person didn't stop it. `mic` as in `Plan`; `ready`
/// are the questions of a practice, by `practice::prepare`, and None otherwise.
#[allow(clippy::too_many_arguments)]
pub(super) fn run(desk: &dyn Desk, engine: Arc<dyn Engine>, source: Source, ready: Option<practice::Ready>, mic: Option<Option<String>>, cards: Option<Vec<Card>>, log: &Arc<Mutex<Log>>, stop: &Arc<AtomicBool>, wake: &Wake) -> Result<()> {
    todo!("C4c")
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
            Ok(Box::new(Program { child, sound: Some(sound), heard, gone }))
        }
    }

    impl Hearing for Program {
        fn push(&mut self, samples: &[f32]) -> Result<()> {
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
            std::mem::take(&mut self.heard.lock().unwrap())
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
