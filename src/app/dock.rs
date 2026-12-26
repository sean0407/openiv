//! Dock behaviour winit doesn't provide: quitting from the Dock, the menu or
//! a logout goes through the app's own quit (which finalizes a running
//! recording first), and clicking the Dock icon reopens the main window.
//! The icon follows the recording, and its menu lists what can be recorded.

use std::cell::RefCell;
use std::sync::{LazyLock, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSApplication, NSBezierPath, NSBitmapImageRep, NSColor, NSControlStateValueOff, NSControlStateValueOn, NSDeviceRGBColorSpace, NSFont,
    NSFontAttributeName, NSFontWeightBold, NSForegroundColorAttributeName, NSGraphicsContext, NSImage, NSMenu, NSMenuItem, NSStringDrawing,
};
use objc2_foundation::{NSData, NSDictionary, NSPoint, NSRect, NSSize, NSString};

use super::{Cmd, menubar};
use crate::i18n::t;
use crate::screen::{Listed, Pick};
use crate::settings::Settings;
use crate::util::ns;

/// Set once the app has saved everything and may terminate.
static ALLOW_TERMINATE: AtomicBool = AtomicBool::new(false);

pub fn allow_terminate() {
    ALLOW_TERMINATE.store(true, Ordering::SeqCst);
}

/// -applicationShouldTerminate: → NSTerminateNow (1) once allowed, else
/// NSTerminateCancel (0) and a Quit command that saves and then exits.
extern "C-unwind" fn should_terminate(_this: &AnyObject, _sel: Sel, _app: &AnyObject) -> usize {
    if ALLOW_TERMINATE.load(Ordering::SeqCst) {
        return 1;
    }
    super::push(Cmd::Quit);
    0
}

/// -applicationShouldHandleReopen:hasVisibleWindows: (Dock icon click).
extern "C-unwind" fn should_reopen(_this: &AnyObject, _sel: Sel, _app: &AnyObject, visible: Bool) -> Bool {
    if !visible.as_bool() {
        super::push(Cmd::ShowWindow);
    }
    Bool::YES
}

/// What the icon shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Idle,
    Recording,
    Paused,
}

/// The icon and the time on it, changed only when they differ from the last
/// ones.
#[derive(Default)]
pub struct Tile {
    icon: Option<Icon>,
    image: Option<Retained<NSImage>>,
    badge: String,
}

impl Tile {
    /// Show `icon` with `badge` (the recorded time; empty = none). The first
    /// one also covers `openrec gui` outside the bundle and a stale Dock
    /// cache.
    pub fn show(&mut self, icon: Icon, badge: &str) {
        if self.icon == Some(icon) && self.badge == badge {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else { return };
        if self.icon != Some(icon) {
            self.image = image(icon);
        }
        self.icon = Some(icon);
        self.badge = badge.to_string();
        let Some(img) = &self.image else { return };
        // Once a second for hours: free what drawing leaves behind right away.
        objc2::rc::autoreleasepool(|_| {
            let timed = if badge.is_empty() { None } else { with_time(img, badge) };
            unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(timed.as_ref().unwrap_or(img))) };
        });
    }

    /// What it shows (self-test).
    pub fn shown(&self) -> (Option<Icon>, &str) {
        (self.icon, &self.badge)
    }
}

fn image(icon: Icon) -> Option<Retained<NSImage>> {
    let png: &[u8] = match icon {
        Icon::Idle => include_bytes!("../../support/icon.png"),
        Icon::Recording => include_bytes!("../../support/icon-rec.png"),
        Icon::Paused => include_bytes!("../../support/icon-pause.png"),
    };
    NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(png))
}

/// Side of the icon with the time on it: enough for a magnified Dock.
const TIMED: f64 = 256.0;

/// `icon` with `time` in its top right corner. Drawn, because macOS shows the
/// Dock's own badge only if the person allows this app's notifications to
/// have one.
fn with_time(icon: &NSImage, time: &str) -> Option<Retained<NSImage>> {
    let rep = timed_rep(icon, time)?;
    let img = NSImage::initWithSize(NSImage::alloc(), NSSize::new(TIMED, TIMED));
    img.addRepresentation(&rep);
    Some(img)
}

