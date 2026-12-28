//! ScreenCaptureKit: display video, system audio, and microphone.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_core_graphics::{CGDisplayCopyDisplayMode, CGDisplayMode, CGMainDisplayID, kCGColorSpaceSRGB, kCGDisplayStreamYCbCrMatrix_ITU_R_709_2};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::CVPixelBuffer;
use objc2_foundation::{NSArray, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString};
use objc2_screen_capture_kit::*;
use dispatch2::DispatchQueue;

use crate::record::Shared;
use crate::util::*;
use crate::writer::AudioKind;

pub struct DisplayInfo {
    pub id: u32,
    /// Its place in macOS's own list, from 1. The app numbered displays by that
    /// up to 0.1.3.
    pub listed: usize,
    pub points: (i64, i64),
    pub pixels: (usize, usize),
    pub display: Retained<SCDisplay>,
}

fn shareable_content() -> Result<Retained<SCShareableContent>> {
    let (tx, rx) = mpsc::channel();
    let block = RcBlock::new(move |content: *mut SCShareableContent, err: *mut NSError| {
        let r = if let Some(c) = unsafe { Retained::retain(content) } {
            Ok(SendBox(c))
        } else {
            let msg = unsafe { err.as_ref() }
                .map(|e| e.localizedDescription().to_string())
                .unwrap_or_else(|| "unknown error".into());
            Err(msg)
        };
        let _ = tx.send(r);
    });
    unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&block) };
    match rx.recv_timeout(Duration::from_secs(15)) {
        Ok(Ok(c)) => Ok(c.0),
        Ok(Err(e)) => bail!(
            "ScreenCaptureKit refused: {e}\n  -> grant Screen & System Audio Recording to OpenWhy (see `openwhy permissions`)"
        ),
        Err(_) => bail!("timed out waiting for ScreenCaptureKit shareable content"),
    }
}

/// The connected displays, the main one first: their numbers in the app and
/// for `--display` count from 1 in this order. macOS lists them in an order
/// of its own, where the main one can be anywhere.
pub fn displays() -> Result<Vec<DisplayInfo>> {
    let content = shareable_content()?;
    let mut out = vec![];
    for (i, d) in unsafe { content.displays() }.iter().enumerate() {
        let id = unsafe { d.displayID() };
        let mode = CGDisplayCopyDisplayMode(id);
        let pixels = (
            CGDisplayMode::pixel_width(mode.as_deref()),
            CGDisplayMode::pixel_height(mode.as_deref()),
        );
        let points = unsafe { (d.width() as i64, d.height() as i64) };
        out.push(DisplayInfo { id, listed: i + 1, points, pixels, display: d });
    }
    let main = CGMainDisplayID();
    out.sort_by_key(|d| d.id != main);
    Ok(out)
}

pub struct WindowInfo {
    pub id: u32,
    pub app: String,
    /// The owning app's bundle ID (empty for a bare process).
    pub bundle_id: String,
    /// The owning app's process ID.
    pub pid: i32,
    pub title: String,
    /// Size in points.
    pub size: (f64, f64),
    pub window: Retained<SCWindow>,
}

/// On-screen, normal-layer windows that have a title or an owning app.
pub fn windows() -> Result<Vec<WindowInfo>> {
    let content = shareable_content()?;
    let mut out = vec![];
    for w in unsafe { content.windows() }.iter() {
        unsafe {
            if !w.isOnScreen() || w.windowLayer() != 0 {
                continue;
            }
            let owner = w.owningApplication();
            let app = owner.as_ref().map(|a| a.applicationName().to_string()).unwrap_or_default();
            let bundle_id = owner.as_ref().map(|a| a.bundleIdentifier().to_string()).unwrap_or_default();
            let pid = owner.as_ref().map(|a| a.processID()).unwrap_or(0);
            let title = w.title().map(|t| t.to_string()).unwrap_or_default();
            let f = w.frame();
            if (app.is_empty() && title.is_empty()) || f.size.width < 40.0 || f.size.height < 40.0 {
                continue;
            }
            out.push(WindowInfo { id: w.windowID(), app, bundle_id, pid, title, size: (f.size.width, f.size.height), window: w });
        }
    }
    Ok(out)
}

