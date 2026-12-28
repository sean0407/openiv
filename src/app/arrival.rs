//! The data of the version before the app had this name: they come along when it
//! opens, or later from the settings. What happens to them, and in which order
//! this has to go, is in the header of `moving.rs`.
//!
//! [`Arrival`] keeps where things stand and has no window, so that it can be
//! checked; [`Shell`] is what winit talks to. It has the one window that asks, if
//! the data can't come along, and makes the [`App`] once there is an answer.
//!
//! Copying is done on a thread of its own, as it may take long ([`Arrival::holds`]).
//! Until it is through nothing is read or saved, whatever they click, and the app
//! doesn't quit: it does so afterwards. If it takes longer than [`SOON`] a window
//! says what is going on. A thread that dies is a failure like another
//! ([`Trouble::Stopped`]): nobody waits for it.

use std::path::Path;
use std::process::{Command, Stdio};
use std::cell::Cell;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::WindowId;

use super::{App, Cmd, Gpu, QUEUE, SIG_QUIT, Win, dock, macos, open_window, paint, push, theme, ui};
use crate::i18n::Language;
use crate::moving::{self, Answer, Brought, Doing, Places, Ready, Start, State, Trouble, Watch};

pub struct Arrival {
    /// None in a self-test: nothing is looked for and nothing said.
    at: Option<Places>,
    /// [`Start::Say`] until they have read it.
    pub start: Start,
    /// There are data that can still come.
    pub later: bool,
    /// They were to come from the settings, and didn't.
    pub failed: Option<Trouble>,
    work: Option<Work>,
    /// They want to quit as soon as that is through.
    quit: bool,
}

/// What is quicker than this isn't mentioned.
const SOON: Duration = Duration::from_millis(300);
/// And what is mentioned can be read.
const READ: Duration = Duration::from_millis(600);

struct Work {
    what: Doing,
    since: Instant,
    shown: Cell<Option<Instant>>,
    end: Receiver<Done>,
}

enum Done {
    Start(Start),
    Later(Result<Brought, Trouble>),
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

/// What the window that asks does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Wait,
    Exit,
    /// Something is decided: make the app, or ask again.
    On,
}

impl Arrival {
    /// `at`: where to look; None in a self-test. [`Self::start`] counts once
    /// [`Self::holds`] is over.
    pub fn begin(at: Option<Places>, watch: impl FnOnce() -> Watch<'static> + Send + 'static) -> Arrival {
        let mut a = Arrival { at, start: Start::Go, later: false, failed: None, work: None, quit: false };
        a.work(Doing::Start, move |at| Done::Start(moving::at_start(at, &watch())));
        a
    }

    fn work(&mut self, what: Doing, job: impl FnOnce(&Places) -> Done + Send + 'static) {
        let Some(at) = self.at.clone() else { return };
        let (tx, end) = channel();
        // If it can't begin or dies, `tx` goes, and that is seen.
        let _ = std::thread::Builder::new().name("moving".into()).spawn(move || {
            let _ = tx.send(objc2::rc::autoreleasepool(|_| job(&at)));
            super::wake();
        });
        self.work = Some(Work { what, since: Instant::now(), shown: Cell::new(None), end });
    }

    /// It is at it: nothing else may go on.
    pub fn holds(&self) -> bool {
        self.work.is_some()
    }

    /// What a window has to say about it, and whether the app quits then.
    pub fn shows(&self) -> Option<(Doing, bool)> {
        let w = self.work.as_ref().filter(|w| w.since.elapsed() >= SOON)?;
        w.shown.set(w.shown.get().or(Some(Instant::now())));
        Some((w.what, self.quit))
    }

