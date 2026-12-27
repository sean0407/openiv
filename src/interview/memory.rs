//! What the AI tools on this Mac remember of the person, for drafts of cards.
//! Finding only lists the files; one is read once the person picked it.
//! Nothing is ever written, and nothing else in those folders is looked at:
//! not their keys, settings, conversations or databases.

use std::collections::HashSet;
use std::io::Read as _;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};

use super::cards::Card;
use super::coach::letters;
use super::import::{self, Draft};
use super::secrets::{self, GONE};

/// A bigger one isn't notes.
pub const BYTES: u64 = 200_000;
/// Files listed, and entries looked through, at most.
const MANY: usize = 500;
const ENTRIES: usize = 5_000;
/// Folders inside each other in Codex's memories.
const DEEP: usize = 4;

/// A file that was found, not read.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    /// The program it belongs to.
    tool: &'static str,
    /// Its folder there, which tells of a path on this Mac: only shown here.
    project: String,
    pub name: String,
    /// Seconds since 1970.
    pub at: i64,
    pub size: u64,
    path: PathBuf,
}

impl File {
    pub fn too_big(&self) -> bool {
        self.size > BYTES
    }

    /// Whose it is, for the person.
    pub fn source(&self) -> String {
        if self.project.is_empty() { self.tool.into() } else { format!("{} · {}", self.tool, self.project) }
    }

    pub fn label(&self) -> String {
        format!("{} · {}", self.source(), self.name)
    }
}

/// The program that a file belongs to, by where it is below the home folder;
/// None for everything else.
fn belongs(home: &Path, path: &Path) -> Option<(&'static str, String)> {
    let parts: Vec<&str> = path.strip_prefix(home).ok()?.components().map(|c| c.as_os_str().to_str()).collect::<Option<_>>()?;
    let md = |name: &str| name.to_lowercase().ends_with(".md") && !name.starts_with('.');
    match parts[..] {
        [".claude", "CLAUDE.md"] => Some(("Claude Code", String::new())),
        [".claude", "projects", project, "memory", name] if md(name) => {
            // Its folder's name is the project's path: without the home folder.
            let home: String = home.to_str()?.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
            let project = project.strip_prefix(&home).unwrap_or(project).trim_matches('-');
            Some(("Claude Code", project.into()))
        }
        [".codex", "AGENTS.md"] => Some(("Codex", String::new())),
        [".codex", "memories", ref inside @ .., name] if md(name) && inside.len() < DEEP && !inside.iter().any(|p| p.starts_with('.')) => Some(("Codex", String::new())),
        [".gemini", "GEMINI.md"] => Some(("Gemini", String::new())),
        _ => None,
    }
}

fn home() -> PathBuf {
    // For the window's self-test: never the person's own.
    std::env::var_os("REC_INTERVIEW_HOME").or(std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default()
}

/// What there is on this Mac, the newest first.
pub fn find() -> Vec<File> {
    find_in(&home())
}

pub(crate) fn find_in(home: &Path) -> Vec<File> {
    let Ok(home) = home.canonicalize() else { return vec![] };
    let mut left = ENTRIES;
    let mut inside = |dir: &Path| -> Vec<PathBuf> {
        let all: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok).map(|e| e.path()).take(left).collect();
        left -= all.len();
        all
    };
    let mut paths = [".claude/CLAUDE.md", ".codex/AGENTS.md", ".gemini/GEMINI.md"].map(|p| home.join(p)).to_vec();
    for project in inside(&home.join(".claude/projects")) {
        paths.extend(inside(&project.join("memory")));
    }
    let mut folders = vec![home.join(".codex/memories")];
    for _ in 0..DEEP {
        for path in std::mem::take(&mut folders).iter().flat_map(|f| inside(f)) {
            // Neither .git nor a way out by a link.
            let hidden = path.file_name().is_none_or(|n| n.as_encoded_bytes().starts_with(b"."));
            match path.symlink_metadata() {
                Ok(m) if m.is_dir() && !hidden => folders.push(path),
                Ok(m) if !m.is_dir() => paths.push(path),
                _ => {}
            }
        }
    }
    let mut seen = HashSet::new();
    let mut out: Vec<File> = paths.iter().filter_map(|p| look(&home, p)).filter(|f| seen.insert(f.path.clone())).collect();
    out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.path.cmp(&b.path)));
    out.truncate(MANY);
    out
}

