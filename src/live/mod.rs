//! The replay buffer: an encode of the composited output, apart from the
//! recording, of which the last seconds are kept in memory.
//!
//! The capture session feeds every output frame and every audio buffer in
//! (on the host clock, independent of recording pauses). Nothing is encoded
//! while the buffer is off.

pub mod audio;
pub mod replay;
pub mod video;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use anyhow::Result;
use objc2_core_video::{CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetWidth};

use crate::mixer::Mixer;
use crate::writer::AudioKind;
use audio::{AudioEncoder, AudioPacket};
use video::{VideoConfig, VideoEncoder, VideoPacket};

/// Settings of a live encode.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveConfig {
    /// Encode size (frames of another size are scaled by VideoToolbox).
    pub width: usize,
    pub height: usize,
    /// Video bits per second.
    pub bitrate: u64,
    pub keyframe_secs: f64,
    pub cbr: bool,
    /// AAC bits per second.
    pub audio_bitrate: u32,
    /// HEVC, else H.264.
    pub hevc: bool,
}

impl Default for LiveConfig {
    fn default() -> Self {
        LiveConfig { width: 1920, height: 1080, bitrate: 6_000_000, keyframe_secs: 2.0, cbr: true, audio_bitrate: 160_000, hevc: false }
    }
}

#[derive(Clone)]
pub enum Packet {
    Video(VideoPacket),
    Audio(AudioPacket),
}

/// Sees every packet (tests).
#[cfg(test)]
type Tap = Box<dyn FnMut(&Packet) + Send>;

#[derive(Default)]
struct Hub {
    aac_cookie: Vec<u8>,
    replay: Option<replay::Replay>,
    #[cfg(test)]
    tap: Option<Tap>,
}

impl Hub {
    fn dispatch(&mut self, p: Packet) {
        #[cfg(test)]
        if let Some(t) = &mut self.tap {
            t(&p);
        }
        let Some(r) = &mut self.replay else { return };
        match p {
            Packet::Video(v) => r.push_video(v),
            Packet::Audio(a) => r.push_audio(a),
        }
    }
}

struct Encoders {
    /// The settings the encoders were made for.
    cfg: LiveConfig,
    video: Option<VideoEncoder>,
    aac: Option<AudioEncoder>,
    mixer: Option<Mixer>,
    /// [system, mic] captured by the current session.
    sources: [bool; 2],
    /// Without any audio source, silence is generated up to here.
    silence_t: Option<f64>,
    /// A video encoder is being created in the background.
    creating: bool,
    /// Last frame encoded and its time, repeated over short gaps (a
    /// capture session being swapped) so the clip has no hole.
    last_frame: Option<(f64, crate::util::SendBox<objc2_core_foundation::CFRetained<CVPixelBuffer>>)>,
    /// End time of the audio encoded so far; short gaps get silence.
    audio_end: Option<f64>,
    /// Scaler to the encode size, its output pool and (width, height,
    /// pixel format).
    scaler: Option<(crate::scale::FrameScaler, crate::util::SendBox<objc2_core_foundation::CFRetained<objc2_core_video::CVPixelBufferPool>>, (usize, usize, u32))>,
}

/// Encode size: the frame fitted into the configured size, never larger
/// than the frame (no upscaling), even dimensions.
fn enc_size(cfg: &LiveConfig, frame: &CVPixelBuffer) -> (usize, usize) {
    let (fw, fh) = (CVPixelBufferGetWidth(frame) as f64, CVPixelBufferGetHeight(frame) as f64);
    let s = (cfg.width as f64 / fw).min(cfg.height as f64 / fh).min(1.0);
    (((fw * s).round() as usize).max(16) & !1, ((fh * s).round() as usize).max(16) & !1)
}

/// Gaps up to this long are filled (repeated frame, silence); longer ones
/// restart the timeline.
const MAX_FILL: f64 = 3.0;

type Made = Arc<Mutex<Option<Result<VideoEncoder>>>>;

