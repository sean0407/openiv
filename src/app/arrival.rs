//! The data of the version before the app had this name: they come along when it
//! opens, or later from the settings. What happens to them, and in which order
//! this has to go, is in the header of `moving.rs`.
//!
//! [`Arrival`] keeps where things stand and has no window, so that it can be
//! checked; [`Shell`] is what winit talks to. It has the one window that asks, if
//! the data can't come along, and makes the [`App`] once there is an answer.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::WindowId;

use super::{App, Cmd, Gpu, QUEUE, SIG_QUIT, Win, dock, macos, open_window, paint, theme, ui};
use crate::i18n::Language;
use crate::moving::{self, Answer, Places, Ready, Start, State, Trouble, Watch};

pub struct Arrival {
    /// None in a self-test: nothing is looked for and nothing said.
    at: Option<Places>,
    /// [`Start::Say`] until they have read it.
    pub start: Start,
    /// There are data that can still come.
    pub later: bool,
    /// They were to come from the settings, and didn't.
    pub failed: Option<Trouble>,
}

/// What follows from the data coming later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// End the app at once and open it anew: it has the old state in memory.
    Reopen,
    /// The window says why; the app may go on if [`moving::must_quit`] isn't so.
    Failed,
    /// There was nothing to do.
    Stay,
}

impl Arrival {
    /// `at`: where to look; None in a self-test.
    pub fn begin(at: Option<Places>, watch: &Watch) -> Arrival {
        let start = at.as_ref().map_or(Start::Go, |at| moving::at_start(at, watch));
        let mut a = Arrival { at, start, later: false, failed: None };
        a.look();
        a
    }

    /// The person's own, but never in a self-test: then the settings are
    /// somewhere else, too, or [`moving::ready`] says no.
    pub fn real() -> Arrival {
        Arrival::begin(Places::real().filter(|_| !tested()), &Watch::real())
    }

    pub fn look(&mut self) {
        self.later = self.at.as_ref().is_some_and(|at| moving::state(at) == State::Later);
    }

    /// What they chose in the window that asks, or that they read it.
    pub fn answer(&mut self, a: Answer, watch: &Watch) {
        let Some(at) = &self.at else { return };
        match (a, &self.start) {
            (Answer::Again, Start::Stuck(_)) => self.start = moving::at_start(at, watch),
            (Answer::Empty, Start::Stuck(_)) => self.start = moving::begin_empty(at).map_or_else(Start::Stuck, |()| Start::Go),
            (Answer::Seen, Start::Say(_)) => {
                moving::seen(at);
                self.start = Start::Go;
            }
            _ => {}
        }
        self.look();
    }

    /// Bring them over now. The caller has saved what there was to save.
    pub fn bring(&mut self, watch: &Watch) -> Next {
        let Some(at) = &self.at else { return Next::Stay };
        self.failed = None;
        let r = moving::carry(at, watch);
        self.look();
        match r {
            Ok(b) if b != Default::default() || moving::must_quit() => Next::Reopen,
            Ok(_) => Next::Stay,
            Err(t) => {
                self.failed = Some(t);
                Next::Failed
            }
        }
    }

    /// The old app's choices about updates, if something came from it.
    fn choices(&self) -> Vec<(String, bool)> {
        if matches!(self.start, Start::Say(_)) { moving::choices(&moving::old_defaults()) } else { vec![] }
    }
}

/// A script or a self-test drives the app: nothing of the person's may change.
fn tested() -> bool {
    super::scripted() || ["REC_GUI_SELFTEST", "REC_GUI_SHOT"].iter().any(|k| std::env::var_os(k).is_some())
}

/// End now. Nothing is saved: what is in memory is older than what is on disk.
pub fn end() -> ! {
    // SAFETY: a plain call.
    unsafe { libc::_exit(0) }
}

/// Open the app again as soon as this process is gone, and end it.
pub fn reopen() -> ! {
    let bundle = objc2_foundation::NSBundle::mainBundle().bundlePath().to_string();
    let exe = std::env::current_exe().unwrap_or_default();
    if let Err(e) = once_gone(std::process::id(), &opener(&bundle, &exe)).spawn() {
        eprintln!("rec: the app can't open itself again: {e}");
    }
    end()
}

/// The command that opens the app: by its bundle, or outside of one the program.
fn opener(bundle: &str, exe: &Path) -> Vec<String> {
    if bundle.ends_with(".app") { vec!["/usr/bin/open".into(), bundle.into()] } else { vec![exe.to_string_lossy().into(), "gui".into()] }
}