/// `path` as what it really is. A link to anywhere but another memory file
/// doesn't count.
fn look(home: &Path, path: &Path) -> Option<File> {
    let real = path.canonicalize().ok()?;
    let (tool, project) = belongs(home, &real)?;
    let m = real.symlink_metadata().ok().filter(|m| m.is_file())?;
    let at = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    Some(File { tool, project, name: real.file_name()?.to_str()?.into(), at, size: m.len(), path: real })
}

/// It may have changed since it was listed: everything is checked again.
fn read_one(home: &Path, f: &File) -> Result<String> {
    let now = look(home, &f.path).filter(|n| n.path == f.path).context("It is no longer there.")?;
    ensure!(!now.too_big(), "It is too big.");
    let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(&now.path)?;
    ensure!(file.metadata()?.is_file(), "It is no longer there.");
    let mut b = vec![];
    file.take(BYTES + 1).read_to_end(&mut b)?;
    ensure!(b.len() as u64 <= BYTES, "It is too big.");
    import::words(&b)
}

/// The texts of the picked files, as they are.
#[derive(Debug, Default)]
pub struct Read {
    pub texts: Vec<(File, String)>,
    /// Files that couldn't be read or have no text.
    pub failed: Vec<String>,
    /// Files there was no room for.
    pub left: Vec<String>,
}

/// `room`: letters that still fit. The file that goes beyond it is the last
/// one, and it stays whole: what to leave out is the person's to say.
pub fn read(files: &[File], room: usize) -> Result<Read> {
    read_in(&home().canonicalize()?, files, room)
}

pub(crate) fn read_in(home: &Path, files: &[File], room: usize) -> Result<Read> {
    let (mut r, mut used) = (Read::default(), 0);
    for f in files {
        if used >= room {
            r.left.push(f.label());
            continue;
        }
        match read_one(home, f).map(|t| import::clean(&t)) {
            Ok(t) if letters(&t) > 0 => {
                used += t.chars().count();
                r.texts.push((f.clone(), t));
            }
            _ => r.failed.push(f.label()),
        }
    }
    Ok(r)
}

/// One text on its way to Claude: a file's, or what the person pasted. They
/// may change it as they like.
#[derive(Clone, Debug, Default)]
pub struct Piece {
    /// What Claude and a card call it.
    pub label: String,
    /// Whose it is, for the person only.
    pub about: String,
    file: Option<PathBuf>,
    pub text: String,
    /// What the person put back: it stays.
    allowed: Vec<String>,
}

/// Something that was taken out.
#[derive(Clone, Debug)]
struct Hole {
    id: usize,
    was: String,
    sure: bool,
}

/// A place where something was taken out, for the person to look at.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub id: usize,
    /// Which text it is in, and the words around it.
    pub label: String,
    pub around: String,
    /// What was there; None if it is a real key by its form, which stays out.
    pub was: Option<String>,
}

/// All that is to go to Claude. What is read and what is pasted stay apart:
/// reading more files changes nothing that is there.
#[derive(Clone, Debug, Default)]
pub struct Notes {
    pub files: Vec<Piece>,
    pub pasted: Piece,
    holes: Vec<Hole>,
    next: usize,
    pub failed: Vec<String>,
    pub left: Vec<String>,
}

fn mark(id: usize) -> String {
    format!("{} {id}］", GONE.trim_end_matches('］'))
}

