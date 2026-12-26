//! Keeps the screen source of a session running for hours. macOS ends a
//! ScreenCaptureKit stream now and then (a display unplugged or asleep, its
//! capture service restarting). The session stays up through that: the file
//! and the replay buffer hold the last frame, with silence, while the source here
//! starts again.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

use crate::record::Shared;
use crate::screen::{self, Hide, Pick, ScreenCapture, ScreenConfig, Target};
use crate::synth::Synth;

/// How to start the source, also after an interruption.
pub enum Spec {
    Screen(ScreenConfig),
    /// The generated test pattern.
    Pattern { width: usize, height: usize, fps: u32, pixel_format: u32, noise: bool, audio: bool, mic: bool },
}

enum Source {
    Screen(ScreenCapture),
    Pattern(Synth),
}

impl Source {
    fn start(spec: &Spec, shared: &Arc<Shared>) -> Result<Source> {
        Ok(match spec {
            Spec::Screen(cfg) => Source::Screen(ScreenCapture::start(cfg, shared.clone())?),
            Spec::Pattern { width, height, fps, pixel_format, noise, audio, mic } => {
                Source::Pattern(Synth::start(*width, *height, *fps, *pixel_format, *noise, *audio, *mic, shared.clone()))
            }
        })
    }

    fn stop(self) -> Result<()> {
        match self {
            Source::Screen(mut s) => s.stop(),
            Source::Pattern(mut s) => {
                s.stop();
                Ok(())
            }
        }
    }
}

struct Inner {
    spec: Mutex<Spec>,
    source: Mutex<Option<Source>>,
    shared: Arc<Shared>,
    stop: AtomicBool,
    /// Why the source stopped, until it runs again.
    lost: Mutex<Option<Lost>>,
    wake: Condvar,
    /// The size and pixel format the source began with.
    base: (usize, usize, u32),
    /// Counts the moves to another display or window (see `switch`).
    moves: AtomicUsize,
}

struct Lost {
    why: String,
    since: Instant,
    /// It stopped once more while it was being started again.
    again: bool,
}

/// Waits between attempts to start the source again; the last one repeats.
const RETRY: [f64; 5] = [0.2, 0.5, 1.0, 2.0, 5.0];

/// A recorded window that can't be found for this long was closed.
const WINDOW_GONE: Duration = Duration::from_secs(10);

