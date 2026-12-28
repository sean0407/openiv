//! Updates from GitHub Releases, with Sparkle.
//!
//! `scripts/build-app.sh` puts Sparkle.framework into the app, and Info.plist
//! names the list of versions (the feed) and the key every update must be
//! signed with. **While the feed is empty there are no updates at all** ([`feed`]):
//! Sparkle isn't loaded, nothing is looked up, and neither the settings nor the
//! menu show anything of it. Filling in `SUFeedURL` there is all it takes: the page
//! that opens and the packing script go by it, too. Sparkle is loaded at run time rather than linked: without it
//! (`cargo run`) the app works but can't update itself.
//!
//! The feed is read once at launch and then once a day. A newer version is
//! told in a notification, or, with automatic updates on, downloaded in the
//! background and installed when the app isn't in use (see [`may_install`]).
//! Whether that is on is kept by Sparkle in the app's user defaults.

use std::cell::{Cell, OnceCell, RefCell};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use block2::{Block, RcBlock};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSBundle, NSDate, NSDateFormatter, NSDateFormatterStyle, NSError, NSLocale, NSString, NSURL, NSUserDefaults};

use super::{Cmd, alerts, push};
use crate::i18n::{t, tf};
use crate::util::ns;

/// The list of versions that Info.plist names; None while there is none.
pub fn feed() -> Option<String> {
    static WRONG: std::sync::Once = std::sync::Once::new();
    let v = NSBundle::mainBundle().objectForInfoDictionaryKey(&ns("SUFeedURL"));
    let text = v?.downcast::<NSString>().ok()?.to_string();
    let list = list(&text);
    if list.is_none() && !text.is_empty() {
        WRONG.call_once(|| eprintln!("rec: updates are off: SUFeedURL isn't the list of a GitHub project's latest release: {text}"));
    }
    list
}

/// Where the list of a project is, after the project's own address.
const LIST: &str = "/releases/latest/download/appcast.xml";

/// Only what `scripts/package-release.sh` takes as well: the list of a project's
/// latest release, over https.
fn list(text: &str) -> Option<String> {
    let project = text.strip_suffix(LIST)?.strip_prefix("https:")?.strip_prefix("//")?;
    (!project.is_empty()).then(|| text.into())
}

/// The page of the latest version, of a project whose list is at `feed`.
fn page(feed: &str) -> Option<String> {
    feed.strip_suffix(LIST).map(|project| format!("{project}/releases/latest"))
}

/// This version, as macOS and Sparkle see it.
pub fn version() -> &'static str {
    static V: OnceLock<String> = OnceLock::new();
    V.get_or_init(|| {
        let v = NSBundle::mainBundle().objectForInfoDictionaryKey(&ns("CFBundleShortVersionString"));
        v.and_then(|v| v.downcast::<NSString>().ok()).map_or(env!("CARGO_PKG_VERSION").into(), |v| v.to_string())
    })
}

/// Where macOS runs an app that wasn't moved after downloading: a read-only
/// copy, which can't be updated.
fn translocated() -> bool {
    NSBundle::mainBundle().bundlePath().to_string().contains("/AppTranslocation/")
}

/// How long an update may take from its start until the app is told to quit.
const INSTALLING: Duration = Duration::from_secs(60);
/// One that didn't get that far is tried again, unattended, after this.
const RETRY: Duration = Duration::from_secs(60 * 60);

/// How long nobody may have touched the Mac before an update is installed.
/// Info.plist's RECUpdateIdleSeconds changes it (for tests).
const IDLE: Duration = Duration::from_secs(10 * 60);

// Our keys in the app's user defaults.
const NOTIFIED: &str = "UpdateNotifiedVersion";
const LAST_RUN: &str = "LastRunVersion";
const REOPEN: &str = "UpdateReopen";

/// What the windows show about updates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// There is a list of versions; if not, nothing about updates is shown.
    pub listed: bool,
    /// Sparkle is there and running.
    pub works: bool,
    /// Install new versions without asking.
    pub auto: bool,
    /// A newer version than this one.
    pub available: Option<String>,
    /// It is downloaded and waits for a quiet moment.
    pub waiting: bool,
    /// The app must be moved to the Applications folder first.
    pub misplaced: bool,
    pub last_check: Option<String>,
}

#[derive(Default)]
struct Found {
    available: Option<String>,
    /// Installs the downloaded update and reopens the app.
    install: Option<RcBlock<dyn Fn()>>,
    /// The person wants it now, without waiting for the Mac to be idle.
    wanted: bool,
    /// The person chose to install it, but the app was recording.
    postponed: Option<RcBlock<dyn Fn()>>,
    /// The app is about to be told to quit, since then.
    started: Option<Instant>,
}

