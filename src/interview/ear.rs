//! Sound to words, by way of `interview-audio`, the part that the interviewers'
//! app has, too. This header is the agreement: what the App does today, what
//! the shared part can take over, and what stays.
//!
//! # What the App does today, and who does it from now on
//!
//! "Ear": this file, on the shared part's `Engine` and `Hearing`. "Stays": the
//! App's own code. "Later": moves with the capture. Both change in one go, once
//! the shared part has what is listed under "Before the capture can move"; not
//! the recognition first and the capture another time.
//!
//! | What | Where | Now | Why not all of it |
//! |---|---|---|---|
//! | They and the person apart | `listen` (one stream, two outputs), `own` | Stays, later | |
//! | Which microphone, and it is gone | `listen`, `mod::feed`, `app::interview::mic` | Stays, later | The shared part is better here: a microphone that comes back is heard again. Now only the call is heard from then on. |
//! | Pause | None in an interview; a recording has its own | Stays | |
//! | Who speaks, by hand | None: the two sounds are apart | Stays | |
//! | Chinese and English | `mod::change_language`, `own` | Stays, each `Ear` has one language | `Session` takes back lines of the old language and changes later; here old lines stay, and the new one takes over once it is ready. |
//! | A recording at the same time | `screen`, `mixer`: a stream of its own | Stays | See "Recording". |
//! | Times of the lines | `pace::Ahead`, `Log::base` | Ear | From the first sample that this ear got. |
//! | Words so far, and final ones | `Log::take` | Ear writes the same lines | |
//! | The pause after a question | `mod::feed` (`loud`, `began`, `steady`), `pace`, `coach` | Stays; the silence ahead goes through the ear | `Session` doesn't tell how loud it is. |
//! | Echo of the call | `own::Gate`, `Log::echo` | Stays | `Session` lets the first seconds through and has another rule for short words. |
//! | Permissions | `tcc`, `listen`, `app::interview` | Stays | |
//! | The transcriber crashes | Theirs: the interview ends and says why. Own: it goes on without | Ear says why, once | Neither starts it again. Nor does the shared part. |
//! | Nothing is lost in a long one | A queue of 10 s, then it says so | Ear, the same | |
//! | Loading a model | "downloading", however long; no sound before it is ready | Ear, the same | `Session` listens at once and gives up after two minutes. |
//! | The practice's voice | `practice`, helper/voice.swift | Stays | Out of this. So openiv-transcriber is still built and shipped. |
//!
//! # Before the capture can move
//!
//! `Session` would take over `listen` and most of `own`. The shared part needs
//! these first, as each would make something worse; they are agreed there, in
//! CONTRACT.md, and being built. The App's own renaming has to be merged, too:
//!
//! 1. A call without a microphone. `Call { mic: None }` opens the default one,
//!    also for somebody who turned it off.
//! 2. How loud their sound is, as it comes. Without that the App doesn't know
//!    when a question is over, and every answer comes later.
//! 3. Their sound handed over live, with a real microphone: the practice.
//!
//! Then the App also has to: open the engine before the capture, so that a
//! download can take its time; count times from `Log::since`; have words for
//! `NoPermission` and `NoDevice` in `i18n`; and decide about echo and language.
//!
//! # Recording
//!
//! A recording opens its own stream in `screen`, and nothing here touches it.
//! `listen` only borrows `mixer::Resampler`, `mixer::decode`,
//! `screen::displays` and `screen::wait_err`; those stay where they are.
//!
//! # For whoever builds it
//!
//! - `Ear` keeps the face that `mod::Ear` has, except that it gets an `Engine`
//!   and not a program. One thread of its own has the `Hearing`; `start` and
//!   `send` never wait, whatever the engine does.
//! - `hear` gets the lines that openiv-transcriber writes, as JSON: `type`
//!   ("downloading", "ready", "partial", "final", "error"), `text`, `start`,
//!   `end`. `Log` and its tests don't change.
//! - Sound goes through `pace::Ahead` on its way in, times on their way out.
//! - What fails is told once, as an "error" line after all words from before
//!   it, and by `check` from then on. A panic in the engine is a failure, too.
//!   But what fails after `finish` was called is only its result, no line: the
//!   person stopped the interview, and a slow end is nothing to tell them.
//! - Partial words with the same end come together, once 9 ms have brought no
//!   more: Apple's model writes a result letter by letter. Each step here is
//!   short (1 to 3 ms), as all of it is on the way to the answer. Without this,
//!   `coach` asked for half a question in each round of the measurement, and
//!   again 0.6 s later. It can happen without this file, too, by chance.
//! - `finish` is back within 4.5 s, with the last words told. After `drop`
//!   nothing is told any more, and `drop` doesn't wait for the engine.
//! - Then, in `mod.rs`: `Ear` and `write` go; `Helper` and `transcriber` stay
//!   for `voice`. `paid`, `run` and `own` take an `Arc<dyn Engine>`, and `start`
//!   and `batch` pass `interview_audio::engine::apple()`. `with` and `saving`
//!   are for tests: they keep their path and wrap it in `Script`, so no test
//!   there changes. In `batch`, one test wraps its script itself.
//! - `scripts/build-app.sh` copies interview-transcriber from target/release
//!   beside openiv, and signs it before the whole. The shared part has the same
//!   license and the same holder as this one: LICENSE-MIT and LICENSE-APACHE
//!   cover both. There is no NOTICE in either.
//! - The revision in Cargo.toml only changes together with the measurements. No
//!   single question may be answered more than 0.05 s later than the slowest one
//!   was; the middle may be 0.05 s later for now.
//! - Sound is never written to a file.
//!
//! # Only by hand
//!
//! No test can do these; each needs a person at a Mac, and none has been done:
//!
//! - A real call: they and the person apart, with headphones and without.
//! - Unplug the microphone, change it, take AirPods off, in the middle.
//! - Refuse and then allow the screen and the microphone.
//! - Stop it from macOS's menu.
//! - Sleep and wake in the middle.
//! - A recording and an interview at the same time, and stop one of them.
//! - The first start on a Mac without the speech model.
//! - The signed and notarized app: interview-transcriber is found and may run.
//! - An hour with real sound from a call.

// Until it is built, and wired in `mod`.
#![allow(dead_code, unused_variables)]

use std::sync::Arc;

use anyhow::Result;
use interview_audio::Engine;

use super::Lang;

/// A transcriber for one language, with its sound and its words.
pub(crate) struct Ear {
    pub(super) id: usize,
    pub(super) lang: Lang,
}

impl Ear {
    /// `hear` gets each line, as openiv-transcriber writes it.
    pub fn start(engine: &Arc<dyn Engine>, id: usize, lang: Lang, hear: impl FnMut(&str) + Send + 'static) -> Result<Ear> {
        todo!("C4c")
    }

    /// Why it stopped, if it did.
    pub fn check(&mut self) -> Result<()> {
        todo!("C4c")
    }

    /// Never waits. An error once ten seconds of sound wait.
    pub fn send(&self, sound: &[f32]) -> Result<()> {
        todo!("C4c")
    }

    /// No more sound: wait for the last words.
    pub fn finish(&mut self) -> Result<()> {
        todo!("C4c")
    }
}

#[cfg(test)]
pub(super) use stand_in::Script;

/// A program in the transcriber's place, for tests: gets the sound as
/// openiv-transcriber does and writes the same lines, JSON.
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
