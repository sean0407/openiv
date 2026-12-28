//! Nothing is read from or saved in the new folder before the person has
//! answered. How the app uses it is in the header of `moving.rs`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{NAME, Places, State, state};

/// The person has answered, or there was nothing to ask. `App::new` takes one, and
/// nothing but [`ready`] makes one.
#[derive(Debug)]
pub struct Ready(());

/// None while old data wait for an answer, and once [`must_quit`].
pub fn ready() -> Option<Ready> {
    (!must_quit() && answered()).then_some(Ready(()))
}

/// The folder where the app keeps everything. While old data wait for an answer,
/// and once [`must_quit`], it is one that can't be there: nothing is read, and
/// whatever wants to save gets an error.
pub fn folder() -> PathBuf {
    if !must_quit() && answered() { support().join(NAME) } else { nowhere() }
}

static CLOSED: AtomicBool = AtomicBool::new(false);

/// Old data came, or were about to, while the app had the new ones in memory. It
/// can't save any more, and has to be opened anew.
pub fn must_quit() -> bool {
    CLOSED.load(Ordering::SeqCst)
}

/// For good: there is no way to open it again.
pub(super) fn close() {
    CLOSED.store(true, Ordering::SeqCst);
}

/// Whether this process may already have read what is in there.
pub(super) fn in_use(at: &Places) -> bool {
    YES.load(Ordering::SeqCst) && Places::real().as_ref() == Some(at)
}

/// In something that isn't a folder, nobody can make one.
fn nowhere() -> PathBuf {
    PathBuf::from("/dev/null").join(NAME)
}

static YES: AtomicBool = AtomicBool::new(false);

/// Once it is so it stays so: nothing makes the old data wait again.
fn answered() -> bool {
    if !YES.load(Ordering::SeqCst) && Places::real().is_none_or(|at| open(&at)) {
        YES.store(true, Ordering::SeqCst);
    }
    YES.load(Ordering::SeqCst)
}

fn open(at: &Places) -> bool {
    state(at) != State::First
}

