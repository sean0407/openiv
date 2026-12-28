//! Pictures of what they show on the screen, for Claude: of a window, an area
//! or a whole display, when the person asks for one, or, if they turn that
//! on, when it changes. Pictures are never saved, and OpenWhy's own windows
//! are never in one.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use objc2::AnyThread;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImageCompressionFactor};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::{NSDataBase64EncodingOptions, NSDictionary, NSError, NSNumber};
use objc2_screen_capture_kit::{SCScreenshotManager, SCStreamConfiguration};

use super::coach::Ai;
use super::{Log, Phase, Wake};
use crate::screen::{Hide, Listed, Pick, Target};

/// What to take pictures of.
#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    Window(u32, String),
    /// A part of a display: x, y, width and height as fractions of it.
    Area(u32, [f64; 4]),
    Display(u32),
    /// A picture file (for tests and trials).
    File(std::path::PathBuf),
}

/// Ready to be sent.
#[derive(PartialEq)]
pub struct Picture {
    /// JPEG, in base64.
    pub data: String,
    pub size: (usize, usize),
    /// Taken because something changed, not because the person asked.
    pub auto: bool,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Picture {:?}, auto: {}", self.size, self.auto)
    }
}

impl Picture {
    /// What Claude counts for it: a token for each 28 x 28 pixels.
    pub fn tokens(&self) -> u64 {
        (self.size.0.div_ceil(28) * self.size.1.div_ceil(28)) as u64
    }
}

/// How the pictures are doing, in the interview's log.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    /// Agreed to.
    pub on: bool,
    pub busy: bool,
    /// What is watched for changes.
    pub auto: Option<Way>,
    /// Counts the changes of `auto`, and of the place that is read.
    pub turn: (usize, usize),
    pub problem: Option<String>,
    /// Claude found nothing to answer in the one the person asked for.
    pub empty: bool,
    /// For the coach to take.
    pub waiting: Option<Arc<Picture>>,
}

/// No longer than this: any Claude model takes it as it is.
const LONGEST: usize = 1568;

/// Pixels as they are shown, four bytes each: red, green, blue, nothing.
pub struct Still {
    pub rgba: Vec<u8>,
    pub size: (usize, usize),
}

/// The displays: their ID, and their size in points.
pub fn displays() -> Vec<(u32, (f64, f64))> {
    let mut ids = [0u32; 16];
    let mut n = 0;
    // SAFETY: room for 16, and it is told so.
    let r = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) };
    if r != CGError::Success {
        return vec![];
    }
    ids[..n as usize].iter().map(|id| (*id, CGDisplayBounds(*id).size)).map(|(id, s)| (id, (s.width, s.height))).collect()
}

/// The window of a call, if one is open.
pub fn guess(windows: &[Listed]) -> Option<Way> {
    let score = |w: &Listed| {
        let (app, title) = (w.app.to_lowercase(), w.title.to_lowercase());
        let meeting = ["meeting", "會議", "webinar"].iter().any(|m| title.contains(m));
        match () {
            _ if app.contains("zoom") => 2 + meeting as u32,
            _ if title.starts_with("meet ") || title.contains("google meet") => 3,
            _ if app.contains("teams") => 1 + 2 * meeting as u32,
            _ => 0,
        }
    };
    windows.iter().filter(|w| score(w) > 0).max_by_key(|w| score(w)).map(|w| Way::Window(w.id, w.label()))
}

impl Way {
    /// An image of it, `longest` pixels at most. May take a second.
    fn image(&self, longest: usize) -> Result<CFRetained<CGImage>> {
        let (target, area) = match self {
            Way::Window(id, _) => (Pick::Window(*id).find()?, None),
            Way::Display(id) => (Pick::Display(*id).find()?, None),
            Way::Area(id, a) => (Pick::Display(*id).find()?, Some(*a)),
            Way::File(path) => {
                let data = objc2_foundation::NSData::with_bytes(&std::fs::read(path)?);
                let image = NSBitmapImageRep::imageRepWithData(&data).and_then(|r| r.CGImage()).context("not a picture")?;
                // SAFETY: one that is there, and one more count of it.
                return Ok(unsafe { CFRetained::retain(std::ptr::NonNull::from(&*image)) });
            }
        };
        shoot(&target, area, longest)
    }

    pub fn still(&self, longest: usize) -> Result<Still> {
        let image = self.image(longest)?;
        let (w, h) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
        let by = (longest as f64 / w.max(h) as f64).min(1.0);
        let size = (((w as f64 * by) as usize).max(1), ((h as f64 * by) as usize).max(1));
        Ok(Still { rgba: draw(&image, size)?, size })
    }