/// What an update would cut off or lose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Busy {
    #[default]
    No,
    /// Recording, paused or saving.
    Recording,
    /// Keeping the replay buffer.
    Replay,
    /// An interview runs, or its text is still open.
    Interview,
}

thread_local! {
    static FOUND: RefCell<Found> = RefCell::default();
    static BUSY: Cell<Busy> = const { Cell::new(Busy::No) };
    /// A check of our own accord runs, and the person asked for one meanwhile.
    static CHECKING: Cell<bool> = const { Cell::new(false) };
    static ASKED: Cell<bool> = const { Cell::new(false) };
    static UPDATER: OnceCell<Option<Updater>> = const { OnceCell::new() };
}

struct Updater {
    /// `SPUStandardUpdaterController`; it doesn't retain its delegate.
    controller: Retained<AnyObject>,
    updater: Retained<AnyObject>,
    _delegate: Retained<Delegate>,
}

fn version_of(item: &AnyObject) -> String {
    // SAFETY: `-[SUAppcastItem displayVersionString]` returns a non-null string.
    let v: Retained<NSString> = unsafe { msg_send![item, displayVersionString] };
    v.to_string()
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RecUpdaterDelegate"]
    struct Delegate;

    // The methods of SPUUpdaterDelegate that are used; Sparkle looks for each.
    impl Delegate {
        #[unsafe(method(updater:mayPerformUpdateCheck:error:))]
        fn may_check(&self, _updater: &AnyObject, check: isize, _error: *mut *mut NSError) -> Bool {
            // SPUUpdateCheckUpdatesInBackground
            CHECKING.set(check == 1);
            Bool::YES
        }

        #[unsafe(method(updater:didFinishUpdateCycleForUpdateCheck:error:))]
        fn finished(&self, _updater: &AnyObject, _check: isize, _error: Option<&NSError>) {
            CHECKING.set(false);
            if ASKED.take() {
                push(Cmd::CheckForUpdates);
            }
        }

        /// A check of our own accord found an update. Unless updates install
        /// themselves, tell about it and leave it at that: the next check runs
        /// as planned, and the person opens Sparkle's window when they like.
        #[unsafe(method(updater:shouldProceedWithUpdate:updateCheck:error:))]
        fn should_proceed(&self, updater: &AnyObject, item: &AnyObject, check: isize, error: *mut *mut NSError) -> Bool {
            let version = version_of(item);
            eprintln!("rec: version {version} is available");
            FOUND.with_borrow_mut(|f| f.available = Some(version.clone()));
            // SPUUpdateCheckUpdates: the person asked.
            let auto: bool = unsafe { msg_send![updater, automaticallyDownloadsUpdates] };
            if check == 0 || auto {
                return Bool::YES;
            }
            tell_once(&version);
            if !error.is_null() {
                let e = NSError::new(1, &ns("io.github.sean0407.openwhy.update"));
                // SAFETY: an autoreleased error is what the caller expects.
                unsafe { *error = Retained::autorelease_ptr(e) };
            }
            Bool::NO
        }

        #[unsafe(method(updaterDidNotFindUpdate:error:))]
        fn found_nothing(&self, _updater: &AnyObject, _error: &NSError) {
            // Also after an update that was skipped.
            FOUND.with_borrow_mut(|f| f.available = None);
        }

        /// Downloaded and checked. It is installed when the app quits, or
        /// with the block, which also reopens it.
        #[unsafe(method(updater:willInstallUpdateOnQuit:immediateInstallationBlock:))]
        fn downloaded(&self, _updater: &AnyObject, item: &AnyObject, install: &Block<dyn Fn()>) -> Bool {
            eprintln!("rec: version {} is ready to install", version_of(item));
            FOUND.with_borrow_mut(|f| {
                f.available = Some(version_of(item));
                f.install = Some(install.copy());
            });
            // The person's click that came before this.
            CHECKING.set(false);
            if ASKED.take() {
                push(Cmd::CheckForUpdates);
            }
            Bool::YES
        }

        #[unsafe(method(updater:shouldPostponeRelaunchForUpdate:untilInvokingBlock:))]
        fn postpone(&self, _updater: &AnyObject, _item: &AnyObject, go_on: &Block<dyn Fn()>) -> Bool {
            let busy = BUSY.get();
            FOUND.with_borrow_mut(|f| match busy {
                Busy::No => f.started = Some(Instant::now()),
                _ => f.postponed = Some(go_on.copy()),
            });
            tell_later(busy);
            Bool::new(busy != Busy::No)
        }

        #[unsafe(method(updater:didAbortWithError:))]
        fn aborted(&self, _updater: &AnyObject, error: &NSError) {
            eprintln!("rec: update check: {}", error.localizedDescription());
        }

        #[unsafe(method(updater:willScheduleUpdateCheckAfterDelay:))]
        fn scheduled(&self, _updater: &AnyObject, delay: f64) {
            eprintln!("rec: next update check in {delay:.0} s");
        }
    }
);