/// The encode and the buffer it feeds.
///
/// VideoToolbox can make a caller wait, for seconds when the Mac is busy, to
/// encode a frame and also to end a session. So only the encode's own thread
/// (`Worker`) locks `enc`; other threads leave it a note.
struct Encode {
    hub: Arc<Mutex<Hub>>,
    /// A video encoder finished in the background.
    made: Made,
    enc: Mutex<Encoders>,
    cfg: Mutex<LiveConfig>,
    active: AtomicBool,
}

impl Encoders {
    /// End the encoders; the next frame makes new ones.
    fn reset(&mut self) {
        self.video = None;
        self.aac = None;
        self.last_frame = None;
        self.audio_end = None;
    }
}

impl Default for Encode {
    fn default() -> Self {
        Encode {
            hub: Arc::default(),
            enc: Mutex::new(Encoders {
                cfg: LiveConfig::default(),
                video: None,
                aac: None,
                mixer: None,
                sources: [false; 2],
                silence_t: None,
                creating: false,
                last_frame: None,
                audio_end: None,
                scaler: None,
            }),
            made: Arc::default(),
            cfg: Mutex::new(LiveConfig::default()),
            active: AtomicBool::new(false),
        }
    }
}

impl Encode {
    /// The replay buffer is on.
    fn active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    fn update_active(&self) {
        let hub = self.hub.lock().unwrap();
        self.active.store(hub.replay.is_some(), Ordering::Relaxed);
    }

    /// Free the hardware encoder when nothing needs it.
    fn rest(&self) {
        if !self.active() {
            let mut e = self.enc.lock().unwrap();
            e.reset();
            e.mixer = None;
        }
    }

    fn config(&self) -> LiveConfig {
        self.cfg.lock().unwrap().clone()
    }

    /// Change the encode: it restarts with a keyframe at the next frame.
    fn set_config(&self, c: LiveConfig) {
        *self.cfg.lock().unwrap() = c;
    }

    /// Restart the encoders if the settings changed. The replay buffer starts
    /// over (a clip holds one set of parameter sets).
    fn apply_config(&self) -> LiveConfig {
        let cfg = self.config();
        let mut e = self.enc.lock().unwrap();
        if e.cfg != cfg {
            e.cfg = cfg.clone();
            e.reset();
            self.made.lock().unwrap().take();
            e.creating = false;
            let mut hub = self.hub.lock().unwrap();
            hub.aac_cookie.clear();
            if let Some(r) = &mut hub.replay {
                r.clear();
            }
        }
        cfg
    }

    /// A capture session starts: which audio sources it delivers (already
    /// through their faders).
    fn begin_session(&self, system: bool, mic: bool) {
        let mut e = self.enc.lock().unwrap();
        e.sources = [system, mic];
        e.mixer = None;
        e.silence_t = None;
    }

