//! Window chrome helpers shared with paper-rs: traffic lights inset into the
//! unified toolbar of a transparent-titlebar window.

use objc2_app_kit::{NSView, NSWindow, NSWindowButton};
use objc2_foundation::NSPoint;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

fn ns_window(window: &Window) -> Option<objc2::rc::Retained<NSWindow>> {
    let RawWindowHandle::AppKit(h) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: winit hands out a valid NSView pointer for the lifetime of the window, and we
    // are on the main thread (all winit window callbacks are).
    let view: &NSView = unsafe { h.ns_view.cast().as_ref() };
    view.window()
}

/// Whether none of the window can be seen (covered, minimized, on another
/// Space, or the screen locked): drawing it would be wasted.
pub fn is_occluded(window: &Window) -> bool {
    ns_window(window).is_some_and(|w| !w.occlusionState().contains(objc2_app_kit::NSWindowOcclusionState::Visible))
}

/// Tag the window's Metal layers sRGB, so the window server color-manages
/// what we draw (sRGB values) for the display instead of showing them as
/// display-native values.
pub fn tag_layers_srgb(window: &Window) {
    use objc2::runtime::AnyObject;
    use objc2::{msg_send, ClassType};
    let RawWindowHandle::AppKit(h) = window.window_handle().map(|h| h.as_raw()).unwrap_or(RawWindowHandle::Web(winit::raw_window_handle::WebWindowHandle::new(0))) else {
        return;
    };
    // SAFETY: valid NSView on the main thread (see `ns_window`).
    let view: &NSView = unsafe { h.ns_view.cast().as_ref() };
    let Some(cs) = objc2_core_graphics::CGColorSpace::with_name(Some(unsafe { objc2_core_graphics::kCGColorSpaceSRGB })) else { return };
    unsafe {
        let Some(root) = view.layer() else { return };
        let mut layers = vec![root.clone()];
        if let Some(subs) = root.sublayers() {
            layers.extend(subs.iter());
        }
        for l in layers {
            let any: &AnyObject = &l;
            if any.class().name().to_str().unwrap_or("") == objc2_quartz_core::CAMetalLayer::class().name().to_str().unwrap_or("-") {
                let _: () = msg_send![any, setColorspace: &*cs];
            }
        }
    }
}

/// Do what a double-click on a title bar does in System Settings > Desktop &
/// Dock: fill the screen (and back), minimize or nothing. Ours is drawn by the
/// app, so AppKit doesn't do it.
pub fn title_double_clicked(window: &Window) {
    use objc2_foundation::{NSString, NSUserDefaults};
    let Some(win) = ns_window(window) else { return };
    let action = NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str("AppleActionOnDoubleClick"));
    match action.map(|a| a.to_string()).as_deref() {
        Some("None") => {}
        Some("Minimize") => win.performMiniaturize(None),
        _ => win.performZoom(None),
    }
}

/// Press or release the mouse in the middle of the toolbar with an event that
/// goes the same way as a real one's, as the `clicks`th click (self-test).
/// Returns the view under it.
pub fn post_title_click(window: &Window, bar_h: f64, down: bool, clicks: isize) -> Option<String> {
    use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
    let (win, mtm) = (ns_window(window)?, objc2::MainThreadMarker::new()?);
    let size = win.frame().size;
    let at = NSPoint::new(size.width / 2.0, size.height - bar_h / 2.0);
    let e = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        if down { NSEventType::LeftMouseDown } else { NSEventType::LeftMouseUp },
        at,
        NSEventModifierFlags::empty(),
        objc2_foundation::NSProcessInfo::processInfo().systemUptime(),
        win.windowNumber(),
        None,
        0,
        clicks,
        1.0,
    )?;
    NSApplication::sharedApplication(mtm).postEvent_atStart(&e, false);
    // SAFETY: a plain view-hierarchy getter on the main thread.
    let frame_view = unsafe { win.contentView()?.superview() }?;
    let hit = frame_view.hitTest(at)?;
    Some(hit.class().name().to_string_lossy().into_owned())
}