fn timed_rep(icon: &NSImage, time: &str) -> Option<Retained<NSBitmapImageRep>> {
    let side = TIMED as isize;
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), side, side, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
        )
    }?;
    let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&ctx));
    icon.drawInRect(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(TIMED, TIMED)));
    let text = ns(time);
    let styled = |size: f64| {
        let font = NSFont::monospacedDigitSystemFontOfSize_weight(size, unsafe { NSFontWeightBold });
        let white = NSColor::whiteColor();
        let attrs = unsafe {
            NSDictionary::<NSString, AnyObject>::from_slices(&[NSFontAttributeName, NSForegroundColorAttributeName], &[&*font as &AnyObject, &*white as &AnyObject])
        };
        let size = unsafe { text.sizeWithAttributes(Some(&attrs)) };
        (attrs, size)
    };
    const PAD: f64 = 20.0;
    const RING: f64 = 5.0;
    let room = TIMED - 2.0 * (PAD + RING) - 4.0;
    let (mut attrs, mut size) = styled(58.0);
    if size.width > room {
        // From 10 hours on.
        (attrs, size) = styled(58.0 * room / size.width);
    }
    let (w, h) = (size.width + 2.0 * PAD, 76.0);
    let pill = NSRect::new(NSPoint::new(TIMED - RING - w, TIMED - RING - h), NSSize::new(w, h));
    let round = |r: NSRect| NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, r.size.height / 2.0, r.size.height / 2.0);
    NSColor::whiteColor().setFill();
    round(NSRect::new(NSPoint::new(pill.origin.x - RING, pill.origin.y - RING), NSSize::new(w + 2.0 * RING, h + 2.0 * RING))).fill();
    NSColor::colorWithSRGBRed_green_blue_alpha(0.86, 0.12, 0.1, 1.0).setFill();
    round(pill).fill();
    let at = NSPoint::new(pill.origin.x + PAD, pill.origin.y + (h - size.height) / 2.0);
    unsafe { text.drawAtPoint_withAttributes(at, Some(&attrs)) };
    NSGraphicsContext::restoreGraphicsState_class();
    Some(rep)
}

/// The displays for the menu, by ID, the source in use, and the apps and
/// windows hidden from recordings. The menu is asked
/// for in the middle of a click, so the app leaves them here beforehand.
#[derive(Clone, Default, PartialEq)]
pub struct Sources {
    pub displays: Vec<(u32, String)>,
    pub current: Option<Pick>,
    pub hidden: Settings,
}

static SOURCES: LazyLock<Mutex<Sources>> = LazyLock::new(Default::default);

pub fn set_sources(s: Sources) {
    *SOURCES.lock().unwrap() = s;
}

/// A line of the menu: its text, and the source it picks (a heading has none).
type Line = (String, Option<Pick>);

/// The longest window title in the menu, in characters.
const TITLE_MAX: usize = 60;

fn lines(displays: &[(u32, String)], windows: &[Listed]) -> Vec<Line> {
    let mut out: Vec<Line> = vec![(t("Displays").into(), None)];
    out.extend(displays.iter().map(|(id, name)| (name.clone(), Some(Pick::Display(*id)))));
    out.push((t("Windows").into(), None));
    if windows.is_empty() {
        out.push((t("No windows to record").into(), None));
    }
    out.extend(windows.iter().map(|w| {
        let label = w.label();
        let short = match label.char_indices().nth(TITLE_MAX) {
            Some((i, _)) => label[..i].trim_end().to_string() + "…",
            None => label,
        };
        (short, Some(Pick::Window(w.id)))
    }));
    out
}

/// A source as a menu item's tag, all the Dock keeps of an item, and back.
fn tag(p: Pick) -> isize {
    match p {
        Pick::Window(id) => id as isize,
        Pick::Display(id) => -(id as isize) - 1,
    }
}

pub fn picked(tag: isize) -> Option<Pick> {
    if tag < 0 { u32::try_from(-(tag + 1)).ok().map(Pick::Display) } else { u32::try_from(tag).ok().map(Pick::Window) }
}

thread_local! {
    /// The menu in the Dock and the target of its items, which nothing else
    /// holds on to.
    static MENU: RefCell<Option<(Retained<NSMenu>, Retained<menubar::Target>)>> = const { RefCell::new(None) };
}

fn build(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let sources = SOURCES.lock().unwrap().clone();
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    let target = menubar::Target::new(mtm);
    let mut windows = crate::screen::list_windows();
    windows.retain(|w| !sources.hidden.hides(w.id, &w.label()));
    for (text, pick) in lines(&sources.displays, &windows) {
        let action = pick.map(|_| sel!(pickSource:));
        let it = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(&text), action, &ns("")) };
        it.setEnabled(pick.is_some());
        if let Some(p) = pick {
            unsafe { it.setTarget(Some(&target)) };
            it.setTag(tag(p));
            it.setIndentationLevel(1);
            it.setState(if sources.current == Some(p) { NSControlStateValueOn } else { NSControlStateValueOff });
        }
        menu.addItem(&it);
    }
    MENU.with(|m| *m.borrow_mut() = Some((menu.clone(), target)));
    menu
}

/// -applicationDockMenu: (right click on the icon). The Dock waits for this:
/// nothing here may ask ScreenCaptureKit.
extern "C-unwind" fn dock_menu(_this: &AnyObject, _sel: Sel, _app: &AnyObject) -> *const NSMenu {
    // `MENU` keeps it alive.
    MainThreadMarker::new().map_or(std::ptr::null(), |mtm| Retained::as_ptr(&build(mtm)))
}