    /// One composited output frame at host time `t` (seconds).
    fn video(&self, frame: &CVPixelBuffer, t: f64, fps: u32) {
        if !self.active() {
            return;
        }
        let cfg = self.apply_config();
        let mut e = self.enc.lock().unwrap();
        if e.video.as_ref().is_some_and(|v| v.broken()) {
            eprintln!("rec: the live video encoder stopped working; starting another");
            e.video = None;
        }
        let vc = VideoConfig {
            width: enc_size(&cfg, frame).0,
            height: enc_size(&cfg, frame).1,
            fps,
            bitrate: cfg.bitrate,
            keyframe_secs: cfg.keyframe_secs,
            cbr: cfg.cbr,
            hevc: cfg.hevc,
        };
        if e.video.as_ref().is_some_and(|v| v.cfg.fps == fps) {
            // One that was started for settings from before came too late.
            self.made.lock().unwrap().take();
        } else {
            // Creating a hardware session takes ~100 ms: do it off the
            // capture path (frames until then are skipped).
            if !e.creating {
                e.creating = true;
                let vc = vc.clone();
                let hub = self.hub.clone();
                let made = self.made.clone();
                std::thread::spawn(move || {
                    let r = VideoEncoder::new(vc, Box::new(move |p| hub.lock().unwrap().dispatch(Packet::Video(p))));
                    *made.lock().unwrap() = Some(r);
                });
            }
            let ready = self.made.lock().unwrap().take();
            match ready {
                Some(Ok(v)) if v.cfg == vc => {
                    e.video = Some(v);
                    e.creating = false;
                }
                Some(Ok(_)) => e.creating = false, // settings changed meanwhile
                Some(Err(err)) => {
                    eprintln!("rec: live video encoder: {err:#}");
                    e.creating = false;
                    return;
                }
                None => return,
            }
        }
        let last = e.last_frame.take();
        // A smaller live encode than the capture: scale with the same
        // Lanczos scaler as the recording, not inside the encoder.
        let size = e.video.as_ref().map(|v| (v.cfg.width, v.cfg.height));
        let scaled = size.and_then(|sz| {
            if (CVPixelBufferGetWidth(frame), CVPixelBufferGetHeight(frame)) == sz {
                return None;
            }
            let fmt = objc2_core_video::CVPixelBufferGetPixelFormatType(frame);
            if e.scaler.as_ref().is_none_or(|s| s.2 != (sz.0, sz.1, fmt)) {
                let sc = crate::scale::FrameScaler::new(sz.0, sz.1)?;
                e.scaler = Some((sc, crate::util::SendBox(crate::util::make_pool(sz.0, sz.1, fmt)), (sz.0, sz.1, fmt)));
            }
            let (sc, pool, _) = e.scaler.as_mut()?;
            let mut buf = std::ptr::null_mut();
            unsafe { objc2_core_video::CVPixelBufferPool::create_pixel_buffer(None, &pool.0, std::ptr::NonNull::from(&mut buf)) };
            let out: objc2_core_foundation::CFRetained<CVPixelBuffer> = unsafe { objc2_core_foundation::CFRetained::from_raw(std::ptr::NonNull::new(buf)?) };
            sc.scale(frame, &out).then_some(out)
        });
        let frame: &CVPixelBuffer = scaled.as_deref().unwrap_or(frame);
        if let Some(v) = e.video.as_mut() {
            // A short hole (sessions swapped): repeat the last frame on the
            // frame grid up to this one.
            let step = 1.0 / fps.max(1) as f64;
            if let Some((lt, lf)) = &last
                && t - lt > 1.5 * step
                && t - lt < MAX_FILL
            {
                let mut ft = lt + step;
                while ft < t - 0.5 * step {
                    v.encode(&lf.0, ft);
                    ft += step;
                }
            }
            v.encode(frame, t);
            e.last_frame = Some((t, crate::util::SendBox(objc2_core_foundation::Type::retain(frame))));
        }
        // No audio source: keep a silent track so players that
        // expect audio accept the clip.
        if e.sources == [false, false] {
            let from = e.silence_t.unwrap_or(t);
            let n = ((t - from) * audio::RATE).round() as usize;
            if n > 0 || e.silence_t.is_none() {
                e.silence_t = Some(from + n as f64 / audio::RATE);
                drop(e);
                self.encode_audio(from, &vec![[0.0f32; 2]; n]);
            }
        }
    }

    /// Captured audio (decoded to stereo f32) of `kind` at host time `pts`.
    fn audio(&self, kind: AudioKind, pts: f64, rate: f64, frames: Vec<[f32; 2]>) {
        if !self.active() {
            return;
        }
        let mixed = {
            let mut e = self.enc.lock().unwrap();
            let sources = e.sources;
            let m = e.mixer.get_or_insert_with(|| Mixer::new(pts, sources[0], sources[1]));
            m.push(kind, pts, rate, frames);
            let mut out = vec![];
            while let Some(x) = m.pull_frames(false) {
                out.push(x);
            }
            out
        };
        for (t, frames) in mixed {
            self.encode_audio(t, &frames);
        }
    }

