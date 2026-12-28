//! The app: a main window (live preview, sources, record/pause, timer,
//! level meters), a settings window and a menu bar item, in egui on wgpu
//! with a transparent titlebar and Inter (the paper-rs look). ⇧⌘R toggles
//! recording from anywhere; ⇧⌘S saves the replay buffer while it is on.
//!
//! The replay buffer (`crate::live`) is attached to every capture session,
//! so it keeps running across preview and recording sessions and while the
//! window is closed.

mod alerts;
mod arrival;
mod dock;
mod interview;
mod macos;
mod menubar;
mod preview;
mod shot;
mod theme;
mod ui;
mod updater;
mod widgets;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::Result;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

use crate::compose::Scene;
use crate::i18n::{t, tf};
use crate::screen::Pick;
use crate::record::{self, Session};
use crate::settings::Settings;
use crate::writer::Stats;

/// Things that happen to the app from menus, the hotkey, signals and
/// buttons; handled on the main thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    ToggleRecording,
    TogglePause,
    ShowWindow,
    ShowSettings,
    ShowInterview,
    ReadScreen,
    RevealLast,
    OpenFolder,
    SaveReplay,
    /// Put up a card, or take it down.
    Cover(Option<Cover>),
    /// Record this display or window, from now on if a recording runs.
    Source(Pick),
    CheckForUpdates,
    /// Install new versions without asking, or not.
    AutoUpdate(bool),
    /// Bring the previous version's data over now.
    BringOver,
    Quit,
}

/// Hotkey registration IDs.
const HOTKEY_RECORD: u32 = 1;
const HOTKEY_REPLAY: u32 = 2;
const HOTKEY_SCREEN: u32 = 3;

/// The cards that can cover the picture (see `card`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    /// "Starting soon", counting down to this host time in milliseconds
    /// (0 = no countdown).
    Soon(u64),
    /// "Be right back".
    Back,
}

static QUEUE: Mutex<Vec<Cmd>> = Mutex::new(Vec::new());
static PROXY: OnceLock<Mutex<EventLoopProxy<()>>> = OnceLock::new();
/// A capture device was plugged in or removed.
static DEVICES_CHANGED: AtomicBool = AtomicBool::new(false);

/// REC_GUI_BACKGROUND: open windows without taking focus from the app in
/// use (scripted runs and screenshots while someone works).
fn background() -> bool {
    scripted() || QUIET.load(Ordering::SeqCst)
}

/// Only REC_GUI_BACKGROUND. Then nothing may make macOS ask the person for a
/// permission: they didn't open this window, and every build is a new app to macOS.
pub fn scripted() -> bool {
    std::env::var_os("REC_GUI_BACKGROUND").is_some()
}

/// macOS's list of displays or windows. Asking for it without Screen Recording
/// `allowed` finds nothing, and makes macOS ask the person.
fn listed<T>(allowed: bool, list: impl FnOnce() -> Result<Vec<T>>) -> Vec<T> {
    if allowed { list().unwrap_or_default() } else { vec![] }
}

fn screen_allowed() -> bool {
    crate::tcc::screen_status() == crate::tcc::Status::Granted
}

/// May the lists be filled in when a window opens?
fn may_list(allowed: bool, scripted: bool) -> bool {
    allowed && !scripted
}

/// An update reopened the app while nobody was there: don't take the focus
/// until someone uses it.
static QUIET: AtomicBool = AtomicBool::new(false);

/// Wake the event loop (from any thread).
fn wake() {
    if let Some(p) = PROXY.get() {
        let _ = p.lock().unwrap().send_event(());
    }
}

pub fn push(c: Cmd) {
    QUEUE.lock().unwrap().push(c);
    wake();
}

/// SIGINT (`openwhy stop`) stops the recording; SIGTERM/SIGHUP quit after
/// saving it. SIGUSR1/2 (`openwhy pause`/`resume`) use record's flags.
static SIG_STOP: AtomicBool = AtomicBool::new(false);
static SIG_QUIT: AtomicBool = AtomicBool::new(false);
extern "C" fn on_sigint(_: libc::c_int) {
    SIG_STOP.store(true, Ordering::SeqCst);
}
extern "C" fn on_sigterm(_: libc::c_int) {
    SIG_QUIT.store(true, Ordering::SeqCst);
}

/// One OS window rendered with egui.
struct Win {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    egui: egui_winit::State,
    ctx: egui::Context,
    renderer: egui_wgpu::Renderer,
    repaint_at: Option<Instant>,
    /// Fully covered, minimized or the screen locked: nothing would be
    /// presented, so don't draw.
    occluded: bool,
}

struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// Level meter state for one source.
#[derive(Default, Clone, Copy)]
pub struct Meter {
    /// Displayed level in dBFS (decays smoothly).
    pub db: f32,
    pub peak_db: f32,
    pub peak_at: Option<Instant>,
}

impl Meter {
    fn feed(&mut self, linear: f32, dt: f32) {
        let db = if linear <= 1e-5 { -90.0 } else { 20.0 * linear.log10() };
        self.db = db.max(self.db - 24.0 * dt).max(-90.0);
        if db >= self.peak_db || self.peak_at.is_none_or(|t| t.elapsed() > Duration::from_millis(1500)) {
            self.peak_db = db;
            self.peak_at = Some(Instant::now());
        }
    }
}

#[derive(Clone)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// Everything the UI shows and edits.
pub struct State {
    pub settings: Settings,
    pub recording: Option<Session>,
    pub preview: Option<Session>,
    /// A running camera between sessions (preview -> recording -> preview),
    /// handed over so it never restarts dark (see `Session::take_camera`).
    spare_cam: Option<crate::camera::Camera>,
    /// Settings the running preview session was started with.
    preview_settings: Option<Settings>,
    pub finishing: bool,
    pub last_file: Option<PathBuf>,
    pub error: Option<String>,
    pub meters: [Meter; 2],
    pub displays: Vec<String>,
    pub windows: Vec<(u32, String)>,
    /// Other apps' titled windows and the apps with windows on screen, to
    /// pick from for "Hide from recording" (OpenWhy's own are never recorded).
    pub hideable_windows: Vec<(u32, String)>,
    pub hideable_apps: Vec<crate::settings::HiddenApp>,
    pub cameras: Vec<Device>,
    pub mics: Vec<Device>,
    pub hotkey_ok: bool,
    /// The preview frame as a native (IOSurface-backed) egui texture.
    pub preview_tex: Option<egui::TextureId>,
    /// Its size in pixels.
    pub preview_px: [u32; 2],
    pub preview_aspect: f32,
    /// Preview frames shown (for the self-test).
    frames_shown: u64,
    /// UI requests handled after the frame.
    pub cmds: Vec<Cmd>,
    pub refresh_devices: bool,
    /// Overlay last sent to the running session.
    pip_applied: Option<crate::compose::PipSpec>,
    /// Audio levels last sent to the running session.
    volumes_applied: Option<[crate::mixer::Volume; 2]>,
    /// Camera adjustments last sent to the running session.
    adjust_applied: Option<crate::look::Adjust>,
    /// Hidden apps and windows last sent to the running session.
    hide_applied: Option<crate::screen::Hide>,
    /// The running session's camera: (unique ID, name).
    pub camera_in_use: Option<(String, String)>,
    /// The system's default camera's name (for "Default camera").
    pub default_camera: Option<String>,
    /// The running camera's hardware controls over USB.
    pub uvc: crate::uvc::Hardware,
    /// Camera aspect ratio from the running session (for drag hit-testing).
    pub cam_aspect: f64,
    pub permissions_missing: bool,
    /// The replay buffer.
    pub live: Arc<crate::live::Live>,
    /// Replay buffer (seconds held, bytes) when on.
    pub replay_stats: Option<(f64, usize)>,
    /// ⇧⌘S is registered (it is only held while the replay buffer is on).
    pub replay_hotkey: Option<bool>,
    replay_saves: Vec<std::thread::JoinHandle<Result<PathBuf>>>,
    /// The card on screen, and what was last sent to the session.
    pub cover: Option<Cover>,
    card_applied: Option<Option<crate::card::Card>>,
    /// The muted mic has been hearing someone talk for this long.
    muted_talk: f32,
    /// The IDs of `displays`, and the one the settings' number stands for: a
    /// number means another display once one is unplugged.
    display_ids: Vec<u32>,
    display_picked: Option<(usize, u32)>,
    /// A short confirmation (replay saved) and when it was shown.
    pub notice: Option<(String, Instant)>,
    /// The mic the running session opened (None = system default), and the
    /// device fallback warning last shown, so it isn't repeated on restarts.
    mic_in_use: Option<Option<String>>,
    mic_warned: Option<String>,
    /// The device that mic is, while it is connected.
    mic_device: Option<String>,
    /// The recording's camera was unplugged.
    camera_away: bool,
    /// The display or window being recorded, and one the recording is moving
    /// to (see `sync_source`).
    recorded: Option<Pick>,
    /// The display in the settings, and which one it is, before that.
    display_before: (usize, Option<(usize, u32)>),
    switching: Option<(Pick, std::sync::mpsc::Receiver<Result<()>>)>,
    /// Why the screen capture is down, while it is (see `capture`).
    pub interrupted: Option<String>,
    /// Recording time left on the output disk at the current settings.
    pub disk_left: Option<f64>,
    pub update: updater::Status,
    pub interview: interview::State,
    /// The previous version's data.
    pub arrival: arrival::Arrival,
}

impl State {
    /// What closing the app now would cut off or lose.
    fn busy(&self) -> updater::Busy {
        if self.recording.is_some() || self.finishing || !self.replay_saves.is_empty() || record::running_elsewhere() {
            updater::Busy::Recording
        } else if self.interview.open() {
            updater::Busy::Interview
        } else if self.settings.replay_enabled {
            updater::Busy::Replay
        } else {
            updater::Busy::No
        }
    }

    /// "Starting soon", counting down from now.
    pub fn soon(&self) -> Cover {
        let min = self.settings.soon_minutes as f64;
        Cover::Soon(if min > 0.0 { ((crate::util::secs(crate::util::host_now()) + min * 60.0) * 1000.0) as u64 } else { 0 })
    }

    /// The card to show, with the words from the settings.
    pub fn card(&self) -> Option<crate::card::Card> {
        let s = &self.settings;
        Some(match self.cover? {
            Cover::Soon(until) => {
                crate::card::Card { title: s.soon_title.clone(), line: String::new(), until: (until > 0).then_some(until as f64 / 1000.0) }
            }
            Cover::Back => crate::card::Card { title: s.back_title.clone(), line: s.back_line.clone(), until: None },
        })
    }

    /// Send the card to the running session if it changed.
    fn apply_card(&mut self) {
        let card = self.card();
        let Some(sess) = self.recording.as_ref().or(self.preview.as_ref()) else {
            self.card_applied = None;
            return;
        };
        if self.card_applied.as_ref() != Some(&card) {
            sess.set_card(card.clone());
            self.card_applied = Some(card);
        }
    }

    /// The mic is on in the settings but muted while recording.
    pub fn muted_live(&self) -> bool {
        self.recording.is_some() && self.settings.mic_enabled && self.settings.mic_muted && self.cover.is_none()
    }

    /// The display or window picked in the settings; None while the display
    /// isn't connected.
    pub fn wanted(&self) -> Option<Pick> {
        match self.settings.window {
            Some(id) => Some(Pick::Window(id)),
            None => self.display_ids.get(self.settings.display.checked_sub(1)?).map(|id| Pick::Display(*id)),
        }
    }

    /// Pick it in the settings.
    fn want(&mut self, p: Pick) {
        match p {
            Pick::Window(id) => self.settings.window = Some(id),
            Pick::Display(id) => {
                self.settings.window = None;
                self.settings.display = self.display_ids.iter().position(|d| *d == id).map_or(0, |i| i + 1);
                self.display_picked = Some((self.settings.display, id));
            }
        }
    }

    /// The recording is moving to another display or window.
    pub fn is_switching(&self) -> bool {
        self.switching.is_some()
    }

    /// Whether another display or window can be picked now: not while a
    /// recording is being saved or is still moving to the last one picked.
    pub fn can_pick_source(&self) -> bool {
        !self.finishing && self.switching.is_none()
    }

    pub fn is_paused(&self) -> bool {
        self.recording.as_ref().is_some_and(|s| s.is_paused())
    }

    /// Recorded time (excluding pauses) of the running recording.
    pub fn clock(&self) -> String {
        self.recording.as_ref().map(|s| record::clock(s.recorded_secs())).unwrap_or_default()
    }

    /// Send the overlay settings to the running session if they changed:
    /// moving or restyling the camera is live in the preview and the file.
    pub fn apply_pip(&mut self) {
        let Some(sess) = self.recording.as_ref().or(self.preview.as_ref()) else {
            self.pip_applied = None;
            return;
        };
        if let Some(a) = sess.cam_aspect() {
            self.cam_aspect = a;
        }
        let spec = self.settings.pip_spec();
        if self.pip_applied.as_ref() != Some(&spec) {
            sess.set_pip(spec.clone());
            self.pip_applied = Some(spec);
        }
    }