    pub fn picture(&self, auto: bool) -> Result<Picture> {
        let image = self.image(LONGEST)?;
        let size = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
        let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image);
        // SAFETY: the key's value is a number, as it should be.
        let data = unsafe {
            let how = NSDictionary::from_retained_objects(&[NSImageCompressionFactor], &[objc2::rc::Retained::into_super(objc2::rc::Retained::into_super(objc2::rc::Retained::into_super(NSNumber::new_f64(0.85))))]);
            rep.representationUsingType_properties(NSBitmapImageFileType::JPEG, &how)
        };
        let data = data.context("the picture can't be made")?.base64EncodedStringWithOptions(NSDataBase64EncodingOptions(0)).to_string();
        Ok(Picture { data, size, auto })
    }

    /// Coarse, to tell whether it changed.
    fn print(&self) -> Result<Vec<u8>> {
        let rgba = draw(&*self.image(480)?, GRID)?;
        Ok(rgba.chunks(4).map(|p| ((p[0] as u32 + 2 * p[1] as u32 + p[2] as u32) / 4) as u8).collect())
    }
}

/// `image`, stretched to `size`.
fn draw(image: &CGImage, size: (usize, usize)) -> Result<Vec<u8>> {
    let (w, h) = size;
    let mut out = vec![0u8; w * h * 4];
    let space = CGColorSpace::new_device_rgb().context("no colors")?;
    // SAFETY: `out` has room for the pixels, and outlives the context.
    unsafe {
        let c = CGBitmapContextCreate(out.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::NoneSkipLast.0).context("no room for the picture")?;
        CGContext::set_interpolation_quality(Some(&c), CGInterpolationQuality::High);
        CGContext::draw_image(Some(&c), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)), Some(image));
    }
    Ok(out)
}

fn shoot(target: &Target, area: Option<[f64; 4]>, longest: usize) -> Result<CFRetained<CGImage>> {
    // Leaves out OpenWhy itself.
    let filter = target.content(&Hide::default())?;
    // SAFETY: plain calls.
    let rx = unsafe {
        let (all, scale) = (filter.contentRect().size, filter.pointPixelScale() as f64);
        let conf = SCStreamConfiguration::new();
        let mut size = all;
        if let Some([x, y, w, h]) = area {
            size = CGSize::new((all.width * w).max(1.0), (all.height * h).max(1.0));
            conf.setSourceRect(CGRect::new(CGPoint::new(all.width * x, all.height * y), size));
        }
        let (w, h) = (size.width * scale, size.height * scale);
        let by = (longest as f64 / w.max(h)).min(1.0);
        conf.setWidth(((w * by) as usize).max(1));
        conf.setHeight(((h * by) as usize).max(1));
        conf.setShowsCursor(false);
        let (tx, rx) = channel();
        let done = RcBlock::new(move |image: *mut CGImage, e: *mut NSError| {
            let r = match std::ptr::NonNull::new(image) {
                Some(i) => Ok(crate::util::SendBox(CFRetained::retain(i))),
                None => Err(e.as_ref().map(|e| e.localizedDescription().to_string()).unwrap_or_default()),
            };
            let _ = tx.send(r);
        });
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(&filter, &conf, Some(&done));
        rx
    };
    match rx.recv_timeout(Duration::from_secs(8)) {
        Ok(Ok(i)) => Ok(i.0),
        Ok(Err(e)) => Err(anyhow!(e)).context("the screen can't be read"),
        Err(_) => bail!("the screen can't be read"),
    }
}

const GRID: (usize, usize) = (32, 18);
/// How often it looks, and how long it waits after a picture.
const EVERY: Duration = Duration::from_secs(2);
const BETWEEN: Duration = Duration::from_secs(10);

/// Tells a new page or slide from faces that move.
#[derive(Default)]
struct Changes {
    last: Vec<u8>,
    sent: Vec<u8>,
    at: Option<Instant>,
}

/// How much of the picture differs.
fn differs(a: &[u8], b: &[u8]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 1.0;
    }
    a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 10).count() as f32 / a.len() as f32
}

impl Changes {
    /// Whether to send what looks like `now`: it is another page than the last
    /// one, and rests.
    fn see(&mut self, now: Vec<u8>, at: Instant) -> bool {
        let rests = differs(&self.last, &now) < 0.1;
        let new = differs(&self.sent, &now) > 0.12;
        self.last = now;
        let go = rests && new && self.at.is_none_or(|t| at - t >= BETWEEN);
        if go {
            (self.sent, self.at) = (self.last.clone(), Some(at));
        }
        go
    }
}

/// Take a picture for the coach, on a thread of its own.
pub fn take(log: &Arc<Mutex<Log>>, way: Way, wake: Wake) {
    let place = {
        let mut l = log.lock().unwrap();
        if !l.look.on || l.look.busy || l.phase != Phase::Listening {
            return;
        }
        (l.look.busy, l.look.empty) = (true, false);
        l.look.turn.1
    };
    let log = log.clone();
    std::thread::spawn(move || {
        let r = objc2::rc::autoreleasepool(|_| way.picture(false));
        // Not if another place was chosen meanwhile.
        if log.lock().unwrap().look.turn.1 == place {
            hand_in(&log, r);
        }
        log.lock().unwrap().look.busy = false;
        wake();
    });
}

fn hand_in(log: &Mutex<Log>, r: Result<Picture>) {
    let mut l = log.lock().unwrap();
    match r {
        // The one the person asked for goes first.
        Ok(p) if p.auto && l.look.waiting.as_ref().is_some_and(|w| !w.auto) => {}
        Ok(p) if l.phase == Phase::Listening => (l.look.waiting, l.look.problem) = (Some(Arc::new(p)), None),
        Ok(_) => {}
        Err(e) => l.look.problem = Some(e.to_string()),
    }
}