/// The menu as the Dock gets it: each item's text, ticked or not (self-test).
/// `choose` is then clicked.
pub fn try_menu(choose: Option<Pick>) -> Vec<(String, bool)> {
    let Some(mtm) = MainThreadMarker::new() else { return vec![] };
    let app = NSApplication::sharedApplication(mtm);
    let menu: Option<Retained<NSMenu>> = app.delegate().and_then(|d| unsafe { objc2::msg_send![&*d, applicationDockMenu: &*app] });
    let Some(menu) = menu else { return vec![] };
    let items = menu.itemArray().to_vec();
    if let Some(i) = choose.and_then(|p| items.iter().position(|it| it.isEnabled() && it.tag() == tag(p))) {
        menu.performActionForItemAtIndex(i as isize);
    }
    items.iter().map(|it| (it.title().to_string(), it.state() == NSControlStateValueOn)).collect()
}

/// Add the methods to winit's application delegate class. Call after the
/// event loop is built (the class is registered then).
pub fn install() {
    let Some(cls) = AnyClass::get(c"WinitApplicationDelegate") else {
        eprintln!("rec: warning: winit app delegate not found; Dock quit won't finalize recordings");
        return;
    };
    let cls = cls as *const AnyClass as *mut AnyClass;
    unsafe {
        let term: Imp = std::mem::transmute(should_terminate as extern "C-unwind" fn(_, _, _) -> _);
        objc2::ffi::class_addMethod(cls, sel!(applicationShouldTerminate:), term, c"Q@:@".as_ptr());
        let reopen: Imp = std::mem::transmute(should_reopen as extern "C-unwind" fn(_, _, _, _) -> _);
        objc2::ffi::class_addMethod(cls, sel!(applicationShouldHandleReopen:hasVisibleWindows:), reopen, c"B@:@B".as_ptr());
        let menu: Imp = std::mem::transmute(dock_menu as extern "C-unwind" fn(_, _, _) -> _);
        objc2::ffi::class_addMethod(cls, sel!(applicationDockMenu:), menu, c"@@:@".as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_stands_for_its_source() {
        for p in [Pick::Display(0), Pick::Display(1), Pick::Display(u32::MAX), Pick::Window(0), Pick::Window(1), Pick::Window(u32::MAX)] {
            assert_eq!(picked(tag(p)), Some(p));
        }
    }

    /// The time is in the picture itself, inside it whatever its length, and
    /// each one looks different. REC_TIMED_DIR keeps the pictures.
    #[test]
    fn the_time_is_drawn_on_the_icon() {
        let mut seen = vec![];
        for (icon, time) in [(Icon::Recording, "00:07"), (Icon::Recording, "00:08"), (Icon::Paused, "1:02:33"), (Icon::Recording, "12:34:56")] {
            let rep = timed_rep(&image(icon).unwrap(), time).unwrap();
            let bytes = unsafe { std::slice::from_raw_parts(rep.bitmapData(), (rep.bytesPerRow() * rep.pixelsHigh()) as usize) }.to_vec();
            let px = |x: usize, y: usize| &bytes[y * rep.bytesPerRow() as usize + x * 4..][..4];
            // The pill's red just above its text; nothing cut off at the left.
            let p = px(190, 10);
            assert!(p[0] > 180 && p[1] < 90 && p[3] == 255, "{time}: {p:?}");
            assert!((0..90).all(|y| px(0, y)[3] < 128), "{time} is cut off");
            if let Some(dir) = std::env::var_os("REC_TIMED_DIR") {
                let png = unsafe { rep.representationUsingType_properties(objc2_app_kit::NSBitmapImageFileType::PNG, &NSDictionary::new()) }.unwrap();
                std::fs::write(std::path::Path::new(&dir).join(format!("{icon:?}-{}.png", time.replace(':', ""))), png.to_vec()).unwrap();
            }
            assert!(!seen.contains(&bytes));
            seen.push(bytes);
        }
    }

    #[test]
    fn the_menu_lists_displays_then_windows() {
        let w = |id, title: &str| Listed { id, app: "Safari".into(), title: title.into() };
        let long = "很長的標題".repeat(30);
        let l = lines(&[(5, "Display 1".into())], &[w(9, "News"), w(10, &long)]);
        assert_eq!(l.iter().map(|x| x.1).collect::<Vec<_>>(), [None, Some(Pick::Display(5)), None, Some(Pick::Window(9)), Some(Pick::Window(10))]);
        assert_eq!(l[3].0, "Safari — News");
        assert!(l[4].0.ends_with('…') && l[4].0.chars().count() <= TITLE_MAX + 1);
        assert_eq!(lines(&[], &[]).len(), 3, "says that there are none");
    }
}