pub struct Capture {
    inner: Arc<Inner>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Capture {
    pub fn start(spec: Spec, shared: Arc<Shared>) -> Result<Capture> {
        let source = Source::start(&spec, &shared)?;
        let base = match &spec {
            Spec::Screen(c) => (c.width, c.height, c.pixel_format),
            Spec::Pattern { width, height, pixel_format, .. } => (*width, *height, *pixel_format),
        };
        let inner = Arc::new(Inner {
            spec: Mutex::new(spec),
            source: Mutex::new(Some(source)),
            shared: shared.clone(),
            stop: AtomicBool::new(false),
            lost: Mutex::new(None),
            wake: Condvar::new(),
            base,
            moves: AtomicUsize::new(0),
        });
        let weak = Arc::downgrade(&inner);
        shared.on_interrupted(move |why| {
            if let Some(i) = weak.upgrade() {
                let mut lost = i.lost.lock().unwrap();
                match &mut *lost {
                    Some(l) => l.again = true,
                    None => *lost = Some(Lost { why, since: Instant::now(), again: false }),
                }
                drop(lost);
                i.wake.notify_all();
            }
        });
        let run = inner.clone();
        let thread = std::thread::Builder::new().name("rec.capture".into()).spawn(move || run.supervise())?;
        Ok(Capture { inner, thread: Some(thread) })
    }

    /// Moves the capture to another display or window while everything else
    /// carries on. It takes a moment, so call the result off the main thread,
    /// and don't change the mic or the hidden windows until it returns. On an
    /// error the capture stays where it was.
    pub fn switcher(&self, to: Pick) -> impl FnOnce() -> Result<()> + Send + use<> {
        let inner = self.inner.clone();
        move || inner.switch(to)
    }

    /// Why the source is down and for how long, while it is.
    pub fn interruption(&self) -> Option<(String, Duration)> {
        self.inner.lost.lock().unwrap().as_ref().map(|l| (l.why.clone(), l.since.elapsed()))
    }

    /// Change what a display capture leaves out, now and after a restart.
    pub fn set_hide(&self, hide: &Hide) {
        if let Spec::Screen(cfg) = &mut *self.inner.spec.lock().unwrap() {
            cfg.hide = hide.clone();
        }
        if let Some(Source::Screen(s)) = &*self.inner.source.lock().unwrap() {
            s.set_hide(hide.clone());
        }
    }

    /// Record another microphone from now on (None = the system default).
    /// Only for a source that captures the mic itself.
    pub fn set_mic(&self, id: Option<&str>) -> Result<()> {
        match &mut *self.inner.spec.lock().unwrap() {
            Spec::Screen(cfg) if cfg.mic.is_some() => cfg.mic = Some(id.map(str::to_string)),
            Spec::Screen(_) => return Ok(()),
            Spec::Pattern { .. } => {
                crate::synth::switch_mic();
                return Ok(());
            }
        }
        match &mut *self.inner.source.lock().unwrap() {
            Some(Source::Screen(s)) => s.set_mic(id),
            _ => Ok(()),
        }
    }

    pub fn stop(&mut self) -> Result<()> {
        {
            // Under the lock, so the thread can't miss it before it waits.
            let _lost = self.inner.lost.lock().unwrap();
            self.inner.stop.store(true, Ordering::SeqCst);
            self.inner.wake.notify_all();
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let source = self.inner.source.lock().unwrap().take();
        source.map_or(Ok(()), Source::stop)
    }
}

impl Inner {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn supervise(&self) {
        loop {
            {
                let mut lost = self.lost.lock().unwrap();
                while lost.is_none() && !self.stopped() {
                    lost = self.wake.wait(lost).unwrap();
                }
            }
            if self.stopped() {
                return;
            }
            self.restart();
        }
    }

    fn switch(&self, to: Pick) -> Result<()> {
        // In this order everywhere: the spec, then the source.
        let mut spec = self.spec.lock().unwrap();
        let mut source = self.source.lock().unwrap();
        if self.stopped() {
            bail!("the capture has ended");
        }
        match (&mut *spec, &mut *source) {
            (Spec::Screen(cfg), Some(Source::Screen(s))) => s.switch(cfg, to.find()?, self.base.2, &self.shared)?,
            // It is down and being started again: that goes to the new place.
            (Spec::Screen(cfg), _) => {
                let to = to.find()?;
                let format = if to.is_window() { crate::util::PIX_BGRA } else { self.base.2 };
                let size = to.pixels(&cfg.hide)?;
                screen::get_ready(&self.shared, size, to.is_window());
                self.shared.with(|s| s.release_screen(Some(to.is_window())));
                (cfg.width, cfg.height, cfg.pixel_format, cfg.target) = (size.0, size.1, format, to);
            }
            // The test pattern: window 0 is closed, any other is a tall one.
            (Spec::Pattern { width, height, pixel_format, .. }, s) => {
                let (w, h, f) = match to {
                    Pick::Window(0) => bail!("{}", crate::i18n::t("the window is closed or not on screen")),
                    Pick::Window(_) => (1000, 1400, crate::util::PIX_BGRA),
                    Pick::Display(_) => self.base,
                };
                screen::get_ready(&self.shared, (w, h), matches!(to, Pick::Window(_)));
                if let Some(Source::Pattern(s)) = s {
                    s.switch(w, h, f);
                }
                (*width, *height, *pixel_format) = (w, h, f);
                self.shared.with(|s| s.release_screen(Some(matches!(to, Pick::Window(_)))));
            }
        }
        self.moves.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// Start the source again, for as long as it takes.
    fn restart(&self) {
        let why = self.lost.lock().unwrap().as_ref().map(|l| l.why.clone()).unwrap_or_default();
        eprintln!("rec: {why}; starting it again");
        if let Some(s) = self.source.lock().unwrap().take() {
            // It has stopped already, so this may report that.
            let _ = s.stop();
        }
        let mut began = Instant::now();
        let mut moves = self.moves.load(Ordering::SeqCst);
        let mut said = String::new();
        for wait in RETRY.into_iter().chain(std::iter::repeat(RETRY[RETRY.len() - 1])) {
            crate::util::sleep_unless_stopped(&self.stop, Duration::from_secs_f64(wait));
            if self.stopped() {
                return;
            }
            // The old source is stopped: from here on, a stop is the new one's.
            if let Some(l) = &mut *self.lost.lock().unwrap() {
                l.again = false;
            }
            let attempt = objc2::rc::autoreleasepool(|_| self.attempt());
            // Held to the end, so it can't move between this and there.
            let spec = self.spec.lock().unwrap();
            let now = self.moves.load(Ordering::SeqCst);
            if now != moves {
                // It moved before or during the attempt: start over there.
                (moves, began) = (now, Instant::now());
                drop(spec);
                if let Ok(s) = attempt {
                    let _ = s.stop();
                }
                continue;
            }
            match attempt {
                Ok(s) => {
                    let mut lost = self.lost.lock().unwrap();
                    if lost.as_ref().is_some_and(|l| l.again) {
                        // It came up and went down again already.
                        drop(lost);
                        drop(spec);
                        let _ = s.stop();
                        continue;
                    }
                    *self.source.lock().unwrap() = Some(s);
                    *lost = None;
                    drop(lost);
                    eprintln!("rec: screen capture is back after {:.1} s", began.elapsed().as_secs_f64());
                    return;
                }
                Err(e) => {
                    drop(spec);
                    let msg = format!("{e:#}");
                    if self.window() && began.elapsed() > WINDOW_GONE {
                        eprintln!("rec: screen capture: {msg}");
                        self.shared.fail(crate::i18n::t("the recorded window was closed").into());
                        return;
                    }
                    if msg != said {
                        eprintln!("rec: screen capture: {msg}; trying again");
                        said = msg;
                    }
                }
            }
        }
    }

    fn window(&self) -> bool {
        matches!(&*self.spec.lock().unwrap(), Spec::Screen(ScreenConfig { target: Target::Window(_), .. }))
    }

    fn attempt(&self) -> Result<Source> {
        let mut spec = self.spec.lock().unwrap();
        if let Spec::Screen(cfg) = &mut *spec {
            // The display's or window's object may be stale: look it up again.
            cfg.target = match &cfg.target {
                Target::Window(w) => Target::Window(screen::find_window(&w.id.to_string())?),
                Target::Display(d, region) => {
                    let mut displays = screen::displays()?;
                    // Never another display: its contents weren't chosen to
                    // be seen.
                    let Some(i) = displays.iter().position(|x| x.id == d.id) else {
                        bail!("{}", crate::i18n::t("the display is not connected or not awake"));
                    };
                    Target::Display(displays.swap_remove(i), *region)
                }
            };
        }
        Source::start(&spec, &self.shared)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for(what: &str, secs: f64, mut ok: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while !ok() {
            assert!(Instant::now() < end, "timed out: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// It moves while running, and a restart goes to the new place.
    #[test]
    fn moves_and_restarts_there() {
        let _one = crate::synth::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let shared = Arc::new(Shared::new(None));
        let spec = Spec::Pattern { width: 64, height: 36, fps: 30, pixel_format: crate::util::PIX_BGRA, noise: false, audio: false, mic: false };
        let mut c = Capture::start(spec, shared).unwrap();
        let size = |c: &Capture| match &*c.inner.spec.lock().unwrap() {
            Spec::Pattern { width, height, .. } => (*width, *height),
            _ => unreachable!(),
        };
        c.switcher(Pick::Window(7))().unwrap();
        assert_eq!(size(&c), (1000, 1400));
        assert!(c.switcher(Pick::Window(0))().is_err(), "a closed window");
        assert_eq!(size(&c), (1000, 1400), "it stays where it was");
        // Down, and moved before it is back.
        crate::synth::interrupt();
        wait_for("the interruption", 3.0, || c.interruption().is_some());
        c.switcher(Pick::Display(1))().unwrap();
        wait_for("the restart", 4.0, || c.interruption().is_none());
        assert_eq!(size(&c), (64, 36));
        let late = c.switcher(Pick::Window(7));
        c.stop().unwrap();
        assert!(late().is_err(), "over");
    }

    /// The source is started again after it stops, and says why meanwhile.
    #[test]
    fn restarts_after_an_interruption() {
        let _one = crate::synth::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let shared = Arc::new(Shared::new(None));
        let spec = Spec::Pattern { width: 64, height: 36, fps: 30, pixel_format: crate::util::PIX_BGRA, noise: false, audio: false, mic: false };
        let mut c = Capture::start(spec, shared.clone()).unwrap();
        assert!(c.interruption().is_none());
        crate::synth::interrupt();
        wait_for("the interruption", 3.0, || c.interruption().is_some());
        assert!(c.interruption().unwrap().0.contains("screen capture stopped"));
        wait_for("the restart", 3.0, || c.interruption().is_none());
        assert!(!shared.stop.load(Ordering::SeqCst), "the session keeps running");
        // Down again and again: it still ends up running.
        for _ in 0..3 {
            crate::synth::interrupt();
            std::thread::sleep(Duration::from_millis(210));
        }
        std::thread::sleep(Duration::from_millis(100));
        wait_for("the last restart", 3.0, || c.interruption().is_none());
        c.stop().unwrap();
    }
}