/// Find a window by numeric ID, or case-insensitive substring of
/// "<app> <title>". Prefers the largest match.
pub fn find_window(sel: &str) -> Result<WindowInfo> {
    let ws = windows()?;
    if let Ok(id) = sel.parse::<u32>() {
        if let Some(w) = ws.into_iter().find(|w| w.id == id) {
            return Ok(w);
        }
        eprintln!("rec: no on-screen window with id {id} (see `openwhy devices`)");
        bail!("{}", crate::i18n::t("the window is closed or not on screen"));
    }
    let lower = sel.to_lowercase();
    ws.into_iter()
        .filter(|w| format!("{} {}", w.app, w.title).to_lowercase().contains(&lower))
        .max_by(|a, b| (a.size.0 * a.size.1).total_cmp(&(b.size.0 * b.size.1)))
        .ok_or_else(|| anyhow!("no on-screen window matches {sel:?} (see `openwhy devices`)"))
}

/// A display or a window to move the capture to, by ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Display(u32),
    Window(u32),
}

impl Pick {
    /// Look it up. Asks ScreenCaptureKit, so not for the main thread.
    pub fn find(self) -> Result<Target> {
        match self {
            Pick::Window(id) => match windows()?.into_iter().find(|w| w.id == id && w.pid != std::process::id() as i32) {
                Some(w) => Ok(Target::Window(w)),
                None => bail!("{}", crate::i18n::t("the window is closed or not on screen")),
            },
            Pick::Display(id) => match displays()?.into_iter().find(|d| d.id == id) {
                Some(d) => Ok(Target::Display(d, None)),
                None => bail!("{}", crate::i18n::t("the display is not connected or not awake")),
            },
        }
    }
}

/// A window in the window server's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub id: u32,
    pub app: String,
    pub title: String,
}

impl Listed {
    pub fn label(&self) -> String {
        window_label(&self.app, &self.title)
    }
}

/// A window in the pickers.
pub fn window_label(app: &str, title: &str) -> String {
    format!("{app} — {title}")
}

/// Other apps' titled windows on screen, by app. Asks the window server
/// directly: a few milliseconds, where ScreenCaptureKit can take seconds, so
/// a menu can wait for it. Titles need the Screen Recording permission.
pub fn list_windows() -> Vec<Listed> {
    use objc2_core_foundation::{CFArray, CFString};
    use objc2_core_graphics::*;
    let options = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(options, 0) else { return vec![] };
    // SAFETY: the list is an array of dictionaries with string keys, which
    // are toll-free bridged.
    let list: &NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { &*(&*list as *const CFArray as *const NSArray<NSDictionary<NSString, AnyObject>>) };
    let me = std::process::id() as i64;
    let mut out = vec![];
    for w in list.iter() {
        // SAFETY: CFString and NSString are toll-free bridged.
        let get = |key: &CFString| w.objectForKey(unsafe { &*(key as *const CFString as *const NSString) });
        let num = |key| get(key).and_then(|v| v.downcast::<NSNumber>().ok()).map(|n| n.longLongValue());
        let text = |key| get(key).and_then(|v| v.downcast::<NSString>().ok()).map(|s| s.to_string()).unwrap_or_default();
        // SAFETY: constants of the framework.
        let (id, layer, pid, app, title) =
            unsafe { (num(kCGWindowNumber), num(kCGWindowLayer), num(kCGWindowOwnerPID), text(kCGWindowOwnerName), text(kCGWindowName)) };
        let Some(id) = id.and_then(|i| u32::try_from(i).ok()) else { continue };
        if layer == Some(0) && pid != Some(me) && !title.is_empty() {
            out.push(Listed { id, app, title });
        }
    }
    out.sort_by_key(|w| (w.app.to_lowercase(), w.title.to_lowercase(), w.id));
    out
}

pub enum Target {
    /// A display, optionally cropped to a region (points, top-left origin).
    Display(DisplayInfo, Option<objc2_core_foundation::CGRect>),
    Window(WindowInfo),
}