fn defaults_text(key: &str) -> Option<String> {
    NSUserDefaults::standardUserDefaults().stringForKey(&ns(key)).map(|s| s.to_string())
}

fn set_default(key: &str, value: Option<&str>) {
    let d = NSUserDefaults::standardUserDefaults();
    match value {
        // SAFETY: a string is a property list object.
        Some(v) => unsafe { d.setObject_forKey(Some(&ns(v)), &ns(key)) },
        None => d.removeObjectForKey(&ns(key)),
    }
}

/// Say what the update that the person chose waits for.
fn tell_later(busy: Busy) {
    let why = match busy {
        Busy::No => return,
        Busy::Recording => t("The update installs once the recording is saved."),
        Busy::Replay => t("The update installs once the replay buffer is off or OpenWhy quits."),
        Busy::Interview => t("The update installs once the interview window is closed."),
    };
    alerts::update(t("OpenWhy will update later"), why, false);
}

/// One notification for each version.
fn tell_once(version: &str) {
    if defaults_text(NOTIFIED).as_deref() == Some(version) {
        return;
    }
    set_default(NOTIFIED, Some(version));
    alerts::update(&tf("OpenWhy {} is available", &[&version]), t("Click to see what's new and update."), true);
}

/// How the app was showing when it closed for an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reopen {
    /// Its window was closed: only the menu bar item.
    pub hidden: bool,
    /// The process that was in front, and gets the focus back: macOS gives it
    /// to an app that opens.
    front: i32,
}

impl Reopen {
    /// Hand the focus back if this app has it by now. Whether it did.
    pub fn give_back(&self, mtm: MainThreadMarker) -> bool {
        let app = NSApplication::sharedApplication(mtm);
        if !app.isActive() {
            return false;
        }
        if let Some(front) = NSRunningApplication::runningApplicationWithProcessIdentifier(self.front) {
            app.yieldActivationToApplication(&front);
            front.activateWithOptions(NSApplicationActivationOptions::empty());
        }
        true
    }
}

/// Whether an update just reopened the app; asked once.
pub fn reopened() -> Option<Reopen> {
    let text = defaults_text(REOPEN)?;
    set_default(REOPEN, None);
    how_reopened(&text, version())
}

/// `text`: how it was showing, the version that was, and what was in front. An update that
/// failed must not hide the window from who opens the app next.
fn how_reopened(text: &str, version: &str) -> Option<Reopen> {
    let mut words = text.split(' ');
    let (how, before, front) = (words.next()?, words.next()?, words.next()?.parse().ok()?);
    (before != version).then_some(Reopen { hidden: how == "hidden", front })
}

/// The choices from the previous version, where the person has made none here.
pub fn begin_with(choices: &[(String, bool)]) {
    let d = NSUserDefaults::standardUserDefaults();
    for (key, on) in choices.iter().filter(|(key, _)| d.objectForKey(&ns(key)).is_none()) {
        d.setBool_forKey(*on, &ns(key));
    }
}

/// Load Sparkle and look for updates, now and then once a day.
pub fn start() {
    let bundled = NSBundle::mainBundle().bundlePath().to_string().ends_with(".app");
    if !bundled || feed().is_none() || std::env::var_os("REC_GUI_SELFTEST").is_some() {
        return;
    }
    // Not on the first run, nor on the same version.
    if defaults_text(LAST_RUN).as_deref() != Some(version()) {
        if defaults_text(LAST_RUN).is_some() {
            alerts::update(&tf("OpenWhy was updated to {}", &[&version()]), t("Your settings are as they were."), false);
        }
        set_default(LAST_RUN, Some(version()));
    }
    with(|u| unsafe {
        let () = msg_send![&*u.updater, checkForUpdatesInBackground];
    });
}