    /// Send the fader levels to the running session if they changed: the
    /// preview's meters, the file and the live encode follow at once.
    pub fn apply_volumes(&mut self) {
        let Some(sess) = self.recording.as_ref().or(self.preview.as_ref()) else {
            self.volumes_applied = None;
            return;
        };
        let v = self.settings.volumes();
        if self.volumes_applied != Some(v) {
            sess.set_volumes(v);
            self.volumes_applied = Some(v);
        }
    }

    /// Send the hidden apps and windows to the running session if they
    /// changed: the preview and the file leave them out within
    /// a frame or two, without a restart.
    pub fn apply_hide(&mut self) {
        // The capture is busy while it moves; this follows when it is done.
        if self.switching.is_some() {
            return;
        }
        let Some(sess) = self.recording.as_ref().or(self.preview.as_ref()) else {
            self.hide_applied = None;
            return;
        };
        let h = self.settings.hide();
        if self.hide_applied.as_ref() != Some(&h) {
            sess.set_hide(&h);
            self.hide_applied = Some(h);
        }
    }

    /// Keep the running camera in step with its saved picture settings:
    /// the software adjustments go to the session (live in the preview,
    /// the file and the replay buffer), and its hardware controls are opened (and
    /// saved values set) for the UI.
    pub fn apply_camera(&mut self) {
        let sess = self.recording.as_ref().or(self.preview.as_ref());
        self.camera_in_use = sess.and_then(|s| s.camera()).map(|(id, name)| (id.to_string(), name.to_string()));
        let (Some(sess), Some((id, name))) = (sess, &self.camera_in_use) else {
            self.adjust_applied = None;
            self.uvc.detach();
            return;
        };
        let look = self.settings.look(name);
        if self.adjust_applied != Some(look.adjust) {
            sess.set_cam_adjust(&look.adjust);
            self.adjust_applied = Some(look.adjust);
        }
        self.uvc.attach(id, &look.hardware);
    }

    /// The camera whose picture settings the app shows: the running one,
    /// else the selected one.
    pub fn look_camera(&self) -> Option<String> {
        if let Some((_, name)) = &self.camera_in_use {
            return Some(name.clone());
        }
        match &self.settings.camera {
            Some(id) => self.cameras.iter().find(|d| &d.id == id).map(|d| d.name.clone()),
            None => self.default_camera.clone(),
        }
    }

    /// Whether the recording can switch to `scene` at once. A camera scene in
    /// a recording that began without a camera starts it first (`add_camera`).
    pub fn can_switch_live(&self, scene: Scene) -> bool {
        !scene.uses_cam() || self.recording.as_ref().is_some_and(|s| s.has_camera())
    }
}

/// The setting keeps pointing at the display that was picked when the numbers
/// change: at its new number, or at 0 while it isn't connected. The running
/// capture goes on, since it is the same display.
fn renumber_display(st: &mut State) {
    let old = st.settings.display;
    let Some(now) = new_number(&st.display_ids, old, st.display_picked) else { return };
    st.settings.display = now;
    st.display_picked = st.display_picked.map(|(_, id)| (now, id));
    if let Some(p) = st.preview_settings.as_mut().filter(|p| p.display == old) {
        p.display = now;
    }
}

/// The number of the picked display in a new list, or 0 if it isn't there.
/// None: nothing to go by (no list, or another number was picked since).
fn new_number(ids: &[u32], old: usize, picked: Option<(usize, u32)>) -> Option<usize> {
    let (_, id) = picked.filter(|(n, _)| *n == old && !ids.is_empty())?;
    Some(ids.iter().position(|d| *d == id).map_or(0, |i| i + 1))
}

/// The number of the display that the app up to 0.1.3 called `old`, its place in
/// macOS's list. An update must not switch anyone to another screen. `listed`
/// has those places in today's order. The number stays if it isn't connected.
fn number_from_listed(listed: &[usize], old: usize) -> usize {
    listed.iter().position(|l| *l == old).map_or(old, |i| i + 1)
}

/// The number (from 1) of the display to capture now: `wanted` as the person
/// picked it from `listed`, found again among the ones `connected` now (both
/// are IDs). `picked` is what an earlier capture settled on. None: it isn't
/// connected.
fn find_display(connected: &[u32], listed: &[u32], wanted: usize, picked: Option<(usize, u32)>) -> Option<(usize, u32)> {
    let id = match picked {
        Some((n, id)) if n == wanted => id,
        _ => *listed.get(wanted.checked_sub(1)?)?,
    };
    connected.iter().position(|c| *c == id).map(|i| (i + 1, id))
}

/// Follow someone talking into a muted mic: the seconds so far (negative
/// once told) with `dt` more at `db`, and whether to tell them now. Speech is
/// about -30 dB; a cough or a door doesn't last long enough.
fn muted_talk(so_far: f32, db: f32, dt: f32) -> (f32, bool) {
    if so_far < 0.0 {
        return (so_far, false);
    }
    let t = if db > -38.0 { so_far + dt } else { (so_far - dt * 0.5).max(0.0) };
    if t > 2.5 { (-1.0, true) } else { (t, false) }
}

/// `text` with its first letter in upper case.
fn capitalized(text: &str) -> String {
    let mut c = text.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// A finalized recording: (file, outcome).
type Finished = (PathBuf, Result<Stats, String>);

/// OpenWhy's windows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    Main,
    Settings,
    Interview,
}

struct App {
    gpu: Option<Gpu>,
    main: Option<Win>,
    settings_win: Option<Win>,
    interview_win: Option<Win>,
    interview_above: bool,
    /// ⌃⌥S is OpenWhy's: only while the screen may be read.
    interview_key: bool,
    main_visible: bool,
    /// Everything is saved and closed: nothing may start again while macOS
    /// gets around to ending the event loop.
    quitting: bool,
    /// Quitting as soon as everything is saved; the windows keep working
    /// until then, or macOS would call the app unresponsive.
    leaving: bool,
    /// The preview's capture, closing for that.
    closing: Option<std::thread::JoinHandle<()>>,
    tile: dock::Tile,
    /// What the Dock icon's menu was last told.
    sources: dock::Sources,
    /// The language the menus are in.
    language: crate::i18n::Language,
    st: State,
    menubar: Option<menubar::MenuBar>,
    _main_menu: Option<objc2::rc::Retained<menubar::Target>>,
    scaler: preview::Scaler,
    /// Textures of the last preview frames (egui may still draw them).
    preview_textures: std::collections::VecDeque<wgpu::Texture>,
    last_tick: Instant,
    last_meter: Instant,
    start_recording: bool,
    launched: Instant,
    menu_shown: bool,
    selftest: Option<SelfTest>,
    finished: Arc<Mutex<Option<Finished>>>,
    /// The recording being saved has let go of the screen and the camera.
    released: Arc<AtomicBool>,
    /// A capture that couldn't start is tried again from here on, after a
    /// wait that grows.
    retry_at: Instant,
    retry_wait: Duration,
    /// The error on screen is a capture that couldn't start.
    start_failed: bool,
    /// Screen sharing was stopped from macOS's menu: nothing captures again
    /// until the person dismisses the message or starts something.
    halted: bool,
    /// The error on show because a capture could not start or go on, and the
    /// settings it had.
    failed_with: Option<(String, Settings)>,
    /// Keeps the display awake while recording.
    awake: Option<crate::awake::DisplayAwake>,
    outages: alerts::Outages,
    disk_at: Option<Instant>,
    update_at: Instant,
    /// How the app showed before an update reopened it.
    reopened: Option<updater::Reopen>,
    shot: Option<shot::Shot>,
    /// A camera starting for the recording that is running.
    late_camera: Option<std::sync::mpsc::Receiver<Result<record::LateCamera>>>,
}

/// Longest wait between attempts to start a capture that failed.
const RETRY_MAX: Duration = Duration::from_secs(15);

/// The screen capture may be down this long before OpenWhy says so.
const OUTAGE_GRACE: Duration = Duration::from_secs(5);

/// Fill the display picker, and keep the setting on the display it was on.
fn list_displays(st: &mut State, displays: &[crate::screen::DisplayInfo]) {
    st.displays = displays.iter().enumerate().map(|(i, d)| tf("Display {} — {}×{}", &[&(i + 1), &d.pixels.0, &d.pixels.1])).collect();
    st.display_ids = displays.iter().map(|d| d.id).collect();
    if !st.settings.main_display_first && !displays.is_empty() {
        let listed: Vec<usize> = displays.iter().map(|d| d.listed).collect();
        st.settings.display = number_from_listed(&listed, st.settings.display);
        st.settings.main_display_first = true;
        let _ = st.settings.save();
    }
    renumber_display(st);
}

fn load_devices(st: &mut State) {
    let may = may_list(screen_allowed(), scripted());
    list_displays(st, &listed(may, crate::screen::displays));
    let windows = listed(may, crate::screen::windows);
    let label = |w: &crate::screen::WindowInfo| crate::screen::window_label(&w.app, &w.title);
    let me = std::process::id() as i32;
    let others = || windows.iter().filter(|w| w.pid != me);
    st.windows = others().filter(|w| !w.title.is_empty()).map(|w| (w.id, label(w))).collect();
    st.hideable_windows = st.windows.clone();
    st.hideable_apps.clear();
    for w in others().filter(|w| !w.app.is_empty()) {
        let app = crate::settings::HiddenApp { bundle_id: w.bundle_id.clone(), name: w.app.clone() };
        if !st.hideable_apps.contains(&app) {
            st.hideable_apps.push(app);
        }
    }
    st.hideable_apps.sort_by_key(|a| a.name.to_lowercase());
    st.cameras = crate::camera::cameras().into_iter().map(|d| Device { id: d.id, name: d.name }).collect();
    st.default_camera = crate::camera::Camera::find(None).ok().map(|d| d.name);
    st.mics = crate::camera::microphones().into_iter().map(|d| Device { id: d.id, name: d.name }).collect();
}

/// Whether the `error` on show is the one of a capture that `failed` with
/// other settings than `now`.
fn outdated(failed: Option<&(String, Settings)>, error: Option<&str>, now: &Settings) -> bool {
    failed.is_some_and(|(msg, with)| error == Some(msg) && *with != now.capture_key())
}

/// The banner for a preview that didn't start, and whether it failed for
/// missing privacy grants, which shows the Request Permissions button. The
/// CLI's wording names a `rec` command, and installing the app doesn't put one
/// on the PATH.
fn start_error(what: &str, e: &anyhow::Error) -> (String, bool) {
    match e.downcast_ref::<record::MissingPermissions>() {
        Some(m) => (
            tf(
                "{}: OpenWhy needs permission for {}. Click Request Permissions, then allow OpenWhy when macOS asks or in System Settings > Privacy & Security.",
                &[&t(what), &m.0.iter().map(|p| t(p)).collect::<Vec<_>>().join(t(", "))],
            ),
            true,
        ),
        None => (tf("{}: {}", &[&t(what), &format!("{e:#}")]), false),
    }
}

impl App {
    fn new(_: crate::moving::Ready, arrival: arrival::Arrival, start_recording: bool) -> App {
        let mut st = State {
            settings: {
                let s = Settings::load();
                crate::i18n::set(s.language);
                s
            },
            recording: None,
            preview: None,
            spare_cam: None,
            preview_settings: None,
            finishing: false,
            last_file: None,
            error: None,
            meters: Default::default(),
            displays: vec![],
            windows: vec![],
            hideable_windows: vec![],
            hideable_apps: vec![],
            cameras: vec![],
            mics: vec![],
            hotkey_ok: true,
            preview_tex: None,
            preview_px: [0, 0],
            preview_aspect: 16.0 / 9.0,
            frames_shown: 0,
            cmds: vec![],
            refresh_devices: false,
            permissions_missing: false,
            pip_applied: None,
            volumes_applied: None,
            adjust_applied: None,
            hide_applied: None,
            camera_in_use: None,
            default_camera: None,
            uvc: crate::uvc::Hardware::new(wake),
            cam_aspect: 16.0 / 9.0,
            live: crate::live::Live::new(),
            replay_stats: None,
            replay_hotkey: None,
            replay_saves: vec![],
            cover: None,
            card_applied: None,
            muted_talk: 0.0,
            display_ids: vec![],
            display_picked: None,
            notice: None,
            mic_in_use: None,
            mic_warned: None,
            mic_device: None,
            camera_away: false,
            recorded: None,
            display_before: (0, None),
            switching: None,
            interrupted: None,
            disk_left: None,
            update: Default::default(),
            interview: interview::State::new(),
            arrival,
        };
        std::thread::spawn(|| crate::interview::voice::tidy(&std::env::temp_dir()));
        // Interviews that the service doesn't know are over.
        if let Some(b) = crate::interview::service::Backend::real().filter(|_| !scripted()) {
            std::thread::spawn(move || objc2::rc::autoreleasepool(|_| b.catch_up()));
        }
        st.live.set_config(st.settings.live_config());
        load_devices(&mut st);
        let changed = || {
            DEVICES_CHANGED.store(true, Ordering::SeqCst);
            wake();
        };
        crate::camera::on_device_change(changed);
        macos::on_screens_change(changed);
        App {
            gpu: None,
            main: None,
            settings_win: None,
            interview_win: None,
            interview_above: false,
            interview_key: false,
            main_visible: true,
            quitting: false,
            leaving: false,
            closing: None,
            tile: Default::default(),
            sources: Default::default(),
            language: st.settings.language,
            st,
            menubar: None,
            _main_menu: None,
            scaler: preview::Scaler::new(),
            preview_textures: Default::default(),
            last_tick: Instant::now(),
            last_meter: Instant::now(),
            start_recording,
            launched: Instant::now(),
            menu_shown: false,
            selftest: std::env::var_os("REC_GUI_SELFTEST").map(|_| SelfTest::default()),
            finished: Arc::new(Mutex::new(None)),
            released: Arc::new(AtomicBool::new(true)),
            retry_at: Instant::now(),
            retry_wait: Duration::ZERO,
            start_failed: false,
            halted: false,
            failed_with: None,
            awake: None,
            outages: Default::default(),
            disk_at: None,
            update_at: Instant::now(),
            reopened: None,
            shot: shot::Shot::from_env(),
            late_camera: None,
        }
    }