impl Notes {
    /// This file was read already.
    pub fn has(&self, f: &File) -> bool {
        self.files.iter().any(|p| p.file.as_ref() == Some(&f.path))
    }

    pub fn add(&mut self, r: Read) {
        (self.failed, self.left) = (r.failed, r.left);
        for (f, text) in r.texts {
            if self.has(&f) {
                continue;
            }
            // Its name may tell something, too.
            let name = without(&format!("{} · {}", f.tool, f.name));
            let label = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name} ({n})") }).find(|l| self.files.iter().all(|p| p.label != *l)).unwrap_or_default();
            let mut p = Piece { label, about: f.project.clone(), file: Some(f.path), text, allowed: vec![] };
            self.hide(&mut p);
            self.files.push(p);
        }
    }

    /// Takes a file's text away; the file may be read again.
    pub fn remove(&mut self, n: usize) {
        self.files.remove(n);
    }

    /// Takes out what is secret or private, and says how much it was. Keys go
    /// first: with a hole in it for something like a phone number, the rest of
    /// a key would no longer look like one.
    fn hide(&mut self, p: &mut Piece) -> usize {
        let mut n = 0;
        for _ in 0..secrets::ROUNDS {
            let c: Vec<char> = p.text.chars().collect();
            let back = |f: &secrets::Found| {
                !f.sure && p.allowed.iter().any(|a| {
                    let a: Vec<char> = a.chars().collect();
                    (f.to.saturating_sub(a.len())..=f.from).any(|i| c[i..].starts_with(&a))
                })
            };
            let found: Vec<secrets::Found> = secrets::find(&p.text).into_iter().filter(|f| !back(f)).collect();
            if found.is_empty() {
                break;
            }
            n += found.len();
            let before = p.text.clone();
            p.text = secrets::replace(&before, &found, |f, was| {
                self.next += 1;
                // The text may have such a mark of its own.
                while before.contains(&mark(self.next)) {
                    self.next += 1;
                }
                self.holes.push(Hole { id: self.next, was, sure: f.sure });
                mark(self.next)
            });
        }
        let (text, masked) = import::mask(&p.text);
        if masked > 0 {
            p.text = text;
        }
        n + masked
    }

    /// Once more, before it goes: they may have pasted or typed something.
    /// How much was taken out just now.
    pub fn clean(&mut self) -> usize {
        let (mut files, mut pasted) = (std::mem::take(&mut self.files), std::mem::take(&mut self.pasted));
        let n = files.iter_mut().chain([&mut pasted]).map(|p| self.hide(p)).sum();
        (self.files, self.pasted) = (files, pasted);
        n
    }

    /// Where something was taken out and still is.
    pub fn places(&self) -> Vec<Place> {
        let mut out = vec![];
        for p in self.files.iter().chain([&self.pasted]) {
            for h in &self.holes {
                let m = mark(h.id);
                let Some(at) = p.text.find(&m) else { continue };
                let (before, after) = (&p.text[..at], &p.text[at + m.len()..]);
                let line = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
                let before: String = line(before.rsplit('\n').next().unwrap_or_default());
                let skip = before.chars().count().saturating_sub(16);
                let before: String = before.chars().skip(skip).collect();
                let after: String = line(after.lines().next().unwrap_or_default()).chars().take(16).collect();
                out.push(Place { id: h.id, label: p.label.clone(), around: format!("{before}{m}{after}"), was: (!h.sure).then(|| h.was.clone()) });
            }
        }
        out
    }

    /// The person says it is no secret.
    pub fn restore(&mut self, id: usize) {
        let Some(h) = self.holes.iter().find(|h| h.id == id && !h.sure).cloned() else { return };
        let m = mark(id);
        if let Some(p) = self.files.iter_mut().chain([&mut self.pasted]).find(|p| p.text.contains(&m)) {
            // Private details in it stay out.
            let (was, _) = import::mask(&h.was);
            p.text = p.text.replacen(&m, &was, 1);
            p.allowed.push(was);
        }
    }

    /// Private details that were taken out.
    pub fn masked(&self) -> usize {
        self.files.iter().chain([&self.pasted]).map(|p| p.text.matches(import::MASK).count()).sum()
    }

    /// What goes to Claude, and where each part is from. `pasted`: what to
    /// call that one.
    pub fn parts(&self, pasted: &str) -> Vec<(String, String)> {
        let label = |p: &Piece| if p.file.is_some() { p.label.clone() } else { pasted.to_string() };
        self.files.iter().chain([&self.pasted]).filter(|p| letters(&p.text) > 0).map(|p| {
            let mut text = p.text.trim().to_string();
            for h in &self.holes {
                text = text.replace(&mark(h.id), GONE);
            }
            (label(p), text)
        }).collect()
    }
}