/// The window's frame, then the part of its screen a window can fill, as
/// (x, y, width, height) (self-test).
pub fn frames(window: &Window) -> Option<[(f64, f64, f64, f64); 2]> {
    let win = ns_window(window)?;
    let screen = win.screen()?;
    Some([win.frame(), screen.visibleFrame()].map(|r| (r.origin.x, r.origin.y, r.size.width, r.size.height)))
}

/// Move the close/minimise/zoom buttons so they start `x` points from the left and are
/// vertically centred in a titlebar area `bar_h` points tall (our toolbar). AppKit lays the
/// titlebar out again on show, resize and fullscreen changes, so this is re-applied from
/// redraw; it returns early when the buttons are already in place.
pub fn inset_traffic_lights(window: &Window, x: f64, bar_h: f64) {
    let Some(win) = ns_window(window) else { return };
    let (Some(close), Some(mini), Some(zoom)) = (
        win.standardWindowButton(NSWindowButton::CloseButton),
        win.standardWindowButton(NSWindowButton::MiniaturizeButton),
        win.standardWindowButton(NSWindowButton::ZoomButton),
    ) else {
        return;
    };
    // SAFETY: plain view-hierarchy getters on main-thread AppKit objects.
    let Some(container) = (unsafe { close.superview().and_then(|v| v.superview()) }) else {
        return;
    };
    let close_rect = close.frame();
    let btn_y = ((bar_h - close_rect.size.height) / 2.0).round();
    if (close_rect.origin.x - x).abs() < 0.5
        && (close_rect.origin.y - btn_y).abs() < 0.5
        && (container.frame().size.height - bar_h).abs() < 0.5
    {
        return;
    }
    let mut bar = container.frame();
    bar.size.height = bar_h;
    bar.origin.y = win.frame().size.height - bar_h;
    container.setFrame(bar);
    // The buttons' own superview (NSTitlebarView) must grow with the container.
    // SAFETY: as above.
    if let Some(tv) = unsafe { close.superview() } {
        let mut f = tv.frame();
        f.origin.y = 0.0;
        f.size.height = bar_h;
        tv.setFrame(f);
    }
    let gap = mini.frame().origin.x - close_rect.origin.x;
    for (i, b) in [close, mini, zoom].iter().enumerate() {
        b.setFrameOrigin(NSPoint::new(x + gap * i as f64, btn_y));
    }
}


/// Call `f` on the main queue whenever a display is connected, disconnected
/// or changes. The observer lives for the process.
pub fn on_screens_change(f: impl Fn() + 'static) {
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSOperationQueue};
    let block = block2::RcBlock::new(move |_n: std::ptr::NonNull<NSNotification>| f());
    let token = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(objc2_app_kit::NSApplicationDidChangeScreenParametersNotification),
            None,
            Some(&NSOperationQueue::mainQueue()),
            &block,
        )
    };
    std::mem::forget(token);
}

/// Bring the app (an accessory app without a Dock icon) to the front.
pub fn activate() {
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        objc2_app_kit::NSApplication::sharedApplication(mtm).activate();
    }
}

/// Reveal a file in Finder.
pub fn reveal(path: &std::path::Path) {
    use objc2_foundation::{NSArray, NSURL};
    // With the recording's separate screen and camera files, if any.
    let urls: Vec<_> =
        crate::separate::recording_files(path).iter().map(|p| NSURL::fileURLWithPath(&crate::util::ns(&p.to_string_lossy()))).collect();
    objc2_app_kit::NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&urls));
}

/// Open a folder in Finder.
pub fn open_folder(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    let url = objc2_foundation::NSURL::fileURLWithPath(&crate::util::ns(&dir.to_string_lossy()));
    objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&url);
}

/// Open a web page in the browser.
pub fn open_url(url: &str) {
    if let Some(url) = objc2_foundation::NSURL::URLWithString(&crate::util::ns(url)).filter(|_| url.starts_with("https://") || url.starts_with("http://")) {
        objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&url);
    }
}