/// Run `then` when the process `pid` has ended.
fn once_gone(pid: u32, then: &[String]) -> Command {
    use std::os::unix::process::CommandExt;
    let mut c = Command::new("/bin/sh");
    c.args(["-c", "while /bin/kill -0 \"$0\" 2>/dev/null; do /bin/sleep 0.2; done; exec \"$@\"", &pid.to_string()]).args(then);
    // Its own group: it stays when this one ends.
    c.process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c
}

impl App {
    /// Bring the old data over, if nothing is under way that would still be saved.
    pub(super) fn bring_over(&mut self) {
        if self.leaving || self.quitting || !(moving::must_quit() || self.st.may_bring()) {
            return;
        }
        // With what is saved here, nothing is left to be saved later.
        if !moving::must_quit() && !self.st.interview.saved() {
            self.st.arrival.failed = Some(Trouble::NotYet);
            return;
        }
        match self.st.arrival.bring(&Watch::real()) {
            Next::Reopen => reopen(),
            Next::Failed if moving::must_quit() => self.shut(),
            Next::Failed | Next::Stay => {}
        }
        if let Some(w) = &self.settings_win {
            w.window.request_redraw();
        }
    }

    /// Nothing can be saved any more: only the window that says so stays.
    fn shut(&mut self) {
        if let Some(s) = self.st.preview.take() {
            let _ = s.finish();
        }
        if let Some(c) = self.st.spare_cam.take() {
            c.stop();
        }
        (self.main, self.interview_win, self.main_visible) = (None, None, false);
        self.preview_textures.clear();
        self.st.preview_tex = None;
        if let Some(m) = self.menubar.take() {
            m.remove();
        }
        for id in [super::HOTKEY_RECORD, super::HOTKEY_REPLAY, super::HOTKEY_SCREEN] {
            crate::hotkey::unregister(id);
        }
    }

    /// In place of `tick` from then on: only another try, or the end.
    pub(super) fn tick_shut(&mut self) {
        let mut cmds: Vec<Cmd> = std::mem::take(&mut *QUEUE.lock().unwrap());
        cmds.append(&mut self.st.cmds);
        if SIG_QUIT.swap(false, Ordering::SeqCst) || cmds.contains(&Cmd::Quit) {
            end();
        }
        if cmds.contains(&Cmd::BringOver) {
            self.bring_over();
        }
    }
}

type Make = Box<dyn FnOnce(Ready, Arrival) -> App>;

/// The app, or before it the window that asks.
pub struct Shell {
    asking: Option<Asking>,
    make: Option<Make>,
    app: Option<App>,
}

struct Asking {
    arrival: Arrival,
    gpu: Option<Gpu>,
    win: Option<Win>,
    answer: Option<Answer>,
}

impl Shell {
    /// `make` builds the app as soon as it may read and save.
    pub fn new(arrival: Arrival, make: Make) -> anyhow::Result<Shell> {
        let mut s = Shell { asking: None, make: Some(make), app: None };
        if let Some(arrival) = s.go_on(arrival) {
            // Nobody is there to ask.
            anyhow::ensure!(!tested(), "data from the previous version wait for an answer: set REC_SETTINGS to test with other settings");
            s.asking = Some(Asking { arrival, gpu: None, win: None, answer: None });
        }
        Ok(s)
    }

    /// Make the app, or give `arrival` back because there is something to ask.
    fn go_on(&mut self, mut arrival: Arrival) -> Option<Arrival> {
        if matches!(arrival.start, Start::Stuck(_)) {
            return Some(arrival);
        }
        match moving::ready() {
            Some(r) => {
                super::updater::begin_with(&arrival.choices());
                self.app = self.make.take().map(|make| make(r, arrival));
                None
            }
            None => {
                arrival.start = Start::Stuck(Trouble::NotYet);
                Some(arrival)
            }
        }
    }

    /// What was answered, and commands from the Dock.
    fn step(&mut self, el: &ActiveEventLoop) {
        let Some(a) = &mut self.asking else { return };
        let cmds: Vec<Cmd> = std::mem::take(&mut *QUEUE.lock().unwrap());
        if SIG_QUIT.swap(false, Ordering::SeqCst) || cmds.contains(&Cmd::Quit) || a.answer == Some(Answer::Quit) {
            dock::allow_terminate();
            el.exit();
            return;
        }
        let Some(answer) = a.answer.take() else { return };
        a.arrival.answer(answer, &Watch::real());
        if let Some(w) = &a.win {
            w.window.request_redraw();
        }
        let Some(a) = self.asking.take() else { return };
        match self.go_on(a.arrival) {
            Some(arrival) => self.asking = Some(Asking { arrival, ..a }),
            None => {
                if let Some(app) = &mut self.app {
                    // The window that asked goes when there is another one.
                    app.resumed(el);
                }
            }
        }
    }
}