/// Watches what the person turned on, until the interview stops.
pub fn watch(log: Arc<Mutex<Log>>, stop: Arc<AtomicBool>, wake: Wake) {
    let (mut changes, mut on, mut next) = (Changes::default(), None, Instant::now());
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
        let want = {
            let mut l = log.lock().unwrap();
            if matches!(l.coach.ai, Ai::NoKey | Ai::NoCards | Ai::Limit | Ai::Stopped(_)) {
                l.look.auto = None;
            }
            l.look.auto.clone().filter(|_| l.look.on && l.phase == Phase::Listening)
        };
        if want != on {
            (changes, on, next) = (Changes::default(), want, Instant::now());
        }
        let Some(way) = on.as_ref().filter(|_| Instant::now() >= next) else { continue };
        next = Instant::now() + EVERY;
        let r = objc2::rc::autoreleasepool(|_| Ok(if changes.see(way.print()?, Instant::now()) { Some(way.picture(true)?) } else { None }));
        // Turned off in the meantime.
        if log.lock().unwrap().look.auto != on {
            continue;
        }
        match r {
            Ok(None) => log.lock().unwrap().look.problem = None,
            Ok(Some(p)) => hand_in(&log, Ok(p)),
            Err(e) => hand_in(&log, Err(e)),
        }
        wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_slide_counts_once_and_faces_dont() {
        let slide = |v: u8| vec![v; GRID.0 * GRID.1];
        // A face in a corner that never rests.
        let with_face = |v: u8, f: u8| {
            let mut s = slide(v);
            s[..40].fill(f);
            s
        };
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        let mut c = Changes::default();
        assert!(!c.see(slide(200), s(0)), "not before it rests");
        assert!(c.see(slide(200), s(2)));
        assert!(!c.see(slide(200), s(20)));
        for i in 0..10 {
            assert!(!c.see(with_face(200, 20 * i), s(20 + 2 * i as u64)));
        }
        assert!(!c.see(slide(50), s(40)), "it just changed");
        assert!(c.see(slide(50), s(42)));
        assert!(!c.see(slide(120), s(44)));
        assert!(!c.see(slide(120), s(46)), "too soon after the last one");
        assert!(c.see(slide(120), s(52)));
    }

    #[test]
    fn the_calls_window_is_guessed() {
        let w = |id, app: &str, title: &str| Listed { id, app: app.into(), title: title.into() };
        let all = [w(1, "Finder", "Meeting notes"), w(2, "zoom.us", "Zoom Workplace"), w(3, "zoom.us", "Zoom 會議"), w(4, "Google Chrome", "News")];
        assert_eq!(guess(&all), Some(Way::Window(3, all[2].label())));
        assert_eq!(guess(&[w(5, "Google Chrome", "Meet - abc-defg-hij")]).unwrap(), Way::Window(5, "Google Chrome — Meet - abc-defg-hij".into()));
        assert_eq!(guess(&all[..1]), None);
    }

    #[test]
    fn a_picture_is_small_enough_and_the_right_way_up() {
        let icon = Way::File(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/screen/question.png"));
        let p = icon.picture(false).unwrap();
        assert!(p.data.starts_with("/9j/") && p.size == (1200, 675) && p.tokens() == 43 * 25, "{p:?}");
        let s = icon.still(400).unwrap();
        assert_eq!((s.size, s.rgba.len()), ((400, 225), 400 * 225 * 4));
        // Its top is dark, its bottom is light.
        assert!(s.rgba[400 * 4 * 5 + 40] < 80 && s.rgba[400 * 4 * 220 + 40] > 200);
        assert!(Way::File("/nowhere.png".into()).picture(false).is_err());
    }

    /// Looks at the real screen, but keeps and shows nothing of it.
    #[test]
    #[ignore = "needs the screen recording permission"]
    fn every_way_takes_a_picture() {
        let (id, (w, h)) = displays()[0];
        let whole = Way::Display(id).picture(false).unwrap();
        assert_eq!(whole.size.0.max(whole.size.1), LONGEST);
        assert!((whole.size.0 as f64 / whole.size.1 as f64 - w / h).abs() < 0.01);
        let part = Way::Area(id, [0.25, 0.25, 0.5, 0.25]).picture(false).unwrap();
        assert!((part.size.0 as f64 / part.size.1 as f64 - 2.0 * w / h).abs() < 0.02, "{part:?}");
        let windows = crate::screen::list_windows();
        println!("{} windows", windows.len());
        let ok = windows.iter().filter(|w| Way::Window(w.id, String::new()).picture(false).is_ok_and(|p| p.tokens() > 0)).count();
        println!("{ok} of them give a picture");
        assert!(ok > 0);
        assert!(Way::Window(u32::MAX, String::new()).picture(false).is_err());
        assert_eq!(Way::Display(id).print().unwrap().len(), GRID.0 * GRID.1);
    }
}