    fn open_window(&mut self, el: &ActiveEventLoop, title: &str, size: (f64, f64), min: (f64, f64)) -> Win {
        open_window(&mut self.gpu, el, title, size, min)
    }

    fn show_main(&mut self, el: &ActiveEventLoop) {
        if self.main.is_none() {
            // REC_MAIN_SIZE=WxH or full: open at this size or fullscreen (layout checks).
            let size = std::env::var("REC_MAIN_SIZE")
                .ok()
                .and_then(|v| v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))))
                .unwrap_or((1040.0, 660.0));
            let w = self.open_window(el, "OpenWhy", size, (860.0, 560.0));
            if std::env::var("REC_MAIN_SIZE").as_deref() == Ok("full") {
                w.window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
            }
            self.main = Some(w);
        }
        if let Some(w) = &self.main {
            w.window.set_visible(true);
            if !background() {
                w.window.focus_window();
            }
            w.window.request_redraw();
        }
        self.main_visible = true;
        preview::set_wanted(true);
        if !background() {
            macos::activate();
        }
        self.sync_preview();
    }

    fn hide_main(&mut self) {
        if let Some(w) = &self.main {
            w.window.set_visible(false);
        }
        self.main_visible = false;
        preview::set_wanted(false);
        self.sync_preview();
    }

    fn show_settings(&mut self, el: &ActiveEventLoop) {
        if self.settings_win.is_none() {
            self.st.arrival.look();
            let w = self.open_window(el, t("OpenWhy Settings"), (520.0, 820.0), (460.0, 480.0));
            self.settings_win = Some(w);
        }
        if let Some(w) = &self.settings_win {
            if !background() {
                w.window.focus_window();
            }
            w.window.request_redraw();
        }
        if !background() {
            macos::activate();
        }
    }

    fn show_interview(&mut self, el: &ActiveEventLoop) {
        if self.interview_win.is_none() {
            self.st.interview.refresh();
            // REC_INTERVIEW_SIZE=WxH: open at this size (layout checks).
            let size = std::env::var("REC_INTERVIEW_SIZE")
                .ok()
                .and_then(|v| v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))))
                .unwrap_or((460.0, 680.0));
            self.interview_win = Some(self.open_window(el, t("OpenWhy Interview"), size, (360.0, 420.0)));
        }
        if let Some(w) = &self.interview_win {
            if !background() {
                w.window.focus_window();
            }
            w.window.request_redraw();
        }
        if !background() {
            macos::activate();
        }
    }

    /// The interview window stays above the call while it runs.
    fn sync_interview(&mut self) {
        use winit::window::WindowLevel;
        let key = self.st.interview.may_look();
        if key != self.interview_key {
            use crate::hotkey::{CONTROL, KEY_S, OPTION};
            self.interview_key = key;
            if !key {
                crate::hotkey::unregister(HOTKEY_SCREEN);
            } else if let Err(code) = crate::hotkey::register(HOTKEY_SCREEN, KEY_S, CONTROL | OPTION, || push(Cmd::ReadScreen)) {
                eprintln!("rec: could not register ⌃⌥S (error {code}); use the Read Screen button");
            }
        }
        let on = self.st.interview.running();
        if let Some(w) = &self.interview_win
            && on != self.interview_above
        {
            self.interview_above = on;
            w.window.set_window_level(if on { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
        }
    }

    /// The window with this ID.
    fn win(&mut self, id: WindowId) -> Option<(Which, &mut Win)> {
        [(Which::Main, &mut self.main), (Which::Settings, &mut self.settings_win), (Which::Interview, &mut self.interview_win)]
            .into_iter()
            .find_map(|(which, w)| w.as_mut().filter(|w| w.window.id() == id).map(|w| (which, w)))
    }

    fn options(&mut self, output: Option<&std::path::Path>) -> Result<(record::Options, Option<crate::screen::Target>)> {
        // The preview gets here as soon as the window opens, too.
        let displays = listed(screen_allowed(), crate::screen::displays);
        // Nothing could be listed before Screen Recording was allowed: now the
        // windows and the apps to hide can be, too.
        if self.st.display_ids.is_empty() && !displays.is_empty() {
            list_displays(&mut self.st, &displays);
            self.st.refresh_devices |= !scripted();
        }
        // A display that was unplugged falls back to the main one.
        let mut settings = self.st.settings.clone();
        let mut warning = None;
        let connected: Vec<u32> = displays.iter().map(|d| d.id).collect();
        if !connected.is_empty() && settings.window.is_none() {
            match find_display(&connected, &self.st.display_ids, settings.display, self.st.display_picked) {
                Some((now, id)) => {
                    self.st.display_picked = Some((settings.display, id));
                    settings.display = now;
                }
                None => {
                    warning = Some(t("The display you picked isn't connected; using display 1").to_string());
                    settings.display = 1;
                    eprintln!("rec: warning: {}", warning.as_deref().unwrap_or_default());
                }
            }
        }
        let mut args = settings.record_args(output);
        // The camera's saved adjustments, from its first frame (they follow
        // live changes through `apply_camera` after that).
        if settings.scene.uses_cam()
            && let Ok(cam) = crate::camera::Camera::find(settings.camera.as_deref())
        {
            let adjust = settings.look(&cam.name).adjust.to_arg();
            if !adjust.is_empty() {
                args.extend(["--cam-adjust".into(), adjust]);
            }
        }
        // REC_TEST_PATTERN: the CLI's synthetic source, for self-tests that
        // need no privacy grants.
        if std::env::var_os("REC_TEST_PATTERN").is_some() {
            args.push("--test-pattern".into());
        }
        // REC_TEST_CAMERA: the CLI's generated camera, in camera scenes.
        if std::env::var_os("REC_TEST_CAMERA").is_some() && settings.scene.uses_cam() {
            args.push("--test-camera".into());
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let (mut o, t) = crate::prepare(crate::parse_record_args(&refs)?)?;
        o.live = Some(self.st.live.clone());
        // Covered from the first frame, not after a glimpse of the screen.
        o.card = self.st.card();
        settings.complete(&mut o);
        // Fallbacks never block: say so once.
        let warning = [warning, o.mic_warning.clone()].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let warning = Some(warning).filter(|w| !w.is_empty());
        if warning != self.st.mic_warned {
            if let Some(w) = &warning {
                self.st.notice = Some((w.clone(), Instant::now()));
            }
            self.st.mic_warned = warning;
        }
        self.st.mic_in_use = o.mic.clone();
        self.st.mic_device = o.mic.clone().and_then(|m| m.or_else(crate::camera::default_mic));
        self.st.camera_away = false;
        Ok((o, t))
    }

    /// After a device was plugged in or removed: refresh the lists, and
    /// restart the preview if the saved mic now resolves differently.
    fn devices_changed(&mut self) {
        load_devices(&mut self.st);
        // A camera plugged in again is a new USB device: reopen its controls.
        self.st.uvc.detach();
        self.follow_devices();
    }

    /// Keep the running session's mic and camera going when one is unplugged
    /// or comes back: another mic takes over, and the camera reopens. It
    /// says so in a notification while recording.
    fn follow_devices(&mut self) {
        let busy = self.st.recording.is_some();
        let tell = |title: &str, text: &str| {
            if busy {
                alerts::send(title, text);
            }
        };
        let Some(sess) = self.st.recording.as_mut().or(self.st.preview.as_mut()) else { return };
        let s = &self.st.settings;
        if let Some(chosen) = self.st.mic_in_use.clone() {
            let there = |id: &str| self.st.mics.iter().any(|m| m.id == id);
            let lost = self.st.mic_device.as_deref().is_none_or(|id| !there(id));
            // The mic picked in the settings, back again or on another port.
            let picked = s.mic.as_deref().or(chosen.as_deref()).and_then(|sel| crate::camera::pick_mic(sel, s.mic_name.as_deref()).id);
            let want = picked.or_else(|| if lost { crate::camera::default_mic() } else { self.st.mic_device.clone() });
            if want.is_some() && want != self.st.mic_device {
                let name = self.st.mics.iter().find(|m| Some(&m.id) == want.as_ref()).map_or(t("another microphone").into(), |m| m.name.clone());
                match sess.set_mic(want.as_deref()) {
                    Ok(()) => {
                        self.st.mic_device = want;
                        self.st.notice = Some((tf("Using {} now", &[&name]), Instant::now()));
                        if lost {
                            tell(t("Your microphone was disconnected"), &tf("OpenWhy is using {} instead.", &[&name]));
                        }
                    }
                    Err(e) => eprintln!("rec: {e:#}"),
                }
            } else if want.is_none() && lost && self.st.mic_device.take().is_some() {
                tell(t("Your microphone was disconnected"), t("There is no other one, so the mic is silent until you connect it."));
            }
        }
        if let Some((id, name)) = sess.camera().map(|(i, n)| (i.to_string(), n.to_string())) {
            let there = self.st.cameras.iter().any(|c| c.id == id);
            if !there && !self.st.camera_away {
                self.st.camera_away = true;
                tell(&tf("{} was disconnected", &[&name]), t("The camera picture is frozen until you connect it again."));
            } else if there && self.st.camera_away {
                match sess.reopen_camera() {
                    Ok(()) => {
                        self.st.camera_away = false;
                        self.st.notice = Some((tf("{} is back", &[&name]), Instant::now()));
                    }
                    Err(e) => eprintln!("rec: reopening {name}: {e:#}"),
                }
            }
        }
    }

    /// The disk's room, the display's sleep, and alerts about a capture that
    /// went down or came back.
    fn watch(&mut self) {
        let now = Instant::now();
        let busy = self.st.recording.is_some();
        if busy != self.awake.is_some() {
            self.awake = busy.then(|| crate::awake::DisplayAwake::new("recording"));
        }
        let sess = self.st.recording.as_ref().or(self.st.preview.as_ref());
        self.st.interrupted = sess.and_then(|s| s.interruption()).map(|(why, _)| why);
        if let Some(left) = self.st.recording.as_ref().and_then(|s| s.take_low_disk()) {
            alerts::send(t("Your disk is filling up"), &tf("There is room for about {} more of recording.", &[&crate::disk::duration(left)]));
        }
        if let Some(s) = &self.st.recording {
            self.st.disk_left = s.disk_left();
        } else if self.disk_at.is_none_or(|t| now.duration_since(t) > Duration::from_secs(5)) {
            self.disk_at = Some(now);
            let s = &self.st.settings;
            let free = crate::disk::free(&s.output_dir);
            self.st.disk_left = free.map(|f| crate::disk::secs_left(f, s.bytes_per_sec(self.st.preview_aspect as f64)));
        }
        if busy {
            let what = "screen";
            match self.outages.update(what, self.st.interrupted.is_none(), OUTAGE_GRACE, now) {
                Some(alerts::News::Down) => {
                    alerts::send(t("macOS stopped the screen capture"), t("OpenWhy keeps trying to start it again. The recording shows the last picture until then."));
                }
                Some(alerts::News::Back) => alerts::send(t("The screen capture is back"), t("The recording carried on.")),
                None => {}
            }
        }
        self.outages.retain(|_| busy);
    }

    /// Start the camera for a recording that began without one, once the
    /// person picks a camera scene.
    fn sync_late_camera(&mut self) {
        let scene = self.st.settings.scene;
        let Some(sess) = self.st.recording.as_mut() else {
            self.late_camera = None;
            return;
        };
        match self.late_camera.as_ref().map(|rx| rx.try_recv()) {
            None if scene.uses_cam() && !sess.has_camera() => {
                let s = &self.st.settings;
                let test = std::env::var_os("REC_TEST_CAMERA").is_some();
                let start = sess.camera_starter(s.camera.clone(), s.camera_resolution, test);
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(objc2::rc::autoreleasepool(|_| start()));
                    wake();
                });
                self.late_camera = Some(rx);
                self.st.notice = Some((t("Starting the camera…").into(), Instant::now()));
            }
            Some(Ok(Ok(cam))) => {
                self.late_camera = None;
                sess.attach_camera(cam, scene, self.st.settings.pip_spec(), &Default::default());
                // The overlay and the camera's saved look follow next.
                self.st.pip_applied = None;
                self.st.adjust_applied = None;
            }
            Some(Ok(Err(e))) => {
                self.late_camera = None;
                self.st.settings.scene = Scene::Screen;
                self.st.error = Some(tf("Could not start the camera: {}", &[&format!("{e:#}")]));
            }
            _ => {}
        }
    }

    /// Move the recording to the display or window picked in the settings, in
    /// the same file. If it can't, it stays where it was and so do they.
    fn sync_source(&mut self) {
        let st = &mut self.st;
        let Some(sess) = st.recording.as_ref() else {
            (st.recorded, st.switching) = (None, None);
            return;
        };
        if let Some((to, rx)) = &st.switching {
            let to = *to;
            let r = match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => Err(anyhow::anyhow!("internal: the switch crashed")),
                Ok(r) => r,
            };
            st.switching = None;
            match r {
                Ok(()) => {
                    st.recorded = Some(to);
                    if let Pick::Display(id) = to {
                        st.display_picked = Some((st.settings.display, id));
                    }
                }
                Err(e) => {
                    if let Some(p) = st.recorded {
                        (st.settings.display, st.display_picked) = st.display_before;
                        st.want(p);
                    }
                    let text = tf("Could not switch, still recording the same source: {}", &[&format!("{e:#}")]);
                    eprintln!("rec: {text}");
                    // The window may be closed: the Dock's menu works then too.
                    alerts::send(t("The recording carried on."), &text);
                    st.notice = Some((text, Instant::now()));
                }
            }
            let _ = st.settings.save();
            return;
        }
        let Some(to) = st.wanted().filter(|to| st.recorded != Some(*to)) else {
            st.display_before = (st.settings.display, st.display_picked);
            return;
        };
        let Some(switch) = sess.switcher(to) else {
            st.recorded = Some(to);
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(objc2::rc::autoreleasepool(|_| switch()));
            wake();
        });
        st.switching = Some((to, rx));
    }

    /// The Dock icon follows the recording, and its menu the displays.
    fn sync_dock(&mut self) {
        let icon = match &self.st.recording {
            Some(_) if self.st.is_paused() => dock::Icon::Paused,
            Some(_) => dock::Icon::Recording,
            None => dock::Icon::Idle,
        };
        self.tile.show(icon, &self.st.clock());
        let s = &self.st.settings;
        let hidden = crate::settings::Settings { hidden_apps: s.hidden_apps.clone(), hidden_windows: s.hidden_windows.clone(), ..Default::default() };
        let sources =
            dock::Sources { displays: self.st.display_ids.iter().copied().zip(self.st.displays.iter().cloned()).collect(), current: self.st.wanted(), hidden };
        if sources != self.sources {
            dock::set_sources(sources.clone());
            self.sources = sources;
        }
    }

    /// Picked in the Dock icon's menu.
    fn pick_source(&mut self, p: Pick) {
        if !self.st.can_pick_source() {
            return;
        }
        if let Pick::Window(id) = p
            && !self.st.windows.iter().any(|w| w.0 == id)
            && let Some(w) = crate::screen::list_windows().into_iter().find(|w| w.id == id)
        {
            // Opened since the pickers were filled.
            self.st.windows.push((id, w.label()));
        }
        self.st.want(p);
        let _ = self.st.settings.save();
    }

    /// Follow a language picked in the settings: the windows draw in it by
    /// themselves; menus, titles and the list of displays are set here.
    fn sync_language(&mut self) {
        let l = self.st.settings.language;
        if l == self.language {
            return;
        }
        self.language = l;
        crate::i18n::set(l);
        if let Some(mb) = &mut self.menubar {
            mb.retitle();
        }
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            self._main_menu = Some(menubar::install_main_menu(mtm));
        }
        if let Some(w) = &self.settings_win {
            w.window.set_title(t("OpenWhy Settings"));
        }
        if let Some(w) = &self.interview_win {
            w.window.set_title(t("OpenWhy Interview"));
        }
        // The preview tries again and words its error anew.
        if self.start_failed {
            self.clear_error();
        }
        self.st.notice = None;
        self.st.refresh_devices = true;
        for w in [&self.main, &self.settings_win, &self.interview_win].into_iter().flatten() {
            w.window.request_redraw();
        }
    }

    /// Install an update that is ready, if nothing would be lost, and show
    /// how things stand.
    fn sync_update(&mut self) {
        // For its first seconds only: after that it was the person.
        if let Some(r) = self.reopened
            && let Some(mtm) = objc2::MainThreadMarker::new()
            && (r.give_back(mtm) || self.launched.elapsed() > Duration::from_secs(3))
        {
            self.reopened = None;
        }
        if self.update_at.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.update_at = Instant::now();
        if !self.leaving {
            updater::tick(self.st.busy(), self.main_visible);
        }
        let now = updater::status();
        if now != self.st.update {
            self.st.update = now;
            for w in [&self.main, &self.settings_win, &self.interview_win].into_iter().flatten() {
                w.window.request_redraw();
            }
        }
    }

    /// Say it once when someone talks into a muted mic while recording.
    fn warn_muted(&mut self, dt: f32) {
        if !self.st.muted_live() {
            self.st.muted_talk = 0.0;
            return;
        }
        // The meter shows a muted mic's level.
        let (talk, tell) = muted_talk(self.st.muted_talk, self.st.meters[1].db, dt);
        self.st.muted_talk = talk;
        if tell {
            alerts::send(t("You're muted"), t("OpenWhy hears you talking, but your mic is muted in the recording."));
        }
    }

    fn cover(&mut self, c: Option<Cover>) {
        self.st.cover = c;
        self.st.apply_card();
    }

    /// Whether the replay buffer needs a capture session.
    fn live_wanted(&self) -> bool {
        self.st.settings.replay_enabled
    }

    /// Apply the replay buffer's settings, and hold ⇧⌘S while the
    /// replay buffer is on (it is "Save As" in most apps otherwise).
    fn sync_live(&mut self) {
        let cfg = self.st.settings.live_config();
        if self.st.live.config() != cfg {
            self.st.live.set_config(cfg);
        }
        let want = self.st.settings.replay_enabled.then(|| self.st.settings.replay_secs.clamp(15, 300) as f64);
        let have = self.st.live.replay_stats().is_some();
        if want.is_some() || have {
            self.st.live.set_replay(want);
        }
        self.st.replay_stats = self.st.live.replay_stats();
        match (want.is_some(), self.st.replay_hotkey.is_some()) {
            (true, false) => {
                let ok = crate::hotkey::register(HOTKEY_REPLAY, crate::hotkey::KEY_S, crate::hotkey::CMD | crate::hotkey::SHIFT, || {
                    push(Cmd::SaveReplay)
                });
                if let Err(code) = ok {
                    eprintln!("rec: could not register ⇧⌘S (error {code}); use the Save Replay button");
                }
                self.st.replay_hotkey = Some(ok.is_ok());
            }
            (false, true) => {
                crate::hotkey::unregister(HOTKEY_REPLAY);
                self.st.replay_hotkey = None;
            }
            _ => {}
        }
    }

    fn save_replay(&mut self) {
        if self.st.replay_stats.is_none() {
            return;
        }
        let path = self.st.settings.output_dir.join(crate::settings::timestamped("replay", "mp4"));
        let r = std::fs::create_dir_all(&self.st.settings.output_dir)
            .map_err(anyhow::Error::from)
            .and_then(|_| self.st.live.save_replay(path));
        match r {
            Ok(h) => self.st.replay_saves.push(h),
            Err(e) => self.st.error = Some(tf("Replay: {}", &[&format!("{e:#}")])),
        }
    }

    /// Show why a capture could not start or go on, until the settings it had
    /// change. Not if the person stopped it: only they start it again.
    fn capture_failed(&mut self, msg: String) {
        self.failed_with = (!self.halted).then(|| (msg.clone(), self.st.settings.capture_key()));
        self.st.error = Some(msg);
    }

    /// The person acted on the error, or started something new.
    fn clear_error(&mut self) {
        self.st.error = None;
        self.halted = false;
        self.start_failed = false;
        self.failed_with = None;
        self.retry_at = Instant::now();
        self.retry_wait = Duration::ZERO;
    }

    /// Run a preview session while the window is visible and nothing is
    /// recording; restart it when the settings change.
    fn sync_preview(&mut self) {
        // The replay buffer keeps a session running while the window is
        // closed.
        // A long recording takes a while to save: only wait for its capture.
        let saving = self.st.finishing && !self.released.load(Ordering::SeqCst);
        let want = !self.leaving && (self.main_visible || self.live_wanted()) && self.st.recording.is_none() && !saving;
        // Overlay changes are applied live (`apply_pip`), not by restarting.
        let stale = self.st.preview_settings.as_ref().map(Settings::capture_key) != Some(self.st.settings.capture_key());
        if self.st.preview.is_some() && (!want || stale) {
            if let Some(mut s) = self.st.preview.take() {
                if want {
                    self.st.spare_cam = s.take_camera();
                }
                let _ = s.finish();
            }
            self.st.preview_settings = None;
        }
        if outdated(self.failed_with.as_ref(), self.st.error.as_deref(), &self.st.settings) {
            // Another source, or no microphone: that may well work.
            self.clear_error();
        }
        if self.st.error.is_none() {
            self.halted = false;
        }
        // An error holds the preview back until it is dismissed. It never
        // holds back the replay buffer, which would freeze.
        let held = self.st.error.is_some() && (self.halted || !self.live_wanted());
        if want && self.st.preview.is_none() && !held && Instant::now() >= self.retry_at {
            let cb = preview::callback(Arc::new(wake));
            let cam = self.st.spare_cam.take();
            match self.options(None).and_then(|(o, t)| Session::start_with_camera(&o, t, false, Some(cb), cam)) {
                Ok(s) => {
                    self.st.pip_applied = Some(self.st.settings.pip_spec());
                    self.st.volumes_applied = Some(self.st.settings.volumes());
                    self.st.adjust_applied = None;
                    self.st.hide_applied = Some(self.st.settings.hide());
                    self.st.preview = Some(s);
                    self.st.permissions_missing = false;
                    self.retry_wait = Duration::ZERO;
                    if std::mem::take(&mut self.start_failed) {
                        self.st.error = None;
                    }
                }
                Err(e) => {
                    let (msg, missing) = start_error("Preview unavailable", &e);
                    self.st.permissions_missing = missing;
                    self.capture_failed(msg);
                    self.start_failed = true;
                    self.retry_wait = (self.retry_wait * 2).clamp(Duration::from_secs(1), RETRY_MAX);
                    self.retry_at = Instant::now() + self.retry_wait;
                }
            }
            self.st.preview_settings = Some(self.st.settings.clone());
        }
        // Nothing took the camera (window hidden, or a scene without it):
        // turn it off.
        if !self.st.finishing
            && let Some(c) = self.st.spare_cam.take()
        {
            c.stop();
        }
    }

    fn toggle_recording(&mut self) {
        if self.st.finishing {
            return;
        }
        if self.st.recording.is_some() {
            self.stop_recording();
        } else {
            self.start_recording();
        }
    }

    fn start_recording(&mut self) {
        // One capture session at a time: the recording feeds the preview,
        // and takes over its camera (already exposed for the room).
        let mut cam = self.st.spare_cam.take();
        if let Some(mut s) = self.st.preview.take() {
            cam = cam.or_else(|| s.take_camera());
            let _ = s.finish();
        }
        self.st.preview_settings = None;
        self.clear_error();
        alerts::authorize();
        let file = self.st.settings.new_output_file();
        let mut recorded = None;
        let mut no_source = false;
        let cb = preview::callback(Arc::new(wake));
        let r = std::fs::create_dir_all(&self.st.settings.output_dir)
            .map_err(anyhow::Error::from)
            .and_then(|_| self.options(Some(&file)).inspect_err(|_| no_source = true))
            .and_then(|(o, t)| {
                recorded = t.as_ref().map(|t| t.pick());
                Session::start_with_camera(&o, t, true, Some(cb), cam)
            });
        match r {
            Ok(sess) => {
                let _ = std::fs::write(record::pidfile_path(), record::pidfile_text(&sess.outputs));
                self.st.pip_applied = Some(self.st.settings.pip_spec());
                self.st.volumes_applied = Some(self.st.settings.volumes());
                self.st.adjust_applied = None;
                self.st.hide_applied = Some(self.st.settings.hide());
                self.st.recorded = recorded.or(self.st.wanted());
                self.st.recording = Some(sess);
                record::PAUSE_REQ.store(false, Ordering::SeqCst);
                record::RESUME_REQ.store(false, Ordering::SeqCst);
            }
            Err(e) => {
                eprintln!("rec: could not start recording: {e:#}");
                let (msg, missing) = start_error("Could not start recording", &e);
                self.st.permissions_missing = missing;
                if missing || no_source {
                    self.capture_failed(msg);
                } else {
                    // The folder or the file: another source won't help.
                    self.st.error = Some(msg);
                }
                self.sync_preview();
            }
        }
    }

    fn stop_recording(&mut self) {
        let Some(mut sess) = self.st.recording.take() else { return };
        // The camera goes back to the preview once the file is finished.
        self.st.spare_cam = sess.take_camera();
        let file = sess.output.clone().unwrap_or_default();
        self.st.finishing = true;
        self.released.store(false, Ordering::SeqCst);
        let (done, released) = (self.finished.clone(), self.released.clone());
        // Finalizing can take a moment; keep the UI responsive.
        std::thread::spawn(move || {
            let let_go = || {
                released.store(true, Ordering::SeqCst);
                wake();
            };
            let r = objc2::rc::autoreleasepool(|_| sess.finish_with(let_go)).map_err(|e| format!("{e:#}"));
            released.store(true, Ordering::SeqCst);
            *done.lock().unwrap() = Some((file, r));
            let _ = std::fs::remove_file(record::pidfile_path());
            wake();
        });
    }

    /// `openwhy stop` prints the files it finds in the pidfile: keep it up to
    /// date when the recording starts another part.
    fn sync_pidfile(&mut self) {
        let Some(s) = self.st.recording.as_mut().filter(|_| self.st.settings.split_minutes > 0) else { return };
        let files = s.files();
        if files.len() > s.outputs.len() {
            let _ = std::fs::write(record::pidfile_path(), record::pidfile_text(&files));
            s.outputs = files;
        }
    }

    fn toggle_pause(&mut self) {
        if let Some(s) = &self.st.recording {
            if s.is_paused() {
                s.resume();
            } else {
                s.pause();
            }
        }
    }

    /// Save everything, then quit (see `leave`). A long recording takes a
    /// while, so nothing here waits for it.
    fn quit(&mut self) {
        if std::mem::replace(&mut self.leaving, true) {
            return;
        }
        self.stop_recording();
        let (preview, cam) = (self.st.preview.take(), self.st.spare_cam.take());
        let (interview, ending) = self.st.interview.take();
        self.st.preview_settings = None;
        self.closing = Some(std::thread::spawn(move || {
            objc2::rc::autoreleasepool(|_| {
                if let Some(s) = preview {
                    let _ = s.finish();
                }
                if let Some(c) = cam {
                    c.stop();
                }
                drop(interview);
                for e in ending {
                    let _ = e.join();
                }
                if let Some(b) = crate::interview::service::Backend::real() {
                    b.close();
                }
            });
            wake();
        }));
    }

    /// End the app once everything is saved.
    fn leave(&mut self, el: &ActiveEventLoop) {
        if !self.leaving || self.st.finishing || !self.st.replay_saves.is_empty() || self.closing.as_ref().is_some_and(|c| !c.is_finished()) {
            return;
        }
        self.quitting = true;
        dock::allow_terminate();
        el.exit();
    }

    fn handle(&mut self, el: &ActiveEventLoop, c: Cmd) {
        match c {
            // Nothing new starts on the way out.
            Cmd::ToggleRecording | Cmd::SaveReplay | Cmd::Source(_) if self.leaving => {}
            // It would be cut off in a moment.
            Cmd::ToggleRecording if self.st.recording.is_none() && updater::installing() => {
                self.st.notice = Some((t("Installing an update; OpenWhy reopens in a moment.").into(), Instant::now()));
            }
            Cmd::ToggleRecording => self.toggle_recording(),
            Cmd::TogglePause => self.toggle_pause(),
            Cmd::ShowWindow => self.show_main(el),
            Cmd::ShowSettings => self.show_settings(el),
            Cmd::ShowInterview => self.show_interview(el),
            Cmd::ReadScreen => self.st.interview.look(),
            Cmd::RevealLast => {
                if let Some(f) = &self.st.last_file {
                    macos::reveal(f);
                }
            }
            Cmd::OpenFolder => macos::open_folder(&self.st.settings.output_dir),
            Cmd::SaveReplay => self.save_replay(),
            Cmd::Cover(c) => self.cover(c),
            Cmd::Source(p) => self.pick_source(p),
            Cmd::CheckForUpdates => updater::check(),
            Cmd::AutoUpdate(on) => updater::set_auto(on),
            Cmd::BringOver => self.bring_over(),
            Cmd::Quit => self.quit(),
        }
    }

    /// Periodic work: commands, signals, finished recordings, failures,
    /// menu bar, meters.
    fn tick(&mut self, el: &ActiveEventLoop) {
        if self.quitting {
            return;
        }
        if self.st.arrival.holds() || crate::moving::must_quit() {
            return self.tick_shut();
        }
        // REC_SHOW_MENU: open the menu bar menu once, 3 s after launch
        // (for screenshots). It tracks modally until dismissed.
        if !self.menu_shown && std::env::var_os("REC_SHOW_MENU").is_some() && self.launched.elapsed() > Duration::from_secs(3) {
            self.menu_shown = true;
            if let Some(m) = &self.menubar {
                m.pop_up();
            }
        }
        if let Some(mut t) = self.selftest.take() {
            t.step(self);
            self.selftest = Some(t);
        }
        if let Some(shot) = self.shot.take_if(|s| self.launched.elapsed().as_secs_f64() > s.at)
            && let Some(gpu) = &self.gpu
        {
            let st = &mut self.st;
            if let Some(w) = &mut self.main {
                shot.take(gpu, w, "main", |ui| ui::main_window(ui, st));
            }
            if let Some(w) = &mut self.settings_win {
                shot.take(gpu, w, "settings", |ui| ui::settings_window(ui, st));
            }
            if let Some(w) = &mut self.interview_win {
                shot.take(gpu, w, "interview", |ui| interview::window(ui, &mut st.interview));
            }
        }
        if SIG_QUIT.swap(false, Ordering::SeqCst) {
            self.quit();
        }
        if SIG_STOP.swap(false, Ordering::SeqCst) && self.st.recording.is_some() {
            self.stop_recording();
        }
        if self.st.recording.as_ref().is_some_and(|s| s.has_frames()) {
            if record::PAUSE_REQ.swap(false, Ordering::SeqCst) {
                self.st.recording.as_ref().unwrap().pause();
            }
            if record::RESUME_REQ.swap(false, Ordering::SeqCst) {
                self.st.recording.as_ref().unwrap().resume();
            }
        }
        // `openwhy save-replay` (SIGINFO).
        if record::REPLAY_REQ.swap(false, Ordering::SeqCst) {
            push(Cmd::SaveReplay);
        }
        self.sync_language();
        self.sync_live();
        let cmds: Vec<Cmd> = std::mem::take(&mut *QUEUE.lock().unwrap());
        let ui_cmds = std::mem::take(&mut self.st.cmds);
        let mut cmds = cmds.into_iter().chain(ui_cmds);
        while let Some(c) = cmds.next() {
            self.handle(el, c);
            if self.st.arrival.holds() || crate::moving::must_quit() {
                // One of them may be to quit.
                self.st.cmds.extend(cmds);
                return;
            }
        }
        self.sync_update();
        let (finished, running): (Vec<_>, Vec<_>) = self.st.replay_saves.drain(..).partition(|h| h.is_finished());
        self.st.replay_saves = running;
        for h in finished {
            match h.join() {
                Ok(Ok(p)) => {
                    eprintln!("rec: replay saved {}", p.display());
                    self.st.notice = Some((tf("Replay saved: {}", &[&p.file_name().unwrap_or_default().to_string_lossy()]), Instant::now()));
                    self.st.last_file = Some(p);
                }
                Ok(Err(e)) => self.st.error = Some(tf("Replay: {}", &[&format!("{e:#}")])),
                Err(_) => self.st.error = Some(t("Replay: the writer crashed").into()),
            }
        }
        let done = self.finished.lock().unwrap().take();
        if let Some((file, r)) = done {
            self.st.finishing = false;
            if self.leaving && self.selftest.is_some() {
                println!("selftest: saved on quit={file:?} ok={}", r.is_ok());
            }
            match r {
                Ok(_) => self.st.last_file = Some(file),
                Err(e) => self.st.error = Some(tf("Recording failed: {}", &[&e])),
            }
        }
        let failed = self.st.recording.as_ref().is_some_and(|s| s.failed());
        let by_user = self.st.recording.as_ref().or(self.st.preview.as_ref()).is_some_and(|s| s.failed() && s.stopped_by_user());
        if by_user {
            // They want nothing of the screen to go out.
            self.halted = true;
        }
        if failed {
            let err = self.st.recording.as_ref().and_then(|s| s.error()).unwrap_or_default();
            // Read again: it may have failed since.
            self.halted |= self.st.recording.as_ref().is_some_and(|s| s.stopped_by_user());
            self.stop_recording();
            self.capture_failed(tf("Recording stopped: {}", &[&err]));
            alerts::send(t("The recording stopped"), &tf("{}.", &[&capitalized(&err)]));
        }
        if self.st.preview.as_ref().is_some_and(|s| s.failed()) {
            let err = self.st.preview.as_ref().and_then(|s| s.error()).unwrap_or_default();
            if let Some(s) = self.st.preview.take() {
                self.halted |= s.stopped_by_user();
                let _ = s.finish();
            }
            self.capture_failed(tf("Preview stopped: {}", &[&err]));
        }
        if self.st.refresh_devices {
            self.st.refresh_devices = false;
            load_devices(&mut self.st);
        }
        // Another mic can't be set while the capture moves.
        if self.st.switching.is_none() && DEVICES_CHANGED.swap(false, Ordering::SeqCst) {
            self.devices_changed();
        }
        // Meters.
        let dt = self.last_meter.elapsed().as_secs_f32();
        self.last_meter = Instant::now();
        let sess = self.st.recording.as_ref().or(self.st.preview.as_ref());
        let lv = sess.map(|s| s.poll().1).unwrap_or([0.0; 2]);
        for (m, l) in self.st.meters.iter_mut().zip(lv) {
            m.feed(l, dt);
        }
        self.warn_muted(dt);
        self.sync_preview();
        self.watch();
        self.sync_pidfile();
        self.sync_late_camera();
        self.sync_source();
        self.st.apply_card();
        self.st.apply_pip();
        self.st.apply_volumes();
        self.st.apply_hide();
        self.st.apply_camera();
        let clock = self.st.clock();
        let view = menubar::View {
            recording: self.st.recording.is_some(),
            paused: self.st.is_paused(),
            finishing: self.st.finishing,
            clock: &clock,
            has_last: self.st.last_file.is_some(),
            replay: self.st.replay_stats.is_some(),
        };
        if let Some(m) = &mut self.menubar {
            m.update(&view);
        }
        self.sync_dock();
        self.sync_interview();
        self.leave(el);
    }

    fn redraw(&mut self, which: WindowId) {
        let is_main = self.main.as_ref().is_some_and(|w| w.window.id() == which);
        let Some(gpu) = self.gpu.as_ref() else { return };
        preview::set_low_power(self.st.settings.preview_low_power);
        if is_main
            && let Some(f) = self.scaler.take(&gpu.device)
            && let Some(w) = self.main.as_mut()
        {
            self.st.preview_aspect = f.size[0] as f32 / f.size[1] as f32;
            self.st.preview_px = f.size;
            let view = f.texture.create_view(&Default::default());
            // Drawn pixel-aligned at its own size: nearest is exact, and
            // avoids a blur when the area is mid-resize.
            let filter = wgpu::FilterMode::Nearest;
            match self.st.preview_tex {
                Some(id) => w.renderer.update_egui_texture_from_wgpu_texture(&gpu.device, &view, filter, id),
                None => self.st.preview_tex = Some(w.renderer.register_native_texture(&gpu.device, &view, filter)),
            }
            self.preview_textures.push_back(f.texture);
            while self.preview_textures.len() > 2 {
                self.preview_textures.pop_front();
            }
            self.st.frames_shown += 1;
        }
        let windows = [(Which::Main, &mut self.main), (Which::Settings, &mut self.settings_win), (Which::Interview, &mut self.interview_win)];
        let Some((kind, win)) = windows.into_iter().find_map(|(k, w)| w.as_mut().filter(|w| w.window.id() == which).map(|w| (k, w))) else {
            return;
        };
        let st = &mut self.st;
        paint(gpu, win, |ui| match kind {
            Which::Main => ui::main_window(ui, st),
            Which::Settings => ui::settings_window(ui, st),
            Which::Interview => interview::window(ui, &mut st.interview),
        });
    }
}