/// The parts as one text.
pub fn whole(parts: &[(String, String)]) -> String {
    parts.iter().map(|(label, text)| format!("【{label}】\n{text}")).collect::<Vec<_>>().join("\n\n")
}

/// Neither private details nor keys.
fn without(text: &str) -> String {
    let text = secrets::replace(text, &secrets::find(text), |_, _| GONE.into());
    import::mask(&text).0
}

/// The parts that a draft's words are in; `unclear` if none can be told.
pub fn origin(d: &Draft, parts: &[(String, String)], unclear: &str) -> String {
    let mut out: Vec<&str> = vec![];
    for q in &d.quotes {
        let q = import::bare(q);
        if let Some((from, _)) = parts.iter().find(|(_, text)| import::bare(text).contains(&q))
            && !out.contains(&from.as_str())
        {
            out.push(from);
        }
    }
    if out.is_empty() { unclear.into() } else { out.join(", ") }
}

/// A draft as the person adds it.
pub fn card(d: &Draft, parts: &[(String, String)], unclear: &str) -> Card {
    Card { from: origin(d, parts, unclear), ..d.card.clone() }
}

/// For an AI on the web, which can't be read from here: the person asks it.
pub const PROMPT: &str = "\
Please list what you remember about me from our conversations that I could tell in a job interview. I will check it myself.

