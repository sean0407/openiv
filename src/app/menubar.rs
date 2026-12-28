//! Menu bar status item: record icon (red with the elapsed time while
//! recording) and a menu. Menu actions are queued as `Cmd`s for the app.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;

use super::Cmd;
use crate::i18n::t;
use crate::util::ns;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RecMenuTarget"]
    pub struct Target;

    impl Target {
        #[unsafe(method(toggleRecording:))]
        fn toggle_recording(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::ToggleRecording);
        }
        #[unsafe(method(togglePause:))]
        fn toggle_pause(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::TogglePause);
        }
        #[unsafe(method(saveReplay:))]
        fn save_replay(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::SaveReplay);
        }
        #[unsafe(method(showWindow:))]
        fn show_window(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::ShowWindow);
        }
        #[unsafe(method(showSettings:))]
        fn show_settings(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::ShowSettings);
        }
        #[unsafe(method(showInterview:))]
        fn show_interview(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::ShowInterview);
        }
        #[unsafe(method(revealLast:))]
        fn reveal_last(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::RevealLast);
        }
        #[unsafe(method(openFolder:))]
        fn open_folder(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::OpenFolder);
        }
        #[unsafe(method(pickSource:))]
        fn pick_source(&self, s: Option<&NSMenuItem>) {
            if let Some(p) = s.and_then(|it| super::dock::picked(it.tag())) {
                super::push(Cmd::Source(p));
            }
        }
        #[unsafe(method(checkUpdates:))]
        fn check_updates(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::CheckForUpdates);
        }
        #[unsafe(method(quit:))]
        fn quit(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::Quit);
        }
    }
);