/// One more window; the first one brings `gpu` with it.
fn open_window(gpu: &mut Option<Gpu>, el: &ActiveEventLoop, title: &str, size: (f64, f64), min: (f64, f64)) -> Win {
    use winit::platform::macos::WindowAttributesExtMacOS;
    let attrs = Window::default_attributes()
        .with_title(title)
        .with_inner_size(winit::dpi::LogicalSize::new(size.0, size.1))
        .with_min_inner_size(winit::dpi::LogicalSize::new(min.0, min.1))
        .with_titlebar_transparent(true)
        .with_fullsize_content_view(true)
        .with_title_hidden(true)
        // REC_GUI_UNSEEN: for REC_GUI_SHOT while someone uses this Mac.
        .with_visible(std::env::var_os("REC_GUI_UNSEEN").is_none())
        .with_active(!background());
    let window = Arc::new(el.create_window(attrs).expect("create window"));
    // A throwaway instance creates the first surface; the shared one
    // after that (surfaces must come from the adapter's instance).
    let surface = match gpu.as_ref() {
        Some(g) => g.instance.create_surface(window.clone()).expect("surface"),
        None => {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
            let s = instance.create_surface(window.clone()).expect("surface");
            let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&s),
                ..Default::default()
            }))
            .expect("no compatible GPU adapter");
            let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("openwhy"),
                required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
                ..Default::default()
            }))
            .expect("create device");
            *gpu = Some(Gpu { instance, adapter, device, queue });
            s
        }
    };
    let g = gpu.as_ref().expect("made just now");
    let caps = surface.get_capabilities(&g.adapter);
    let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(caps.formats[0]);
    let px = window.inner_size();
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: px.width.max(1),
        height: px.height.max(1),
        present_mode: wgpu::PresentMode::AutoVsync,
        desired_maximum_frame_latency: 2,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
        color_space: Default::default(),
    };
    surface.configure(&g.device, &config);
    let renderer = egui_wgpu::Renderer::new(&g.device, format, egui_wgpu::RendererOptions::default());
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let egui = egui_winit::State::new(
        ctx.clone(),
        egui::ViewportId::ROOT,
        &window,
        Some(window.scale_factor() as f32),
        window.theme(),
        Some(g.device.limits().max_texture_dimension_2d as usize),
    );
    let (x, y) = theme::TRAFFIC_LIGHTS;
    macos::inset_traffic_lights(&window, x, y);
    // egui and the preview are sRGB: let macOS convert them for the
    // display (wide-gamut panels otherwise show them oversaturated).
    macos::tag_layers_srgb(&window);
    window.request_redraw();
    Win { window, surface, config, egui, ctx, renderer, repaint_at: None, occluded: false }
}