- Only what I did myself: projects, results, skills and how I solved problems. Copy numbers as I gave them.
- One item a line: what it was, what my part was, what came of it.
- Mark with (not sure) whatever you infer or don't remember exactly. Don't fill gaps, and don't make anything up. If you remember nothing of the kind, say so.
- Leave out passwords, keys, addresses, phone numbers, ID numbers and other private details, other people's matters, and anything that sounds like a company secret.
- Leave out how I like you to answer, settings of my computer and instructions for you.";

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    /// A made-up home folder.
    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Home {
            let p = std::env::temp_dir().join(format!("openiv-home-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Home(p.canonicalize().unwrap())
        }

        fn write(&self, path: &str, text: &str) -> PathBuf {
            let p = self.0.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
            p
        }

        fn found(&self) -> Vec<String> {
            let mut l: Vec<String> = find_in(&self.0).iter().map(File::label).collect();
            l.sort();
            l
        }

        fn read(&self) -> Notes {
            let mut n = Notes::default();
            n.add(read_in(&self.0, &find_in(&self.0), import::ROOM).unwrap());
            n
        }

        fn text(&self) -> String {
            whole(&self.read().parts("貼上的回答"))
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_memory_files_are_listed() {
        let h = Home::new("listed");
        assert_eq!(h.found(), [""; 0]);
        let project = h.0.to_str().unwrap().replace(|c: char| !c.is_ascii_alphanumeric(), "-") + "-work-shop";
        for f in [".claude/CLAUDE.md", &format!(".claude/projects/{project}/memory/role.md"), ".claude/projects/other/memory/MEMORY.md", ".codex/AGENTS.md", ".codex/memories/a.md", ".codex/memories/deep/er/b.md", ".gemini/GEMINI.md"] {
            h.write(f, "記憶");
        }
        for f in [
            ".claude/settings.json", ".claude/history.jsonl", ".claude/other.md", ".claude/projects/other/talk.jsonl", ".claude/projects/other/notes.md", ".claude/projects/other/memory/x.json", ".claude/projects/other/memory/deep/c.md",
            ".codex/auth.json", ".codex/config.toml", ".codex/state.sqlite", ".codex/sessions/s.md", ".codex/memories/.git/d.md", ".codex/memories/.hidden.md", ".codex/memories/raw.jsonl", ".codex/memories/1/2/3/4/5.md",
            ".gemini/oauth_creds.json", ".gemini/settings.json", ".gemini/other.md", "Documents/e.md",
        ] {
            h.write(f, "不該看到");
        }
        assert_eq!(h.found(), ["Claude Code · CLAUDE.md", "Claude Code · other · MEMORY.md", "Claude Code · work-shop · role.md", "Codex · AGENTS.md", "Codex · a.md", "Codex · b.md", "Gemini · GEMINI.md"]);
        let f = &find_in(&h.0)[0];
        assert!(f.size == 6 && super::super::past::now() - f.at < 60);
        assert!(!h.text().contains("不該看到"));
    }

    #[test]
    fn links_to_anywhere_else_are_not_followed() {
        let (h, other) = (Home::new("links"), Home::new("elsewhere"));
        let secret = other.write("secret.md", "外面的內容");
        other.write("memory/inside.md", "外面的內容");
        h.write(".codex/auth.json", "外面的內容");
        h.write(".codex/memories/real.md", "裡面的內容");
        h.write(".claude/projects/p/x", "");
        symlink(&secret, h.0.join(".claude/CLAUDE.md")).unwrap();
        symlink(h.0.join(".codex/auth.json"), h.0.join(".codex/memories/auth.md")).unwrap();
        symlink(&other.0, h.0.join(".codex/memories/folder")).unwrap();
        symlink(other.0.join("memory"), h.0.join(".claude/projects/p/memory")).unwrap();
        symlink(&other.0, h.0.join(".gemini")).unwrap();
        other.write("GEMINI.md", "外面的內容");
        // One memory by two names is one file.
        symlink(h.0.join(".codex/memories/real.md"), h.0.join(".codex/AGENTS.md")).unwrap();
        assert_eq!(h.found(), ["Codex · real.md"]);
        // Swapped for a link after it was listed.
        let files = find_in(&h.0);
        std::fs::remove_file(&files[0].path).unwrap();
        symlink(&secret, &files[0].path).unwrap();
        let r = read_in(&h.0, &files, import::ROOM).unwrap();
        assert!(r.texts.is_empty() && r.failed == ["Codex · real.md"]);
    }

    #[test]
    fn files_are_read_within_limits_and_never_written() {
        let h = Home::new("limits");
        h.write(".codex/memories/big.md", &"大".repeat(BYTES as usize / 3 + 1));
        h.write(".codex/memories/bad.md", "");
        std::fs::write(h.0.join(".codex/memories/bad.md"), [0xa4, 0xa4, 0xe5]).unwrap();
        h.write(".claude/CLAUDE.md", &"我帶過 25 人的團隊。\n".repeat(4000));
        let ok = h.write(".gemini/GEMINI.md", "我把盤點誤差降到 0.5%");
        let before = std::fs::metadata(&ok).unwrap().modified().unwrap();
        let all = find_in(&h.0);
        assert_eq!(all.iter().filter(|f| f.too_big()).map(|f| f.name.as_str()).collect::<Vec<_>>(), ["big.md"]);
        let n = read_in(&h.0, &all, 100_000).unwrap();
        let mut failed = n.failed.clone();
        failed.sort();
        assert_eq!(failed, ["Codex · bad.md", "Codex · big.md"]);
        // Whole, however long; what then has no room is said.
        assert!(n.texts.iter().any(|(_, t)| t.chars().count() > import::ROOM) && n.left.is_empty());
        let big = all.iter().position(|f| f.name == "CLAUDE.md").unwrap();
        let mut order = all.clone();
        order.swap(0, big);
        let n = read_in(&h.0, &order, import::ROOM).unwrap();
        assert_eq!((n.texts.len(), n.left.len()), (1, all.len() - 1));
        assert_eq!((std::fs::metadata(&ok).unwrap().modified().unwrap(), std::fs::read_to_string(&ok).unwrap()), (before, "我把盤點誤差降到 0.5%".into()));
        for i in 0..MANY + 20 {
            h.write(&format!(".codex/memories/n{i}.md"), "一");
        }
        assert_eq!(find_in(&h.0).len(), MANY);
    }

    #[test]
    fn neither_private_details_nor_keys_are_left() {
        let h = Home::new("private");
        let key = format!("sk-ant-api03-{}", "a1B2c3D4".repeat(8));
        h.write(".claude/CLAUDE.md", &format!("手機 0912-345-678，信箱 me@example.com\n金鑰 {key}\n資料庫 postgres://amy:pw0912345678@db.example.com/x\n負責 token 用量控管，每月少 40%"));
        let mut n = h.read();
        let text = h.text();
        for gone in ["0912", "me@example", "sk-ant", "amy", "db.example"] {
            assert!(!text.contains(gone), "{gone}: {text}");
        }
        assert!(text.contains("負責 token 用量控管，每月少 40%") && text.starts_with("【Claude Code · CLAUDE.md】"));
        assert_eq!((n.masked(), n.places().len()), (2, 2));
        assert_eq!(n.clean(), 0, "once is enough");
        // A key with something like a phone number in it goes whole.
        n.pasted.text = "sk-proj-abcdefgh-0912345678-abcdefgh1234".into();
        assert_eq!(n.clean(), 1);
        assert!(!n.pasted.text.contains("abcdefgh"), "{}", n.pasted.text);
    }

    #[test]
    fn a_projects_path_stays_on_this_mac() {
        let h = Home::new("paths");
        for project in ["-Volumes-work-secret-client", "-Users-amy-other-client"] {
            h.write(&format!(".claude/projects/{project}/memory/MEMORY.md"), &format!("在 {} 帶過 25 人", project.len()));
        }
        h.write(".codex/memories/amy 0912-345-678.md", "帶過 3 人");
        assert!(h.found().iter().any(|l| l.contains("secret-client")), "the person can tell them apart");
        let text = h.text();
        assert!(text.contains("【Claude Code · MEMORY.md】") && text.contains("【Claude Code · MEMORY.md (2)】") && !text.contains("client") && !text.contains("0912"), "{text}");
    }

    #[test]
    fn what_is_there_stays_when_more_is_read() {
        let h = Home::new("apart");
        for n in 1..=3 {
            h.write(&format!(".codex/memories/{n}.md"), &format!("第 {n} 個檔案\n這行是機密 {n}"));
        }
        let mut files = find_in(&h.0);
        files.sort_by(|a, b| a.name.cmp(&b.name));
        let mut n = Notes::default();
        n.pasted.text = "網頁版的回答".into();
        n.add(read_in(&h.0, &files[..1], import::ROOM).unwrap());
        n.files[0].text = "第 1 個檔案，改過".into();
        // Twice, the first one among them.
        for _ in 0..2 {
            n.add(read_in(&h.0, &files, import::ROOM).unwrap());
        }
        let text = whole(&n.parts("貼上的回答"));
        assert_eq!(text, "【Codex · 1.md】\n第 1 個檔案，改過\n\n【Codex · 2.md】\n第 2 個檔案\n這行是機密 2\n\n【Codex · 3.md】\n第 3 個檔案\n這行是機密 3\n\n【貼上的回答】\n網頁版的回答");
        n.files[1].text.clear();
        assert!(!whole(&n.parts("")).contains("2.md"), "an emptied one doesn't go");
        n.remove(0);
        assert!(!n.has(&files[0]) && n.has(&files[1]));
    }

    #[test]
    fn what_was_taken_out_can_be_put_back_but_no_real_key() {
        let mut n = Notes::default();
        let key = format!("ghp_{}", "a1B2c3D4".repeat(5));
        // It has a mark of its own.
        n.pasted.text = format!("［已移除 1］\n密碼改成 abcd1234 那種長度\n用 {key}\n密碼：0912345678");
        assert_eq!(n.clean(), 3);
        let places = n.places();
        assert_eq!(places.iter().map(|p| (p.id, p.was.as_deref())).collect::<Vec<_>>(), [(2, Some("abcd1234")), (3, None), (4, Some("0912345678"))]);
        assert_eq!(places[0].around, "密碼改成 ［已移除 2］ 那種長度");
        for id in [2, 3, 4, 99] {
            n.restore(id);
        }
        assert!(n.pasted.text.contains("改成 abcd1234 那種") && !n.pasted.text.contains("ghp_") && !n.pasted.text.contains("0912"), "{}", n.pasted.text);
        assert_eq!(n.clean(), 0, "what they put back stays");
        assert_eq!(n.places().len(), 1);
        assert!(whole(&n.parts("")).contains("用 ［已移除］\n"), "Claude gets no numbers");
        // But only there, and nothing else.
        n.pasted.text += "\n密碼：efgh5678";
        assert_eq!(n.clean(), 1);
        let mut other = Read::default();
        other.texts.push((File { tool: "Codex", project: String::new(), name: "a.md".into(), at: 0, size: 1, path: "/a.md".into() }, "密碼：abcd1234".into()));
        n.add(other);
        assert!(!n.files[0].text.contains("abcd1234"));
    }

    /// Whatever is put back, the same text may go then.
    #[test]
    fn putting_everything_back_comes_to_an_end() {
        for (_, text, _) in secrets::samples::secret() {
            let mut n = Notes::default();
            n.pasted.text = format!("{text}\n密碼：Zz11yy22 和 {text}");
            let rounds = (0..12).take_while(|_| {
                n.places().iter().for_each(|p| n.restore(p.id));
                n.clean() > 0
            }).count();
            assert!(rounds < 6, "{text}: {}", n.pasted.text);
        }
    }

    #[test]
    fn a_draft_says_which_file_it_is_from() {
        let parts = vec![("Claude Code · a.md".to_string(), "帶 25 人的\n團隊".to_string()), ("Codex · b.md".into(), "誤差降到 0.5%".into())];
        let draft = |quotes: &[&str]| Draft { quotes: quotes.iter().map(|q| q.to_string()).collect(), ..Draft::default() };
        assert_eq!(origin(&draft(&["帶 25 人的團隊"]), &parts, "分不出來"), "Claude Code · a.md");
        assert_eq!(origin(&draft(&["誤差降到 0.5%", "帶 25 人的團隊", "誤差降到"]), &parts, "分不出來"), "Codex · b.md, Claude Code · a.md");
        assert_eq!(card(&draft(&["別處的話"]), &parts, "分不出來").from, "分不出來", "never what wasn't pasted");
    }

    #[test]
    fn the_question_for_other_ais_asks_for_nothing_private() {
        for p in [PROMPT, crate::i18n::translate(true, PROMPT)] {
            assert!(!p.contains('—') && p.lines().count() == 7, "{p}");
        }
        let zh = crate::i18n::translate(true, PROMPT);
        for w in ["我本人", "成果", "技能", "不確定", "密碼", "身分證", "公司機密", "不要編造"] {
            assert!(zh.contains(w), "{w}");
        }
    }
}