/// The person's `Application Support`; made up in a test.
pub(super) fn support() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("openwhy-test-{}", std::process::id()));
    }
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Library/Application Support")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{Start, Trouble, Watch, at_start, begin_empty, carry};
    use super::*;

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn made_up(name: &str) -> (Folder, Places) {
        let dir = std::env::temp_dir().join(format!("openwhy-gate-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("OpenIV/more/deep")).unwrap();
        std::fs::write(dir.join("OpenIV/settings.json"), "{}").unwrap();
        std::fs::write(dir.join("OpenIV/more/deep/a.json"), "[]").unwrap();
        let at = Places::at(&dir);
        (Folder(dir), at)
    }

    fn closed() -> Watch<'static> {
        Watch { running: &|| false, step: &|_| Ok(()) }
    }

    #[test]
    fn it_opens_with_the_answer_and_not_before() {
        let still_open = Watch { running: &|| true, step: &|_| Ok(()) };
        for again in [true, false] {
            let (_f, at) = made_up(if again { "again" } else { "empty" });
            assert!(!open(&at));
            assert_eq!(at_start(&at, &still_open), Start::Stuck(Trouble::Running));
            assert!(!open(&at), "it failed, and nobody has answered");
            if again { drop(carry(&at, &closed()).unwrap()) } else { begin_empty(&at).unwrap() }
            assert!(open(&at));
        }
    }

    #[test]
    fn until_then_nothing_can_be_saved() {
        let dir = nowhere();
        assert!(std::fs::create_dir_all(&dir).is_err());
        assert!(std::fs::write(dir.join("settings.json"), "{}").is_err());
        assert!(crate::interview::budget::write_private(&dir.join("cards.json"), b"[]").is_err());
        assert!(crate::interview::cards::save(&dir.join("cards.json"), &[]).is_err());
        assert!(!dir.exists());
    }

    /// Folders that may not be written to are copied, and don't keep a failed try
    /// from being cleared up.
    #[test]
    fn a_folder_nobody_may_write_to_is_no_hindrance() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let (f, at) = made_up("read-only");
        let mode = |p: &Path, m| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        mode(&at.old().join("more/deep"), 0o500);
        mode(&at.old().join("more"), 0o500);
        let no = Watch { running: &|| false, step: &|s| if s == super::super::Step::Place { Err(std::io::Error::from_raw_os_error(libc::EIO)) } else { Ok(()) } };
        assert_eq!(carry(&at, &no), Err(Trouble::Disk(libc::EIO)));
        assert_eq!(std::fs::read_dir(&f.0).unwrap().count(), 1, "only the old one");
        carry(&at, &closed()).unwrap();
        let new = at.new().join("more");
        assert_eq!(std::fs::metadata(&new).unwrap().mode() & 0o777, 0o500);
        assert_eq!(std::fs::read(new.join("deep/a.json")).unwrap(), b"[]");
        for top in [at.old(), at.new()] {
            mode(&top.join("more"), 0o700);
            mode(&top.join("more/deep"), 0o700);
        }
    }

    /// What was made with a link in the new folder would be outside of it.
    #[test]
    fn a_link_in_the_new_folder_isnt_followed() {
        let (f, at) = made_up("link");
        begin_empty(&at).unwrap();
        let out = f.0.join("outside");
        std::fs::create_dir(&out).unwrap();
        std::os::unix::fs::symlink(&out, at.new().join("more")).unwrap();
        let b = carry(&at, &closed()).unwrap();
        assert_eq!((b.files, b.kept), (vec!["settings.json".to_string()], vec!["more/deep/a.json".to_string()]));
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
    }

    /// Only what has exactly the name of a try is cleared up.
    #[test]
    fn what_only_looks_like_a_try_stays() {
        let (f, at) = made_up("names");
        for name in [".OpenWhy.partial-", ".OpenWhy.partial-1a", ".OpenWhy.partial-7.bak", ".OpenWhy.partial-77"] {
            std::fs::create_dir(f.0.join(name)).unwrap();
        }
        std::fs::write(f.0.join(".OpenWhy.partial-8"), "a file").unwrap();
        carry(&at, &closed()).unwrap();
        let there = |n: &str| f.0.join(n).exists();
        assert!(!there(".OpenWhy.partial-77"));
        assert!([".OpenWhy.partial-", ".OpenWhy.partial-1a", ".OpenWhy.partial-7.bak", ".OpenWhy.partial-8"].into_iter().all(there));
    }

    /// The app is open while they are added, and saves its first card and its
    /// first settings just before.
    #[test]
    fn what_is_written_at_the_last_moment_stays() {
        let (_f, at) = made_up("last");
        std::fs::write(at.old().join("cards.json"), r#"[{"title": "old"}]"#).unwrap();
        begin_empty(&at).unwrap();
        std::fs::write(at.new().join("cards.json"), "[]").unwrap();
        let mine = [("cards.json", r#"[{"title": "new"}]"#), ("settings.json", r#"{"fps": 24}"#)];
        let save = Watch { running: &|| false, step: &|s| {
            if s == super::super::Step::Place {
                mine.iter().try_for_each(|(f, text)| std::fs::write(at.new().join(f), text))?;
            }
            Ok(())
        } };
        let b = carry(&at, &save).unwrap();
        assert_eq!((b.files, b.kept), (vec!["more/deep/a.json".to_string()], vec!["cards.json".to_string(), "settings.json".to_string()]));
        for (f, text) in mine {
            assert_eq!(std::fs::read_to_string(at.new().join(f)).unwrap(), text, "{f}");
        }
    }

    /// A crash while they were added later: the copies don't lie there until
    /// someone asks for them again.
    #[test]
    fn the_next_start_clears_up_what_a_crash_left() {
        let (f, at) = made_up("crash");
        begin_empty(&at).unwrap();
        let left = f.0.join(".OpenWhy.partial-77");
        std::fs::create_dir_all(left.join("facts")).unwrap();
        assert_eq!(at_start(&at, &closed()), Start::Go);
        assert!(!left.exists());
        assert_eq!(state(&at), State::Later);
    }

    /// What is missing in the program for the header's two promises, once the
    /// settings are in the new folder.
    fn forgotten(settings: &str, app: &str) -> Vec<&'static str> {
        let code = |t: &str| t.split("#[cfg(test)]\nmod tests").next().unwrap().lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        let (settings, app) = (code(settings), code(app));
        let mut out = vec![];
        if settings.contains("Application Support/OpenIV") {
            return out;
        }
        if !settings.contains("moving::folder()") || settings.contains("Application Support") {
            out.push("Settings::path() has to be in moving::folder()");
        }
        if !app.split_once("fn new(").is_some_and(|(_, a)| a.split(')').next().unwrap().contains("moving::Ready")) {
            out.push("App::new has to take a moving::Ready");
        }
        if app.contains("moving::carry(") && !(app.contains("moving::must_quit()") && app.contains("moving::show_later(")) {
            out.push("after moving::carry the app has to end");
        }
        out
    }

    #[test]
    fn whoever_puts_it_into_the_app_cannot_forget_it() {
        let read = |p: &str| std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).unwrap();
        let more: String = ["src/app/ui.rs", "src/app/interview.rs", "src/app/arrival.rs"].map(read).concat();
        let calls: String = more.lines().filter(|l| l.contains("moving::") && !l.trim_start().starts_with("//")).map(|l| format!("{l}\n")).collect();
        assert_eq!(forgotten(&read("src/settings.rs"), &format!("{calls}{}", read("src/app/mod.rs"))), [""; 0]);
        // That it would say so.
        let (good, app) = ("crate::moving::folder().join(\"settings.json\")", "fn new(_: crate::moving::Ready, start: bool) -> App {");
        assert_eq!(forgotten(good, app), [""; 0]);
        assert_eq!(forgotten("home.join(\"Library/Application Support/OpenIV/settings.json\")", ""), [""; 0], "not yet");
        assert_eq!(forgotten("home.join(\"Library/Application Support/OpenWhy/settings.json\")", app).len(), 1);
        assert_eq!(forgotten(good, "fn new(start: bool) -> App {").len(), 1);
        let carries = format!("{app}\nmoving::carry(&at, &w);");
        assert_eq!(forgotten(good, &carries).len(), 1);
        assert_eq!(forgotten(good, &format!("{carries} if moving::must_quit() {{ moving::show_later(ui, t, true, zh); }}")), [""; 0]);
    }

    /// The new folder as someone has it who began empty.
    fn later(name: &str) -> (Folder, Places) {
        let (f, at) = made_up(name);
        std::fs::write(at.old().join("cards.json"), r#"[{"title": "old"}]"#).unwrap();
        begin_empty(&at).unwrap();
        (f, at)
    }

    fn text(p: PathBuf) -> String {
        std::fs::read_to_string(p).unwrap_or_else(|_| "nothing".into())
    }

    fn step_fails(at: usize) -> impl Fn(super::super::Step<'_>) -> std::io::Result<()> {
        let n = std::cell::Cell::new(0);
        move |s| {
            if s == super::super::Step::Place {
                n.set(n.get() + 1);
                if n.get() == at {
                    return Err(std::io::Error::from_raw_os_error(libc::EIO));
                }
            }
            Ok(())
        }
    }

    /// Nobody can take the power away here, but the order says what would be there.
    #[test]
    fn what_is_added_is_on_the_disk_before_it_counts() {
        let (f, at) = later("order");
        // Folders that it doesn't make.
        std::fs::create_dir_all(at.new().join("more/deep")).unwrap();
        super::super::LOG.with_borrow_mut(|l| l.clear());
        carry(&at, &closed()).unwrap();
        let real = |p: &Path| p.to_string_lossy().trim_start_matches("/private").to_string();
        let log: Vec<(&str, String)> = super::super::LOG.with_borrow(|l| l.iter().map(|(w, p)| (*w, real(p))).collect());
        let new = real(&at.new());
        let files: Vec<usize> = (0..log.len()).filter(|i| log[*i].0 == "rename" && log[*i].1.starts_with(&new)).collect();
        assert_eq!(files.len(), 3);
        let (first, last) = (files[0], files[2]);
        let stage = real(&f.0.join(".OpenWhy.partial-"));
        let whole = log[..first].iter().rposition(|(w, p)| *w == "whole" && p.starts_with(&stage)).expect("the copies are on the disk first");
        for d in ["/more/deep", "/more"] {
            assert!(log[..whole].iter().any(|(w, p)| *w == "flush" && p.starts_with(&stage) && p.ends_with(d)), "{d}: the copies");
        }
        let done = log.iter().rposition(|(w, _)| *w == "note").unwrap();
        for d in ["/more/deep", "/more", ""] {
            assert!(log[last..done].iter().any(|(w, p)| *w != "rename" && *p == format!("{new}{d}")), "{d:?} is on the disk before the note says that it is done");
        }
    }

    /// Without power in the middle: some came, one of them only half, and OpenIV
    /// has written since.
    #[test]
    fn the_next_try_knows_what_the_last_one_left() {
        for torn in ["", "[{\"ti", "[{\"ti\0\0\0"] {
            let (_f, at) = later("torn");
            assert_eq!(carry(&at, &Watch { running: &|| false, step: &step_fails(3) }), Err(Trouble::Disk(libc::EIO)));
            let there = |f: &str| at.new().join(f);
            assert_eq!((text(there("cards.json")).len() > 9, text(there("more/deep/a.json")), text(there("settings.json"))), (true, "[]".into(), "nothing".into()));
            assert_eq!(at_start(&at, &closed()), Start::Go);
            std::fs::write(there("cards.json"), torn).unwrap();
            std::fs::write(at.old().join("more/deep/a.json"), "[1]").unwrap();
            let b = carry(&at, &closed()).unwrap();
            assert_eq!((b.files.len(), b.kept.len(), b.damaged.len()), (3, 0, 0), "{torn:?}");
            assert_eq!((text(there("cards.json")), text(there("more/deep/a.json"))), (r#"[{"title": "old"}]"#.into(), "[1]".into()));
        }
        // What the person wrote in between is theirs.
        let (_f, at) = later("between");
        carry(&at, &Watch { running: &|| false, step: &step_fails(3) }).unwrap_err();
        for (file, theirs) in [("cards.json", r#"[{"title": "new"}]"#), ("more/deep/a.json", "[2]")] {
            std::fs::write(at.new().join(file), theirs).unwrap();
        }
        assert_eq!(carry(&at, &closed()).unwrap().kept, ["cards.json", "more/deep/a.json"]);
        assert_eq!((text(at.new().join("cards.json")), text(at.new().join("more/deep/a.json"))), (r#"[{"title": "new"}]"#.into(), "[2]".into()));
    }

    /// The app died just after the two had changed places.
    #[test]
    fn what_the_person_wrote_is_never_cleared_up() {
        let (new, old) = (r#"[{"title": "new"}]"#, r#"[{"title": "old"}]"#);
        let crash = |name: &str, has: &str| {
            let (f, at) = later(name);
            let left = f.0.join(".OpenWhy.partial-77/.openwhy-swapped");
            std::fs::create_dir_all(&left).unwrap();
            std::fs::write(left.join("cards.json"), new).unwrap();
            if !has.is_empty() {
                std::fs::write(at.new().join("cards.json"), has).unwrap();
            }
            (f, at)
        };
        for (name, has) in [("back", old), ("alone", "")] {
            let (f, at) = crash(name, has);
            assert_eq!(at_start(&at, &closed()), Start::Go);
            assert_eq!(text(at.new().join("cards.json")), new, "{name}");
            assert!(!f.0.join(".OpenWhy.partial-77").exists());
        }
        // They have gone on with the other one: both stay, and it says so.
        let (f, at) = crash("both", r#"[{"title": "newer"}]"#);
        let found = super::super::Brought { kept: vec!["cards.own-1.json".into()], ..Default::default() };
        assert_eq!(at_start(&at, &closed()), Start::Say(found.clone()));
        assert_eq!((text(at.new().join("cards.json")), text(at.new().join("cards.own-1.json"))), (r#"[{"title": "newer"}]"#.into(), new.into()));
        assert!(!f.0.join(".OpenWhy.partial-77").exists());
        for (zh, says) in [(true, "另外存"), (false, "separate file")] {
            let w = super::super::words(&found, zh);
            assert!(w.contains(says) && w.contains("OpenWhy") && !w.contains("own-1"), "{w}");
        }
        super::super::seen(&at);
        assert_eq!((at_start(&at, &closed()), state(&at)), (Start::Go, State::Later));
        assert_eq!(carry(&at, &closed()).unwrap().kept, ["cards.json", "cards.own-1.json"]);
        // It can't go back: then the try stays, too.
        let (f, at) = crash("link", old);
        std::fs::rename(at.new(), f.0.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(f.0.join("elsewhere"), at.new()).unwrap();
        at_start(&at, &closed());
        assert_eq!(text(f.0.join(".OpenWhy.partial-77/.openwhy-swapped/cards.json")), new);
    }

    #[test]
    fn another_one_at_it_is_said_as_what_it_is() {
        use std::os::fd::AsRawFd;
        let (f, at) = made_up("lock");
        let dir = std::fs::File::open(&f.0).unwrap();
        // SAFETY: a plain call.
        assert_eq!(unsafe { libc::flock(dir.as_raw_fd(), libc::LOCK_EX) }, 0);
        assert_eq!(carry(&at, &closed()), Err(Trouble::Another));
        assert_eq!(begin_empty(&at), Err(Trouble::Another));
        drop(dir);
        carry(&at, &closed()).unwrap();
        let zh = super::super::trouble_words(Trouble::Another, true);
        assert!(zh.contains("另一個 OpenWhy") && !zh.contains("磁碟") && !zh.contains("先用空的"), "{zh}");
        let en = super::super::trouble_words(Trouble::Another, false);
        assert!(en.contains("Another OpenWhy") && !en.contains("isk") && !en.contains("empty"), "{en}");
    }

    #[test]
    fn a_folder_that_someone_only_looked_into_is_empty() {
        let (f, at) = made_up("finder");
        std::fs::create_dir(at.new()).unwrap();
        std::fs::write(at.new().join(".DS_Store"), "x").unwrap();
        assert_eq!(state(&at), State::First);
        assert!(matches!(at_start(&at, &closed()), Start::Say(b) if b.files.len() == 2 && b.kept.is_empty()));
        assert_eq!(std::fs::read_dir(&f.0).unwrap().count(), 2, "nothing is left over");
        let (_f, at) = made_up("finder-empty");
        std::fs::create_dir(at.new()).unwrap();
        std::fs::write(at.new().join(".DS_Store"), "x").unwrap();
        begin_empty(&at).unwrap();
        assert_eq!(state(&at), State::Later);
    }

    /// Being signed in belongs to the app that it was.
    #[test]
    fn who_is_signed_in_doesnt_come_along() {
        let (_f, at) = made_up("signed-in");
        for file in ["sessions.json", "account.lock", "more/sessions.json"] {
            std::fs::write(at.old().join(file), "[]").unwrap();
        }
        let b = carry(&at, &closed()).unwrap();
        assert_eq!((b.files, b.left.len()), (vec!["more/deep/a.json".to_string(), "more/sessions.json".into(), "settings.json".into()], 0));
        assert!(!at.new().join("sessions.json").exists() && !at.new().join("account.lock").exists());
        assert!(at.old().join("sessions.json").exists());
    }

    #[test]
    fn debug_says_how_many_and_not_which() {
        let b = super::super::Brought { files: vec!["secret.json".into()], kept: vec!["secret.json".into(); 2], left: vec![], damaged: vec!["secret.json".into()] };
        let (_f, at) = made_up("debug");
        let said = format!("{b:?} {:?} {:?} {at:?}", Start::Say(b.clone()), super::super::Step::File("secret.json"));
        assert!(said.contains("1 files, 2 kept, 0 left, 1 damaged") && !said.contains("secret") && !said.contains("openwhy-gate"), "{said}");
    }

    /// It offers only what is possible, and says what may have come already.
    #[test]
    fn it_promises_nothing_that_cannot_be() {
        use super::super::{later_words, trouble_words};
        for t in [Trouble::Running, Trouble::Changing, Trouble::Full, Trouble::Denied, Trouble::Link, Trouble::Differs, Trouble::Disk(5), Trouble::Another, Trouble::Stopped, Trouble::Unsaved] {
            for quit in [true, false] {
                let (zh, en) = (later_words(t, quit, true), later_words(t, quit, false));
                assert!(!zh.contains("空的開始") && !en.contains("empty"), "{zh}\n{en}");
                assert_eq!((zh.contains("一部分"), zh.contains("接著"), zh.contains("不會再存")), (quit, quit, quit), "{zh}");
                assert_eq!((en.contains("Some of it"), en.contains("the rest"), en.contains("no longer saves")), (quit, quit, quit), "{en}");
            }
        }
        // Depends on which of the two it is.
        assert!(trouble_words(Trouble::Link, true).contains("如果連結是 OpenIV"));
        assert!(trouble_words(Trouble::Disk(5), true).contains("只要磁碟還能寫入"));
        assert!(trouble_words(Trouble::Denied, true).contains("如果只是讀不到 OpenIV"));
    }

    /// In a process of its own: what is closed stays closed.
    #[test]
    #[ignore = "closes the folder for good"]
    fn child() {
        let Ok(how) = std::env::var("OPENWHY_GATE") else { return };
        let dir = support();
        let _f = Folder(dir.clone());
        std::fs::create_dir_all(dir.join("OpenIV")).unwrap();
        for (file, text) in [("cards.json", r#"[{"title": "old"}]"#), ("settings.json", "{}")] {
            std::fs::write(dir.join("OpenIV").join(file), text).unwrap();
        }
        let at = Places::real().unwrap();
        // Before the app is there, nothing has to be closed.
        assert!(ready().is_none() && folder() == nowhere());
        begin_empty(&at).unwrap();
        assert!(ready().is_some() && folder() == at.new() && !must_quit());
        let fails = step_fails(2);
        let r = match how.as_str() {
            "works" => carry(&at, &closed()),
            "fails" => carry(&at, &Watch { running: &|| false, step: &fails }),
            "open" => carry(&at, &Watch { running: &|| true, step: &|_| Ok(()) }),
            _ => carry(&at, &closed()),
        };
        if how == "open" || how == "another" {
            assert_eq!(r, Err(if how == "open" { Trouble::Running } else { Trouble::Another }));
            assert!(!must_quit() && ready().is_some() && folder() == at.new(), "nothing was changed");
            assert_eq!(std::fs::read_dir(at.new()).unwrap().count(), 1, "only the note");
        } else {
            assert_eq!(r.is_ok(), how == "works");
            assert!(must_quit() && ready().is_none() && folder() == nowhere());
            assert!(crate::interview::cards::save(&folder().join("cards.json"), &[]).is_err());
            assert_eq!(text(at.new().join("cards.json")), r#"[{"title": "old"}]"#);
            // Again, and still closed.
            carry(&at, &closed()).unwrap();
            assert!(text(at.new().join("settings.json")) == "{}" && must_quit() && folder() == nowhere());
        }
        println!("all of it");
    }

    #[test]
    fn once_it_begins_the_app_can_save_nothing_more() {
        for how in ["works", "fails", "open", "another"] {
            let mut c = std::process::Command::new(std::env::current_exe().unwrap());
            c.args(["--ignored", "--exact", "--nocapture", "moving::gate::tests::child"]).env_remove("REC_SETTINGS").env("OPENWHY_GATE", how);
            if how == "another" {
                c.env("OPENWHY_ALSO", super::super::BUNDLE_ID);
            }
            let out = c.output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success() && said.contains("all of it"), "{how}: {said} {}", String::from_utf8_lossy(&out.stderr));
        }
        let id = |n| vec![("com.example".to_string(), 3), (super::super::BUNDLE_ID.to_string(), n)];
        assert!(super::super::another_is_open(&id(8), 7) && !super::super::another_is_open(&id(7), 7));
    }
}