/// Draw what `ui` shows into the window.
fn paint(gpu: &Gpu, win: &mut Win, ui: impl FnMut(&mut egui::Ui)) {
    let input = win.egui.take_egui_input(&win.window);
    let out = win.ctx.run_ui(input, ui);
    // Taken here: they are this window's, even if it isn't drawn below.
    let (drag, zoom) = (ui::take_drag_request(), ui::take_zoom_request());
    win.egui.handle_platform_output(&win.window, out.platform_output);
    let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
    win.repaint_at = if delay < Duration::from_secs(60) { Some(Instant::now() + delay) } else { None };
    let ppp = out.pixels_per_point;
    let prims = win.ctx.tessellate(out.shapes, ppp);
    let frame = match win.surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
        _ => {
            win.surface.configure(&gpu.device, &win.config);
            update_textures(gpu, win, &out.textures_delta);
            return;
        }
    };
    let (x, y) = theme::TRAFFIC_LIGHTS;
    macos::inset_traffic_lights(&win.window, x, y);
    let view = frame.texture.create_view(&Default::default());
    let px = [win.config.width, win.config.height];
    draw(gpu, win, &view, px, ppp, &prims, &out.textures_delta);
    win.window.pre_present_notify();
    gpu.queue.present(frame);
    // Drag the window by the toolbar (the titlebar is transparent).
    if drag {
        let _ = win.window.drag_window();
    }
    if zoom {
        macos::title_double_clicked(&win.window);
    }
}