impl Target {
    pub fn pick(&self) -> Pick {
        match self {
            Target::Display(d, _) => Pick::Display(d.id),
            Target::Window(w) => Pick::Window(w.id),
        }
    }

    pub fn is_window(&self) -> bool {
        matches!(self, Target::Window(_))
    }

    /// The size of its frames.
    pub fn pixels(&self, hide: &Hide) -> Result<(usize, usize)> {
        Ok(pixels(&self.filter(hide)?.0))
    }

    /// What a picture of it shows, without OpenWhy's own windows and `hide`.
    pub fn content(&self, hide: &Hide) -> Result<Retained<SCContentFilter>> {
        Ok(self.filter(hide)?.0)
    }

    /// Its filter, and a display's with the plan it follows. OpenWhy's
    /// own windows and hidden ones must never show, so there is no capture
    /// of a display without that.
    #[allow(clippy::type_complexity)]
    fn filter(&self, hide: &Hide) -> Result<(Retained<SCContentFilter>, Option<(Retained<SCDisplay>, Plan)>)> {
        Ok(match self {
            Target::Display(d, _) => {
                let (filter, plan) = display_filter(&d.display, hide).context("listing the windows to leave out")?;
                (filter, Some((d.display.clone(), plan)))
            }
            Target::Window(w) => {
                (unsafe { SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &w.window) }, None)
            }
        })
    }

    pub fn describe(&self) -> String {
        match self {
            Target::Display(d, None) => format!("display {}", d.id),
            Target::Display(d, Some(r)) => format!(
                "display {} region {}x{}+{}+{}",
                d.id, r.size.width, r.size.height, r.origin.x, r.origin.y
            ),
            Target::Window(w) => format!("window \"{} {}\" ({})", w.app, w.title, w.id),
        }
    }
}

/// Apps and windows left out of a display capture. They stay on screen, so
/// a script or notes can be read while recording.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hide {
    /// Bundle IDs or app names (either matches, ignoring case).
    pub apps: Vec<String>,
    /// Window IDs (`openwhy devices`).
    pub windows: Vec<u32>,
}

impl Hide {
    pub fn is_empty(&self) -> bool {
        self.apps.is_empty() && self.windows.is_empty()
    }
}

/// A running app as the filter plan sees it.
struct AppRef {
    pid: i32,
    bundle_id: String,
    name: String,
}

/// A window and the process ID of its app.
struct WinRef {
    id: u32,
    pid: i32,
}

/// What a display filter leaves out: apps, by process ID, and the windows
/// of those apps that stay in the picture all the same.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Plan {
    exclude: Vec<i32>,
    keep: Vec<u32>,
    /// A hidden app isn't running: it would show from its first window until
    /// the filter names it, so `Hider` looks more often.
    absent: bool,
}

/// OpenWhy's own windows (`me`; the preview would be recorded as a hall of
/// mirrors) and the hidden apps are left out whole. ScreenCaptureKit can't
/// leave out a window of an app that is otherwise captured, so a hidden
/// window's app is left out and its other windows are kept. A window that
/// app opens later is hidden until `Hider` next looks, which errs towards
/// hiding.
fn plan(apps: &[AppRef], windows: &[WinRef], me: i32, hide: &Hide) -> Plan {
    let named = |a: &AppRef| {
        hide.apps.iter().any(|s| !s.is_empty() && (s.eq_ignore_ascii_case(&a.bundle_id) || s.eq_ignore_ascii_case(&a.name)))
    };
    let whole: Vec<i32> = apps.iter().filter(|a| a.pid == me || named(a)).map(|a| a.pid).collect();
    let absent = hide.apps.iter().any(|s| {
        !s.is_empty() && !apps.iter().any(|a| s.eq_ignore_ascii_case(&a.bundle_id) || s.eq_ignore_ascii_case(&a.name))
    });
    let mut partial: Vec<i32> =
        windows.iter().filter(|w| hide.windows.contains(&w.id) && !whole.contains(&w.pid)).map(|w| w.pid).collect();
    partial.sort_unstable();
    partial.dedup();
    let mut keep: Vec<u32> =
        windows.iter().filter(|w| partial.contains(&w.pid) && !hide.windows.contains(&w.id)).map(|w| w.id).collect();
    keep.sort_unstable();
    let mut exclude = [whole, partial].concat();
    exclude.sort_unstable();
    exclude.dedup();
    Plan { exclude, keep, absent }
}

