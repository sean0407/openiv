//! Everything that the app saves, from 0.4.1 to today.
//!
//! "0.4.1" is two things. The released 0.4.1 was still called OpenREC and keeps
//! `OpenREC/settings.json`. OpenIV began from it with the same number, and until
//! it had an interview it kept `OpenIV/settings.json` and nothing more. The
//! settings themselves have the same form in all three. [`Mac::first`] is that
//! folder, [`Mac::now`] one with all there is today.
//!
//! In `~/Library/Application Support/OpenIV` (all of it comes along but for what
//! is marked "no"):
//!
//! | what | since | by | |
//! |---|---|---|---|
//! | `settings.json` | 0.4.1 | `settings` | sources, picture, sound, language, hidden apps … |
//! | `interview.json` | interview | `prefs` | language, microphone, layout, the voice |
//! | `cards.json` | interview | `cards` | the experience cards |
//! | `job.json` | interview | `cards` | what the job asks for |
//! | `material.json` | interview | `vet` | what Claude found in the material; not in Time Machine |
//! | `agreement.json` | OpenWhy | `notice` | which privacy notice and terms they agreed to, and when |
//! | `claude.json` | interview | `budget` | model, the month's limit and what was spent |
//! | `interviews/*.json` | interview | `past` | a talk's text with its review and score; not in Time Machine |
//! | `facts/facts.json` | interview | `facts` | what the person confirmed; not in Time Machine |
//! | `claude.lock`, `facts/facts.lock` | interview | `budget`, `facts` | no: empty |
//! | `*.json.new`, `facts/facts.json.new` | interview | `write_private`, `facts` | no: half written when it crashed; it counts for nothing |
//!
//! A talk that isn't over is only in memory: a crash leaves nothing of it to
//! recover, on either side. What other AI tools remember (`memory`) is only read.
//!
//! Elsewhere, and none of it is copied:
//!
//! | what | why not |
//! |---|---|
//! | keychain `OpenIV Claude API key` | macOS would ask for the password |
//! | user defaults `io.github.sean0407.openiv`: `SUEnableAutomaticChecks`, `SUAutomaticallyUpdate` | the two choices are taken over ([`choices`]) |
//! | the same: `SULastCheckTime`, `SUFeedURL` and Sparkle's others, `UpdateNotifiedVersion`, `LastRunVersion`, `UpdateReopen` | about the old app |
//! | Sparkle's downloads in `Caches` | old versions |
//! | permissions, and whether notifications may show | macOS keeps them by bundle id |
//! | recordings, in the folder of the settings | they are the person's, and stay |
//! | `openiv.pid`, `openiv-*.wav`, `openiv-question-*.caf`, `openiv-page-*` in the temporary folder | gone by themselves |
//!
//! There are no login items, no log files and no saved window positions.
//!
//! All that is in the folders here is made up. Nothing here goes to the person's
//! own folders (`only_made_up`), the keychain or the net.

use std::cell::{Cell, RefCell};
use std::ffi::CString;
use std::io::Error;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use serde_json::json;

use super::*;
use crate::interview::budget::{Book, Model};
use crate::interview::cards::{self, Card};
use crate::interview::facts::{Fact, Store};
use crate::interview::past::{self, Past};
use crate::interview::prefs::Prefs;
use crate::interview::vet::{self, Vet};
use crate::interview::{Line, Who};
use crate::notice::{Agreement, Notice, Now, Text, Texts, texts::MADE_UP};
use crate::settings::Settings;

/// As 0.4.1 wrote it.
const SETTINGS: &str = r#"{
  "output_dir": "/Users/example/Movies/示範",
  "container": "mp4",
  "files": "both",
  "split_minutes": 30,
  "codec": "hevc",
  "resolution": "1080p",
  "fps": 30,
  "bitrate_mbps": 12.5,
  "display": 2,
  "main_display_first": true,
  "scene": "screen-cam",
  "camera": "example-camera-1",
  "camera_resolution": "1080p",
  "camera_looks": {},
  "mic_enabled": true,
  "mic": "example-mic-1",
  "mic_name": "示範麥克風",
  "system_audio": false,
  "audio_tracks": "mix",
  "system_gain_db": -3.0,
  "mic_gain_db": 2.0,
  "system_muted": false,
  "mic_muted": true,
  "pip_size": 0.25,
  "pip_place": { "at": [0.5, 0.25] },
  "pip_shape": "circle",
  "pip_roundness": 0.5,
  "pip_border": 2.0,
  "pip_border_color": [255, 200, 0],
  "pip_shadow": true,
  "mirror": false,
  "cursor": false,
  "clicks": true,
  "preview_low_power": true,
  "replay_enabled": false,
  "replay_secs": 90,
  "soon_title": "示範課程馬上開始",
  "soon_minutes": 7,
  "back_title": "休息一下",
  "back_line": "十分鐘後回來",
  "live_resolution": "1080p",
  "live_bitrate_kbps": 5000,
  "live_bitrate_auto": false,
  "live_codec": "hevc",
  "keyframe_secs": 1.0,
  "live_cbr": false,
  "live_audio_kbps": 160,
  "language": "zh-Hant",
  "cards_chinese": true,
  "hidden_apps": [{ "bundle_id": "com.example.notes", "name": "示範筆記" }]
}"#;

/// The files of [`Mac::now`] that come along.
const ALL: [&str; 11] = [
    "agreement.json", "cards.json", "claude.json", "facts/facts.json", "interview.json", "interviews/1766700000-1-0.json", "interviews/1766800000-1-0.json",
    "job.json", "material.json", "settings.json", "一份舊檔.txt",
];
/// Those that don't.
const NOT: [&str; 6] = [".DS_Store", "cards.json.new", "claude.lock", "facts/facts.json.new", "facts/facts.lock", "interviews/1766900000-1-0.json.new"];
/// Of `ALL`, what isn't in Time Machine.
const MARKED: [&str; 3] = ["facts", "interviews", "material.json"];
/// Words in the files that must not show up anywhere else.
const PRIVATE: [&str; 6] = ["烘焙坊", "門市搬遷", "陶藝", "咖啡師", "盤點", "半途"];

const MARK: &str = "com.apple.metadata:com_apple_backup_excludeItem";

fn c(p: &Path) -> CString {
    CString::new(p.as_os_str().as_bytes()).unwrap()
}

fn marked(p: &Path) -> bool {
    // SAFETY: plain calls with strings that live long enough; asks for the size.
    unsafe { libc::getxattr(c(p).as_ptr(), CString::new(MARK).unwrap().as_ptr(), std::ptr::null_mut(), 0, 0, libc::XATTR_NOFOLLOW) >= 0 }
}

/// The mark that macOS gave `like`, on `p` too.
fn mark(p: &Path, like: &Path) {
    let (name, mut b) = (CString::new(MARK).unwrap(), [0u8; 256]);
    // SAFETY: as above, and the buffer is as long as it says.
    unsafe {
        let n = libc::getxattr(c(like).as_ptr(), name.as_ptr(), b.as_mut_ptr().cast(), b.len(), 0, 0);
        assert!(n > 0, "macOS marked {like:?}");
        assert_eq!(libc::setxattr(c(p).as_ptr(), name.as_ptr(), b.as_ptr().cast(), n as usize, 0, 0), 0);
    }
}

fn mode(p: &Path) -> u32 {
    std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777
}

fn chmod(p: &Path, mode: u32) {
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Every path in `dir`, from there, with folders.
fn paths(dir: &Path) -> Vec<String> {
    fn go(top: &Path, d: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            out.push(e.path().strip_prefix(top).unwrap().to_string_lossy().into());
            if e.file_type().unwrap().is_dir() {
                go(top, &e.path(), out);
            }
        }
    }
    let mut out = vec![];
    go(dir, dir, &mut out);
    out.sort();
    out
}

/// All there is to a folder, but for when it was last read.
#[derive(Debug, PartialEq)]
struct Entry {
    mode: u32,
    changed: (i64, i64),
    status: (i64, i64),
    inode: u64,
    marked: bool,
    bytes: Option<Vec<u8>>,
}

fn whole(dir: &Path) -> BTreeMap<String, Entry> {
    let entry = |p: &Path| {
        let m = std::fs::symlink_metadata(p).unwrap();
        let bytes = match m.file_type() {
            t if t.is_file() => std::fs::read(p).ok(),
            t if t.is_symlink() => Some(std::fs::read_link(p).unwrap().as_os_str().as_bytes().to_vec()),
            _ => None,
        };
        Entry { mode: m.mode(), changed: (m.mtime(), m.mtime_nsec()), status: (m.ctime(), m.ctime_nsec()), inode: m.ino(), marked: marked(p), bytes }
    };
    let mut all: BTreeMap<_, _> = paths(dir).into_iter().map(|p| (p.clone(), entry(&dir.join(p)))).collect();
    if dir.exists() {
        all.insert(".".into(), entry(dir));
    }
    all
}

/// [`whole`] once nothing touches it any more. Seen once on a Mac: a folder that
/// was just made and marked got a new `status`, and nothing else, a millisecond
/// after the last of [`Mac::now`], before `carry` had got to it. What is compared
/// with this is compared as strictly as ever.
fn still(dir: &Path) -> BTreeMap<String, Entry> {
    let (begun, mut last) = (Instant::now(), whole(dir));
    loop {
        std::thread::sleep(Duration::from_millis(20));
        let now = whole(dir);
        if now == last {
            return now;
        }
        assert!(begun.elapsed() < Duration::from_secs(20), "something keeps changing the made-up folder");
        last = now;
    }
}