/// Look now, and show what comes of it in Sparkle's window; or install what is
/// downloaded already. Without Sparkle, open the page of the latest version.
pub fn check() {
    let Some(feed) = feed() else { return };
    if FOUND.with_borrow_mut(|f| {
        f.wanted |= f.install.is_some();
        f.wanted
    }) {
        // Sparkle has nothing more to show: `tick` installs it.
        tell_later(BUSY.get());
        return;
    }
    if CHECKING.get() {
        ASKED.set(true);
        return;
    }
    let checked = with(|u| unsafe {
        let () = msg_send![&*u.controller, checkForUpdates: None::<&AnyObject>];
    });
    if checked.is_none()
        && let Some(url) = page(&feed).and_then(|p| NSURL::URLWithString(&ns(&p)))
    {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

pub fn set_auto(on: bool) {
    with(|u| unsafe {
        let () = msg_send![&*u.updater, setAutomaticallyDownloadsUpdates: Bool::new(on)];
        // One that is known already needn't wait for tomorrow.
        if on && FOUND.with_borrow(|f| f.available.is_some() && f.install.is_none()) {
            let () = msg_send![&*u.updater, checkForUpdatesInBackground];
        }
    });
}

pub fn status() -> Status {
    if feed().is_none() {
        return Status::default();
    }
    let (available, waiting) = FOUND.with_borrow(|f| (f.available.clone(), f.install.is_some() || f.postponed.is_some()));
    with(|u| {
        // SAFETY: properties of SPUUpdater with these types.
        let (auto, last): (bool, Option<Retained<NSDate>>) =
            unsafe { (msg_send![&*u.updater, automaticallyDownloadsUpdates], msg_send![&*u.updater, lastUpdateCheckDate]) };
        let last_check = last.map(|d| {
            // In the language of the window, which needn't be the Mac's.
            let f = NSDateFormatter::new();
            f.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(&ns(t("en_US")))));
            f.setDateStyle(NSDateFormatterStyle::MediumStyle);
            f.setTimeStyle(NSDateFormatterStyle::ShortStyle);
            f.stringFromDate(&d).to_string()
        });
        Status { listed: true, works: true, auto, available: available.clone(), waiting, misplaced: false, last_check }
    })
    .unwrap_or_else(|| Status { listed: true, misplaced: translocated(), ..Default::default() })
}

/// Whether a downloaded update may install now: the app has nothing to do,
/// and the person asked for it, or lets it happen and has been away a while.
fn may_install(busy: Busy, wanted: bool, auto: bool, idle: Duration, wait: Duration) -> bool {
    busy == Busy::No && (wanted || (auto && idle >= wait))
}

/// An update is about to make the app quit: nothing may start that it would
/// cut off.
pub fn installing() -> bool {
    FOUND.with_borrow(|f| f.started.is_some_and(|s| s.elapsed() < INSTALLING))
}

/// Install what is ready, if this is a good moment.
pub fn tick(busy: Busy, window_shown: bool) {
    BUSY.set(busy);
    if FOUND.with_borrow(|f| f.install.is_none() && f.postponed.is_none()) || busy != Busy::No || installing() {
        return;
    }
    // Chosen in Sparkle's window.
    if let Some(go_on) = FOUND.with_borrow_mut(|f| f.postponed.take()) {
        FOUND.with_borrow_mut(|f| f.started = Some(Instant::now()));
        go_on.call(());
        return;
    }
    let (install, wanted, tried) = FOUND.with_borrow(|f| (f.install.clone(), f.wanted, f.started));
    // Turned off in the meantime: only when the app quits, or when asked for.
    let auto = with(|u| unsafe { msg_send![&*u.updater, automaticallyDownloadsUpdates] }).unwrap_or(false);
    let auto = auto && tried.is_none_or(|t| t.elapsed() >= RETRY);
    if let Some(install) = install.filter(|_| may_install(busy, wanted, auto, macos_idle(), idle_wait())) {
        if !wanted {
            let front = NSWorkspace::sharedWorkspace().frontmostApplication().map_or(0, |a| a.processIdentifier());
            set_default(REOPEN, Some(&format!("{} {} {front}", if window_shown { "behind" } else { "hidden" }, version())));
        }
        FOUND.with_borrow_mut(|f| (f.wanted, f.started) = (false, Some(Instant::now())));
        install.call(());
    }
}

/// Time since the mouse or keyboard was last used.
fn macos_idle() -> Duration {
    use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};
    // kCGAnyInputEventType
    let s = CGEventSource::seconds_since_last_event_type(CGEventSourceStateID::CombinedSessionState, CGEventType(!0));
    Duration::try_from_secs_f64(s).unwrap_or_default()
}