impl Asking {
    fn draw(&mut self) {
        let (Some(gpu), Some(win)) = (&self.gpu, &mut self.win) else { return };
        let (start, answer) = (&self.arrival.start, &mut self.answer);
        paint(gpu, win, |ui| {
            use egui::{Key, Modifiers};
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Q) || i.consume_key(Modifiers::COMMAND, Key::W)) {
                *answer = Some(Answer::Quit);
            }
            if let Some(a) = moving::show(ui, start, Language::default().is_chinese()) {
                *answer = Some(a);
            }
            ui::title_strip(ui);
        });
    }

    fn event(&mut self, event: &WindowEvent) {
        let Some(win) = &mut self.win else { return };
        let resp = win.egui.on_window_event(&win.window, event);
        match event {
            WindowEvent::CloseRequested => self.answer = Some(Answer::Quit),
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                let s = win.window.inner_size();
                (win.config.width, win.config.height) = (s.width.max(1), s.height.max(1));
                if let Some(g) = &self.gpu {
                    win.surface.configure(&g.device, &win.config);
                }
                win.window.request_redraw();
            }
            WindowEvent::ThemeChanged(_) => {
                theme::set_accent(theme::system_accent());
                theme::apply(&win.ctx);
                win.window.request_redraw();
            }
            _ if resp.repaint => win.window.request_redraw(),
            _ => {}
        }
    }
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if let Some(app) = &mut self.app {
            return app.resumed(el);
        }
        if let Some(a) = self.asking.as_mut().filter(|a| a.win.is_none()) {
            a.win = Some(open_window(&mut a.gpu, el, moving::NAME, (560.0, 460.0), (360.0, 360.0)));
            macos::activate();
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, e: ()) {
        match &mut self.app {
            Some(app) => app.user_event(el, e),
            None => self.step(el),
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(app) = &mut self.app {
            return app.window_event(el, id, event);
        }
        if let Some(a) = self.asking.as_mut().filter(|a| a.win.as_ref().is_some_and(|w| w.window.id() == id)) {
            a.event(&event);
        }
        self.step(el);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(app) = &mut self.app {
            return app.about_to_wait(el);
        }
        self.step(el);
        let now = Instant::now();
        let mut next = now + Duration::from_millis(250);
        if let Some(w) = self.asking.as_mut().and_then(|a| a.win.as_mut())
            && let Some(t) = w.repaint_at
        {
            if t <= now {
                w.repaint_at = None;
                w.window.request_redraw();
            } else {
                next = next.min(t);
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(next));
    }
}

impl super::State {
    /// Nothing is under way that would still have to be saved, or be lost.
    pub fn may_bring(&self) -> bool {
        may_bring(self.busy(), self.finishing, super::updater::installing(), self.interview.holds())
    }

    /// Some if the settings have the part about it: whether it can be done now.
    pub fn offer(&self) -> Option<bool> {
        (self.arrival.later && self.arrival.failed.is_none()).then(|| self.may_bring())
    }
}

fn may_bring(busy: super::updater::Busy, finishing: bool, installing: bool, holds: bool) -> bool {
    busy == super::updater::Busy::No && !finishing && !installing && !holds
}


#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::updater::Busy;
    use super::*;

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Someone's folders, with a card of the previous version.
    fn made_up(name: &str) -> (Folder, Places) {
        let dir = std::env::temp_dir().join(format!("openwhy-arrival-{name}-{}", std::process::id()));
        let at = Places::at(&dir);
        std::fs::create_dir_all(at.old()).unwrap();
        std::fs::write(at.old().join("cards.json"), r#"[{"title": "old"}]"#).unwrap();
        (Folder(dir), at)
    }

    fn open(is: bool) -> Watch<'static> {
        Watch { running: if is { &|| true } else { &|| false }, step: &|_| Ok(()) }
    }

    #[test]
    fn they_come_when_the_app_opens_and_it_says_so_once() {
        let (_f, at) = made_up("first");
        let mut a = Arrival::begin(Some(at.clone()), &open(false));
        assert!(matches!(&a.start, Start::Say(b) if b.files == ["cards.json"]) && !a.later);
        // Not read yet: said again the next time.
        assert!(matches!(Arrival::begin(Some(at.clone()), &open(false)).start, Start::Say(_)));
        a.answer(Answer::Seen, &open(false));
        assert_eq!(a.start, Start::Go);
        assert_eq!(Arrival::begin(Some(at), &open(false)).start, Start::Go);
    }

    #[test]
    fn it_asks_until_they_can_come_or_the_person_begins_empty() {
        let (_f, at) = made_up("stuck");
        let mut a = Arrival::begin(Some(at.clone()), &open(true));
        assert_eq!(a.start, Start::Stuck(Trouble::Running));
        a.answer(Answer::Again, &open(true));
        assert!(a.start == Start::Stuck(Trouble::Running) && !at.new().exists());
        // What isn't an answer to this changes nothing.
        a.answer(Answer::Seen, &open(false));
        assert!(a.start == Start::Stuck(Trouble::Running) && !at.new().exists());
        a.answer(Answer::Empty, &open(true));
        assert!(a.start == Start::Go && a.later, "the settings offer them");
        assert!(!at.new().join("cards.json").exists());
        // And later they come.
        assert_eq!((a.bring(&open(true)), a.failed, a.later), (Next::Failed, Some(Trouble::Running), true));
        assert_eq!((a.bring(&open(false)), a.failed, a.later), (Next::Reopen, None, false));
        assert!(at.new().join("cards.json").exists());
        assert_eq!(a.bring(&open(false)), Next::Stay);
    }

    #[test]
    fn it_asks_again_when_trying_once_more_works() {
        let (_f, at) = made_up("again");
        let mut a = Arrival::begin(Some(at), &open(true));
        a.answer(Answer::Again, &open(false));
        assert!(matches!(a.start, Start::Say(_)));
    }

    #[test]
    fn a_self_test_finds_nothing_and_says_nothing() {
        let mut a = Arrival::begin(None, &open(false));
        assert!(a.start == Start::Go && !a.later && a.choices().is_empty());
        assert_eq!(a.bring(&open(false)), Next::Stay);
        // `real` is None for one, and the command line has no such thing.
        let code = |t: &str| t.split("#[cfg(test)]\nmod tests").next().unwrap().to_string();
        assert!(code(include_str!("arrival.rs")).contains("Places::real().filter(|_| !tested())"));
        assert!(!code(include_str!("../main.rs")).contains("at_start"));
    }

    #[test]
    fn they_come_only_while_nothing_is_left_to_save() {
        assert!(may_bring(Busy::No, false, false, false));
        for busy in [Busy::Recording, Busy::Replay, Busy::Interview] {
            assert!(!may_bring(busy, false, false, false));
        }
        assert!(!may_bring(Busy::No, true, false, false) && !may_bring(Busy::No, false, true, false) && !may_bring(Busy::No, false, false, true));
    }

    /// After the copy the app ends without a word: whatever it saved on the way out
    /// would take the place of what came.
    #[test]
    fn nothing_is_saved_between_the_copy_and_the_end() {
        let code = include_str!("arrival.rs").split("#[cfg(test)]\nmod tests").next().unwrap();
        let body = |name: &str| code.split(&format!("fn {name}(")).nth(1).unwrap().split("\n}\n").next().unwrap().to_string();
        assert!(body("end").contains("libc::_exit(0)"));
        assert!(body("reopen").trim_end().ends_with("end()"));
        assert!(code.contains("Next::Reopen => reopen(),"));
        // Everything else the app does in turn stops there, too.
        let app = include_str!("mod.rs");
        let tick = app.split("fn tick(&mut self").nth(1).unwrap();
        assert!(tick.find("return self.tick_shut();").unwrap() < tick.find("self.sync_language()").unwrap());
    }

    #[test]
    fn it_opens_again_only_once_it_is_gone() {
        assert_eq!(opener("/Applications/A b.app", Path::new("/x")), ["/usr/bin/open", "/Applications/A b.app"]);
        assert_eq!(opener("/target/release", Path::new("/target/release/app")), ["/target/release/app", "gui"]);
        let (f, _) = made_up("reopen");
        let mark = f.0.join("a 'mark' $HOME");
        let mut first = Command::new("/bin/sleep").arg("1").spawn().unwrap();
        let mut then = once_gone(first.id(), &["/usr/bin/touch".into(), mark.to_string_lossy().into()]).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(!mark.exists(), "the first one is still there");
        first.wait().unwrap();
        assert!(then.wait().unwrap().success() && mark.exists());
    }
}