/// Upload every frame's textures, even when the frame itself is skipped, or
/// a later partial update targets a texture that was never allocated.
fn update_textures(gpu: &Gpu, win: &mut Win, delta: &egui::TexturesDelta) {
    for (id, deltas) in &delta.set {
        for d in deltas {
            win.renderer.update_texture(&gpu.device, &gpu.queue, *id, d);
        }
    }
    for id in &delta.free {
        win.renderer.free_texture(id);
    }
}

/// Draw one egui frame of `win` into `view`.
fn draw(gpu: &Gpu, win: &mut Win, view: &wgpu::TextureView, px: [u32; 2], ppp: f32, prims: &[egui::ClippedPrimitive], delta: &egui::TexturesDelta) {
    for (id, deltas) in &delta.set {
        for d in deltas {
            win.renderer.update_texture(&gpu.device, &gpu.queue, *id, d);
        }
    }
    let sd = egui_wgpu::ScreenDescriptor { size_in_pixels: px, pixels_per_point: ppp };
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    let extra = win.renderer.update_buffers(&gpu.device, &gpu.queue, &mut enc, prims, &sd);
    {
        let bg = theme::palette(win.ctx.theme() == egui::Theme::Dark).window;
        let [r, g, b, _] = bg.to_normalized_gamma_f32();
        let mut pass = enc
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: r as f64, g: g as f64, b: b as f64, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime();
        win.renderer.render(&mut pass, prims, &sd);
    }
    gpu.queue.submit(extra.into_iter().chain([enc.finish()]));
    for id in &delta.free {
        win.renderer.free_texture(id);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.menubar.is_some() {
            return;
        }
        let mtm = objc2::MainThreadMarker::new().expect("main thread");
        let mut mb = menubar::MenuBar::new(mtm);
        let ok = crate::hotkey::register(HOTKEY_RECORD, crate::hotkey::KEY_R, crate::hotkey::CMD | crate::hotkey::SHIFT, || {
            push(Cmd::ToggleRecording)
        });
        if let Err(code) = ok {
            eprintln!("{}", crate::hotkey::failed(code, mb.has_icon()));
            mb.hotkey_unavailable();
            self.st.hotkey_ok = false;
        }
        self.menubar = Some(mb);
        self._main_menu = Some(menubar::install_main_menu(mtm));
        self.tile.show(dock::Icon::Idle, "");
        if std::env::var_os("REC_GUI_HIDDEN").is_some() || self.reopened.is_some_and(|r| r.hidden) {
            self.main_visible = false;
        } else {
            self.show_main(el);
        }
        QUIET.store(false, Ordering::SeqCst);
        alerts::listen(mtm);
        alerts::authorize();
        updater::start();
        if self.start_recording {
            push(Cmd::ToggleRecording);
        }
        eprintln!("rec: app running (⇧⌘R toggles recording)");
    }

    fn user_event(&mut self, el: &ActiveEventLoop, _: ()) {
        self.tick(el);
        if let Some(w) = &self.main
            && self.main_visible
            && !w.occluded
        {
            w.window.request_redraw();
        }
        for w in [&self.settings_win, &self.interview_win].into_iter().flatten() {
            w.window.request_redraw();
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.st.arrival.holds() && arrival::stopped(&event) {
            return;
        }
        let Some((which, win)) = self.win(id) else { return };
        let resp = win.egui.on_window_event(&win.window, &event);
        match event {
            WindowEvent::CloseRequested => {
                match which {
                    Which::Main => self.hide_main(),
                    // The app has nothing else to show any more.
                    Which::Settings if crate::moving::must_quit() => arrival::end(),
                    Which::Settings => {
                        self.st.arrival.failed = None;
                        self.settings_win = None;
                    }
                    Which::Interview => {
                        self.st.interview.closed();
                        self.interview_win = None;
                        self.interview_above = false;
                    }
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                let s = win.window.inner_size();
                win.config.width = s.width.max(1);
                win.config.height = s.height.max(1);
                win.window.request_redraw();
                let win = match which {
                    Which::Main => &self.main,
                    Which::Settings => &self.settings_win,
                    Which::Interview => &self.interview_win,
                };
                if let (Some(g), Some(win)) = (&self.gpu, win) {
                    win.surface.configure(&g.device, &win.config);
                }
            }
            WindowEvent::Occluded(o) => {
                win.occluded = o;
                if !o {
                    win.window.request_redraw();
                }
                if which == Which::Main {
                    preview::set_wanted(self.main_visible && !o);
                }
            }
            WindowEvent::ThemeChanged(_) => {
                theme::set_accent(theme::system_accent());
                theme::apply(&win.ctx);
                win.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                self.redraw(id);
                if !self.st.cmds.is_empty() {
                    self.tick(el);
                }
            }
            _ => {
                if resp.repaint {
                    win.window.request_redraw();
                }
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.last_tick.elapsed() >= Duration::from_millis(100) {
            self.last_tick = Instant::now();
            self.tick(el);
        }
        // Animate while capturing (preview, meters, timer); otherwise idle
        // with a slow tick for signals.
        let holds = self.st.arrival.holds();
        let live = self.st.recording.is_some() || self.st.preview.is_some() || self.st.finishing || holds;
        let now = Instant::now();
        let mut next = now + Duration::from_millis(if live { 100 } else { 250 });
        // The occlusion event only reports changes (not a window created
        // while the screen is locked): ask AppKit each pass.
        for (w, main) in [(self.main.as_mut(), true), (self.settings_win.as_mut(), false), (self.interview_win.as_mut(), false)] {
            if let Some(w) = w {
                let o = macos::is_occluded(&w.window);
                if o != w.occluded {
                    w.occluded = o;
                    if main {
                        preview::set_wanted(self.main_visible && !o);
                    }
                }
            }
        }
        for w in [self.main.as_mut(), self.settings_win.as_mut(), self.interview_win.as_mut()] {
            let Some(w) = w else { continue };
            let visible = w.window.is_visible().unwrap_or(true) && !w.occluded;
            if live && visible {
                // Timer, meters: ~15 fps; preview frames wake us on arrival.
                w.window.request_redraw();
            }
            if let Some(t) = w.repaint_at.filter(|_| !w.occluded) {
                if t <= now {
                    w.repaint_at = None;
                    w.window.request_redraw();
                } else {
                    next = next.min(t);
                }
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(next));
    }
}

/// REC_GUI_SELFTEST=1: drive the real app paths on a timer (preview,
/// record via the hotkey's command, pause/resume, stop, settings window,
/// close) and print what happened.
#[derive(Default)]
struct SelfTest {
    t0: Option<Instant>,
    step: u32,
    /// Start time of the preview session before an overlay change.
    session_before: Option<Instant>,
}

impl SelfTest {
    fn step(&mut self, app: &mut App) {
        let t = self.t0.get_or_insert_with(Instant::now).elapsed().as_secs_f64();
        // REC_GUI_SELFTEST=terminate: quit the way the Dock does
        // (-[NSApp terminate:]) mid-recording; the file must be finalized.
        if std::env::var("REC_GUI_SELFTEST").as_deref() == Ok("terminate") {
            match self.step {
                0 if t > 2.0 => {
                    push(Cmd::ToggleRecording);
                    self.step = 1;
                }
                1 if t > 5.0 => {
                    println!("selftest: recording={} -> NSApp terminate:", app.st.recording.is_some());
                    let mtm = objc2::MainThreadMarker::new().unwrap();
                    objc2_app_kit::NSApplication::sharedApplication(mtm).terminate(None);
                    self.step = 2;
                }
                _ => {}
            }
            return;
        }
        // REC_GUI_SELFTEST=interview: the window as it opens, or, with
        // REC_INTERVIEW_FILE (sound) and REC_INTERVIEW_CARDS, an interview on
        // that file. It never listens to the Mac.
        if std::env::var("REC_GUI_SELFTEST").as_deref() == Ok("interview") {
            let iv = &mut app.st.interview;
            if std::env::var("REC_INTERVIEW_REVIEW").is_ok_and(|v| v == "end") {
                iv.review_at_end();
            }
            // With REC_INTERVIEW_FILE: "over", "taken" or "scored".
            if let Ok(how) = std::env::var("REC_INTERVIEW_SHOWS") {
                iv.shows_for_test(&how);
            }
            match self.step {
                0 if t > 0.5 => {
                    push(Cmd::ShowInterview);
                    if let Some(p) = std::env::var_os("REC_INTERVIEW_CARDS") {
                        iv.for_test(crate::interview::cards::load(std::path::Path::new(&p)).expect("cards"));
                    }
                    // As if it were built for a service, with nobody there: the account
                    // is "out", "in", "delete" and so on (`account_view::Desk::for_test`).
                    if let Ok(how) = std::env::var("REC_INTERVIEW_ACCOUNT") {
                        iv.account_for_test(&how);
                    }
                    if std::env::var("REC_INTERVIEW_LANG").as_deref() == Ok("en") {
                        iv.lang = crate::interview::Lang::English;
                    }
                    if let Some(f) = std::env::var_os("REC_INTERVIEW_IMPORT") {
                        iv.import_for_test(f.into());
                    }
                    // How to fill the six questions, and how far down: "choices 300".
                    if let Ok(how) = std::env::var("REC_INTERVIEW_YOURS") {
                        let (how, down) = how.split_once(' ').unwrap_or((&how, "0"));
                        iv.yours_for_test(how, down.parse().unwrap_or(0.0));
                    }
                    // How many files to read of REC_INTERVIEW_HOME, a made-up
                    // home folder; "2 last" goes on to the last page, "2 send" also
                    // asks the stand-in, and "2 busy" stays at looking it through.
                    if let (Ok(n), Some(_)) = (std::env::var("REC_INTERVIEW_MEMORY"), std::env::var_os("REC_INTERVIEW_HOME")) {
                        iv.memory_for_test(n.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0), n.split(' ').nth(1).unwrap_or_default());
                    }
                    if let Some(f) = std::env::var_os("REC_INTERVIEW_CHECK") {
                        let last = std::env::var_os("REC_INTERVIEW_VET").map(|p| crate::interview::vet::load(std::path::Path::new(&p)).expect("check"));
                        iv.check_for_test(f.into(), last);
                    }
                    if let Some(f) = std::env::var_os("REC_INTERVIEW_FILE") {
                        let consent = crate::interview::Consent { told: true, transcript: true, suggestions: true, cloud: crate::interview::coach::stand_in().is_some(), screen: std::env::var_os("REC_INTERVIEW_LOOK").is_some(), keep: std::env::var_os("REC_INTERVIEW_KEEP").is_some() };
                        iv.start(crate::interview::Source::File(f.clone().into()));
                        println!("selftest: started without consent={}", iv.running());
                        iv.consent = consent;
                        iv.start(match std::env::var_os("REC_INTERVIEW_MIC") {
                            Some(m) => crate::interview::Source::Both(f.into(), m.into()),
                            None => crate::interview::Source::File(f.into()),
                        });
                        if let Some(f) = std::env::var_os("REC_INTERVIEW_LOOK") {
                            iv.way_for_test(f.into(), std::env::var_os("REC_INTERVIEW_WATCH").is_some());
                        }
                        println!("selftest: started with consent={}", iv.running());
                    }
                    if std::env::var_os("REC_INTERVIEW_PRACTICE").is_some() {
                        iv.practice(vec!["請你介紹一個跟這個職位最相關的專案，你負責什麼，結果怎麼樣？".into(), "如果上線前一天發現答案會出錯，你會怎麼決定要不要延後？".into()], false);
                    }
                    if let Ok(n) = std::env::var("REC_INTERVIEW_PAST") {
                        iv.past_for_test(n.parse().ok());
                    }
                    if std::env::var("REC_INTERVIEW_REVIEW").is_ok_and(|v| v != "end") {
                        iv.review_for_test();
                    }
                    self.step = 1;
                }
                1 if app.shot.is_none() && t > 2.0 => {
                    println!("selftest: running={}", iv.running());
                    push(Cmd::Quit);
                    self.step = 2;
                }
                _ => {}
            }
            return;
        }
        // REC_GUI_SELFTEST=hide: while recording, hide the app REC_HIDE_APP
        // (a bundle ID), show it again and hide only its window titled
        // REC_HIDE_WINDOW, as the sidebar does. Each change prints the
        // recording's time, for scripts/hidecheck.py.
        if std::env::var("REC_GUI_SELFTEST").as_deref() == Ok("hide") {
            use crate::settings::{HiddenApp, HiddenWindow};
            let at = |app: &App| app.st.recording.as_ref().map_or(0.0, |r| r.recorded_secs());
            match self.step {
                0 if t > 2.0 => {
                    push(Cmd::ToggleRecording);
                    self.step = 1;
                }
                1 if t > 4.5 => {
                    let bundle_id = std::env::var("REC_HIDE_APP").unwrap_or_default();
                    app.st.settings.hidden_apps.push(HiddenApp { bundle_id, name: String::new() });
                    println!("selftest: hide app at {:.3}", at(app));
                    self.step = 2;
                }
                2 if t > 7.0 => {
                    let title = std::env::var("REC_HIDE_WINDOW").unwrap_or_default();
                    load_devices(&mut app.st);
                    let found = app.st.hideable_windows.iter().find(|(_, l)| l.ends_with(&format!(" — {title}"))).cloned();
                    app.st.settings.hidden_apps.clear();
                    if let Some((id, label)) = found.clone() {
                        app.st.settings.hidden_windows.push(HiddenWindow { id, label });
                    }
                    println!("selftest: show app, hide window found={} at {:.3}", found.is_some(), at(app));
                    self.step = 3;
                }
                3 if t > 9.5 => {
                    push(Cmd::ToggleRecording);
                    self.step = 4;
                }
                4 if !app.st.finishing && app.st.recording.is_none() => {
                    println!("selftest: saved={:?} error={:?}", app.st.last_file, app.st.error);
                    push(Cmd::Quit);
                    self.step = 5;
                }
                _ => {}
            }
            return;
        }
        // REC_GUI_SELFTEST=switch (with REC_TEST_PATTERN): while recording,
        // move to a window, while paused back to the display (by the Dock's
        // menu), then to a closed window, which must change nothing.
        if std::env::var("REC_GUI_SELFTEST").as_deref() == Ok("switch") {
            let report = |app: &App, what: &str| {
                println!(
                    "selftest: {what} at {:.2} recorded={:?} wanted={:?} dock={:?} notice={:?}",
                    app.st.recording.as_ref().map_or(0.0, |r| r.recorded_secs()),
                    app.st.recorded,
                    app.st.wanted(),
                    app.tile.shown(),
                    app.st.notice.as_ref().map(|n| &n.0),
                );
            };
            // There is no list without the privacy grant.
            if app.st.display_ids.is_empty() {
                app.st.display_ids = vec![1, 2];
                app.st.displays = vec!["Display 1".into(), "Display 2".into()];
                app.st.settings.display = 1;
            }
            let at = [2.0, 4.5, 6.5, 7.5, 8.5, 9.5, 11.5, 12.5, 14.5];
            let Some(at) = at.get(self.step as usize) else {
                if self.step == 9 && !app.st.finishing && app.st.recording.is_none() {
                    report(app, "stopped");
                    println!("selftest: saved={:?} error={:?}", app.st.last_file, app.st.error);
                    push(Cmd::Quit);
                    self.step = 10;
                }
                return;
            };
            if t < *at {
                return;
            }
            match self.step {
                0 | 8 => push(Cmd::ToggleRecording),
                1 => push(Cmd::Source(Pick::Window(7))),
                2 => report(app, "window"),
                3 | 5 => {
                    push(Cmd::TogglePause);
                    report(app, "pause");
                }
                4 => {
                    report(app, "paused");
                    for (text, ticked) in dock::try_menu(app.st.display_ids.first().map(|d| Pick::Display(*d))).iter().take(5) {
                        println!("selftest: dock menu {} {text:?}", if *ticked { "x" } else { "-" });
                    }
                }
                6 => {
                    report(app, "display");
                    push(Cmd::Source(Pick::Window(0)));
                }
                _ => report(app, "closed window"),
            }
            self.step += 1;
            return;
        }
        // REC_GUI_SELFTEST=live: the replay buffer keeps running across window
        // close and a recording; then it is saved with the hotkey's command.
        if std::env::var("REC_GUI_SELFTEST").as_deref() == Ok("live") {
            match self.step {
                0 if t > 6.0 => {
                    println!("selftest: replay on={}", app.st.replay_stats.is_some());
                    app.hide_main();
                    println!("selftest: window hidden, live session={}", app.st.preview.is_some());
                    push(Cmd::ToggleRecording);
                    self.step = 1;
                }
                1 if t > 9.0 => {
                    push(Cmd::ToggleRecording);
                    self.step = 2;
                }
                2 if t > 11.0 && !app.st.finishing => {
                    println!("selftest: after recording live session={} saved={:?}", app.st.preview.is_some(), app.st.last_file);
                    push(Cmd::SaveReplay);
                    self.step = 3;
                }
                3 if app.st.notice.is_some() || app.st.error.is_some() || t > 27.0 => {
                    let held = app.st.replay_stats.map_or(0.0, |r| r.0);
                    println!("selftest: replay saved={:?} held={held:.1}s error={:?}", app.st.last_file, app.st.error);
                    push(Cmd::Quit);
                    self.step = 4;
                }
                _ => {}
            }
            return;
        }
        // REC_GUI_SELFTEST=interrupt (with REC_TEST_PATTERN): record, then stop
        // the capture the way macOS does. The recording must carry on. With
        // REC_SELFTEST_FAIL the recording fails instead.
        if std::env::var("REC_GUI_SELFTEST").as_deref() == Ok("interrupt") {
            let report = |app: &App, what: &str| {
                let sess = app.st.recording.as_ref().or(app.st.preview.as_ref());
                println!(
                    "selftest: {what} t={t:.1} recording={} recorded={:.1} capturing={} error={:?}",
                    app.st.recording.is_some(),
                    app.st.recording.as_ref().map_or(0.0, |r| r.recorded_secs()),
                    sess.is_some(),
                    app.st.error
                );
            };
            match self.step {
                0 if t > 4.0 => {
                    push(Cmd::ToggleRecording);
                    self.step = 2;
                }
                2 if t > 9.0 => {
                    report(app, "before");
                    match &app.st.recording {
                        Some(r) if std::env::var_os("REC_SELFTEST_FAIL").is_some() => r.fail("the self-test failed it"),
                        _ => crate::synth::interrupt(),
                    }
                    self.step = 3;
                }
                3 if t > 19.0 => {
                    report(app, "after");
                    if app.st.recording.is_some() {
                        push(Cmd::ToggleRecording);
                    }
                    self.step = 4;
                }
                4 if t > 21.0 && !app.st.finishing && app.st.recording.is_none() => {
                    println!("selftest: saved={:?} error={:?}", app.st.last_file, app.st.error);
                    push(Cmd::Quit);
                    self.step = 5;
                }
                _ => {}
            }
            return;
        }
        // REC_GUI_SELFTEST=language: pick the other language and print the
        // menus and titles before and after.
        if std::env::var("REC_GUI_SELFTEST").as_deref() == Ok("language") {
            use crate::i18n::Language;
            let report = |app: &App| {
                let mb = app.menubar.as_ref().map(|m| m.titles()).unwrap_or_default();
                let win = app.settings_win.as_ref().map(|w| w.window.title());
                println!("selftest: menu={mb:?} main={:?} settings={win:?} card={:?}", menubar::main_titles(), app.st.settings.soon_title);
            };
            match self.step {
                0 if t > 2.0 => {
                    push(Cmd::ShowSettings);
                    self.step = 1;
                }
                1 if t > 3.0 => {
                    report(app);
                    let s = &mut app.st.settings;
                    s.language = if s.language.is_chinese() { Language::English } else { Language::Chinese };
                    s.localize_cards();
                    self.step = 2;
                }
                2 if t > 4.0 => {
                    report(app);
                    push(Cmd::Quit);
                    self.step = 3;
                }
                _ => {}
            }
            return;
        }
        // REC_GUI_SELFTEST=zoom: double-click the toolbar twice (the settings
        // window's with --settings) and print the window's frame and its
        // screen's before, between and after.
        if std::env::var("REC_GUI_SELFTEST").as_deref() == Ok("zoom") {
            let Some(w) = app.settings_win.as_ref().or(app.main.as_ref()).map(|w| w.window.clone()) else { return };
            // Clicks 0.3 s apart (egui's own limit, under macOS's 0.5 s), then
            // the window settles.
            let at = 2.0 + [0.0, 0.1, 0.2, 0.4, 0.5][self.step as usize % 5] + (self.step / 5) as f64 * 2.0;
            if t < at {
                return;
            }
            match self.step % 5 {
                0 => println!("selftest: [window, screen]={:?} occluded={}", macos::frames(&w), macos::is_occluded(&w)),
                n => {
                    let hit = macos::post_title_click(&w, theme::TOOLBAR_H as f64, n % 2 == 1, (n as isize + 1) / 2);
                    if n == 1 {
                        println!("selftest: click lands on {hit:?}");
                    }
                }
            }
            self.step += 1;
            if self.step > 10 {
                push(Cmd::Quit);
            }
            return;
        }
        // REC_GUI_SELFTEST=separate: record about 3 s with the settings as
        // saved (the files option among them) and list the files written.
        if std::env::var("REC_GUI_SELFTEST").as_deref() == Ok("separate") {
            match self.step {
                0 if t > 2.0 => {
                    push(Cmd::ToggleRecording);
                    self.step = 1;
                }
                1 if t > 5.0 => {
                    println!("selftest: recording={} error={:?}", app.st.recording.is_some(), app.st.error);
                    push(Cmd::ToggleRecording);
                    self.step = 2;
                }
                2 if !app.st.finishing && app.st.recording.is_none() => {
                    let files = app.st.last_file.as_deref().map(crate::separate::recording_files).unwrap_or_default();
                    println!("selftest: saved={:?} files={files:?} error={:?}", app.st.last_file, app.st.error);
                    push(Cmd::Quit);
                    self.step = 3;
                }
                _ => {}
            }
            return;
        }
        // REC_GUI_SELFTEST=levels (with REC_TEST_PATTERN, whose beeps are the
        // system audio): move the system fader while recording, from 0 dB to
        // -12 dB, muted, then 0 dB again, and save the replay buffer.
        // scripts/levelcheck.py checks that both files follow the fader.
        if std::env::var("REC_GUI_SELFTEST").as_deref() == Ok("levels") {
            let s = &mut app.st.settings;
            let mut set = |db: f32, muted: bool| {
                (s.system_gain_db, s.system_muted) = (db, muted);
                println!("selftest: system fader {db} dB muted={muted} t={t:.2}");
            };
            match self.step {
                0 if t > 2.0 => {
                    push(Cmd::ToggleRecording);
                    self.step = 1;
                }
                1 if t > 4.5 => {
                    set(-12.0, false);
                    self.step = 2;
                }
                2 if t > 6.5 => {
                    set(-12.0, true);
                    self.step = 3;
                }
                3 if t > 8.5 => {
                    set(0.0, false);
                    self.step = 4;
                }
                4 if t > 10.5 => {
                    push(Cmd::ToggleRecording);
                    self.step = 5;
                }
                5 if !app.st.finishing && app.st.recording.is_none() => {
                    println!("selftest: saved={:?} error={:?}", app.st.last_file, app.st.error);
                    push(Cmd::SaveReplay);
                    self.step = 6;
                }
                6 if app.st.notice.is_some() || app.st.error.is_some() || t > 25.0 => {
                    println!("selftest: replay saved={:?} error={:?}", app.st.last_file, app.st.error);
                    push(Cmd::Quit);
                    self.step = 7;
                }
                _ => {}
            }
            return;
        }
        match self.step {
            0 if t > 3.0 => {
                println!("selftest: idle preview session={} frame_shown={}", app.st.preview.is_some(), app.st.frames_shown > 0);
                app.st.frames_shown = 0;
                push(Cmd::ToggleRecording);
                self.step = 1;
            }
            1 if t > 4.0 => {
                println!("selftest: recording={} error={:?}", app.st.recording.is_some(), app.st.error);
                push(Cmd::TogglePause);
                self.step = 2;
            }
            2 if t > 5.5 => {
                println!("selftest: paused={}", app.st.is_paused());
                push(Cmd::TogglePause);
                self.step = 3;
            }
            3 if t > 8.0 => {
                println!("selftest: preview during recording frame_shown={}", app.st.frames_shown > 0);
                println!(
                    "selftest: {} recorded={:.2}s wall={:.2}s",
                    app.menubar.as_ref().map_or_else(|| shot::title_says(None, true), |m| shot::title_says(m.title().as_deref(), m.has_icon())),
                    app.st.recording.as_ref().map_or(0.0, |s| s.recorded_secs()),
                    app.st.recording.as_ref().map_or(0.0, |s| s.started.elapsed().as_secs_f64())
                );
                push(Cmd::ToggleRecording);
                self.step = 4;
            }
            4 if !app.st.finishing && app.st.recording.is_none() => {
                println!("selftest: saved={:?} error={:?}", app.st.last_file, app.st.error);
                push(Cmd::ShowSettings);
                self.step = 5;
            }
            5 if t > 9.0 && app.st.preview.is_some() => {
                // Move and restyle the overlay: must apply live, not restart.
                self.session_before = app.st.preview.as_ref().map(|s| s.started);
                app.st.settings.pip_place = crate::compose::Place::At([0.3, 0.4]);
                app.st.settings.pip_shape = crate::compose::Shape::Squircle;
                // Warm the camera's picture: also live.
                if let Some((_, name)) = app.st.camera_in_use.clone() {
                    let mut look = app.st.settings.look(&name);
                    look.adjust.temperature = 4000.0;
                    look.adjust.sharpness = -1.0;
                    app.st.settings.set_look(&name, look);
                }
                self.step = 6;
            }
            6 if t > 10.0 => {
                let now = app.st.preview.as_ref().map(|s| s.started);
                println!(
                    "selftest: overlay change live={} applied={}",
                    now.is_some() && now == self.session_before,
                    app.st.pip_applied.as_ref() == Some(&app.st.settings.pip_spec())
                );
                let look = app.st.camera_in_use.as_ref().map(|(_, name)| app.st.settings.look(name).adjust);
                println!(
                    "selftest: camera adjust live={} applied={}",
                    now.is_some() && now == self.session_before,
                    look.is_some_and(|a| !a.is_neutral() && app.st.adjust_applied == Some(a))
                );
                println!(
                    "selftest: settings window={} preview_restarted={}",
                    app.settings_win.is_some(),
                    app.st.preview.is_some()
                );
                app.hide_main();
                println!("selftest: after close preview_session={}", app.st.preview.is_some());
                push(Cmd::Quit);
                self.step = 7;
            }
            _ => {}
        }
    }
}

pub fn run(start_recording: bool, settings: bool, window: Option<u32>) -> Result<()> {
    use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
    unsafe {
        libc::signal(libc::SIGINT, on_sigint as *const () as usize);
        libc::signal(libc::SIGTERM, on_sigterm as *const () as usize);
        libc::signal(libc::SIGHUP, on_sigterm as *const () as usize);
    }
    record::install_pause_signals();
    let reopened = updater::reopened();
    QUIET.store(reopened.is_some(), Ordering::SeqCst);
    let el = EventLoop::<()>::with_user_event()
        .with_activate_ignoring_other_apps(!background())
        // A regular app: Dock icon (support/AppIcon.icns) and a menu bar.
        .with_activation_policy(ActivationPolicy::Regular)
        .with_default_menu(false)
        .build()?;
    let _ = PROXY.set(Mutex::new(el.create_proxy()));
    dock::install();
    // Before anything is read or saved.
    let mut shell = arrival::Shell::new(arrival::Arrival::real(), Box::new(move |ready, arrival| {
        let mut app = App::new(ready, arrival, start_recording);
        app.st.settings.window = window;
        app.reopened = reopened;
        if settings {
            push(Cmd::ShowSettings);
        }
        app
    }))?;
    el.run_app(&mut shell)?;
    let _ = std::fs::remove_file(record::pidfile_path());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// macOS asks the person as soon as its lists are asked for without the
    /// permission, and a build that is new each time never has it.
    #[test]
    fn nothing_is_listed_without_permission_or_for_a_script() {
        use std::cell::Cell;
        for (allowed, scripted, times) in [(false, false, 0), (false, true, 0), (true, true, 0), (true, false, 1)] {
            let asked = Cell::new(0);
            let found = listed(may_list(allowed, scripted), || {
                asked.set(asked.get() + 1);
                Ok(vec![1])
            });
            assert_eq!((asked.get(), found.len()), (times, times), "allowed {allowed}, scripted {scripted}");
        }
        // And there is no way around it.
        let code = include_str!("mod.rs").split("#[cfg(test)]\nmod tests").next().unwrap();
        let calls: Vec<&str> = code.lines().filter(|l| ["screen::displays", "screen::windows"].iter().any(|w| l.contains(w))).collect();
        assert!(calls.len() == 3 && calls.iter().all(|l| l.contains("listed(")), "{calls:#?}");
        // Nor is the microphone asked for but by `ask_for_mic`.
        assert_eq!(include_str!("interview.rs").matches("tcc::request_all(").count(), 1);
    }

    /// The preview and a recording look for the screen as they always did.
    #[test]
    fn with_permission_the_screen_is_looked_for_as_before() {
        let asked = std::cell::Cell::new(0);
        let list = |r: Result<Vec<i32>>| {
            asked.set(asked.get() + 1);
            r
        };
        assert_eq!(listed(true, || list(Ok(vec![2, 1]))), [2, 1], "in the same order");
        assert!(listed(true, || list(Err(anyhow::anyhow!("no answer")))).is_empty());
        assert_eq!(asked.get(), 2);
        // Also in a script's window, which may record a real screen.
        let code = include_str!("mod.rs").split("#[cfg(test)]\nmod tests").next().unwrap();
        let options = code.split("fn options(&mut self").nth(1).unwrap().split("\n    }\n").next().unwrap();
        assert!(options.contains("listed(screen_allowed(), crate::screen::displays)"));
    }

    /// Pressing Record says what is missing, and has the button for it.
    #[test]
    fn without_permission_a_recording_says_so_and_offers_to_ask() {
        // Before it looks for a screen, which would only say that there is none.
        let prepare = include_str!("../main.rs").split("pub fn prepare(").nth(1).unwrap();
        assert!(prepare.find("check_permissions(").unwrap() < prepare.find("screen::displays()").unwrap());
        let e = record::MissingPermissions(vec!["Screen & System Audio Recording"]).into();
        let (says, button) = start_error("Could not start recording", &e);
        assert!(button && says.contains(t("Request Permissions")) && says.contains(t("Screen & System Audio Recording")), "{says}");
        let code = include_str!("mod.rs").split("#[cfg(test)]\nmod tests").next().unwrap();
        let start = code.split("fn start_recording(&mut self)").nth(1).unwrap().split("\n    }\n").next().unwrap();
        assert!(start.contains("self.options(Some(&file))") && start.contains("permissions_missing = missing"));
        assert!(include_str!("ui.rs").contains("st.permissions_missing && ui.button(t(\"Request Permissions\"))"));
    }

    /// Another source, or turning off a microphone without permission, takes
    /// back the error of a capture that failed; nothing else does.
    #[test]
    fn other_settings_take_back_a_failed_captures_error() {
        let old = Settings { window: Some(5), mic_enabled: true, ..Default::default() };
        let failed = ("Preview stopped".to_string(), old.capture_key());
        let is = |now: Settings, error: Option<&str>| outdated(Some(&failed), error, &now);
        let shown = Some("Preview stopped");
        assert!(is(Settings { window: None, ..old.clone() }, shown));
        assert!(is(Settings { mic_enabled: false, ..old.clone() }, shown));
        assert!(!is(old.clone(), shown), "the same settings would fail again");
        assert!(!is(Settings { mic_gain_db: 3.0, ..old.clone() }, shown), "no part of the capture");
        assert!(!is(Settings { window: None, ..old.clone() }, Some("Recording failed")), "another error");
        assert!(!is(Settings { window: None, ..old.clone() }, None));
        assert!(!outdated(None, shown, &old));
    }

    #[test]
    fn an_update_keeps_the_same_display() {
        // macOS lists the external display first, the main one second.
        let listed = [2, 1, 3];
        assert_eq!(number_from_listed(&listed, 1), 2, "still the external one");
        assert_eq!(number_from_listed(&listed, 2), 1, "still the main one");
        assert_eq!(number_from_listed(&listed, 3), 3);
        assert_eq!(number_from_listed(&listed, 4), 4, "not connected");
        assert_eq!(number_from_listed(&[1], 1), 1);
    }

    #[test]
    fn a_display_keeps_its_identity() {
        let (external, laptop, tv) = (7, 1, 9);
        let listed = [external, laptop, tv];
        assert_eq!(find_display(&listed, &listed, 1, None), Some((1, external)));
        // The external one is unplugged: number 1 is the laptop's now, and
        // that isn't what was picked.
        assert_eq!(find_display(&[laptop, tv], &listed, 1, Some((1, external))), None);
        assert_eq!(find_display(&[laptop, tv], &[laptop, tv], 1, Some((1, external))), None, "also with a fresh list");
        // The others only change their numbers.
        assert_eq!(find_display(&[laptop, tv], &listed, 3, Some((3, tv))), Some((2, tv)));
        // Back again, in another order.
        assert_eq!(find_display(&[laptop, external], &listed, 1, Some((1, external))), Some((2, external)));
        // Picking another one from the list replaces it.
        assert_eq!(find_display(&[laptop, tv], &[laptop, tv], 2, Some((1, external))), Some((2, tv)));
        assert_eq!(find_display(&[laptop], &[laptop], 4, None), None);
        assert_eq!(find_display(&[], &[], 0, None), None);
        // The setting follows it: gone, back in another place, then picked anew.
        assert_eq!(new_number(&[laptop, tv], 1, Some((1, external))), Some(0));
        assert_eq!(find_display(&[laptop, tv], &[laptop, tv], 0, Some((0, external))), None);
        assert_eq!(new_number(&[laptop, tv, external], 0, Some((0, external))), Some(3));
        assert_eq!(new_number(&[laptop, tv], 2, Some((1, external))), None);
        assert_eq!(new_number(&[], 1, Some((1, external))), None, "the list couldn't be read");
    }

    #[test]
    fn talking_while_muted_is_told_once() {
        let run = |levels: &[(f32, f32)]| {
            let (mut t, mut told) = (0.0, 0);
            for &(db, secs) in levels {
                for _ in 0..(secs * 10.0) as usize {
                    let (next, tell) = muted_talk(t, db, 0.1);
                    t = next;
                    told += tell as u32;
                }
            }
            told
        };
        assert_eq!(run(&[(-60.0, 60.0)]), 0, "a quiet room");
        assert_eq!(run(&[(-20.0, 0.5), (-60.0, 5.0), (-10.0, 1.0), (-60.0, 5.0)]), 0, "a cough, then a door");
        assert_eq!(run(&[(-30.0, 1.5), (-60.0, 0.6), (-30.0, 2.0)]), 1, "talking with a pause");
        assert_eq!(run(&[(-30.0, 60.0)]), 1, "not again and again");
    }

    #[test]
    fn missing_permissions_banner_points_at_its_button() {
        let e = anyhow::Error::from(record::MissingPermissions(vec!["Screen & System Audio Recording", "Microphone"]));
        // The CLI keeps telling people to run `openwhy permissions --request`.
        assert!(format!("{e:#}").contains("run `openwhy permissions --request`"));
        let (msg, missing) = start_error("Preview unavailable", &e);
        assert!(missing);
        assert_eq!(
            msg,
            "Preview unavailable: OpenWhy needs permission for Screen & System Audio Recording, Microphone. Click Request Permissions, then allow OpenWhy when macOS asks or in System Settings > Privacy & Security."
        );
        let (msg, missing) = start_error("Preview unavailable", &anyhow::anyhow!("no displays"));
        assert!(!missing);
        assert_eq!(msg, "Preview unavailable: no displays");
    }
}