    fn encode_audio(&self, t: f64, frames: &[[f32; 2]]) {
        let cfg = self.apply_config();
        let mut packets = vec![];
        {
            let mut e = self.enc.lock().unwrap();
            // A short hole (sessions swapped): fill it with silence so the
            // audio timeline stays continuous.
            let mut t = t;
            let mut filled;
            let mut frames = frames;
            if let Some(end) = e.audio_end
                && t - end > 0.005
                && t - end < MAX_FILL
            {
                let n = ((t - end) * audio::RATE).round() as usize;
                filled = vec![[0.0f32; 2]; n];
                filled.extend_from_slice(frames);
                frames = &filled;
                t = end;
            }
            e.audio_end = Some(t + frames.len() as f64 / audio::RATE);
            if e.aac.is_none() {
                match AudioEncoder::new(cfg.audio_bitrate) {
                    Ok(a) => e.aac = Some(a),
                    Err(err) => eprintln!("rec: live audio encoder: {err:#}"),
                }
            }
            if let Some(a) = e.aac.as_mut() {
                packets.extend(a.push(t, frames));
                if !a.cookie.is_empty() {
                    let mut hub = self.hub.lock().unwrap();
                    if hub.aac_cookie.is_empty() {
                        hub.aac_cookie = a.cookie.clone();
                    }
                }
            }
        }
        let mut hub = self.hub.lock().unwrap();
        for p in packets {
            hub.dispatch(Packet::Audio(p));
        }
    }

    // --- Replay buffer -------------------------------------------------

    /// Keep the last `secs` seconds (None turns the buffer off).
    fn set_replay(&self, secs: Option<f64>) {
        {
            let mut hub = self.hub.lock().unwrap();
            match (secs, hub.replay.as_mut()) {
                (Some(s), Some(r)) => r.secs = s,
                (Some(s), None) => hub.replay = Some(replay::Replay::new(s)),
                (None, _) => hub.replay = None,
            }
        }
        self.update_active();
    }

    /// (seconds held, bytes held), if the replay buffer is on.
    fn replay_stats(&self) -> Option<(f64, usize)> {
        self.hub.lock().unwrap().replay.as_ref().map(|r| (r.held(), r.bytes()))
    }

    /// Save the buffer to `path` (an .mp4). It keeps running. Blocks: the
    /// frames still in the encoder belong in the clip.
    fn save_replay(&self, path: PathBuf) -> Result<PathBuf> {
        if let Some(v) = self.enc.lock().unwrap().video.as_ref() {
            v.flush();
        }
        let (v, a, cookie) = {
            let hub = self.hub.lock().unwrap();
            let r = hub.replay.as_ref().ok_or_else(|| anyhow::anyhow!("{}", crate::i18n::t("the replay buffer is off")))?;
            let (v, a) = r.snapshot();
            (v, a, hub.aac_cookie.clone())
        };
        if v.is_empty() {
            anyhow::bail!("{}", crate::i18n::t("the replay buffer is still empty"));
        }
        replay::write_mp4(&path, &v, &a, &cookie)
    }

}

type Frame = crate::util::SendBox<objc2_core_foundation::CFRetained<CVPixelBuffer>>;

enum Job {
    /// Nothing may need the encode any more.
    Rest,
    Begin(bool, bool),
    Video(Frame, f64, u32),
    Audio(AudioKind, f64, f64, Vec<[f32; 2]>),
}

/// Frames that may wait for an encode. ScreenCaptureKit has only a few
/// buffers to fill, so it can't be many.
const WAITING_MAX: usize = 4;

/// An encode on a thread of its own. VideoToolbox makes the caller wait when
/// the hardware falls behind, and the capture must never wait: it holds the
/// lock that the recording and the UI need too. A frame that comes while
/// `WAITING_MAX` are waiting is skipped, in the replay buffer only.
struct Worker {
    encode: Arc<Encode>,
    jobs: mpsc::Sender<Job>,
    waiting: Arc<AtomicUsize>,
    skipped: AtomicU64,
}

impl Worker {
    fn new() -> Worker {
        let (jobs, rx) = mpsc::channel();
        let (encode, waiting) = (Arc::new(Encode::default()), Arc::new(AtomicUsize::new(0)));
        let (e, w) = (encode.clone(), waiting.clone());
        // It ends when the sender goes with the worker.
        let run = move || {
            for job in rx {
                objc2::rc::autoreleasepool(|_| match job {
                    Job::Rest => e.rest(),
                    Job::Begin(system, mic) => e.begin_session(system, mic),
                    Job::Video(f, t, fps) => {
                        e.video(&f.0, t, fps);
                        w.fetch_sub(1, Ordering::SeqCst);
                    }
                    Job::Audio(kind, pts, rate, frames) => e.audio(kind, pts, rate, frames),
                });
            }
        };
        std::thread::Builder::new().name("rec.live".into()).spawn(run).expect("spawn a live encode");
        Worker { encode, jobs, waiting, skipped: AtomicU64::new(0) }
    }