/// A filter for `display` that leaves out OpenWhy's own windows and `hide`,
/// and the plan it follows (to tell whether a later one differs).
fn display_filter(display: &SCDisplay, hide: &Hide) -> Result<(Retained<SCContentFilter>, Plan)> {
    let content = shareable_content()?;
    unsafe {
        let apps: Vec<Retained<SCRunningApplication>> = content.applications().iter().collect();
        let windows: Vec<Retained<SCWindow>> = content.windows().iter().collect();
        let app_refs: Vec<AppRef> = apps
            .iter()
            .map(|a| AppRef { pid: a.processID(), bundle_id: a.bundleIdentifier().to_string(), name: a.applicationName().to_string() })
            .collect();
        let win_refs: Vec<WinRef> =
            windows.iter().filter_map(|w| Some(WinRef { id: w.windowID(), pid: w.owningApplication()?.processID() })).collect();
        let plan = plan(&app_refs, &win_refs, std::process::id() as i32, hide);
        let excluded: Vec<Retained<SCRunningApplication>> =
            apps.into_iter().filter(|a| plan.exclude.contains(&a.processID())).collect();
        let kept: Vec<Retained<SCWindow>> = windows.into_iter().filter(|w| plan.keep.contains(&w.windowID())).collect();
        if std::env::var_os("REC_DEBUG").is_some() {
            eprintln!("rec: debug: capture filter leaves out {} app(s), keeps {} of their windows", excluded.len(), kept.len());
        }
        let filter = SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
            SCContentFilter::alloc(),
            display,
            &NSArray::from_retained_slice(&excluded),
            &NSArray::from_retained_slice(&kept),
        );
        Ok((filter, plan))
    }
}

/// How often `Hider` looks again while a hidden app isn't running (it shows
/// until the filter names it), and otherwise: then it only finds windows a
/// hidden window's app opened, which stay hidden until it does, or a hidden
/// app that quit and started again. Each check costs about 7 ms of CPU
/// (PERFORMANCE.md).
const HIDE_REFRESH_ABSENT: Duration = Duration::from_millis(250);
const HIDE_REFRESH: Duration = Duration::from_secs(1);

/// Keeps a display capture's hidden apps and windows current: a change from
/// `ScreenCapture::set_hide` applies at once, and while anything is hidden
/// the windows are looked at again (`HIDE_REFRESH`). The filter is only
/// replaced when its plan changes.
struct Hider {
    display: SendBox<Retained<SCDisplay>>,
    stream: SendBox<Retained<SCStream>>,
    state: Mutex<HiderState>,
    wake: Condvar,
}

struct HiderState {
    hide: Hide,
    changed: bool,
    stop: bool,
}

impl Hider {
    fn start(display: Retained<SCDisplay>, stream: &Retained<SCStream>, hide: Hide, plan: Plan) -> (Arc<Hider>, std::thread::JoinHandle<()>) {
        let h = Arc::new(Hider {
            display: SendBox(display),
            stream: SendBox(stream.clone()),
            state: Mutex::new(HiderState { hide, changed: false, stop: false }),
            wake: Condvar::new(),
        });
        let run = h.clone();
        let thread = std::thread::Builder::new()
            .name("rec.screen.hide".into())
            .spawn(move || run.run(plan))
            .expect("spawn the hidden-windows thread");
        (h, thread)
    }

