//! Nothing is read from or saved in the new folder before the person has
//! answered. How the app uses it is in the header of `moving.rs`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{NAME, Places, State, state};

/// The person has answered, or there was nothing to ask. `App::new` takes one, and
/// nothing but [`ready`] makes one.
#[derive(Debug)]
pub struct Ready(());

/// None while old data wait for an answer.
pub fn ready() -> Option<Ready> {
    answered().then_some(Ready(()))
}

/// The folder where the app keeps everything. While old data wait for an answer it
/// is one that can't be there: nothing is read, and whatever wants to save gets an
/// error.
pub fn folder() -> PathBuf {
    if answered() { support().join(NAME) } else { nowhere() }
}

/// In something that isn't a folder, nobody can make one.
fn nowhere() -> PathBuf {
    PathBuf::from("/dev/null").join(NAME)
}

/// Once it is so it stays so: nothing makes the old data wait again.
fn answered() -> bool {
    static YES: AtomicBool = AtomicBool::new(false);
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
        out
    }

    #[test]
    fn whoever_puts_it_into_the_app_cannot_forget_it() {
        let read = |p: &str| std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).unwrap();
        assert_eq!(forgotten(&read("src/settings.rs"), &read("src/app/mod.rs")), [""; 0]);
        // That it would say so.
        let (good, app) = ("crate::moving::folder().join(\"settings.json\")", "fn new(_: crate::moving::Ready, start: bool) -> App {");
        assert_eq!(forgotten(good, app), [""; 0]);
        assert_eq!(forgotten("home.join(\"Library/Application Support/OpenIV/settings.json\")", ""), [""; 0], "not yet");
        assert_eq!(forgotten("home.join(\"Library/Application Support/OpenWhy/settings.json\")", app).len(), 1);
        assert_eq!(forgotten(good, "fn new(start: bool) -> App {").len(), 1);
    }
}
