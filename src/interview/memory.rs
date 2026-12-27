//! What the AI tools on this Mac remember of the person, for drafts of cards.
//! Finding only lists the files; one is read once the person picked it.
//! Nothing is ever written, and nothing else in those folders is looked at:
//! not their keys, settings, conversations or databases.

use std::collections::HashSet;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};

use super::cards::Card;
use super::coach::letters;
use super::import::{self, Draft, Page};
use super::secrets;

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
    /// The program it belongs to, with the project if it has one.
    pub source: String,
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

    /// For the person and on a card.
    pub fn label(&self) -> String {
        format!("{} · {}", self.source, self.name)
    }
}

/// The program that a file belongs to, by where it is below the home folder;
/// None for everything else.
fn belongs(home: &Path, path: &Path) -> Option<String> {
    let parts: Vec<&str> = path.strip_prefix(home).ok()?.components().map(|c| c.as_os_str().to_str()).collect::<Option<_>>()?;
    let md = |name: &str| name.to_lowercase().ends_with(".md") && !name.starts_with('.');
    match parts[..] {
        [".claude", "CLAUDE.md"] => Some("Claude Code".into()),
        [".claude", "projects", project, "memory", name] if md(name) => {
            // Its folder's name is the project's path: without the home folder.
            let home: String = home.to_str()?.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
            let project = project.strip_prefix(&home).unwrap_or(project).trim_matches('-');
            Some(if project.is_empty() { "Claude Code".into() } else { format!("Claude Code · {project}") })
        }
        [".codex", "AGENTS.md"] => Some("Codex".into()),
        [".codex", "memories", ref inside @ .., name] if md(name) && inside.len() < DEEP && !inside.iter().any(|p| p.starts_with('.')) => Some("Codex".into()),
        [".gemini", "GEMINI.md"] => Some("Gemini".into()),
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
    let source = belongs(home, &real)?;
    let m = real.symlink_metadata().ok().filter(|m| m.is_file())?;
    let at = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    Some(File { source, name: real.file_name()?.to_str()?.into(), at, size: m.len(), path: real })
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

/// The text of the picked files, and where each part of it comes from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    pub page: Page,
    /// Keys, tokens and passwords that were taken out.
    pub secrets: usize,
    /// What a file is called, and what is left of its text.
    pub parts: Vec<(String, String)>,
    /// Files that couldn't be read.
    pub failed: Vec<String>,
}

pub fn read(files: &[File]) -> Result<Notes> {
    read_in(&home().canonicalize()?, files)
}

pub(crate) fn read_in(home: &Path, files: &[File]) -> Result<Notes> {
    let mut n = Notes::default();
    let mut all = vec![];
    for f in files {
        let text = match read_one(home, f) {
            Ok(t) => import::clean(&t),
            Err(_) => {
                n.failed.push(f.label());
                continue;
            }
        };
        let (text, masked, secrets) = without(&text);
        (n.page.masked, n.secrets) = (n.page.masked + masked, n.secrets + secrets);
        all.push(format!("【{}】\n{text}", f.label()));
        n.parts.push((f.label(), text));
    }
    let all = all.join("\n\n");
    ensure!(!n.parts.is_empty(), "None of these files could be read.");
    ensure!(n.parts.iter().map(|p| letters(&p.1)).sum::<usize>() > 0, "There is hardly any text in them.");
    n.page.cut = all.chars().count() > import::ROOM;
    n.page.text = all.chars().take(import::ROOM).collect();
    Ok(n)
}

/// Neither private details nor keys, and how many of each there were. Keys go
/// first: with a hole in it for something like a phone number, the rest of a
/// key would no longer look like one.
pub fn without(text: &str) -> (String, usize, usize) {
    let (text, secrets) = secrets::take_out(text);
    let (text, masked) = import::mask(&text);
    (text, masked, secrets)
}

/// The files that a draft's words are in; what was pasted is in none.
pub fn origin(d: &Draft, parts: &[(String, String)], pasted: &str) -> String {
    let mut out: Vec<&str> = vec![];
    for q in &d.quotes {
        let q = import::bare(q);
        let from = parts.iter().find(|(_, text)| import::bare(text).contains(&q)).map_or(pasted, |p| &p.0);
        if !out.contains(&from) {
            out.push(from);
        }
    }
    out.join(", ")
}

/// A draft as the person adds it.
pub fn card(d: &Draft, parts: &[(String, String)], pasted: &str) -> Card {
    Card { from: origin(d, parts, pasted), ..d.card.clone() }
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
            read_in(&self.0, &find_in(&self.0)).unwrap()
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
        assert!(!h.read().page.text.contains("不該看到"));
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
        assert!(read_in(&h.0, &files).is_err());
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
        let n = read_in(&h.0, &all).unwrap();
        let mut failed = n.failed.clone();
        failed.sort();
        assert_eq!(failed, ["Codex · bad.md", "Codex · big.md"]);
        assert!(n.page.cut && n.page.text.chars().count() == import::ROOM);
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
        let n = h.read();
        for gone in ["0912", "me@example", "sk-ant", "amy", "db.example"] {
            assert!(!n.page.text.contains(gone), "{gone}: {}", n.page.text);
        }
        assert!(n.page.text.contains("負責 token 用量控管，每月少 40%") && n.page.text.starts_with("【Claude Code · CLAUDE.md】"));
        assert_eq!((n.page.masked, n.secrets), (2, 2));
        assert_eq!(without(&n.page.text), (n.page.text.clone(), 0, 0), "once is enough");
        // A key with something like a phone number in it goes whole.
        let (out, _, secrets) = without("sk-proj-abcdefgh-0912345678-abcdefgh1234");
        assert!(secrets == 1 && !out.contains("abcdefgh"), "{out}");
    }

    #[test]
    fn a_draft_says_which_file_it_is_from() {
        let parts = vec![("Claude Code · a.md".to_string(), "帶 25 人的\n團隊".to_string()), ("Codex · b.md".into(), "誤差降到 0.5%".into())];
        let draft = |quotes: &[&str]| Draft { quotes: quotes.iter().map(|q| q.to_string()).collect(), ..Draft::default() };
        assert_eq!(origin(&draft(&["帶 25 人的團隊"]), &parts, "貼上的回答"), "Claude Code · a.md");
        assert_eq!(origin(&draft(&["誤差降到 0.5%", "帶 25 人的團隊", "誤差降到"]), &parts, "貼上的回答"), "Codex · b.md, Claude Code · a.md");
        assert_eq!(card(&draft(&["別處的話"]), &parts, "貼上的回答").from, "貼上的回答");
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