    fn run(&self, mut applied: Plan) {
        let mut absent = applied.absent;
        loop {
            let hide = {
                let mut s = self.state.lock().unwrap();
                if !s.changed && !s.stop {
                    let wait = if absent { HIDE_REFRESH_ABSENT } else { HIDE_REFRESH };
                    s = self.wake.wait_timeout(s, wait).unwrap().0;
                }
                if s.stop {
                    return;
                }
                if !s.changed && s.hide.is_empty() {
                    continue;
                }
                s.changed = false;
                s.hide.clone()
            };
            let next = objc2::rc::autoreleasepool(|_| display_filter(&self.display.0, &hide));
            let (filter, plan) = match next {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("rec: warning: could not update hidden windows: {e:#}");
                    continue;
                }
            };
            absent = plan.absent;
            if plan == applied {
                continue;
            }
            match wait_err(|b| unsafe { self.stream.0.updateContentFilter_completionHandler(&filter, Some(b)) }) {
                Ok(()) => applied = plan,
                Err(e) => eprintln!("rec: warning: could not update hidden windows: {e:#}"),
            }
        }
    }

    fn set(&self, hide: Hide) {
        let mut s = self.state.lock().unwrap();
        if s.hide != hide {
            s.hide = hide;
            s.changed = true;
            self.wake.notify_one();
        }
    }

    fn stop(&self) {
        self.state.lock().unwrap().stop = true;
        self.wake.notify_one();
    }
}

pub struct ScreenConfig {
    pub target: Target,
    /// Left out of a display capture; ignored for a window.
    pub hide: Hide,
    pub width: usize,
    pub height: usize,
    pub fps: u32,
    pub pixel_format: u32,
    pub cursor: bool,
    pub clicks: bool,
    pub system_audio: bool,
    /// None = no mic; Some(None) = default mic; Some(Some(id)) = specific device.
    pub mic: Option<Option<String>>,
}

// SAFETY: ScreenCaptureKit's display and window objects are immutable
// descriptions, and `capture` only touches the config under its lock.
unsafe impl Send for ScreenConfig {}

pub struct Ivars {
    shared: Arc<Shared>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "RecScreenOutput"]
    #[ivars = Ivars]
    pub struct ScreenOutput;

    unsafe impl NSObjectProtocol for ScreenOutput {}

    unsafe impl SCStreamOutput for ScreenOutput {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn did_output(&self, _stream: &SCStream, sb: &CMSampleBuffer, kind: SCStreamOutputType) {
            self.handle(sb, kind);
        }
    }

    unsafe impl SCStreamDelegate for ScreenOutput {
        #[unsafe(method(stream:didStopWithError:))]
        unsafe fn did_stop(&self, _stream: &SCStream, error: &NSError) {
            let shared = &self.ivars().shared;
            if error.code() == SCStreamErrorCode::UserStopped.0 {
                // Stop Sharing in macOS's menu: it stays stopped.
                shared.stopped_by_user.store(true, Ordering::SeqCst);
                shared.fail(crate::i18n::t("screen sharing was stopped from the menu bar").into());
                return;
            }
            shared.interrupted(format!("screen capture stopped: {} [{} {}]", error.localizedDescription(), error.domain(), error.code()));
        }
    }
);

impl ScreenOutput {
    fn create(shared: Arc<Shared>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars { shared });
        unsafe { msg_send![super(this), init] }
    }

    fn handle(&self, sb: &CMSampleBuffer, kind: SCStreamOutputType) {
        unsafe {
            if !sb.is_valid() {
                return;
            }
        }
        let shared = &self.ivars().shared;
        if kind == SCStreamOutputType::Screen {
            if !frame_complete(sb) {
                return;
            }
            let Some(pb) = (unsafe { sb.image_buffer() }) else { return };
            let pts: CMTime = unsafe { sb.presentation_time_stamp() };
            let pb: objc2_core_foundation::CFRetained<CVPixelBuffer> = pb;
            shared.with(|s| s.push_screen(pts, pb));
        } else if kind == SCStreamOutputType::Audio {
            shared.with(|s| s.push_audio(AudioKind::System, sb));
        } else if kind == SCStreamOutputType::Microphone {
            shared.with(|s| s.push_audio(AudioKind::Mic, sb));
        }
    }
}