impl Target {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

/// Whether what runs from this bundle gets an icon in the menu bar. macOS keeps
/// a switch in System Settings for every program that ever put one there, so a
/// build run from `target` would leave one more each time.
fn has_icon(bundle: &str) -> bool {
    bundle.trim_end_matches('/').ends_with(".app")
}

pub struct MenuBar {
    /// None outside the app. The menu is there all the same.
    status: Option<Retained<NSStatusItem>>,
    record: Retained<NSMenuItem>,
    pause: Retained<NSMenuItem>,
    reveal: Retained<NSMenuItem>,
    replay: Retained<NSMenuItem>,
    hotkey: Retained<NSMenuItem>,
    /// The items whose titles only change with the language.
    fixed: Vec<(Retained<NSMenuItem>, &'static str)>,
    hotkey_ok: bool,
    _target: Retained<Target>,
    last: Option<(bool, bool, bool, String, bool)>,
}

/// What the menu bar shows.
pub struct View<'a> {
    pub recording: bool,
    pub paused: bool,
    pub finishing: bool,
    pub clock: &'a str,
    pub has_last: bool,
    /// The replay buffer is on.
    pub replay: bool,
}

impl MenuBar {
    pub fn new(mtm: MainThreadMarker) -> MenuBar {
        let target = Target::new(mtm);
        let item = |title: &str, action: Option<Sel>, key: &str| {
            let it = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(t(title)), action, &ns(key))
            };
            if action.is_some() {
                unsafe { it.setTarget(Some(&target)) };
            }
            it
        };
        let status = has_icon(&NSBundle::mainBundle().bundlePath().to_string())
            .then(|| NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength));
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        let mut fixed = vec![];
        let record = item("Start Recording", Some(sel!(toggleRecording:)), "r");
        record.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
        menu.addItem(&record);
        let pause = item("Pause", Some(sel!(togglePause:)), "");
        menu.addItem(&pause);
        let replay = item("Save Replay", Some(sel!(saveReplay:)), "s");
        replay.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
        menu.addItem(&replay);
        fixed.push((replay.clone(), "Save Replay"));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        fixed.push((item("Show OpenWhy Window", Some(sel!(showWindow:)), ""), "Show OpenWhy Window"));
        menu.addItem(&fixed[fixed.len() - 1].0);
        fixed.push((item("Settings…", Some(sel!(showSettings:)), ","), "Settings…"));
        menu.addItem(&fixed[fixed.len() - 1].0);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let reveal = item("Reveal Last Recording", Some(sel!(revealLast:)), "");
        menu.addItem(&reveal);
        fixed.push((reveal.clone(), "Reveal Last Recording"));
        fixed.push((item("Open Recordings Folder", Some(sel!(openFolder:)), ""), "Open Recordings Folder"));
        menu.addItem(&fixed[fixed.len() - 1].0);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let hotkey = item("Global hotkey: ⇧⌘R", None, "");
        hotkey.setEnabled(false);
        menu.addItem(&hotkey);
        fixed.push((item("Quit OpenWhy", Some(sel!(quit:)), "q"), "Quit OpenWhy"));
        menu.addItem(&fixed[fixed.len() - 1].0);
        if let Some(status) = &status {
            status.setMenu(Some(&menu));
        }
        let mut mb = MenuBar { status, record, pause, reveal, replay, hotkey, fixed, hotkey_ok: true, _target: target, last: None };
        mb.update(&View { recording: false, paused: false, finishing: false, clock: "", has_last: false, replay: false });
        mb
    }

    fn button(&self, mtm: MainThreadMarker) -> Option<Retained<NSStatusBarButton>> {
        self.status.as_ref()?.button(mtm)
    }

    /// Open the status item's menu (REC_SHOW_MENU, for screenshots).
    pub fn pop_up(&self) {
        if let Some(mtm) = MainThreadMarker::new()
            && let Some(b) = self.button(mtm)
        {
            unsafe { b.performClick(None) };
        }
    }

    /// Take the icon away.
    pub fn remove(self) {
        if let Some(s) = &self.status {
            NSStatusBar::systemStatusBar().removeStatusItem(s);
        }
    }

    pub fn hotkey_unavailable(&mut self) {
        self.hotkey_ok = false;
        self.retitle();
    }

    /// Write every title in the current language.
    pub fn retitle(&mut self) {
        for (it, title) in &self.fixed {
            it.setTitle(&ns(t(title)));
        }
        self.hotkey.setTitle(&ns(t(if self.hotkey_ok { "Global hotkey: ⇧⌘R" } else { "Global hotkey ⇧⌘R unavailable" })));
        // The next update writes the rest.
        self.last = None;
    }

    /// Every title in the menu (self-test).
    pub fn titles(&self) -> Vec<String> {
        [&self.record, &self.pause, &self.hotkey].into_iter().chain(self.fixed.iter().map(|(it, _)| it)).map(|it| it.title().to_string()).collect()
    }

    /// Whether it has an icon: only the app does.
    pub fn has_icon(&self) -> bool {
        self.status.is_some()
    }

    pub fn title(&self) -> Option<String> {
        let mtm = MainThreadMarker::new()?;
        self.button(mtm).map(|b| b.title().to_string())
    }

    pub fn update(&mut self, v: &View) {
        let key = (v.recording, v.paused, v.finishing, v.clock.to_string(), v.replay);
        if self.last.as_ref() == Some(&key) {
            return;
        }
        self.last = Some(key);
        self.record.setTitle(&ns(t(if v.finishing {
            "Saving…"
        } else if v.recording {
            "Stop Recording"
        } else {
            "Start Recording"
        })));
        self.record.setEnabled(!v.finishing);
        self.pause.setTitle(&ns(t(if v.paused { "Resume" } else { "Pause" })));
        self.pause.setEnabled(v.recording);
        self.reveal.setEnabled(v.has_last);
        self.replay.setEnabled(v.replay);
        let Some(mtm) = MainThreadMarker::new() else { return };
        let Some(button) = self.button(mtm) else { return };
        let (symbol, title, red) = if v.finishing {
            ("record.circle", format!(" {}", t("Saving…")), false)
        } else if v.paused {
            ("pause.circle.fill", format!(" {}", v.clock), false)
        } else if v.recording {
            ("record.circle.fill", format!(" {}", v.clock), true)
        } else {
            ("record.circle", String::new(), false)
        };
        if let Some(img) = NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(symbol), Some(&ns("OpenWhy"))) {
            img.setTemplate(!red);
            button.setImage(Some(&img));
        }
        button.setContentTintColor(if red { Some(NSColor::systemRedColor()) } else { None }.as_deref());
        button.setImagePosition(NSCellImagePosition::ImageLeft);
        button.setTitle(&ns(&title));
    }
}