    fn send(&self, j: Job) {
        let _ = self.jobs.send(j);
    }

    fn video(&self, frame: &CVPixelBuffer, t: f64, fps: u32) {
        if !self.encode.active() {
            return;
        }
        if self.waiting.load(Ordering::SeqCst) >= WAITING_MAX {
            self.skipped.fetch_add(1, Ordering::SeqCst);
            return;
        }
        self.waiting.fetch_add(1, Ordering::SeqCst);
        self.send(Job::Video(crate::util::SendBox(objc2_core_foundation::Type::retain(frame)), t, fps));
    }

    fn audio(&self, kind: AudioKind, pts: f64, rate: f64, frames: Vec<[f32; 2]>) {
        if self.encode.active() {
            self.send(Job::Audio(kind, pts, rate, frames));
        }
    }

}

/// The replay buffer and its encode, idle while the buffer is off.
pub struct Live {
    main: Worker,
}

impl Live {
    pub fn new() -> Arc<Live> {
        Arc::new(Live { main: Worker::new() })
    }

    /// The replay buffer is on.
    pub fn active(&self) -> bool {
        self.main.encode.active()
    }

    pub fn config(&self) -> LiveConfig {
        self.main.encode.config()
    }

    pub fn set_config(&self, c: LiveConfig) {
        self.main.encode.set_config(c);
    }

    pub fn begin_session(&self, system: bool, mic: bool) {
        self.main.send(Job::Begin(system, mic));
    }

    pub fn video(&self, frame: &CVPixelBuffer, t: f64, fps: u32) {
        self.main.video(frame, t, fps);
    }

    pub fn audio(&self, kind: AudioKind, pts: f64, rate: f64, frames: Vec<[f32; 2]>) {
        self.main.audio(kind, pts, rate, frames);
    }

    pub fn set_replay(&self, secs: Option<f64>) {
        self.main.encode.set_replay(secs);
        if secs.is_none() {
            self.main.send(Job::Rest);
        }
    }

    pub fn replay_stats(&self) -> Option<(f64, usize)> {
        self.main.encode.replay_stats()
    }

    /// Save the replay buffer to `path` (an .mp4) in the background.
    pub fn save_replay(&self, path: PathBuf) -> Result<std::thread::JoinHandle<Result<PathBuf>>> {
        if self.replay_stats().is_none() {
            anyhow::bail!("the replay buffer is off");
        }
        let e = self.main.encode.clone();
        Ok(std::thread::spawn(move || objc2::rc::autoreleasepool(|_| e.save_replay(path))))
    }

    /// Let `t` see every packet from now on.
    #[cfg(test)]
    fn tap(&self, t: impl FnMut(&Packet) + Send + 'static) {
        self.main.encode.hub.lock().unwrap().tap = Some(Box::new(t));
    }