/// Only `Complete` frames carry new pixels; idle/blank/suspended do not.
fn frame_complete(sb: &CMSampleBuffer) -> bool {
    unsafe {
        let Some(arr) = sb.sample_attachments_array(false) else { return false };
        let arr: &NSArray<NSDictionary<NSString, AnyObject>> =
            &*(&*arr as *const objc2_core_foundation::CFArray as *const NSArray<NSDictionary<NSString, AnyObject>>);
        let Some(info) = arr.firstObject() else { return false };
        let Some(status) = info.objectForKey(SCStreamFrameInfoStatus) else { return false };
        let Ok(n) = status.downcast::<NSNumber>() else { return false };
        n.integerValue() == SCFrameStatus::Complete.0
    }
}

pub struct ScreenCapture {
    stream: Retained<SCStream>,
    conf: Retained<SCStreamConfiguration>,
    _output: Retained<ScreenOutput>,
    _queues: Vec<dispatch2::DispatchRetained<DispatchQueue>>,
    /// Display captures only.
    hider: Option<(Arc<Hider>, std::thread::JoinHandle<()>)>,
}

unsafe impl Send for ScreenCapture {}

impl ScreenCapture {
    pub fn start(cfg: &ScreenConfig, shared: Arc<Shared>) -> Result<Self> {
        unsafe {
            let conf = SCStreamConfiguration::new();
            if let Target::Display(_, Some(region)) = &cfg.target {
                conf.setSourceRect(*region);
            }
            let (filter, display_plan) = cfg.target.filter(&cfg.hide)?;
            conf.setWidth(cfg.width);
            conf.setHeight(cfg.height);
            // Slightly under the frame period, so capture jitter never makes
            // ScreenCaptureKit skip a frame the pacer needs (as OBS does).
            conf.setMinimumFrameInterval(CMTime::new(9, cfg.fps as i32 * 10));
            conf.setPixelFormat(cfg.pixel_format);
            conf.setQueueDepth(8);
            conf.setShowsCursor(cfg.cursor);
            conf.setShowMouseClicks(cfg.clicks);
            conf.setScalesToFit(true);
            conf.setPreservesAspectRatio(true);
            conf.setCaptureResolution(SCCaptureResolutionType::Best);
            conf.setColorSpaceName(kCGColorSpaceSRGB);
            if cfg.pixel_format == PIX_420V {
                conf.setColorMatrix(kCGDisplayStreamYCbCrMatrix_ITU_R_709_2);
            }
            conf.setCapturesAudio(cfg.system_audio);
            conf.setSampleRate(48000);
            conf.setChannelCount(2);
            conf.setExcludesCurrentProcessAudio(true);
            if let Some(dev) = &cfg.mic {
                conf.setCaptureMicrophone(true);
                if let Some(id) = dev {
                    conf.setMicrophoneCaptureDeviceID(Some(&NSString::from_str(id)));
                }
            }

            let output = ScreenOutput::create(shared);
            let delegate = ProtocolObject::from_ref(&*output);
            let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &conf, Some(delegate));
            let out_proto: &ProtocolObject<dyn SCStreamOutput> = ProtocolObject::from_ref(&*output);
            let vq = DispatchQueue::new("rec.screen.video", None);
            let aq = DispatchQueue::new("rec.screen.audio", None);
            let mq = DispatchQueue::new("rec.screen.mic", None);
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(out_proto, SCStreamOutputType::Screen, Some(&vq))
                .map_err(|e| anyhow!("add screen output: {}", e.localizedDescription()))?;
            if cfg.system_audio {
                stream
                    .addStreamOutput_type_sampleHandlerQueue_error(out_proto, SCStreamOutputType::Audio, Some(&aq))
                    .map_err(|e| anyhow!("add audio output: {}", e.localizedDescription()))?;
            }
            if cfg.mic.is_some() {
                stream
                    .addStreamOutput_type_sampleHandlerQueue_error(out_proto, SCStreamOutputType::Microphone, Some(&mq))
                    .map_err(|e| anyhow!("add microphone output: {}", e.localizedDescription()))?;
            }
            wait_err(|b| stream.startCaptureWithCompletionHandler(Some(b)))
                .context("starting screen capture")?;
            let hider = display_plan.map(|(display, plan)| Hider::start(display, &stream, cfg.hide.clone(), plan));
            Ok(ScreenCapture { stream, conf, _output: output, _queues: vec![vq, aq, mq], hider })
        }
    }

    /// Change the hidden apps and windows of a running display capture
    /// (nothing for a window capture). It applies within a frame or two.
    pub fn set_hide(&self, hide: Hide) {
        if let Some((h, _)) = &self.hider {
            h.set(hide);
        }
    }

    /// Move the running capture from `cfg.target` to another display or
    /// window, without a gap in the sound, and put it in `cfg`. `base` is the
    /// pixel format the session's file began with. If it fails, the capture
    /// stays where it was.
    pub fn switch(&mut self, cfg: &mut ScreenConfig, to: Target, base: u32, shared: &Shared) -> Result<()> {
        let (filter, plan) = to.filter(&cfg.hide)?;
        let size = pixels(&filter);
        let format = if to.is_window() { PIX_BGRA } else { base };
        // Before the filter changes, or it could put the old one back.
        self.stop_hider();
        get_ready(shared, size, to.is_window());
        if let Err(e) = self.apply(&filter, size, format, None) {
            let region = if let Target::Display(_, r) = &cfg.target { *r } else { None };
            let back = cfg.target.filter(&cfg.hide).and_then(|(filter, plan)| {
                self.apply(&filter, (cfg.width, cfg.height), cfg.pixel_format, region)?;
                Ok(plan)
            });
            match back {
                Ok(plan) => self.start_hider(plan, &cfg.hide),
                // Never on the wrong source: stop, and start again on the old
                // one.
                Err(b) => {
                    let _ = unsafe { wait_err(|b| self.stream.stopCaptureWithCompletionHandler(Some(b))) };
                    shared.interrupted(format!("screen capture stopped: {b:#}"));
                }
            }
            shared.with(|s| s.release_screen(None));
            return Err(e);
        }
        self.start_hider(plan, &cfg.hide);
        shared.with(|s| s.release_screen(Some(to.is_window())));
        (cfg.width, cfg.height, cfg.pixel_format, cfg.target) = (size.0, size.1, format, to);
        Ok(())
    }

    fn apply(&self, filter: &SCContentFilter, (w, h): (usize, usize), format: u32, region: Option<objc2_core_foundation::CGRect>) -> Result<()> {
        unsafe {
            self.conf.setWidth(w);
            self.conf.setHeight(h);
            self.conf.setPixelFormat(format);
            // Empty = all of it.
            self.conf.setSourceRect(region.unwrap_or_default());
            if format == PIX_420V {
                self.conf.setColorMatrix(kCGDisplayStreamYCbCrMatrix_ITU_R_709_2);
            }
            wait_err(|b| self.stream.updateContentFilter_completionHandler(filter, Some(b))).context("switching the capture")?;
            wait_err(|b| self.stream.updateConfiguration_completionHandler(&self.conf, Some(b))).context("switching the capture")
        }
    }

    fn start_hider(&mut self, plan: Option<(Retained<SCDisplay>, Plan)>, hide: &Hide) {
        self.hider = plan.map(|(display, plan)| Hider::start(display, &self.stream, hide.clone(), plan));
    }

    fn stop_hider(&mut self) {
        if let Some((h, thread)) = self.hider.take() {
            h.stop();
            let _ = thread.join();
        }
    }

    /// Record another microphone (None = the system default) without a
    /// restart.
    pub fn set_mic(&self, id: Option<&str>) -> Result<()> {
        unsafe {
            self.conf.setMicrophoneCaptureDeviceID(id.map(NSString::from_str).as_deref());
            wait_err(|b| self.stream.updateConfiguration_completionHandler(&self.conf, Some(b))).context("switching the microphone")
        }
    }

    pub fn stop(&mut self) -> Result<()> {
        self.stop_hider();
        unsafe { wait_err(|b| self.stream.stopCaptureWithCompletionHandler(Some(b))) }
    }
}