fn idle_wait() -> Duration {
    let v = NSBundle::mainBundle().objectForInfoDictionaryKey(&ns("RECUpdateIdleSeconds"));
    v.and_then(|v| v.downcast::<objc2_foundation::NSNumber>().ok()).map_or(IDLE, |n| Duration::from_secs(n.as_u64()))
}

/// Run `f` with the updater, loading Sparkle on first use. Main thread only.
fn with<R>(f: impl FnOnce(&Updater) -> R) -> Option<R> {
    let mtm = MainThreadMarker::new()?;
    UPDATER.with(|u| u.get_or_init(|| load(mtm)).as_ref().map(f))
}

fn load(mtm: MainThreadMarker) -> Option<Updater> {
    if std::env::var_os("REC_GUI_SELFTEST").is_some() || feed().is_none() || translocated() {
        return None;
    }
    let frameworks = NSBundle::mainBundle().privateFrameworksPath()?;
    let bundle = NSBundle::bundleWithPath(&ns(&format!("{frameworks}/Sparkle.framework")))?;
    // SAFETY: the framework is sealed in this app's signature; loading it
    // registers its classes.
    if !unsafe { bundle.load() } {
        eprintln!("rec: Sparkle didn't load; no updates");
        return None;
    }
    let class = AnyClass::get(c"SPUStandardUpdaterController")?;
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(mtm), init] };
    // SAFETY: the documented initializer (nullable delegates) and property.
    let (controller, updater): (Retained<AnyObject>, Retained<AnyObject>) = unsafe {
        let c: Allocated<AnyObject> = msg_send![class, alloc];
        let c: Retained<AnyObject> =
            msg_send![c, initWithStartingUpdater: Bool::NO, updaterDelegate: Some(&*delegate), userDriverDelegate: None::<&AnyObject>];
        let u: Retained<AnyObject> = msg_send![&*c, updater];
        (c, u)
    };
    // SAFETY: `-[SPUUpdater startUpdater:]` follows the error convention.
    let started: Result<(), Retained<NSError>> = unsafe { msg_send![&*updater, startUpdater: _] };
    if let Err(e) = started {
        eprintln!("rec: updates are off: {}", e.localizedDescription());
        return None;
    }
    Some(Updater { controller, updater, _delegate: delegate })
}