    /// Wait until everything handed over is encoded.
    #[cfg(test)]
    fn settle(&self) {
        while self.main.waiting.load(Ordering::SeqCst) > 0 {
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
    }
}

/// The recommended video bitrate (kb/s) at an encode height and frame rate:
/// H.264 2160p60 45 Mb/s, 2160p30 35, 1440p 24/16, 1080p 12/10, 720p 7.5/5;
/// HEVC about a quarter less.
pub fn preset(height: usize, fps: u32, hevc: bool) -> u32 {
    // [H.264 60 fps, H.264 30 fps, HEVC 60 fps, HEVC 30 fps]
    let row = match height {
        h if h > 1440 => [45_000, 35_000, 35_000, 25_000],
        h if h > 1080 => [24_000, 16_000, 18_000, 12_000],
        h if h > 720 => [12_000, 10_000, 9_000, 7_500],
        _ => [7_500, 5_000, 5_500, 3_500],
    };
    row[usize::from(fps <= 30) + if hevc { 2 } else { 0 }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::*;

    /// Feed `secs` of 30 fps frames and audio through the hub. Every whole
    /// second the frame is white and the audio beeps, like the test pattern.
    fn feed(live: &Live, secs: f64, t0: f64) {
        feed_with(live, secs, t0, 30, 1600);
    }

    /// `chunk`: audio frames per call (audio arrives in pieces unrelated to
    /// video frames).
    fn feed_with(live: &Live, secs: f64, t0: f64, fps: usize, chunk: usize) {
        use objc2_core_video::*;
        let pool = make_pool(640, 360, PIX_BGRA);
        let n = (secs * fps as f64) as usize;
        let mut audio_done = 0usize;
        // The encoder starts in the background: let it come up first, as it
        // does while a real capture warms up.
        if live.main.encode.enc.lock().unwrap().video.is_none() {
            let mut buf = std::ptr::null_mut();
            unsafe { CVPixelBufferPool::create_pixel_buffer(None, &pool, std::ptr::NonNull::from(&mut buf)) };
            let pb: objc2_core_foundation::CFRetained<CVPixelBuffer> =
                unsafe { objc2_core_foundation::CFRetained::from_raw(std::ptr::NonNull::new(buf).unwrap()) };
            live.video(&pb, t0 - 1.0, fps as u32);
            for _ in 0..1000 {
                // The next frame puts it to use.
                if live.main.encode.made.lock().unwrap().is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            live.settle();
        }
        for i in 0..n {
            let t = t0 + i as f64 / fps as f64;
            let flash = i % fps == 0;
            let mut buf = std::ptr::null_mut();
            unsafe { CVPixelBufferPool::create_pixel_buffer(None, &pool, std::ptr::NonNull::from(&mut buf)) };
            let pb: objc2_core_foundation::CFRetained<CVPixelBuffer> =
                unsafe { objc2_core_foundation::CFRetained::from_raw(std::ptr::NonNull::new(buf).unwrap()) };
            unsafe {
                CVPixelBufferLockBaseAddress(&pb, CVPixelBufferLockFlags(0));
                let base = CVPixelBufferGetBaseAddress(&pb) as *mut u8;
                std::ptr::write_bytes(base, if flash { 255 } else { 20 }, CVPixelBufferGetBytesPerRow(&pb) * 360);
                CVPixelBufferUnlockBaseAddress(&pb, CVPixelBufferLockFlags(0));
            }
            live.video(&pb, t, fps as u32);
            // Much faster than real time: wait for the encoder.
            live.settle();
            // Audio up to this frame's time, in `chunk`-sized pieces; a
            // 10 ms beep starts on every whole second.
            let until = ((i + 1) as f64 / fps as f64 * 48000.0) as usize;
            while audio_done + chunk <= until {
                let frames: Vec<[f32; 2]> = (audio_done..audio_done + chunk)
                    .map(|k| {
                        let in_sec = k % 48000;
                        let v = if in_sec < 480 { 0.5 * (in_sec as f32 * 0.13).sin() } else { 0.0 };
                        [v, v]
                    })
                    .collect();
                live.audio(AudioKind::System, t0 + audio_done as f64 / 48000.0, 48000.0, frames);
                audio_done += chunk;
            }
            if i % fps == 0 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn presets() {
        assert_eq!(preset(2160, 60, false), 45_000);
        assert_eq!(preset(2160, 30, true), 25_000);
        assert_eq!(preset(1080, 60, false), 12_000);
        assert_eq!(preset(720, 30, false), 5_000);
    }

    /// An encoder that falls behind never makes the capture wait.
    #[test]
    fn a_slow_encode_skips_frames_instead_of_blocking() {
        use objc2_core_video::*;
        let live = Live::new();
        live.begin_session(true, false);
        live.set_replay(Some(15.0));
        // Holds up the encode's thread, as VideoToolbox does when busy.
        live.tap(|_| std::thread::sleep(std::time::Duration::from_millis(100)));
        let pool = make_pool(320, 180, PIX_BGRA);
        let mut buf = std::ptr::null_mut();
        unsafe { CVPixelBufferPool::create_pixel_buffer(None, &pool, std::ptr::NonNull::from(&mut buf)) };
        let pb: objc2_core_foundation::CFRetained<CVPixelBuffer> = unsafe { objc2_core_foundation::CFRetained::from_raw(std::ptr::NonNull::new(buf).unwrap()) };
        let began = std::time::Instant::now();
        for i in 0..60 {
            live.video(&pb, 9000.0 + i as f64 / 60.0, 60);
            live.audio(AudioKind::System, 9000.0 + i as f64 / 60.0, 48000.0, vec![[0.0; 2]; 800]);
        }
        assert!(began.elapsed().as_millis() < 100, "{:?}", began.elapsed());
        assert!(live.main.skipped.load(Ordering::SeqCst) >= 50);
    }

    /// Swapping capture sessions leaves a hole of a few hundred ms; the
    /// clip must stay continuous (repeated frame, silence).
    #[test]
    fn short_gaps_are_filled() {
        let live = Live::new();
        live.set_config(LiveConfig { width: 640, height: 360, bitrate: 1_000_000, keyframe_secs: 1.0, ..Default::default() });
        let got = Arc::new(Mutex::new(vec![]));
        let seen = got.clone();
        live.tap(move |p| {
            seen.lock().unwrap().push(match p {
                Packet::Video(v) => (true, v.pts),
                Packet::Audio(a) => (false, a.pts),
            })
        });
        live.set_replay(Some(15.0));
        live.begin_session(true, false);
        feed(&live, 2.0, 7000.0);
        live.begin_session(true, false);
        feed(&live, 2.0, 7002.25);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let got = got.lock().unwrap();
        let mut video: Vec<f64> = got.iter().filter(|p| p.0).map(|p| p.1).collect();
        video.sort_by(f64::total_cmp);
        let worst = video.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        assert!(video.len() > 110, "{} frames", video.len());
        // The new session's frames are on another phase of the frame grid:
        // at most one and a half frame intervals apart.
        assert!(worst <= 1.5 / 30.0 + 1e-6, "video gap {worst}");
        let audio: Vec<f64> = got.iter().filter(|p| !p.0).map(|p| p.1).collect();
        let worst = audio.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        assert!(worst < 1024.0 / 48000.0 + 0.001, "audio gap {worst}");
    }

    #[test]
    #[ignore]
    fn sync_probe_60fps_10ms_chunks() {
        let live = Live::new();
        live.set_config(LiveConfig { width: 640, height: 360, bitrate: 1_000_000, keyframe_secs: 1.0, ..Default::default() });
        live.begin_session(true, false);
        live.set_replay(Some(15.0));
        feed_with(&live, 12.0, 6000.0, 60, 480);
        let saved = live.save_replay(std::path::PathBuf::from("/tmp/rec_replay_60.mp4")).unwrap().join().unwrap().unwrap();
        println!("saved {}", saved.display());
    }

    #[test]
    fn replay_saves_a_playable_mp4() {
        let live = Live::new();
        live.set_config(LiveConfig { width: 640, height: 360, bitrate: 1_000_000, keyframe_secs: 1.0, ..Default::default() });
        live.begin_session(true, false);
        live.set_replay(Some(15.0));
        feed(&live, 20.0, 5000.0);
        let (held, bytes) = live.replay_stats().unwrap();
        assert!((15.0..17.0).contains(&held), "held {held}");
        assert!(bytes > 100_000);
        let dir = std::env::temp_dir().join(format!("rec-replay-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("replay.mp4");
        let saved = live.save_replay(path.clone()).unwrap().join().unwrap().unwrap();
        let out = std::process::Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_name,duration", "-of", "csv=p=0"])
            .arg(&saved)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        if std::env::var_os("REC_KEEP_REPLAY_TEST").is_some() {
            std::fs::copy(&saved, "/tmp/rec_replay_test.mp4").unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(text.contains("h264"), "{text}");
        assert!(text.contains("aac"), "{text}");
        let durs: Vec<f64> = text.lines().filter_map(|l| l.split(',').nth(1)?.parse().ok()).collect();
        assert!(durs.iter().all(|d| (14.5..17.5).contains(d)), "durations {durs:?}");
    }
}