/// What a filter shows, in pixels. Even, for Y'CbCr.
fn pixels(filter: &SCContentFilter) -> (usize, usize) {
    let (size, scale) = unsafe { (filter.contentRect().size, filter.pointPixelScale() as f64) };
    let px = |v: f64| ((v * scale) as usize & !1).max(2);
    (px(size.width), px(size.height))
}

/// Get the file ready for a source with frames of `size`, a `window` or not,
/// and hold its picture until the capture has moved there.
pub fn get_ready(shared: &Shared, size: (usize, usize), window: bool) {
    let mut missing = None;
    shared.with(|s| missing = Some(s.missing_tools(size, window)));
    // Outside the lock, which the pacer and the capture need.
    let Some(tools) = missing.map(|m| m.make()) else { return };
    shared.with(|s| {
        s.set_tools(tools);
        s.hold_screen(size);
    });
}

impl Drop for ScreenCapture {
    fn drop(&mut self) {
        if let Some((h, _)) = &self.hider {
            h.stop();
        }
    }
}

pub fn wait_err(f: impl FnOnce(&block2::DynBlock<dyn Fn(*mut NSError)>)) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let block = RcBlock::new(move |err: *mut NSError| {
        let r = match unsafe { err.as_ref() } {
            None => Ok(()),
            Some(e) => Err(format!("{} [{} {}]", e.localizedDescription(), e.domain(), e.code())),
        };
        let _ = tx.send(r);
    });
    f(&block);
    match rx.recv_timeout(Duration::from_secs(15)) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => bail!("{e}"),
        Err(_) => bail!("timed out"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(pid: i32, bundle_id: &str, name: &str) -> AppRef {
        AppRef { pid, bundle_id: bundle_id.into(), name: name.into() }
    }

    fn apps() -> Vec<AppRef> {
        vec![app(1, "io.github.sean0407.openwhy", "OpenWhy"), app(2, "com.apple.Notes", "Notes"), app(3, "com.google.Chrome", "Google Chrome")]
    }

    fn windows() -> Vec<WinRef> {
        // OpenWhy 10; Notes 20, 21; Chrome 30, 31, 32.
        [(10, 1), (20, 2), (21, 2), (30, 3), (31, 3), (32, 3)].into_iter().map(|(id, pid)| WinRef { id, pid }).collect()
    }

    #[test]
    fn rec_itself_is_always_left_out() {
        assert_eq!(plan(&apps(), &windows(), 1, &Hide::default()), Plan { exclude: vec![1], keep: vec![], absent: false });
    }

    #[test]
    fn apps_hide_by_bundle_id_or_name_ignoring_case() {
        for sel in ["com.apple.notes", "Notes", "NOTES"] {
            let hide = Hide { apps: vec![sel.into()], windows: vec![] };
            assert_eq!(plan(&apps(), &windows(), 1, &hide), Plan { exclude: vec![1, 2], keep: vec![], absent: false }, "{sel}");
        }
        let hide = Hide { apps: vec!["Note".into(), String::new()], windows: vec![] };
        let p = plan(&apps(), &windows(), 1, &hide);
        assert_eq!(p.exclude, vec![1], "no partial names, and a blank matches nothing");
        assert!(p.absent, "\"Note\" isn't running");
    }

    #[test]
    fn a_hidden_window_keeps_its_apps_other_windows() {
        let hide = Hide { apps: vec![], windows: vec![31] };
        assert_eq!(plan(&apps(), &windows(), 1, &hide), Plan { exclude: vec![1, 3], keep: vec![30, 32], absent: false });
        let both = Hide { apps: vec![], windows: vec![31, 32] };
        assert_eq!(plan(&apps(), &windows(), 1, &both), Plan { exclude: vec![1, 3], keep: vec![30], absent: false });
    }

    #[test]
    fn a_window_of_a_hidden_app_needs_nothing_more() {
        let hide = Hide { apps: vec!["Notes".into()], windows: vec![20] };
        assert_eq!(plan(&apps(), &windows(), 1, &hide), Plan { exclude: vec![1, 2], keep: vec![], absent: false });
    }

    #[test]
    fn closed_windows_and_quit_apps_change_nothing_but_are_watched_for() {
        let hide = Hide { apps: vec!["com.example.gone".into()], windows: vec![99] };
        assert_eq!(plan(&apps(), &windows(), 1, &hide), Plan { exclude: vec![1], keep: vec![], absent: true });
    }
}