    /// Whether it is through, and what follows; never waits.
    pub fn poll(&mut self) -> Option<Next> {
        let w = self.work.as_ref()?;
        if w.shown.get().is_some_and(|t| t.elapsed() < READ) {
            return None;
        }
        let done = match (w.end.try_recv(), w.what) {
            (Ok(done), _) => done,
            (Err(TryRecvError::Empty), _) => return None,
            (Err(TryRecvError::Disconnected), Doing::Later) => Done::Later(Err(Trouble::Stopped)),
            (Err(TryRecvError::Disconnected), _) => Done::Start(Start::Stuck(Trouble::Stopped)),
        };
        self.work = None;
        self.look();
        Some(match done {
            Done::Start(s) => {
                self.start = s;
                Next::Stay
            }
            Done::Later(r) => {
                self.failed = r.as_ref().err().copied();
                match r {
                    Ok(b) if b != Default::default() || moving::must_quit() => Next::Reopen,
                    Ok(_) => Next::Stay,
                    Err(_) => Next::Failed,
                }
            }
        })
    }

    /// Give it the time that nobody notices.
    fn wait(&mut self) {
        let t0 = Instant::now();
        while self.holds() && t0.elapsed() < SOON && self.poll().is_none() {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// One look at the window that asks: `quit` if they want that.
    fn turn(&mut self, quit: bool, answer: Option<Answer>, watch: fn() -> Watch<'static>) -> Turn {
        self.quit |= quit || answer == Some(Answer::Quit);
        if !self.holds() && !self.quit {
            let Some(a) = answer else { return Turn::Wait };
            self.answer(a, watch);
        }
        if self.holds() && self.poll().is_none() {
            Turn::Wait
        } else if self.quit {
            Turn::Exit
        } else {
            Turn::On
        }
    }

    /// The person's own, but never in a self-test: then the settings are
    /// somewhere else, too, or [`moving::ready`] says no.
    pub fn real() -> Arrival {
        Arrival::begin(Places::real().filter(|_| !tested()), Watch::real)
    }

    pub fn look(&mut self) {
        self.later = self.at.as_ref().is_some_and(|at| moving::state(at) == State::Later);
    }

    /// What they chose in the window that asks, or that they read it.
    pub fn answer(&mut self, a: Answer, watch: impl FnOnce() -> Watch<'static> + Send + 'static) {
        if self.holds() {
            return;
        }
        let Some(at) = &self.at else { return };
        match (a, &self.start) {
            (Answer::Again, Start::Stuck(_)) => self.work(Doing::Start, move |at| Done::Start(moving::at_start(at, &watch()))),
            (Answer::Empty, Start::Stuck(_)) => self.work(Doing::Empty, |at| Done::Start(moving::begin_empty(at).map_or_else(Start::Stuck, |()| Start::Go))),
            (Answer::Seen, Start::Say(_)) => {
                moving::seen(at);
                self.start = Start::Go;
            }
            _ => {}
        }
    }

    /// Bring them over now, if everything here is `saved`.
    pub fn bring(&mut self, saved: bool, watch: impl FnOnce() -> Watch<'static> + Send + 'static) {
        if self.holds() {
            return;
        }
        if !saved {
            self.failed = Some(Trouble::Unsaved);
            return;
        }
        self.work(Doing::Later, move |at| Done::Later(moving::carry(at, &watch())));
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
    /// From here on `tick` does nothing but wait for it, and [`stopped`] keeps
    /// them from changing anything.
    pub(super) fn bring_over(&mut self) {
        if self.leaving || self.quitting || self.st.arrival.holds() || !(moving::must_quit() || self.st.may_bring()) {
            return;
        }
        // With what is saved here, nothing is left to be saved later.
        let saved = moving::must_quit() || self.st.interview.saved();
        self.st.arrival.bring(saved, Watch::real);
        if self.st.arrival.holds() {
            // No update makes it quit in the middle.
            super::updater::tick(super::updater::Busy::Recording, true);
        }
        self.redraw_all();
    }

    fn redraw_all(&self) {
        for w in [&self.main, &self.settings_win].into_iter().flatten() {
            w.window.request_redraw();
        }
    }

    /// It is through.
    fn brought(&mut self, next: Next) {
        let quit = std::mem::take(&mut self.st.arrival.quit);
        match next {
            Next::Reopen if quit => end(),
            Next::Reopen => reopen(),
            _ if quit && moving::must_quit() => end(),
            _ if quit => push(Cmd::Quit),
            Next::Failed if moving::must_quit() => self.shut(),
            Next::Failed | Next::Stay => {}
        }
        self.redraw_all();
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

    /// In place of `tick` while it holds, and once nothing can be saved: only the
    /// result, another try, or the end.
    pub(super) fn tick_shut(&mut self) {
        let mut cmds: Vec<Cmd> = std::mem::take(&mut *QUEUE.lock().unwrap());
        cmds.append(&mut self.st.cmds);
        let quit = SIG_QUIT.swap(false, Ordering::SeqCst) || cmds.contains(&Cmd::Quit);
        if self.st.arrival.holds() {
            self.st.arrival.quit |= quit;
            if let Some(next) = self.st.arrival.poll() {
                self.brought(next);
            }
            return;
        }
        if quit {
            end();
        }
        if cmds.contains(&Cmd::BringOver) {
            self.bring_over();
        }
    }
}

/// Whether a window mustn't hear of this while [`Arrival::holds`]: it would change
/// or save something.
pub(super) fn stopped(event: &WindowEvent) -> bool {
    use winit::event::ElementState::Pressed;
    match event {
        WindowEvent::KeyboardInput { event, .. } => event.state == Pressed,
        WindowEvent::MouseInput { state, .. } => *state == Pressed,
        WindowEvent::Touch(_) | WindowEvent::Ime(_) | WindowEvent::DroppedFile(_) | WindowEvent::CloseRequested => true,
        _ => false,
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
    pub fn new(mut arrival: Arrival, make: Make) -> anyhow::Result<Shell> {
        arrival.wait();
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
        if arrival.holds() || matches!(arrival.start, Start::Stuck(_)) {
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
        let quit = SIG_QUIT.swap(false, Ordering::SeqCst) || cmds.contains(&Cmd::Quit);
        match a.arrival.turn(quit, a.answer.take(), Watch::real) {
            Turn::Wait => return,
            Turn::Exit => {
                dock::allow_terminate();
                return el.exit();
            }
            Turn::On => {}
        }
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
        let (arrival, answer) = (&self.arrival, &mut self.answer);
        paint(gpu, win, |ui| {
            use egui::{Key, Modifiers};
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Q) || i.consume_key(Modifiers::COMMAND, Key::W)) {
                *answer = Some(Answer::Quit);
            }
            let zh = Language::default().is_chinese();
            if let Some((what, quit)) = arrival.shows() {
                moving::show_doing(ui, what, quit, zh);
            } else if let Some(a) = moving::show(ui, &arrival.start, zh) {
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
        if let Some(a) = self.asking.as_mut().filter(|a| a.arrival.holds()) {
            next = now + Duration::from_millis(50);
            if let Some(w) = &mut a.win {
                w.repaint_at = w.repaint_at.or(Some(next));
            }
        }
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

    fn open(is: bool) -> impl FnOnce() -> Watch<'static> + Send {
        move || Watch { running: if is { &|| true } else { &|| false }, step: &|_| Ok(()) }
    }

    /// Until it is through.
    fn through(a: &mut Arrival) -> Option<Next> {
        let t0 = Instant::now();
        while a.holds() {
            if let Some(next) = a.poll() {
                return Some(next);
            }
            assert!(t0.elapsed() < Duration::from_secs(20), "it never ends");
            std::thread::sleep(Duration::from_millis(2));
        }
        None
    }

    fn begun(at: &Places, is: bool) -> Arrival {
        let mut a = Arrival::begin(Some(at.clone()), open(is));
        through(&mut a);
        a
    }

    fn answered(a: &mut Arrival, answer: Answer, is: bool) {
        a.answer(answer, open(is));
        through(a);
    }

    fn brought(a: &mut Arrival, is: bool) -> Next {
        a.bring(true, open(is));
        through(a).unwrap()
    }

    #[test]
    fn they_come_when_the_app_opens_and_it_says_so_once() {
        let (_f, at) = made_up("first");
        let mut a = begun(&at, false);
        assert!(matches!(&a.start, Start::Say(b) if b.files == ["cards.json"]) && !a.later);
        // Not read yet: said again the next time.
        assert!(matches!(begun(&at, false).start, Start::Say(_)));
        answered(&mut a, Answer::Seen, false);
        assert_eq!(a.start, Start::Go);
        assert_eq!(begun(&at, false).start, Start::Go);
    }

    #[test]
    fn it_asks_until_they_can_come_or_the_person_begins_empty() {
        let (_f, at) = made_up("stuck");
        let mut a = begun(&at, true);
        assert_eq!(a.start, Start::Stuck(Trouble::Running));
        answered(&mut a, Answer::Again, true);
        assert!(a.start == Start::Stuck(Trouble::Running) && !at.new().exists());
        // What isn't an answer to this changes nothing.
        answered(&mut a, Answer::Seen, false);
        assert!(a.start == Start::Stuck(Trouble::Running) && !at.new().exists());
        answered(&mut a, Answer::Empty, true);
        assert!(a.start == Start::Go && a.later, "the settings offer them");
        assert!(!at.new().join("cards.json").exists());
        // And later they come.
        assert_eq!((brought(&mut a, true), a.failed, a.later), (Next::Failed, Some(Trouble::Running), true));
        assert_eq!((brought(&mut a, false), a.failed, a.later), (Next::Reopen, None, false));
        assert!(at.new().join("cards.json").exists());
        assert_eq!(brought(&mut a, false), Next::Stay);
    }

    #[test]
    fn it_asks_again_when_trying_once_more_works() {
        let (_f, at) = made_up("again");
        let mut a = begun(&at, true);
        answered(&mut a, Answer::Again, false);
        assert!(matches!(a.start, Start::Say(_)));
    }

    /// A disk that takes until it is told, or 10 seconds.
    fn slow(go: &'static std::sync::atomic::AtomicBool) -> impl Fn(moving::Step<'_>) -> std::io::Result<()> + 'static {
        move |s| {
            let t0 = Instant::now();
            while s == moving::Step::Place && !go.load(Ordering::SeqCst) && t0.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        }
    }

    /// Nobody waits for the copy but the window that says so; what they click
    /// changes nothing, and quitting leaves nothing half done.
    #[test]
    fn a_slow_copy_is_said_and_finished_before_the_app_goes() {
        static GO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let (_f, at) = made_up("slow");
        let watch = || Watch { running: &|| false, step: Box::leak(Box::new(slow(&GO))) };
        let mut a = Arrival::begin(Some(at.clone()), watch);
        assert!(a.holds() && a.shows().is_none(), "at first nothing is said");
        a.wait();
        assert!(a.holds());
        assert_eq!(a.shows(), Some((Doing::Start, false)));
        // Another answer, another try: there is one already.
        assert_eq!(a.turn(false, Some(Answer::Empty), || unreachable!()), Turn::Wait);
        a.bring(true, || unreachable!());
        assert!(a.holds() && a.failed.is_none());
        assert_eq!(a.turn(true, None, Watch::real), Turn::Wait, "not in the middle");
        assert_eq!(a.shows(), Some((Doing::Start, true)));
        assert!(!at.new().exists());
        GO.store(true, Ordering::SeqCst);
        let t0 = Instant::now();
        while a.turn(false, None, Watch::real) == Turn::Wait {
            assert!(t0.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(a.turn(false, None, Watch::real), Turn::Exit);
        assert!(at.new().join("cards.json").exists());
        assert!(matches!(begun(&at, false).start, Start::Say(_)), "said the next time");
    }

    #[test]
    fn what_is_said_can_be_read_and_what_is_quick_is_not_said() {
        let (_f, at) = made_up("quick");
        let mut a = Arrival::begin(Some(at), open(false));
        a.wait();
        assert!(!a.holds() && a.shows().is_none() && matches!(a.start, Start::Say(_)));
        // It was on the screen, so it stays there for a moment.
        let (_f, at) = made_up("read");
        let mut a = Arrival::begin(Some(at), open(false));
        std::thread::sleep(SOON);
        assert!(a.shows().is_some());
        let t0 = Instant::now();
        through(&mut a);
        assert!(t0.elapsed() >= READ - Duration::from_millis(50) && t0.elapsed() < READ * 5, "{:?}", t0.elapsed());
    }

    /// A mistake in the program while it copies.
    #[test]
    fn a_thread_that_dies_is_a_failure_and_no_endless_wait() {
        let dies = || Watch { running: &|| false, step: &|s| if s == moving::Step::Place { panic!("made up") } else { Ok(()) } };
        let (_f, at) = made_up("dies");
        let mut a = Arrival::begin(Some(at.clone()), dies);
        through(&mut a);
        assert!(a.start == Start::Stuck(Trouble::Stopped) && !at.new().exists());
        answered(&mut a, Answer::Empty, false);
        assert_eq!(a.start, Start::Go);
        a.bring(true, dies);
        assert_eq!((through(&mut a), a.failed, a.later), (Some(Next::Failed), Some(Trouble::Stopped), true));
        assert_eq!((brought(&mut a, false), a.failed), (Next::Reopen, None));
        assert!(at.new().join("cards.json").exists());
    }

    #[test]
    fn cards_that_cant_be_saved_are_said_as_what_they_are() {
        let (_f, at) = made_up("unsaved");
        let mut a = begun(&at, true);
        answered(&mut a, Answer::Empty, false);
        a.bring(false, || unreachable!());
        assert!(!a.holds() && a.failed == Some(Trouble::Unsaved) && !at.new().join("cards.json").exists());
        let said = |zh| moving::later_words(a.failed.unwrap(), false, zh);
        let (zh, en) = (said(true), said(false));
        assert!(zh.contains("經歷卡") && zh.contains("職缺") && !zh.contains("出錯") && !zh.contains("帶不過來"), "{zh}");
        assert!(en.contains("cards") && en.contains("job") && !en.contains("could not come") && !en.contains("Error"), "{en}");
        // It is the app that says whether they are.
        let code = include_str!("arrival.rs").split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(code.contains("let saved = moving::must_quit() || self.st.interview.saved();") && code.contains(".bring(saved, Watch::real)"));
    }

    /// While it holds, a window takes no click and no key, and isn't closed.
    #[test]
    fn nothing_can_be_changed_meanwhile() {
        use winit::event::{DeviceId, ElementState, MouseButton};
        let click = |state| WindowEvent::MouseInput { device_id: DeviceId::dummy(), state, button: MouseButton::Left };
        assert!(stopped(&click(ElementState::Pressed)) && stopped(&WindowEvent::CloseRequested));
        assert!(!stopped(&click(ElementState::Released)) && !stopped(&WindowEvent::RedrawRequested) && !stopped(&WindowEvent::Focused(true)));
        let app = include_str!("mod.rs").split("impl ApplicationHandler for App").nth(1).unwrap().split("fn window_event(").nth(1).unwrap();
        assert!(app.find("arrival.holds() && arrival::stopped(&event)").unwrap() < app.find("on_window_event").unwrap());
        for what in [Doing::Start, Doing::Empty, Doing::Later] {
            for quit in [true, false] {
                let (zh, en) = (moving::doing_words(what, quit, true), moving::doing_words(what, quit, false));
                assert!(zh.lines().count() == 2 && en.lines().count() == 2 && zh.contains("就會結束") == quit && en.contains("quits") == quit, "{zh} {en}");
            }
        }
    }

    #[test]
    fn a_self_test_finds_nothing_and_says_nothing() {
        let mut a = Arrival::begin(None, open(false));
        assert!(a.start == Start::Go && !a.holds() && !a.later && a.choices().is_empty());
        a.bring(true, open(false));
        assert!(!a.holds() && a.failed.is_none());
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