/// The notification about an update was clicked.
pub fn notification_clicked() {
    push(Cmd::CheckForUpdates);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_never_interrupts() {
        let min = |m: u64| Duration::from_secs(m * 60);
        let unattended = |busy, idle| may_install(busy, false, true, idle, IDLE);
        assert!(unattended(Busy::No, min(10)));
        assert!(!unattended(Busy::No, min(9)), "someone may be back in a moment");
        for busy in [Busy::Recording, Busy::Replay, Busy::Interview] {
            assert!(!unattended(busy, min(600)), "a recording runs unattended for hours");
            assert!(!may_install(busy, true, true, min(600), IDLE), "even when asked for");
        }
        assert!(!may_install(Busy::No, false, false, min(600), IDLE), "turned off after the download");
    }

    /// Once it is downloaded, Sparkle has no window to show for it any more.
    #[test]
    fn a_downloaded_update_installs_when_asked_for() {
        for auto in [true, false] {
            assert!(may_install(Busy::No, true, auto, Duration::ZERO, IDLE));
        }
    }

    #[test]
    fn a_failed_update_does_not_hide_the_window_later() {
        assert_eq!(how_reopened("hidden 0.4.0 7", "0.4.1"), Some(Reopen { hidden: true, front: 7 }));
        assert_eq!(how_reopened("behind 0.4.0 7", "0.4.1"), Some(Reopen { hidden: false, front: 7 }));
        assert_eq!(how_reopened("hidden 0.4.0 7", "0.4.0"), None);
    }

    /// One address turns everything on, and without it there is nothing.
    #[test]
    fn without_a_list_there_are_no_updates() {
        let there = "https://github.com/someone/app/releases/latest/download/appcast.xml";
        // The packing script says the same of each.
        let script = include_str!("../../scripts/package-release.sh");
        let part = script.split_once("case \"$FEED\" in\n").unwrap().1.split_once("\nesac\n").unwrap().0;
        let packs = |feed: &str| {
            let out = std::process::Command::new("/bin/sh").args(["-euc", &format!("case \"$FEED\" in\n{part}\nesac\nprintf %s \"$PLACE\"")]).env("FEED", feed).output().unwrap();
            (out.status.success(), String::from_utf8(out.stdout).unwrap())
        };
        for none in [
            "  ", "https://", "file:///appcast.xml", "é", "https://example.com/appcast.xml", "https:///releases/latest/download/appcast.xml",
            "http://github.com/someone/app/releases/latest/download/appcast.xml", "HTTPS://github.com/someone/app/releases/latest/download/appcast.xml",
            "https://github.com/someone/app/releases/download/v1/appcast.xml", "https://github.com/someone/app/releases/latest/download/appcast.xml?a", " https://github.com/someone/app/releases/latest/download/appcast.xml",
        ] {
            assert_eq!((list(none), packs(none)), (None, (false, String::new())), "{none:?}");
        }
        assert_eq!((list(""), packs("")), (None, (true, String::new())));
        assert_eq!(list(there).as_deref(), Some(there));
        assert_eq!(packs(there), (true, "https://github.com/someone/app/releases/download".into()));
        assert_eq!(page(there).as_deref(), Some("https://github.com/someone/app/releases/latest"));
        assert_eq!(page("https://example.com/appcast.xml"), None);
        // As it is now, or as it will be: whatever the plist in this program says.
        if feed().is_none() {
            assert_eq!(status(), Status::default());
            assert!(!status().listed);
        }
        // Each way in asks for it first.
        let code = include_str!("updater.rs").split("#[cfg(test)]\nmod tests").next().unwrap();
        for (name, before) in [("start", "checkForUpdatesInBackground"), ("check", "openURL"), ("status", "with("), ("load", "Sparkle.framework")] {
            let body = code.split(&format!("fn {name}(")).nth(1).unwrap().split("\n}\n").next().unwrap();
            assert!(body.find("feed()").unwrap() < body.find(before).unwrap(), "{name}");
        }
    }

    /// Without a list the release isn't the project's latest one: there copies of
    /// the version before look for theirs. By the step itself, with another `gh`.
    #[test]
    fn a_release_without_a_list_isnt_the_latest() {
        use std::os::unix::fs::PermissionsExt;
        let steps = include_str!("../../.github/workflows/release.yml");
        let step = steps.split_once("- name: Publish\n").unwrap().1.split_once("run: |\n").unwrap().1;
        let dir = std::env::temp_dir().join(format!("openwhy-publish-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("dist")).unwrap();
        std::fs::write(dir.join("gh"), "#!/bin/sh\necho \"$@\"\n").unwrap();
        std::fs::set_permissions(dir.join("gh"), std::fs::Permissions::from_mode(0o700)).unwrap();
        for f in ["OpenWhy.dmg", "OpenWhy-1.2.3.zip"] {
            std::fs::write(dir.join("dist").join(f), "").unwrap();
        }
        let publish = || {
            let out = std::process::Command::new("/bin/bash").args(["-ec", step]).current_dir(&dir).env("PATH", format!("{}:/usr/bin:/bin", dir.display())).env("TAG", "v1.2.3").output().unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        let without = publish();
        std::fs::write(dir.join("dist/appcast.xml"), "").unwrap();
        let with = publish();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(without.contains("dist/OpenWhy.dmg dist/OpenWhy-1.2.3.zip\n") && without.ends_with("release edit v1.2.3 --draft=false --latest=false\n"), "{without}");
        assert!(with.contains("dist/OpenWhy-1.2.3.zip dist/appcast.xml\n") && with.ends_with("release edit v1.2.3 --draft=false --latest=true\n"), "{with}");
    }

    /// The version is in two files, and macOS and Sparkle go by Info.plist.
    #[test]
    fn info_plist_has_this_version_and_checks_daily() {
        let plist: String = include_str!("../../support/Info.plist").split_whitespace().collect();
        let version = env!("CARGO_PKG_VERSION");
        for key in ["CFBundleShortVersionString", "CFBundleVersion"] {
            assert!(plist.contains(&format!("<key>{key}</key><string>{version}</string>")), "{key} isn't {version}");
        }
        assert!(plist.contains("<key>SUScheduledCheckInterval</key><integer>86400</integer>"));
        assert!(plist.contains("<key>SUEnableAutomaticChecks</key><false/>"));
        assert!(plist.contains("<key>SUAutomaticallyUpdate</key><false/>"), "off until the person turns it on");
        assert!(!plist.contains("RECUpdateIdleSeconds"), "for tests only");
    }
}