/// A Mac's `Application Support`, made up.
struct Mac {
    root: PathBuf,
    /// Another process made it, and clears it up.
    borrowed: bool,
}

impl Drop for Mac {
    fn drop(&mut self) {
        if self.borrowed || !self.root.starts_with(std::env::temp_dir()) {
            return;
        }
        for p in [vec![self.support()], paths(&self.root).into_iter().map(|p| self.root.join(p)).collect()].concat() {
            if std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
                chmod(&p, 0o700);
            }
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Mac {
    fn new() -> Mac {
        static N: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!("openwhy-moving-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
        let m = Mac { root, borrowed: false };
        std::fs::create_dir_all(m.support()).unwrap();
        m
    }

    fn support(&self) -> PathBuf {
        self.root.join("Library/Application Support")
    }

    fn at(&self) -> Places {
        Places::at(&self.support())
    }

    fn put(&self, path: &str, text: &str) {
        let p = self.support().join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// Has only used it to record, with 0.4.1.
    fn first() -> Mac {
        let m = Mac::new();
        m.put("OpenIV/settings.json", SETTINGS);
        m
    }

    /// Has used all there is today.
    fn now() -> Mac {
        let m = Mac::first();
        let old = m.at().old();
        let own = |name: &str| old.join(name);
        cards::save(&own("cards.json"), &cards_of("示範烘焙坊")).unwrap();
        cards::save_job(&own("job.json"), "門市店長\n負責排班與盤點").unwrap();
        // Makes claude.lock as well.
        Book::update(&own("claude.json"), |b| (b.model, b.limit, b.warn) = (Model::Haiku, 30.0, 20.0)).unwrap();
        let mut prefs = Prefs { mic: true, talk: Some(0.4), ..Prefs::default() };
        prefs.say.english = Some("com.example.voice".into());
        prefs.save(&own("interview.json"));
        let need = vet::Need { need: "會排班".into(), have: "示範烘焙坊".into(), shown: true };
        vet::save(&own("material.json"), &Vet { needs: vec![need], whole: true, at: 1_766_700_000, ..Vet::default() }).unwrap();
        let says = |who, text: &str| Line { who, text: text.into(), start: 1.0, end: 4.0 };
        let mut talk = Past { at: 1_766_700_000, secs: 900, title: "咖啡師".into(), lines: vec![says(Who::Them, "請談談門市搬遷"), says(Who::Me, "我帶五個人搬")], ..Past::default() };
        past::save(&own("interviews/1766700000-1-0.json"), &talk).unwrap();
        past::reviewed(&own("interviews/1766700000-1-0.json"), &serde_json::from_value(json!({"items": [{"question": "門市搬遷", "good": ["有數字"], "better": [], "missed": []}], "next": ["先說結果"], "dropped": 0, "cut": false})).unwrap()).unwrap();
        (talk.at, talk.practice) = (1_766_800_000, true);
        past::save(&own("interviews/1766800000-1-0.json"), &talk).unwrap();
        past::scored(&own("interviews/1766800000-1-0.json"), &serde_json::from_value(json!({"items": [], "total": 80, "next": ["多說數字"], "dropped": 0, "cut": false})).unwrap()).unwrap();
        let fact = json!({"version": 1, "facts": [{"id": 7, "text": "我教過陶藝", "said": "我週末教過陶藝", "at": 1_766_700_000, "practice": true, "settled": [3]}]});
        m.put("OpenIV/facts/facts.json", &fact.to_string());
        mark(&own("facts"), &own("interviews"));
        let agreed = Agreement { privacy: MADE_UP.privacy.version(), terms: MADE_UP.terms.version(), at: 1_766_700_000_000, used: true };
        crate::interview::budget::write_private(&own("agreement.json"), &serde_json::to_vec(&agreed).unwrap()).unwrap();
        // What a crash leaves, and what isn't the app's.
        for (name, text) in [("cards.json.new", "[{\"title\":\"半途"), ("facts/facts.json.new", "{\"facts\":[\"半途"), ("facts/facts.lock", ""), ("interviews/1766900000-1-0.json.new", "{\"半途"), (".DS_Store", "x"), ("一份舊檔.txt", "盤點表")] {
            m.put(&format!("OpenIV/{name}"), text);
        }
        for name in ["facts/facts.json", "facts/facts.json.new", "facts/facts.lock", "一份舊檔.txt"] {
            chmod(&own(name), 0o600);
        }
        chmod(&own("facts"), 0o700);
        for p in [&ALL[..], &NOT[..]].concat() {
            assert!(own(p).exists(), "{p}");
        }
        assert!(MARKED.iter().all(|p| marked(&own(p))));
        m
    }

    /// Neither the old nor the new folders: what a try leaves.
    fn others(&self) -> Vec<PathBuf> {
        let known = [NAME, OLD, OLDEST];
        let all = std::fs::read_dir(self.support()).unwrap().flatten();
        all.filter(|e| !known.iter().any(|k| e.file_name() == *k)).map(|e| e.path()).collect()
    }

    /// The new folder is the old one, and nothing is left over.
    fn is_whole(&self, files: &[&str], why: &str) {
        let (old, new) = (self.at().old(), self.at().new());
        for f in files {
            assert_eq!(std::fs::read(new.join(f)).ok(), std::fs::read(old.join(f)).ok(), "{why}: {f}");
            assert!(new.join(f).is_file(), "{why}: {f}");
            let more = mode(&new.join(f)) & !mode(&old.join(f));
            assert_eq!(more, 0, "{why}: {f} has more rights than before: {more:o}");
        }
        for p in paths(&new) {
            assert!(!std::fs::symlink_metadata(new.join(&p)).unwrap().is_symlink(), "{why}: {p}");
            assert!(!NOT.contains(&p.as_str()), "{why}: {p} came along");
            // Its own note may be there, and nothing private is in it.
            if new.join(&p).is_file() && !files.contains(&p.as_str()) {
                assert!(!p.contains('/'), "{why}: {p}");
                let text = String::from_utf8_lossy(&std::fs::read(new.join(&p)).unwrap()).to_string();
                assert!(!PRIVATE.iter().any(|w| text.contains(w)), "{why}: {p}");
            }
        }
        assert_eq!(mode(&new) & 0o077, 0, "{why}: others can look into it");
        for p in MARKED.iter().filter(|p| new.join(p).exists()) {
            assert!(marked(&new.join(p)), "{why}: {p} would be in Time Machine");
        }
        for p in ["", "settings.json", "cards.json"].iter().filter(|p| new.join(p).exists()) {
            assert!(!marked(&new.join(p)), "{why}: {p:?} would not be in Time Machine");
        }
        assert_eq!(self.others(), [PathBuf::new(); 0], "{why}: left over");
    }

    /// While it works, nobody else and no backup may get at the copies.
    fn is_safe(&self, step: Step) {
        for top in self.others() {
            assert_eq!(mode(&top) & 0o077, 0, "{step:?}: others can look into it");
            for p in paths(&top) {
                let private = p.contains("interviews/") || p.contains("facts/") || p.ends_with("material.json");
                if private && top.join(&p).is_file() {
                    assert!(top.join(&p).ancestors().take_while(|a| a.starts_with(&top)).any(marked), "{step:?}: {p} could be in Time Machine");
                }
            }
        }
    }
}

fn cards_of(name: &str) -> Vec<Card> {
    vec![Card { title: name.into(), keywords: "排班, 門市".into(), points: "帶五個人\n盤點誤差降到一成".into(), ..Card::default() }]
}

fn ok(_: Step) -> std::io::Result<()> {
    Ok(())
}

fn quiet() -> Watch<'static> {
    Watch { running: &|| false, step: &ok }
}

fn names(files: &[&str]) -> Vec<String> {
    files.iter().map(|f| f.to_string()).collect()
}

/// All steps of a first copy.
fn steps() -> usize {
    let (m, n) = (Mac::now(), Cell::new(0));
    carry(&m.at(), &Watch { running: &|| false, step: &|_| { n.set(n.get() + 1); Ok(()) } }).unwrap();
    assert!(n.get() >= ALL.len() + 3, "a step for each file, and the others: {}", n.get());
    n.get()
}

// ---- What comes along

#[test]
fn everything_from_today_comes_along() {
    let m = Mac::now();
    let (old, new) = (m.at().old(), m.at().new());
    assert_eq!(state(&m.at()), State::First);
    let before = still(&old);
    let came = Brought { files: names(&ALL), ..Brought::default() };
    assert_eq!(at_start(&m.at(), &Watch { running: &|| false, step: &|s| { m.is_safe(s); Ok(()) } }), Start::Say(came));
    assert_eq!(whole(&old), before, "the old folder is as it was");
    m.is_whole(&ALL, "all");
    // As the app reads them, in the new and still in the old one.
    for dir in [&new, &old] {
        assert_eq!(cards::load(&dir.join("cards.json")).unwrap(), cards_of("示範烘焙坊"));
        assert_eq!(cards::load_job(&dir.join("job.json")).unwrap(), "門市店長\n負責排班與盤點");
        let b = Book::load(&dir.join("claude.json")).unwrap();
        assert_eq!((b.model, b.limit, b.warn), (Model::Haiku, 30.0, 20.0));
        let p = Prefs::load(&dir.join("interview.json"));
        assert!(p.mic && p.talk == Some(0.4) && p.say.english.as_deref() == Some("com.example.voice"));
        assert_eq!(vet::load(&dir.join("material.json")).unwrap().needs[0].need, "會排班");
        let (talks, bad) = past::list(&dir.join("interviews"));
        // The old one has a half written file, which counts as unreadable.
        assert_eq!((talks.len(), bad), (2, (dir == &old) as usize));
        assert!(talks.iter().all(|(_, t)| t.lines.len() == 2 && t.title == "咖啡師"));
        assert_eq!(talks.iter().filter(|(_, t)| t.review.is_some()).count(), 1);
        assert_eq!(talks.iter().filter_map(|(_, t)| t.score.as_ref()?.total).collect::<Vec<_>>(), [80]);
        let fact = Fact { id: 7, text: "我教過陶藝".into(), said: "我週末教過陶藝".into(), at: 1_766_700_000, practice: true, settled: vec![3] };
        assert_eq!(Store { dir: dir.join("facts") }.load().unwrap(), [fact]);
    }
}

#[test]
fn the_settings_of_0_4_1_come_along() {
    // From OpenIV, and from when the released 0.4.1 was called OpenREC.
    for folder in ["OpenIV", "OpenREC"] {
        let m = Mac::new();
        m.put(&format!("{folder}/settings.json"), SETTINGS);
        let old = m.support().join(folder);
        let before = still(&old);
        assert_eq!(state(&m.at()), State::First, "{folder}");
        assert_eq!(at_start(&m.at(), &quiet()), Start::Say(Brought { files: names(&["settings.json"]), ..Brought::default() }), "{folder}");
        assert_eq!(whole(&old), before, "{folder}");
        let text = std::fs::read_to_string(m.at().new().join("settings.json")).unwrap();
        assert_eq!(text, SETTINGS, "{folder}");
        let s: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!((s.fps, s.split_minutes, s.mic_name.as_deref(), s.soon_title.as_str()), (30, 30, Some("示範麥克風"), "示範課程馬上開始"));
        assert_eq!((s.hidden_apps[0].name.as_str(), s.output_dir.to_str()), ("示範筆記", Some("/Users/example/Movies/示範")));
        assert_eq!(m.support().join(OLD).exists(), folder == OLD, "no old folder is made");
        assert_eq!(m.others().len(), 0);
    }
}

/// OpenIV itself read OpenREC's settings until it saved its own.
#[test]
fn of_two_old_settings_the_later_ones_count() {
    let m = Mac::now();
    m.put("OpenREC/settings.json", "{\"fps\": 24}");
    m.put("OpenREC/other.json", "{}");
    carry(&m.at(), &quiet()).unwrap();
    m.is_whole(&ALL, "both");

    let m = Mac::now();
    m.put("OpenREC/settings.json", "{\"fps\": 24}");
    m.put("OpenREC/other.json", "{}");
    std::fs::remove_file(m.at().old().join("settings.json")).unwrap();
    let before = (still(&m.at().old()), still(&m.at().oldest()));
    assert_eq!(carry(&m.at(), &quiet()).unwrap().files, names(&ALL));
    assert_eq!(std::fs::read_to_string(m.at().new().join("settings.json")).unwrap(), "{\"fps\": 24}");
    assert!(!m.at().new().join("other.json").exists(), "only the settings");
    assert_eq!((whole(&m.at().old()), whole(&m.at().oldest())), before);
}

#[test]
fn a_new_mac_has_nothing_to_carry() {
    for old in ["none", "empty", "locks"] {
        let m = Mac::new();
        if old != "none" {
            std::fs::create_dir(m.at().old()).unwrap();
        }
        if old == "locks" {
            m.put("OpenIV/claude.lock", "");
            m.put("OpenIV/cards.json.new", "[");
        }
        let before = still(&m.support());
        assert_eq!(state(&m.at()), State::Nothing, "{old}");
        assert_eq!(at_start(&m.at(), &quiet()), Start::Go, "{old}");
        assert_eq!(carry(&m.at(), &quiet()), Ok(Brought::default()), "{old}");
        assert_eq!(whole(&m.support()), before, "{old}: nothing is made");
        assert_eq!((to_say(&m.at()), key_words(&m.at(), false, true)), (None, None), "{old}");
    }
}

/// It says so, and the rest comes along.
#[test]
fn a_damaged_file_comes_along_as_it_is() {
    let m = Mac::now();
    m.put("OpenIV/cards.json", "[{\"title\": \"示範烘");
    m.put("OpenIV/interviews/1766800000-1-0.json", "");
    let b = carry(&m.at(), &quiet()).unwrap();
    assert_eq!(b, Brought { files: names(&ALL), damaged: names(&["cards.json", "interviews/1766800000-1-0.json"]), ..Brought::default() });
    m.is_whole(&ALL, "damaged");
    for zh in [true, false] {
        let w = words(&b, zh);
        assert!(w.contains(if zh { "讀不出來" } else { "can't be read" }), "{w}");
    }
}

/// What is saved next to the settings is in the list at the top, and in the
/// folder of these checks. Whoever adds something adds it there, too.
#[test]
fn the_list_has_everything_that_is_saved() {
    let mut found = vec![];
    for (path, text) in repo() {
        if path.ends_with(".rs") && !path.starts_with("src/moving") {
            for part in text.split("Settings::path().with_file_name(\"").skip(1) {
                found.push(part.split('"').next().unwrap().to_string());
            }
        }
    }
    found.sort();
    found.dedup();
    assert!(found.len() >= 7, "the search finds them: {found:?}");
    for f in found {
        assert!(ALL.iter().any(|a| *a == f || a.starts_with(&format!("{f}/"))), "{f} is saved: list it, and check that it comes along");
    }
}

/// See `notice`: nobody is asked again because of the move, and a new version still asks.
#[test]
fn what_they_agreed_to_comes_along() {
    let m = Mac::now();
    let opens = |dir: PathBuf, texts| Notice::new(&dir.join("agreement.json"), texts);
    let before = opens(m.at().old(), MADE_UP).agreement().expect("they have agreed");
    assert_eq!((before.at, before.used), (1_766_700_000_000, true));
    let Start::Say(came) = at_start(&m.at(), &quiet()) else { panic!("it says what came") };
    // By a word that tells them what it is, and not as one of the other files.
    let (zh, en) = (say::words(&came, true), say::words(&came, false));
    assert!(zh.contains("你同意過的條款") && en.contains("what you agreed to"), "{zh}\n{en}");
    let new = opens(m.at().new(), MADE_UP);
    assert_eq!((new.now(), new.agreement()), (Now::Agreed, Some(before)));
    assert!(matches!(new.at_the_door(), Now::Ask { .. }), "a sign-in had used it");
    let newer = Texts { terms: Text { zh: "另一份假條款。", ..MADE_UP.terms }, ..MADE_UP };
    assert_eq!(opens(m.at().new(), newer).now(), Now::Ask { again: true });
}

// ---- Once, and then apart

#[test]
fn it_is_said_once_and_the_two_are_apart() {
    let m = Mac::now();
    let Start::Say(came) = at_start(&m.at(), &quiet()) else { panic!("it says what came") };
    // Quit before they read it.
    for _ in 0..2 {
        assert_eq!(to_say(&m.at()).as_ref(), Some(&came));
        assert_eq!(at_start(&m.at(), &quiet()), Start::Say(came.clone()));
    }
    seen(&m.at());
    assert_eq!((to_say(&m.at()), state(&m.at()), at_start(&m.at(), &quiet())), (None, State::Nothing, Start::Go));
    // Changed here, deleted here, and new there.
    cards::save(&m.at().new().join("cards.json"), &cards_of("新的")).unwrap();
    std::fs::remove_file(m.at().new().join("interviews/1766700000-1-0.json")).unwrap();
    m.put("OpenIV/job.json", "\"另一個\"");
    m.put("OpenIV/interviews/1767000000-1-0.json", "{}");
    let before = (still(&m.at().old()), still(&m.at().new()));
    assert_eq!(at_start(&m.at(), &quiet()), Start::Go);
    assert_eq!(carry(&m.at(), &quiet()), Ok(Brought::default()));
    begin_empty(&m.at()).unwrap();
    assert_eq!((whole(&m.at().old()), whole(&m.at().new())), before);
    // They keep the new folder somewhere else, with a link: that is theirs to do.
    std::fs::rename(m.at().new(), m.root.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(m.root.join("elsewhere"), m.at().new()).unwrap();
    assert_eq!((state(&m.at()), at_start(&m.at(), &quiet())), (State::Nothing, Start::Go));
    // The old one is deleted, as the person may.
    std::fs::rename(m.at().old(), m.root.join("trash")).unwrap();
    assert_eq!((state(&m.at()), at_start(&m.at(), &quiet())), (State::Nothing, Start::Go));
}

/// An empty folder is no data.
#[test]
fn an_empty_new_folder_is_none() {
    let m = Mac::now();
    std::fs::create_dir(m.at().new()).unwrap();
    assert_eq!(state(&m.at()), State::First);
    assert_eq!(at_start(&m.at(), &quiet()), Start::Say(Brought { files: names(&ALL), ..Brought::default() }));
    m.is_whole(&ALL, "empty before");
}

// ---- New data win

#[test]
fn new_data_are_never_replaced() {
    let m = Mac::now();
    // Without a word from the old version: nobody asked.
    m.put("OpenWhy/settings.json", "{\"fps\": 24}");
    cards::save(&m.at().new().join("cards.json"), &cards_of("新的")).unwrap();
    m.put("OpenWhy/interviews/1766700000-1-0.json", "{\"title\": \"新的\"}");
    m.put("OpenWhy/damaged.json", "{");
    m.put("OpenIV/damaged.json", "{}");
    let before = still(&m.support());
    assert_eq!((state(&m.at()), at_start(&m.at(), &quiet()), to_say(&m.at())), (State::Later, Start::Go, None));
    assert_eq!(whole(&m.support()), before, "it isn't touched by itself");
    // They ask for it.
    let own = ["cards.json", "damaged.json", "interviews/1766700000-1-0.json", "settings.json"];
    let mine: Vec<_> = own.map(|f| std::fs::read(m.at().new().join(f)).unwrap()).into();
    let rest: Vec<&str> = ALL.into_iter().filter(|f| !own.contains(f)).collect();
    let b = carry(&m.at(), &quiet()).unwrap();
    assert_eq!(b, Brought { files: names(&rest), kept: names(&own), ..Brought::default() });
    assert_eq!(own.map(|f| std::fs::read(m.at().new().join(f)).unwrap()).to_vec(), mine);
    for f in rest {
        assert_eq!(std::fs::read(m.at().new().join(f)).unwrap(), std::fs::read(m.at().old().join(f)).unwrap(), "{f}");
    }
    assert!(marked(&m.at().new().join("facts")) && marked(&m.at().new().join("material.json")));
    assert_eq!((state(&m.at()), to_say(&m.at())), (State::Nothing, Some(b)));
    assert_eq!(m.others().len(), 0);
}

#[test]
fn whoever_begins_empty_can_have_them_later() {
    let m = Mac::now();
    let before = still(&m.at().old());
    begin_empty(&m.at()).unwrap();
    assert_eq!((state(&m.at()), at_start(&m.at(), &quiet()), to_say(&m.at())), (State::Later, Start::Go, None), "not asked again");
    let new = m.at().new();
    assert!(ALL.iter().all(|f| !new.join(f).exists()));
    assert_eq!(mode(&new) & 0o077, 0);
    // What the app writes when there is nothing isn't anything to keep.
    cards::save(&new.join("cards.json"), &[]).unwrap();
    cards::save_job(&new.join("job.json"), " \n").unwrap();
    m.put("OpenWhy/facts/facts.json", "{\"version\":1,\"facts\":[]}");
    assert_eq!(carry(&m.at(), &quiet()), Ok(Brought { files: names(&ALL), ..Brought::default() }));
    m.is_whole(&ALL, "later");
    assert_eq!(whole(&m.at().old()), before);
    assert_eq!(state(&m.at()), State::Nothing);
}

/// The old app isn't there, so there is nothing to begin without.
#[test]
fn another_program_may_make_the_folder_in_between() {
    let m = Mac::now();
    let done = Cell::new(false);
    let r = carry(&m.at(), &Watch { running: &|| false, step: &|s| {
        if matches!(s, Step::Place) && !done.replace(true) {
            m.put("OpenWhy/cards.json", "[{\"title\": \"新的\"}]");
        }
        Ok(())
    } });
    assert!(done.get(), "{r:?}");
    assert_eq!(std::fs::read_to_string(m.at().new().join("cards.json")).unwrap(), "[{\"title\": \"新的\"}]");
    // Either it added the rest, or it said that it couldn't.
    match r {
        Ok(b) => assert_eq!(b.kept, names(&["cards.json"])),
        Err(_) => assert_eq!(paths(&m.at().new()), ["cards.json"]),
    }
    assert_eq!(m.others().len(), 0);
}

#[test]
fn two_at_the_same_time_make_one() {
    let m = Mac::now();
    let at = m.at();
    let all: Vec<_> = std::thread::scope(|s| {
        let both = [0; 2].map(|_| s.spawn(|| carry(&at, &Watch { running: &|| false, step: &ok })));
        both.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert!(all.iter().any(|r| r.is_ok()), "{all:?}");
    if m.others().is_empty() {
        m.is_whole(&ALL, "two");
    } else {
        panic!("left over");
    }
}

// ---- What goes wrong

/// Runs [`child`] and stops it, as without power, at step `stop`. How it ended,
/// and what it wrote.
fn away(m: &Mac, what: &str, stop: usize) -> (Option<i32>, String) {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--ignored", "--exact", "--nocapture", "moving::tests::child"]);
    let out = c.env("OPENWHY_CHILD", &m.root).env("OPENWHY_DO", what).env("OPENWHY_STOP", stop.to_string()).output().unwrap();
    (out.status.code(), [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).to_string()).concat())
}

/// Only for the checks around it, in a process of its own.
#[test]
#[ignore = "ends the process"]
fn child() {
    let Some(root) = std::env::var_os("OPENWHY_CHILD") else { return };
    if std::env::var("OPENWHY_DO").as_deref() == Ok("elsewhere") {
        // Only the path: nothing is read there, whether or not it ends.
        std::thread::spawn(move || drop(Places::at(Path::new(&root)))).join().unwrap();
        return;
    }
    let m = Mac { root: root.into(), borrowed: true };
    let stop: usize = std::env::var("OPENWHY_STOP").unwrap().parse().unwrap();
    let n = Cell::new(0);
    let r = carry(&m.at(), &Watch { running: &|| false, step: &|_| {
        if n.replace(n.get() + 1) == stop {
            // SAFETY: ends it at once, without clearing up.
            unsafe { libc::_exit(9) };
        }
        Ok(())
    } });
    println!("{r:?}");
    let end = match r {
        Ok(b) => {
            println!("{}\n{}", words(&b, true), words(&b, false));
            0
        }
        Err(e) => {
            println!("{}\n{}", trouble_words(e, true), trouble_words(e, false));
            3
        }
    };
    // SAFETY: as above.
    unsafe { libc::_exit(end) };
}

#[test]
fn without_power_it_is_all_or_nothing() {
    for stop in 0.. {
        let m = Mac::now();
        let before = still(&m.at().old());
        let (code, out) = away(&m, "carry", stop);
        assert!(matches!(code, Some(0 | 9)), "{out}");
        let why = format!("stopped at {stop}");
        assert_eq!(whole(&m.at().old()), before, "{why}");
        if m.at().new().exists() {
            for f in ALL {
                assert_eq!(std::fs::read(m.at().new().join(f)).ok(), std::fs::read(m.at().old().join(f)).ok(), "{why}: half of it is there: {f}");
            }
        }
        // The next start.
        assert_eq!(at_start(&m.at(), &quiet()), Start::Say(Brought { files: names(&ALL), ..Brought::default() }), "{why}");
        m.is_whole(&ALL, &why);
        if code == Some(0) {
            assert!(stop >= ALL.len() + 3, "{stop}");
            return;
        }
    }
}

#[test]
fn without_power_new_data_stay() {
    for stop in 0.. {
        let m = Mac::now();
        begin_empty(&m.at()).unwrap();
        cards::save(&m.at().new().join("cards.json"), &cards_of("新的")).unwrap();
        let before = still(&m.at().old());
        let (code, out) = away(&m, "carry", stop);
        assert!(matches!(code, Some(0 | 9)), "{out}");
        let why = format!("stopped at {stop}");
        for f in ALL.iter().filter(|f| **f != "cards.json" && m.at().new().join(f).exists()) {
            assert_eq!(std::fs::read(m.at().new().join(f)).unwrap(), std::fs::read(m.at().old().join(f)).unwrap(), "{why}: half of {f}");
        }
        carry(&m.at(), &quiet()).unwrap();
        assert_eq!(state(&m.at()), State::Nothing, "{why}");
        assert_eq!(cards::load(&m.at().new().join("cards.json")).unwrap(), cards_of("新的"), "{why}");
        for f in ALL.iter().filter(|f| **f != "cards.json") {
            assert_eq!(std::fs::read(m.at().new().join(f)).ok(), std::fs::read(m.at().old().join(f)).ok(), "{why}: {f}");
        }
        let said = to_say(&m.at()).unwrap();
        assert!(said.kept == ["cards.json"] && said.files.len() == ALL.len() - 1, "{why}: {said:?}");
        assert_eq!(whole(&m.at().old()), before, "{why}");
        assert_eq!(m.others(), [PathBuf::new(); 0], "{why}: left over");
        if code == Some(0) {
            return;
        }
    }
}

/// A crash, and then they don't want it after all.
#[test]
fn beginning_empty_clears_up_what_a_crash_left() {
    let m = Mac::now();
    let theirs = m.support().join("OpenWhy 筆記");
    std::fs::create_dir(&theirs).unwrap();
    assert_eq!(away(&m, "carry", ALL.len()).0, Some(9));
    assert!(m.others().len() > 1, "this is about what is left");
    begin_empty(&m.at()).unwrap();
    assert_eq!(m.others(), [theirs], "and only that");
}

#[test]
fn a_disk_that_fails_leaves_nothing_behind() {
    for (code, trouble) in [(libc::ENOSPC, Trouble::Full), (libc::EDQUOT, Trouble::Full), (libc::EACCES, Trouble::Denied), (libc::EPERM, Trouble::Denied), (libc::EIO, Trouble::Disk(libc::EIO))] {
        for bad in 0..steps() {
            let m = Mac::now();
            let before = still(&m.at().old());
            let n = Cell::new(0);
            let last = Cell::new(false);
            let step = |s: Step| {
                m.is_safe(s);
                if n.replace(n.get() + 1) == bad {
                    last.set(s == Step::Placed);
                    return Err(Error::from_raw_os_error(code));
                }
                Ok(())
            };
            let start = at_start(&m.at(), &Watch { running: &|| false, step: &step });
            let why = format!("{trouble:?} at {bad}");
            assert_eq!(whole(&m.at().old()), before, "{why}");
            if last.get() {
                assert!(matches!(start, Start::Say(_)), "{why}: it was all there: {start:?}");
            } else {
                assert_eq!(start, Start::Stuck(trouble), "{why}");
                assert_eq!((m.others().len(), m.at().new().exists()), (0, false), "{why}");
                assert_eq!((state(&m.at()), to_say(&m.at())), (State::First, None), "{why}");
                // They made room, and try again.
                assert_eq!(carry(&m.at(), &quiet()).unwrap().files, names(&ALL), "{why}");
            }
            m.is_whole(&ALL, &why);
        }
    }
}

#[test]
fn what_may_not_be_read_or_written_stops_it() {
    // A file, a folder, and where the new one would be.
    for (path, no, yes) in [("OpenIV/cards.json", 0o000, 0o600), ("OpenIV/interviews", 0o000, 0o700), ("", 0o500, 0o700)] {
        let m = Mac::now();
        let p = m.support().join(path);
        chmod(&p, no);
        let r = at_start(&m.at(), &quiet());
        assert_eq!(mode(&p), no, "{path}: it doesn't help itself to it");
        chmod(&p, yes);
        assert_eq!(r, Start::Stuck(Trouble::Denied), "{path}");
        assert_eq!((m.others().len(), m.at().new().exists()), (0, false), "{path}");
        carry(&m.at(), &quiet()).unwrap();
        m.is_whole(&ALL, path);
    }
}

#[test]
fn a_copy_that_isnt_the_same_doesnt_count() {
    let m = Mac::now();
    let spoilt = Cell::new(0);
    // The disk gives back something else, as long as before.
    let step = |s: Step| {
        if s == Step::Check {
            for top in m.others() {
                for p in paths(&top).iter().filter(|p| p.ends_with("cards.json")).map(|p| top.join(p)) {
                    let mut b = std::fs::read(&p).unwrap();
                    b[3] ^= 1;
                    std::fs::write(&p, b).unwrap();
                    spoilt.set(spoilt.get() + 1);
                }
            }
        }
        Ok(())
    };
    let r = carry(&m.at(), &Watch { running: &|| false, step: &step });
    assert_eq!(r, Err(Trouble::Differs));
    assert!(spoilt.get() > 0);
    assert_eq!((m.others().len(), m.at().new().exists()), (0, false));
}

// ---- The old version is open

#[test]
fn an_open_old_version_has_to_be_closed() {
    let id = |s: &str| s.to_string();
    assert!(old_is_open(&[id("com.apple.finder"), id("io.github.sean0407.openiv")]));
    assert!(!old_is_open(&[id("com.apple.finder"), id(BUNDLE_ID), id("io.github.sean0407.openiv.other")]) && !old_is_open(&[]));

    let m = Mac::now();
    let before = still(&m.support());
    let open = Watch { running: &|| true, step: &|s| panic!("{s:?} though it is open") };
    assert_eq!(at_start(&m.at(), &open), Start::Stuck(Trouble::Running));
    assert_eq!(whole(&m.support()), before);
    // With nothing to carry nobody has to close anything.
    let empty = Mac::new();
    assert_eq!(at_start(&empty.at(), &open), Start::Go);
    // They close it.
    carry(&m.at(), &quiet()).unwrap();
    m.is_whole(&ALL, "closed");
    seen(&m.at());
    assert_eq!(at_start(&m.at(), &open), Start::Go, "then both may be open");
}

/// It saves two files that belong together while they are copied.
#[test]
fn what_is_copied_belongs_together() {
    let save = |m: &Mac, n: usize| {
        cards::save(&m.at().old().join("cards.json"), &cards_of(&format!("第 {n} 版"))).unwrap();
        cards::save_job(&m.at().old().join("job.json"), &format!("第 {n} 版")).unwrap();
        m.put(&format!("OpenIV/interviews/177000000{n}-1-0.json"), "{}");
    };
    for when in 0..steps() - 2 {
        let m = Mac::now();
        save(&m, 0);
        let n = Cell::new(0);
        let r = carry(&m.at(), &Watch { running: &|| false, step: &|_| {
            if n.replace(n.get() + 1) == when {
                save(&m, 1);
            }
            Ok(())
        } });
        match r {
            Ok(_) => {
                let files = [&ALL[..4], &ALL[4..]].concat();
                m.is_whole(&files.into_iter().chain(["interviews/1770000000-1-0.json", "interviews/1770000001-1-0.json"]).collect::<Vec<_>>(), &format!("changed at {when}"));
            }
            Err(e) => {
                assert_eq!(e, Trouble::Changing, "at {when}");
                assert_eq!((m.others().len(), m.at().new().exists()), (0, false), "at {when}");
            }
        }
    }
    // It never stops.
    let m = Mac::now();
    let n = Cell::new(0);
    let r = carry(&m.at(), &Watch { running: &|| false, step: &|s| {
        n.set(n.get() + 1);
        assert!(n.get() < 2000, "it goes on for ever");
        if s != Step::Placed {
            cards::save(&m.at().old().join("cards.json"), &cards_of(&format!("第 {} 版", n.get()))).unwrap();
        }
        Ok(())
    } });
    assert_eq!(r, Err(Trouble::Changing));
    assert_eq!((m.others().len(), m.at().new().exists()), (0, false));
}

// ---- Private

#[test]
fn links_lead_nowhere() {
    use std::os::unix::fs::symlink;
    let m = Mac::now();
    let (old, out) = (m.at().old(), m.root.join("outside"));
    std::fs::create_dir(&out).unwrap();
    std::fs::write(out.join("diary.json"), "陶藝").unwrap();
    symlink(out.join("diary.json"), old.join("interviews/1766950000-1-0.json")).unwrap();
    symlink(&out, old.join("more")).unwrap();
    symlink("nowhere", old.join("dangling.json")).unwrap();
    // Reading this would wait for ever.
    // SAFETY: a plain call.
    assert_eq!(unsafe { libc::mkfifo(c(&old.join("pipe")).as_ptr(), 0o600) }, 0);
    let b = carry(&m.at(), &quiet()).unwrap();
    assert_eq!(b, Brought { files: names(&ALL), left: names(&["dangling.json", "interviews/1766950000-1-0.json", "more", "pipe"]), ..Brought::default() });
    m.is_whole(&ALL, "links");
    assert!(!paths(&m.at().new()).iter().any(|p| p.contains("diary") || p.contains("pipe")));
    assert_eq!(paths(&out), ["diary.json"]);

    // The folder itself.
    for which in ["old", "new", "new, to nowhere"] {
        let m = Mac::now();
        let out = m.root.join("outside");
        match which {
            "old" => std::fs::rename(m.at().old(), &out).and_then(|()| symlink(&out, m.at().old())),
            "new" => std::fs::create_dir(&out).and_then(|()| symlink(&out, m.at().new())),
            _ => symlink(&out, m.at().new()),
        }
        .unwrap();
        let before = still(&m.root);
        assert_eq!(carry(&m.at(), &quiet()), Err(Trouble::Link), "{which}");
        assert_eq!(at_start(&m.at(), &quiet()), Start::Stuck(Trouble::Link), "{which}");
        assert_eq!(whole(&m.root), before, "{which}");
    }
}

#[test]
fn a_copy_gives_nobody_more_rights() {
    for (folder, file) in [(0o700, 0o600), (0o755, 0o644), (0o755, 0o400), (0o777, 0o666)] {
        let m = Mac::now();
        let old = m.at().old();
        for p in paths(&old) {
            chmod(&old.join(&p), if old.join(&p).is_dir() { folder } else { file });
        }
        chmod(&old, folder);
        carry(&m.at(), &Watch { running: &|| false, step: &|s| { m.is_safe(s); Ok(()) } }).unwrap();
        m.is_whole(&ALL, &format!("{file:o}"));
        for d in ["facts", "interviews"] {
            assert_eq!(mode(&m.at().new().join(d)) & !folder, 0, "{d}");
        }
        assert!(ALL.iter().all(|f| mode(&m.at().new().join(f)) & 0o400 != 0), "the person can read them");
    }
}

#[test]
fn nothing_private_is_written_to_the_log() {
    let good = Mac::now();
    let bad = Mac::now();
    chmod(&bad.at().old().join("cards.json"), 0o000);
    let damaged = Mac::now();
    damaged.put("OpenIV/cards.json", "[{\"title\": \"示範烘焙坊");
    for (m, code) in [(&good, 0), (&bad, 3), (&damaged, 0)] {
        let (end, out) = away(m, "carry", usize::MAX);
        assert_eq!(end, Some(code), "{out}");
        for w in PRIVATE {
            assert!(!out.contains(w), "{w}: {out}");
        }
        assert!(!out.contains(&*m.root.to_string_lossy()), "where their folder is: {out}");
    }
}

#[test]
fn a_test_never_gets_to_a_real_folder() {
    // As macOS knows it, whatever HOME says.
    // SAFETY: a plain call; what it gives back is read at once.
    let home = unsafe { std::ffi::CStr::from_ptr((*libc::getpwuid(libc::getuid())).pw_dir) }.to_str().unwrap().to_string();
    let away_from = std::env::temp_dir().join("../../..").join(&home[1..]).join("Library/Application Support");
    for p in [Path::new(&home).join("Library/Application Support"), away_from] {
        let m = Mac { root: p, borrowed: true };
        let (code, out) = away(&m, "elsewhere", 0);
        assert!(code == Some(101) && out.contains("isn't made up"), "{code:?} {out}");
    }
    assert!(Settings::path().starts_with(std::env::temp_dir()));
    assert!(Places::real().is_none_or(|p| p.new().starts_with(std::env::temp_dir())));
}

// ---- The key, updates, shortcuts

#[test]
fn the_key_has_to_be_saved_again() {
    let m = Mac::now();
    assert_eq!(key_words(&m.at(), false, true), None, "nothing came yet");
    carry(&m.at(), &quiet()).unwrap();
    seen(&m.at());
    let zh = key_words(&m.at(), false, true).unwrap();
    assert!(zh.contains("金鑰") && zh.contains("OpenIV") && zh.contains("再"), "{zh}");
    let en = key_words(&m.at(), false, false).unwrap();
    assert!(en.contains("key") && en.contains("OpenIV") && en.contains("again") && !chinese(&en), "{en}");
    assert_eq!(key_words(&m.at(), true, true), None);
    // The old one's is never asked for.
    assert_eq!(crate::interview::claude::KEY.0, "OpenWhy Claude API key");
    let program = include_str!("../moving.rs");
    assert!(!["KEY.read", "KEY.exists", "KEY.save", "KEY.remove"].iter().any(|w| program.contains(w)));
}

#[test]
fn of_the_updater_only_the_choices_come_along() {
    let old = json!({
        "SUEnableAutomaticChecks": true, "SUAutomaticallyUpdate": false, "SUFeedURL": "https://example.com/openiv/appcast.xml",
        "SULastCheckTime": "2026-12-27", "SUHasLaunchedBefore": true, "SUSkippedVersion": "0.4.2", "SUSendProfileInfo": true,
        "UpdateNotifiedVersion": "0.4.2", "LastRunVersion": "0.4.1", "UpdateReopen": "hidden 0.4.1 7"
    });
    let mut new = choices(&serde_json::from_value(old).unwrap());
    new.sort();
    assert_eq!(new, [("SUAutomaticallyUpdate".to_string(), false), ("SUEnableAutomaticChecks".to_string(), true)]);
    assert_eq!(choices(&BTreeMap::from([("SUAutomaticallyUpdate".into(), json!("yes"))])), [], "not a choice");
    assert_eq!(choices(&BTreeMap::new()), []);
}

/// Updates are wholly on or wholly off, never with the old version's list or
/// page. Which of the two it is, `SUFeedURL` in Info.plist says:
///
/// - On: it is an https address of OpenWhy's `appcast.xml`, and the page that
///   opens without Sparkle and the script's downloads are in the same place.
/// - Off, until there is such a place: no `SUFeedURL`, or an empty one, and
///   nothing in Info.plist turns updates on. One function in `updater.rs`, of
///   any name, reads `"SUFeedURL"` from the bundle (its body has the word); here
///   it is `feed`. `load` gives up without it, before it looks for Sparkle
///   (`!feed()`, `feed()?` or `feed().is_none()`). The line before
///   `section(ui, "UPDATES")` is an `if` that asks it, and so is one of the four
///   lines up to the menu's "Check for Updates…". Instead of `feed()` they may ask
///   a field of `update`, if `status` sets it from `feed()`. There is no address
///   in `updater.rs`, and the scripts make no `appcast.xml`, unless who runs them
///   gives the address.
#[test]
fn updates_come_from_the_new_list_only() {
    let wrong = updates_wrong(&repo().into_iter().collect());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const PACK: &str = "scripts/package-release.sh";
const UPDATER: &str = "src/app/updater.rs";
const SETTINGS_UI: &str = "src/app/ui.rs";
const MENU: &str = "src/app/menubar.rs";

/// What is neither on nor off in these files, by their path.
fn updates_wrong(files: &BTreeMap<String, String>) -> Vec<String> {
    let text = |path: &str| program(path, files.get(path).map_or("", |t| t));
    let mut wrong = vec![];
    let mut must = |ok: bool, says: &str| if !ok { wrong.push(says.to_string()) };
    for (path, _) in files.iter().filter(|(p, _)| ["src/", "support/", "scripts/", ".github/"].iter().any(|d| p.starts_with(d)) && !p.starts_with("src/moving")) {
        let low = text(path).to_lowercase();
        must(!low.contains("sean0407/openiv") && !low.contains("sean0407/openrec"), &format!("{path} leads to the old version"));
    }
    let plist = &files["support/Info.plist"];
    let value = |key: &str| plist.split_once(&format!("<key>{key}</key>")).map(|p| p.1.trim_start());
    let feed = value("SUFeedURL").and_then(|v| v.strip_prefix("<string>")?.split_once("</string>")).map_or("", |v| v.0.trim());
    let (updater, pack) = (text(UPDATER), text(PACK));
    // `REC_DOWNLOAD_URL` may give another one.
    let downloads = pack.lines().find(|l| l.starts_with("URL=")).unwrap_or("");
    if !feed.is_empty() {
        let low = feed.to_lowercase();
        must(low.starts_with("https://") && low.contains("openwhy") && low.ends_with("/appcast.xml") && !old_name(&low), "the list isn't OpenWhy's");
        let place = feed.split("/releases/").next().unwrap();
        for (path, line) in [(PACK, downloads), (UPDATER, updater.lines().find(|l| l.starts_with("const RELEASES")).unwrap_or(""))] {
            must(line.contains(&format!("{place}/releases")), &format!("{path} has another place than the list"));
        }
        return wrong;
    }
    for key in ["SUEnableAutomaticChecks", "SUAutomaticallyUpdate"] {
        must(value(key).is_none_or(|v| v.starts_with("<false/>")), &format!("{key} without a list"));
    }
    must(!updater.contains("https://") && !updater.contains("http://"), "the updater has an address");
    let release: String = files.keys().filter(|p| p.starts_with(".github/")).map(|p| text(p)).collect();
    must(!(pack.contains("appcast.xml") || release.contains("appcast.xml")) || !downloads.is_empty() && !downloads.contains("http"), "a list is packed, with nowhere to be");
    let functions = functions(&updater);
    let Some((name, _)) = functions.iter().find(|(_, body)| body.contains("\"SUFeedURL\"")) else {
        must(false, "nothing in the updater reads SUFeedURL");
        return wrong;
    };
    let body = |name: &str| functions.iter().find(|f| f.0 == name).map_or("", |f| f.1.as_str());
    let before = body("load").split("Sparkle.framework").next().unwrap();
    must(["!NAME()", "NAME()?", "NAME().is_none()"].iter().any(|w| before.contains(&w.replace("NAME", name))), "the updater starts without a list");
    let field = body("status").contains(&format!("{name}()"));
    let asks = |l: &str| l.contains("if ") && (l.contains(&format!("{name}()")) || field && l.contains("update."));
    let above = |path: &str, what: &str, lines: usize| {
        let t = text(path);
        let Some(at) = t.find(what) else { return true };
        let all: Vec<&str> = t[..at + what.len()].lines().filter(|l| !l.trim().is_empty()).collect();
        all.iter().rev().take(lines).any(|l| asks(l))
    };
    must(above(SETTINGS_UI, "section(ui, \"UPDATES\")", 2), "the settings show updates");
    must(above(MENU, "\"Check for Updates…\"", 4), "the menu has updates");
    wrong
}

/// The functions that aren't inside anything, with their bodies.
fn functions(program: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut inside = false;
    for l in program.lines() {
        if !l.starts_with(char::is_whitespace) && let Some((_, rest)) = l.split_once("fn ") {
            out.push((rest.split(['(', '<']).next().unwrap().into(), String::new()));
            inside = true;
        }
        if inside {
            out.last_mut().unwrap().1.push_str(&format!("{l}\n"));
            inside = l != "}" && !(l.contains("fn ") && l.ends_with('}'));
        }
    }
    out
}

/// The check above finds what is half on and half off.
#[test]
fn half_an_updater_is_found() {
    let plist = |feed: &str| format!("<dict>{feed}<key>SUEnableAutomaticChecks</key>\n<false/>\n<key>SUAutomaticallyUpdate</key>\n<false/></dict>");
    let key = |url: &str| format!("<key>SUFeedURL</key>\n<string>{url}</string>\n");
    let new = "https://github.com/sean0407/openwhy/releases";
    let old = "https://github.com/sean0407/openiv/releases";
    let made = |files: [(&str, String); 5]| -> BTreeMap<String, String> { files.map(|(p, t)| (p.to_string(), t)).into() };
    let off = made([
        ("support/Info.plist", plist("")),
        (UPDATER, "pub fn listed() -> bool {\n    info(\"SUFeedURL\").is_some_and(|u| !u.is_empty())\n}\n\nfn load() -> Option<Updater> {\n    if translocated() || !listed() {\n        return None;\n    }\n    open(\"Sparkle.framework\")\n}\n\npub fn status() -> Status {\n    Status::default()\n}\n".into()),
        (SETTINGS_UI, "    if super::updater::listed() {\n        section(ui, \"UPDATES\");\n    }\n".into()),
        (MENU, "    if super::updater::listed() {\n        items.push(item(\"Check for Updates…\"));\n    }\n".into()),
        (PACK, "ditto dist/OpenWhy.app dist/OpenWhy.zip\n".into()),
    ]);
    let on = made([
        ("support/Info.plist", plist(&key(&format!("{new}/latest/download/appcast.xml")))),
        (UPDATER, format!("const RELEASES: &str = \"{new}/latest\";\n")),
        (SETTINGS_UI, "    section(ui, \"UPDATES\");\n".into()),
        (MENU, "    item(\"Check for Updates…\")\n".into()),
        (PACK, format!("URL=\"${{REC_DOWNLOAD_URL:-{new}/download}}\"\npack dist/appcast.xml\n")),
    ]);
    let empty = [off.clone(), made([("support/Info.plist", plist(&key(""))), (UPDATER, off[UPDATER].clone()), (SETTINGS_UI, off[SETTINGS_UI].clone()), (MENU, off[MENU].clone()), (PACK, off[PACK].clone())])];
    for good in empty.iter().chain([&on]) {
        assert_eq!(updates_wrong(good), [""; 0]);
    }
    // Through what the window knows about updates.
    let mut by_field = off.clone();
    by_field.insert(SETTINGS_UI.into(), "    if st.update.listed {\n        section(ui, \"UPDATES\");\n    }\n".into());
    assert_eq!(updates_wrong(&by_field), ["the settings show updates"], "nobody sets that field");
    let set = by_field[UPDATER].replace("Status::default()", "Status { listed: listed(), ..Status::default() }");
    by_field.insert(UPDATER.into(), set);
    assert_eq!(updates_wrong(&by_field), [""; 0]);

    let starts = "the updater starts without a list";
    for (files, path, from, to, says) in [
        (&off, UPDATER, " || !listed()", "", starts),
        (&off, UPDATER, "    if translocated() || !listed() {\n        return None;\n    }\n    open(\"Sparkle.framework\")\n", "    open(\"Sparkle.framework\");\n    if !listed() {\n        return None;\n    }\n", starts),
        (&off, UPDATER, "\"SUFeedURL\"", "\"other\"", "nothing in the updater reads SUFeedURL"),
        (&off, UPDATER, "pub fn status", &format!("const RELEASES: &str = \"{new}\";\npub fn status"), "the updater has an address"),
        (&off, UPDATER, "pub fn status", &format!("const RELEASES: &str = \"{old}\";\npub fn status"), "src/app/updater.rs leads to the old version"),
        (&off, SETTINGS_UI, "if super::updater::listed() ", "", "the settings show updates"),
        (&off, MENU, "if super::updater::listed() ", "", "the menu has updates"),
        (&off, "support/Info.plist", "<false/>", "<true/>", "SUEnableAutomaticChecks without a list"),
        (&off, PACK, "ditto", &format!("URL=\"${{REC_DOWNLOAD_URL:-{old}/download}}\"\nmake dist/appcast.xml\nditto"), "scripts/package-release.sh leads to the old version"),
        (&off, PACK, "ditto", "make dist/appcast.xml\nditto", "a list is packed, with nowhere to be"),
        (&on, "support/Info.plist", "openwhy", "openiv", "the list isn't OpenWhy's"),
        (&on, "support/Info.plist", "https:", "http:", "the list isn't OpenWhy's"),
        (&on, "support/Info.plist", "sean0407/openwhy", "sean0407/openwhy-other", "scripts/package-release.sh has another place than the list"),
        (&on, UPDATER, "openwhy", "openiv", "src/app/updater.rs has another place than the list"),
        (&on, PACK, "openwhy", "openiv", "scripts/package-release.sh leads to the old version"),
        // The list taken away, and nothing else.
        (&on, "support/Info.plist", &key(&format!("{new}/latest/download/appcast.xml")), "", "nothing in the updater reads SUFeedURL"),
    ] {
        let mut f = files.clone();
        assert!(f[path].contains(from), "{path}: {from}");
        f.insert(path.into(), f[path].replacen(from, to, 1));
        let wrong = updates_wrong(&f);
        assert!(wrong.iter().any(|w| w == says), "{path}, {from:?} to {to:?}: {wrong:?}");
    }
}

/// `openwhy stop` must not stop a recording of the old version.
#[test]
fn the_two_dont_share_a_recording() {
    let p = crate::record::pidfile_path();
    assert_eq!(p.file_name().unwrap(), "openwhy.pid");
}

// ---- The name

#[test]
fn the_name_and_the_id_are_the_new_ones_everywhere() {
    let plist = file("support/Info.plist");
    for (key, says) in [("CFBundleDisplayName", NAME), ("CFBundleName", NAME), ("CFBundleExecutable", "openwhy"), ("CFBundleIdentifier", BUNDLE_ID)] {
        assert_eq!(after(&plist, &format!("<key>{key}</key>")), says, "{key}");
    }
    let zh = file("support/zh-Hant.lproj/InfoPlist.strings");
    for key in ["NSCameraUsageDescription", "NSMicrophoneUsageDescription", "NSScreenCaptureUsageDescription"] {
        assert!(after(&plist, &format!("<key>{key}</key>")).starts_with("OpenWhy "), "{key}");
        assert!(zh.contains(&format!("\"{key}\" = \"OpenWhy ")), "{key}");
    }
    assert_eq!(env!("CARGO_PKG_NAME"), "openwhy", "the command");
    assert_eq!(Settings::path().parent().unwrap().file_name().unwrap(), NAME);
    for (key, says) in [("OpenWhy Settings", "OpenWhy 設定"), ("OpenWhy Interview", "OpenWhy 面試"), ("Quit OpenWhy", "結束 OpenWhy"), ("About OpenWhy", "關於 OpenWhy"), ("Show OpenWhy Window", "顯示 OpenWhy 視窗")] {
        assert_eq!(crate::i18n::translate(true, key), says);
    }
    for (path, says) in [("scripts/build-app.sh", "OpenWhy"), ("scripts/make-dmg.sh", "OpenWhy.dmg"), ("scripts/package-release.sh", "OpenWhy-"), (".github/workflows/release.yml", "OpenWhy "), ("README.md", "OpenWhy.dmg")] {
        assert!(file(path).contains(says), "{path}");
    }
    // Written out in more than one place, but always the same.
    let mut found = 0;
    for (path, text) in repo().into_iter().filter(|(p, _)| !p.starts_with("src/moving")) {
        for part in text.split("io.github.sean0407.").skip(1) {
            found += 1;
            let id: String = part.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            assert_eq!(format!("io.github.sean0407.{id}"), BUNDLE_ID, "{path}");
        }
    }
    assert!(found >= 2, "{found}");
}

/// What people see, and what the program does.
#[test]
fn the_old_name_is_gone_from_the_program() {
    let found = old_names(true);
    assert!(found.is_empty(), "{} lines:\n{}", found.len(), found.join("\n"));
}

/// The rest: comments and checks. Apart, so that it can be done on its own, once
/// nobody else works on those files.
#[test]
fn the_old_name_is_gone_from_the_comments_and_checks() {
    let found = old_names(false);
    assert!(found.is_empty(), "{} lines:\n{}", found.len(), found.join("\n"));
}

#[test]
fn whose_work_it_is_still_says_so() {
    let readme = file("README.md");
    let licence = sections(&readme).into_iter().find(|s| s.contains("來源與授權")).unwrap();
    for w in ["OpenREC", "https://github.com/sean0407/openrec", "rec-rs", "https://github.com/michaelshimeles/rec-rs", "Michael Shimeles", "MIT OR Apache-2.0", "LICENSE-MIT", "LICENSE-APACHE", "Sparkle"] {
        assert!(licence.contains(w), "{w}");
    }
    assert!(file("LICENSE-MIT").contains("Copyright (c) 2026 Michael Shimeles"));
    assert!(file("LICENSE-APACHE").contains("Apache License"));
    let copyright = after(&file("support/Info.plist"), "<key>NSHumanReadableCopyright</key>");
    assert!(copyright.contains("rec-rs") && copyright.contains("Michael Shimeles"), "{copyright}");
    assert!(file("Cargo.toml").contains("rec-rs") && file("Cargo.toml").contains("license = \"MIT OR Apache-2.0\""));
    let build = file("scripts/build-app.sh");
    assert!(build.contains("cp LICENSE-MIT LICENSE-APACHE"), "they are in the app");
}

#[test]
fn the_readme_says_what_happens_to_the_old_data() {
    let readme = file("README.md");
    let part = sections(&readme).into_iter().find(|s| s.lines().next().unwrap().contains("OpenIV")).expect("a section about OpenIV");
    for w in ["Application Support/OpenIV", "Application Support/OpenWhy", "金鑰"] {
        assert!(part.contains(w), "{w}");
    }
}

/// The start of the app, which no check here can run.
#[test]
fn the_app_uses_it() {
    let app: String = repo().into_iter().filter(|(p, _)| p.starts_with("src/app/")).map(|(p, t)| program(&p, &t)).collect();
    for call in ["moving::at_start(", "moving::show(", "moving::seen(", "moving::begin_empty(", "moving::choices(", "moving::key_words(", "State::Later"] {
        assert!(app.contains(call), "nobody calls {call}");
    }
    assert!(program("moving.rs", include_str!("../moving.rs")).contains("runningApplications"), "Watch::real looks for the old version");
    assert!(!program("settings.rs", &file("src/settings.rs")).contains("first_file"), "the settings look for no older name");
}

// ---- What it says

fn chinese(s: &str) -> bool {
    s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

/// English words in a Chinese text that are neither names nor paths.
fn english(s: &str) -> Vec<String> {
    let s = s.replace("~/Library/Application Support/", "");
    let known = ["OpenIV", "OpenWhy", "OpenREC", "Claude", "Mac", "macOS", "Finder", "Time", "Machine", "App", "AI"];
    s.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| w.len() > 1 && !known.contains(w)).map(Into::into).collect()
}

#[test]
fn it_says_what_came_and_what_is_theirs_to_do() {
    let any = |text: &str, of: &[&str]| of.iter().any(|w| text.contains(w));
    let all = Brought { files: names(&ALL), ..Brought::default() };
    let few = Brought { files: names(&["settings.json"]), ..Brought::default() };
    for (b, full) in [(&all, true), (&few, false)] {
        let zh = words(b, true);
        assert!(zh.contains("OpenIV") && zh.contains("設定"), "{zh}");
        for w in ["經歷卡", "面試"] {
            assert_eq!(zh.contains(w), full, "{w}: {zh}");
        }
        // Still there, where, apart, and nobody deletes it for them.
        assert!(zh.contains("~/Library/Application Support/OpenIV") && any(&zh, &["還在", "沒有刪", "不會刪", "保留"]), "{zh}");
        assert!(any(&zh, &["不會同步", "不再同步", "各自獨立", "互不影響"]) && any(&zh, &["刪掉", "刪除", "垃圾桶"]) && any(&zh, &["自己決定", "由你決定"]), "{zh}");
        assert!(zh.contains("允許") || zh.contains("權限"), "macOS asks again: {zh}");
        assert_eq!(english(&zh), [""; 0], "{zh}");
        let en = words(b, false);
        let low = en.to_lowercase();
        assert!(en.contains("OpenIV") && low.contains("settings") && low.contains("card") == full && low.contains("interview") == full, "{en}");
        assert!(en.contains("~/Library/Application Support/OpenIV") && any(&low, &["still there", "still where", "stays", "untouched"]) && any(&low, &["delete", "trash"]), "{en}");
        assert!(any(&low, &["sync", "separate", "independent"]) && low.contains("permission") && !chinese(&en), "{en}");
    }
    // What didn't come is said too.
    for b in [Brought { kept: names(&["cards.json"]), ..few.clone() }, Brought { left: names(&["more"]), ..few.clone() }] {
        for zh in [true, false] {
            assert_ne!(words(&b, zh), words(&few, zh), "{b:?}");
        }
    }
    assert!(words(&Brought { kept: names(&["cards.json"]), ..few }, true).contains("經歷卡"));
}

const TROUBLES: [Trouble; 7] = [Trouble::Running, Trouble::Changing, Trouble::Full, Trouble::Denied, Trouble::Link, Trouble::Differs, Trouble::Disk(5)];

#[test]
fn it_says_what_went_wrong_and_that_nothing_is_lost() {
    for zh in [true, false] {
        let all = TROUBLES.map(|t| trouble_words(t, zh));
        for (i, w) in all.iter().enumerate() {
            assert!(!all[..i].contains(w), "the same twice: {w:?}");
            assert!(w.contains("OpenIV"), "{w:?}");
            if zh {
                assert!(w.contains("沒有") && english(w).is_empty(), "nothing lost or changed: {w}");
            } else {
                assert!(["nothing", "no data", "unchanged", "still there"].iter().any(|k| w.to_lowercase().contains(k)) && !chinese(w), "{w}");
            }
        }
        assert!(all[0].contains(if zh { "結束" } else { "Quit" }), "{}", all[0]);
        assert!(all[2].contains(if zh { "空間" } else { "space" }), "{}", all[2]);
    }
}

struct Window {
    ctx: egui::Context,
    size: egui::Vec2,
    time: f64,
}

impl Window {
    /// What is written where, and what `show` gave back.
    fn frame(&mut self, start: &Start, zh: bool, events: Vec<egui::Event>) -> (Vec<(egui::Rect, String)>, Option<Answer>) {
        fn texts(s: &egui::Shape, out: &mut Vec<(egui::Rect, String)>) {
            match s {
                egui::Shape::Text(t) => out.push((t.visual_bounding_rect(), t.galley.text().into())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
                _ => {}
            }
        }
        self.time += 0.1;
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)), time: Some(self.time), events, ..Default::default() };
        let mut answer = None;
        let mut out = self.ctx.run_ui(input, |ui| answer = show(ui, start, zh));
        out.textures_delta.clear();
        let mut all = vec![];
        out.shapes.iter().for_each(|s| texts(&s.shape, &mut all));
        (all, answer)
    }

    fn click(&mut self, at: egui::Pos2, start: &Start, zh: bool) -> Option<Answer> {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut answer = None;
        for e in [egui::Event::PointerMoved(at), button(true), button(false)] {
            answer = answer.or(self.frame(start, zh, vec![e]).1);
        }
        answer
    }
}

#[test]
fn the_message_shows_and_its_buttons_work() {
    let long = Brought { files: names(&ALL), kept: names(&["cards.json", "job.json"]), left: names(&["more"; 40]), damaged: names(&["claude.json"]) };
    let mut starts: Vec<(Start, Vec<Answer>)> = vec![(Start::Say(long), vec![Answer::Seen])];
    starts.extend(TROUBLES.map(|t| (Start::Stuck(t), vec![Answer::Again, Answer::Empty])));
    for (start, answers) in &starts {
        for (zh, width) in [(true, 320.0), (false, 320.0), (true, 860.0), (false, 860.0)] {
            let mut w = Window { ctx: egui::Context::default(), size: egui::vec2(width, 480.0), time: 0.0 };
            w.frame(start, zh, vec![]);
            let (texts, answer) = w.frame(start, zh, vec![]);
            assert_eq!(answer, None, "{start:?}: nobody clicked");
            let all: String = texts.iter().map(|t| t.1.as_str()).collect::<Vec<_>>().join("\n");
            let says = match start {
                Start::Say(b) => words(b, zh),
                Start::Stuck(t) => trouble_words(*t, zh),
                Start::Go => unreachable!(),
            };
            let first = says.lines().next().unwrap_or_default();
            assert!(!first.is_empty() && all.contains(first), "{start:?}: {all}");
            for (r, t) in &texts {
                assert!(r.left() >= -2.0 && r.right() <= width + 2.0, "{t:?} is outside: {r:?} of {width}");
            }
            for a in [Answer::Seen, Answer::Again, Answer::Empty] {
                let at = texts.iter().find(|t| t.1 == label(a, zh)).map(|t| t.0.center());
                assert_eq!(at.is_some(), answers.contains(&a), "{start:?} {a:?}: {all}");
                if let Some(at) = at {
                    assert!(at.y < 480.0, "{a:?} can be reached");
                    assert_eq!(w.click(at, start, zh), Some(a), "{start:?}");
                }
            }
        }
    }
    // Nothing to say, nothing to see.
    let mut w = Window { ctx: egui::Context::default(), size: egui::vec2(860.0, 480.0), time: 0.0 };
    assert_eq!(w.frame(&Start::Go, true, vec![]), (vec![], None));
}

// ---- The repository

/// Its text files, by their path in it.
fn repo() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut dirs = vec![root.to_path_buf()];
    let all = RefCell::new(vec![]);
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let (p, name) = (e.path(), e.file_name().to_string_lossy().to_string());
            let path = p.strip_prefix(root).unwrap().to_string_lossy().to_string();
            if e.file_type().unwrap().is_dir() {
                if !(name == "target" || name == "dist" || name.starts_with('.') && name != ".github") {
                    dirs.push(p);
                }
            } else if name != ".git" && let Ok(text) = std::fs::read_to_string(&p) {
                all.borrow_mut().push((path, text));
            }
        }
    }
    let mut all = all.into_inner();
    all.sort();
    assert!(all.len() > 60, "{}", all.len());
    all
}

fn file(path: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The `<string>` after this.
fn after(plist: &str, key: &str) -> String {
    let rest = plist.split_once(key).unwrap_or_else(|| panic!("no {key}")).1;
    rest.split_once("<string>").unwrap().1.split_once("</string>").unwrap().0.into()
}

fn sections(readme: &str) -> Vec<&str> {
    readme.split("\n## ").collect()
}

/// In small letters.
fn old_name(low: &str) -> bool {
    low.contains("openiv") || low.contains("openrec")
}

/// Without its checks and comments, if it is a program.
fn program(path: &str, text: &str) -> String {
    let comment = match path.rsplit('.').next().unwrap() {
        "rs" | "swift" => "//",
        _ => return text.into(),
    };
    let text = text.split("#[cfg(test)]\nmod tests").next().unwrap();
    text.lines().filter(|l| !l.trim_start().starts_with(comment)).map(|l| format!("{}\n", l.split(" // ").next().unwrap())).collect()
}

/// Lines with an old name where none may be: in the program and what people see,
/// or only in the rest.
fn old_names(seen: bool) -> Vec<String> {
    let mut out = vec![];
    for (path, text) in repo() {
        // What it was called then, and this file.
        if path.starts_with("src/moving") || path.starts_with("release-notes/0.4.") || path.starts_with("LICENSE") {
            continue;
        }
        let text = if path == "README.md" {
            let may = |s: &&str| !s.starts_with("來源與授權") && !s.lines().next().unwrap().contains("OpenIV") || s.starts_with("# ");
            sections(&text).into_iter().filter(may).collect::<Vec<_>>().join("\n")
        } else {
            text
        };
        let in_program = program(&path, &text);
        let named = |t: &str| t.lines().filter(|l| old_name(&l.to_lowercase())).map(|l| l.trim().chars().take(110).collect::<String>()).collect::<Vec<_>>();
        let mut lines = named(&in_program);
        if !seen {
            let mut rest = named(&text);
            for l in lines.drain(..) {
                if let Some(i) = rest.iter().position(|r| r.starts_with(&l)) {
                    rest.remove(i);
                }
            }
            lines = rest;
        }
        out.extend(lines.into_iter().map(|l| format!("{path}: {l}")));
    }
    out
}