/// The titles in the main menu (self-test).
pub fn main_titles() -> Vec<String> {
    let menu = MainThreadMarker::new().and_then(|mtm| NSApplication::sharedApplication(mtm).mainMenu());
    let subs = menu.iter().flat_map(|m| m.itemArray().to_vec()).filter_map(|it| it.submenu());
    subs.flat_map(|m| m.itemArray().to_vec()).map(|it| it.title().to_string()).filter(|t| !t.is_empty()).collect()
}

/// The app's main menu (it has a Dock icon, so it needs a menu bar):
/// OpenWhy (About, Check for Updates… if there are any, Settings…, Hide, Quit) and Window
/// (Minimize, Close, Show). Settings, Show and Quit go
/// through `Cmd`s; the rest are standard first-responder actions.
pub fn install_main_menu(mtm: MainThreadMarker) -> Retained<Target> {
    let target = Target::new(mtm);
    let item = |title: &str, action: Option<Sel>, key: &str, ours: bool| {
        let it = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(t(title)), action, &ns(key))
        };
        if ours {
            unsafe { it.setTarget(Some(&target)) };
        }
        it
    };
    let submenu = |title: &str, items: Vec<Retained<NSMenuItem>>| {
        let m = NSMenu::initWithTitle(NSMenu::alloc(mtm), &ns(t(title)));
        for it in &items {
            m.addItem(it);
        }
        let parent = item(title, None, "", false);
        parent.setSubmenu(Some(&m));
        (parent, m)
    };
    let hide_others = item("Hide Others", Some(sel!(hideOtherApplications:)), "h", false);
    hide_others.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Option);
    let mut first = vec![item("About OpenWhy", Some(sel!(orderFrontStandardAboutPanel:)), "", false)];
    if super::updater::feed().is_some() {
        first.push(item("Check for Updates…", Some(sel!(checkUpdates:)), "", true));
    }
    first.push(NSMenuItem::separatorItem(mtm));
    let (app_item, _) = submenu(
        "OpenWhy",
        first.into_iter().chain([
            item("Settings…", Some(sel!(showSettings:)), ",", true),
            item("Interview…", Some(sel!(showInterview:)), "i", true),
            NSMenuItem::separatorItem(mtm),
            item("Hide OpenWhy", Some(sel!(hide:)), "h", false),
            hide_others,
            item("Show All", Some(sel!(unhideAllApplications:)), "", false),
            NSMenuItem::separatorItem(mtm),
            item("Quit OpenWhy", Some(sel!(quit:)), "q", true),
        ]).collect(),
    );
    let (win_item, win_menu) = submenu(
        "Window",
        vec![
            item("Minimize", Some(sel!(performMiniaturize:)), "m", false),
            item("Close", Some(sel!(performClose:)), "w", false),
            NSMenuItem::separatorItem(mtm),
            item("Show OpenWhy Window", Some(sel!(showWindow:)), "0", true),
        ],
    );
    let main = NSMenu::new(mtm);
    main.addItem(&app_item);
    main.addItem(&win_item);
    let app = NSApplication::sharedApplication(mtm);
    app.setMainMenu(Some(&main));
    app.setWindowsMenu(Some(&win_menu));
    target
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_app_puts_an_icon_in_the_menu_bar() {
        assert!(has_icon("/Applications/OpenWhy.app"));
        assert!(has_icon("/Users/me/Applications/OpenWhy.app/"));
        // `cargo run`, a check, or a copy beside the app.
        assert!(!has_icon("/Users/me/openwhy/target/release"));
        assert!(!has_icon("/Users/me/openwhy/target/release/deps"));
        assert!(!has_icon("/Applications"));
        assert!(!has_icon(""));
        // And so none is put there by these checks.
        assert!(!has_icon(&NSBundle::mainBundle().bundlePath().to_string()));
    }
}
