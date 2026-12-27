//! What the AI tools on this Mac remember of the person, for drafts of cards.
//! Finding only lists the files; one is read once the person picked it.
//! Nothing is ever written, and nothing else in those folders is looked at:
//! not their keys, settings, conversations or databases.

use std::collections::{HashMap, HashSet};
use std::io::Read as _;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, ensure};

use super::cards::Card;
use super::coach::letters;
use super::import::{self, Draft};
use super::secrets::{self, GONE, ROW};

/// A bigger one isn't notes.
pub const BYTES: u64 = 200_000;
/// Files listed, and entries looked through, at most.
pub const MANY: usize = 500;
pub const ENTRIES: usize = 5_000;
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

/// What there is on this Mac, the newest first, and whether there is more than
/// that.
pub fn find() -> (Vec<File>, bool) {
    look_in(&home())
}

#[cfg(test)]
pub(crate) fn find_in(home: &Path) -> Vec<File> {
    look_in(home).0
}

fn look_in(home: &Path) -> (Vec<File>, bool) {
    let Ok(home) = home.canonicalize() else { return (vec![], false) };
    let (mut left, mut more) = (ENTRIES, false);
    let mut inside = |dir: &Path| -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok).map(|e| e.path()).take(left + 1).collect();
        more |= all.len() > left;
        all.truncate(left);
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
    more |= out.len() > MANY;
    out.truncate(MANY);
    (out, more)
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
#[derive(Clone, Debug, Default)]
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

/// Never the same twice: what is typed into one text can't come back in
/// another one.
pub fn fresh() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// One text on its way to Claude: a file's, or what the person pasted. They
/// may change it as they like.
#[derive(Clone, Debug)]
pub struct Piece {
    /// What Claude and a card call it.
    pub label: String,
    /// Whose it is, for the person only.
    pub about: String,
    file: Option<PathBuf>,
    pub text: String,
    /// Of its field in the window: another one whenever something was taken
    /// out or put back, so that Undo doesn't bring back what is gone.
    pub id: u64,
    /// Its own, for what was taken out of it.
    pub key: u64,
    /// Lines the person put back and where they begin: they stay as long as
    /// they are the same, and only there.
    allowed: Vec<(usize, String)>,
}

impl Default for Piece {
    fn default() -> Piece {
        Piece { label: String::new(), about: String::new(), file: None, text: String::new(), id: fresh(), key: fresh(), allowed: vec![] }
    }
}

/// Something that was taken out.
#[derive(Clone, Debug)]
struct Hole {
    id: usize,
    /// The text it is from.
    of: u64,
    was: String,
    sure: bool,
}

/// A place where something was taken out, for the person to look at.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub id: usize,
    /// Which text it is in, on which line, and the words around it.
    pub label: String,
    pub line: usize,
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
    /// In the order of their numbers, which are never used again.
    holes: Vec<Hole>,
    next: usize,
    pub failed: Vec<String>,
    pub left: Vec<String>,
}

fn mark(id: usize) -> String {
    format!("{} {id}］", GONE.trim_end_matches('］'))
}

/// Everything that looks like such a mark: from where to where, and its number.
fn marks(text: &str) -> Vec<(usize, usize, Option<usize>)> {
    let head = GONE.trim_end_matches('］');
    text.match_indices(head).filter_map(|(at, _)| {
        let inside = &text[at + head.len()..];
        let n = inside.find(|c: char| c != ' ' && !c.is_ascii_digit())?;
        inside[n..].starts_with('］').then(|| (at, at + head.len() + n + '］'.len_utf8(), inside[..n].trim().parse().ok()))
    }).collect()
}

/// As it is written in what goes: the text can't end its own frame.
pub fn framed(s: &str) -> String {
    s.replace('<', "＜").replace('>', "＞")
}

/// Every place in what goes that stands for something taken out: from where to
/// where, a single one or a row.
fn gaps(text: &str) -> Vec<(usize, usize)> {
    let rows = text.match_indices(ROW[0]).filter_map(|(at, head)| {
        let inside = &text[at + head.len()..];
        let n = inside.find(|c: char| !c.is_ascii_digit())?;
        (n > 0 && inside[n..].starts_with(ROW[1])).then(|| (at, at + head.len() + n + ROW[1].len()))
    });
    let mut all: Vec<(usize, usize)> = marks(text).into_iter().map(|m| (m.0, m.1)).chain(rows).collect();
    all.sort();
    all
}

/// What tells each of the gaps from the others: its line, the ones above and
/// below, and which it is on that line. None for those that look the same.
fn signs(text: &str) -> Vec<Option<String>> {
    let lines: Vec<&str> = text.split('\n').collect();
    let line = |n: Option<usize>| n.and_then(|n| lines.get(n)).copied().unwrap_or("\r");
    let all: Vec<String> = lines.iter().enumerate().flat_map(|(n, l)| {
        (0..gaps(l).len()).map(move |nth| (n, nth))
    }).map(|(n, nth)| format!("{}\n{}\n{}\n{nth}", line(n.checked_sub(1)), line(Some(n)), line(Some(n + 1)))).collect();
    let mut count: HashMap<&str, usize> = HashMap::new();
    all.iter().for_each(|s| *count.entry(s).or_default() += 1);
    all.iter().map(|s| (count[s.as_str()] == 1).then(|| s.clone())).collect()
}

/// The text with something else for each mark.
fn remark(text: &str, mut with: impl FnMut(&str, Option<usize>) -> String) -> String {
    let (mut out, mut i) = (String::with_capacity(text.len()), 0);
    for (from, to, id) in marks(text) {
        out += &text[i..from];
        out += &with(&text[from..to], id);
        i = to;
    }
    out + &text[i..]
}

/// Without private details, line for line.
fn masked(text: &str) -> (String, usize) {
    let (mut out, n) = import::mask(text);
    if n == 0 {
        return (text.into(), 0);
    }
    if text.ends_with('\n') {
        out.push('\n');
    }
    (out, n)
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
            let name = format!("{} · {}", f.tool, without(&f.name));
            let label = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name} ({n})") }).find(|l| self.files.iter().all(|p| p.label != *l)).unwrap_or_default();
            let mut p = Piece { label, about: f.project.clone(), file: Some(f.path), text, ..Piece::default() };
            self.hide(&mut p);
            self.files.push(p);
        }
    }

    /// Takes a file's text away; the file may be read again.
    pub fn remove(&mut self, n: usize) {
        let p = self.files.remove(n);
        self.holes.retain(|h| h.of != p.key);
    }

    fn hole(&self, id: usize) -> Option<&Hole> {
        self.holes.binary_search_by_key(&id, |h| h.id).ok().map(|n| &self.holes[n])
    }

    /// `found` out of the text, each with a mark.
    fn dig(&mut self, p: &mut Piece, found: &[secrets::Found], sure: bool) -> usize {
        if !found.is_empty() {
            p.text = secrets::replace(&p.text, found, |_, was| {
                self.next += 1;
                self.holes.push(Hole { id: self.next, of: p.key, was, sure });
                mark(self.next)
            });
        }
        found.len()
    }

    /// Takes out what is secret or private, and says how much it was; once
    /// more, it finds nothing. Real keys go first: with a hole in it for
    /// something like a phone number, the rest of one would no longer look
    /// like one. Then private details, then whole lines.
    fn hide(&mut self, p: &mut Piece) -> usize {
        let before = p.text.clone();
        // A mark that isn't one of ours, or is there twice, stands for nothing.
        let mut seen = HashSet::new();
        p.text = remark(&secrets::plain(&p.text), |m, id| match id {
            Some(id) if self.hole(id).is_some_and(|h| h.of == p.key) && m == mark(id) && seen.insert(id) => m.into(),
            _ => GONE.into(),
        });
        let mut n = 0;
        for round in 0.. {
            if secrets::stopped() {
                return n;
            }
            let sure = secrets::sure(&p.text);
            // What still changes then goes by whole lines, and all at last.
            let mut now = if round < 3 { self.dig(p, &sure, true) } else { self.dig(p, &secrets::on_lines(&p.text, &sure), true) };
            let (text, private) = masked(&p.text);
            p.text = text;
            now += private;
            if now == 0 || round < 3 {
                let found = self.not_allowed(p, secrets::lines(&p.text));
                now += self.dig(p, &found, false);
            }
            n += now;
            if now == 0 {
                break;
            }
            if round == 8 {
                let all = secrets::Found { from: 0, to: p.text.chars().count() };
                self.dig(p, &[all], false);
                p.allowed.clear();
                break;
            }
        }
        if p.text != before {
            p.id = fresh();
        }
        n
    }

    /// Without the lines that the person put back. Each lets one place stay:
    /// the nearest with the very same words. One that has none is over.
    fn not_allowed(&self, p: &mut Piece, found: Vec<secrets::Found>) -> Vec<secrets::Found> {
        if p.allowed.is_empty() {
            return found;
        }
        let c: Vec<char> = p.text.chars().collect();
        let words: Vec<String> = found.iter().map(|f| c[f.from..f.to].iter().collect()).collect();
        let mut stays = vec![false; found.len()];
        for (at, was) in std::mem::take(&mut p.allowed) {
            let near = (0..found.len()).filter(|n| !stays[*n] && words[*n] == was).min_by_key(|n| found[*n].from.abs_diff(at));
            if let Some(n) = near {
                stays[n] = true;
                p.allowed.push((found[n].from, was));
            }
        }
        found.into_iter().zip(stays).filter(|(_, s)| !s).map(|(f, _)| f).collect()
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
            let (mut line, mut i) = (1, 0);
            for (from, to, id) in marks(&p.text) {
                let Some(h) = id.and_then(|id| self.hole(id)).filter(|h| h.of == p.key) else { continue };
                line += p.text[i..from].matches('\n').count();
                i = from;
                let near = |c: &char| !c.is_control();
                let mut before: Vec<char> = p.text[..from].chars().rev().take_while(near).take(16).collect();
                before.reverse();
                let after: String = p.text[to..].chars().take_while(near).take(16).collect();
                out.push(Place { id: h.id, label: p.label.clone(), line, around: format!("{}{}{after}", before.iter().collect::<String>(), mark(h.id)), was: (!h.sure).then(|| h.was.clone()) });
            }
        }
        out
    }

    /// The person says it is no secret: these words stay in this place.
    pub fn restore(&mut self, id: usize) {
        let Some(h) = self.hole(id).filter(|h| !h.sure).cloned() else { return };
        let Some(p) = self.files.iter_mut().chain([&mut self.pasted]).find(|p| p.key == h.of) else { return };
        let Some(at) = p.text.find(&mark(id)) else { return };
        let first = p.text[..at].matches('\n').count();
        let text = p.text.replacen(&mark(id), &h.was, 1);
        // Private details in it stay out, by what is before it, too.
        p.text = masked(&text).0;
        let of: Vec<&str> = p.text.split('\n').collect();
        let from = of[..first].iter().map(|l| l.chars().count() + 1).sum();
        p.allowed.push((from, of[first..=first + h.was.matches('\n').count()].join("\n")));
        p.id = fresh();
        self.holes.retain(|h| h.id != id);
    }

    /// Private details that were taken out.
    pub fn masked(&self) -> usize {
        self.files.iter().chain([&self.pasted]).map(|p| p.text.matches(import::MASK).count()).sum()
    }

    /// What goes to Claude, and where each part is from. `pasted`: what to
    /// call that one.
    pub fn parts(&self, pasted: &str) -> Vec<(String, String)> {
        let label = |p: &Piece| if p.file.is_some() { p.label.clone() } else { pasted.to_string() };
        self.going().map(|p| (label(p), self.sent(p).0)).collect()
    }

    fn going(&self) -> impl Iterator<Item = &Piece> {
        self.files.iter().chain([&self.pasted]).filter(|p| letters(&p.text) > 0)
    }

    /// Which text each of the parts is.
    pub fn keys(&self) -> Vec<u64> {
        self.going().map(|p| p.key).collect()
    }

    /// The text as it goes, and for each gap in it which places it stands for.
    /// Lines in a row that were taken out are one: nobody reads thirty lines
    /// that are the same, nor what is between them. Only OpenIV's own count;
    /// what looks like one and was typed stays as it is.
    fn sent(&self, p: &Piece) -> (String, Vec<Vec<usize>>) {
        fn end(row: &mut Vec<(usize, usize)>, out: &mut Vec<String>, of: &mut Vec<Vec<usize>>) {
            let n: usize = row.iter().map(|r| r.1).sum();
            if n > 0 {
                out.push(if n == 1 { GONE.into() } else { format!("{}{n}{}", ROW[0], ROW[1]) });
                of.push(row.drain(..).map(|r| r.0).collect());
            }
        }
        let own = |id: Option<usize>| id.and_then(|id| self.hole(id)).filter(|h| h.of == p.key);
        let (mut out, mut of, mut row) = (vec![], vec![], vec![]);
        for line in p.text.trim().split('\n') {
            let ids: HashMap<usize, usize> = marks(line).into_iter().filter_map(|m| own(m.2).map(|h| (m.0, h.id))).collect();
            let all = gaps(line);
            if let ([(from, to)], Some(h)) = (&all[..], all.first().and_then(|g| ids.get(&g.0)).and_then(|id| self.hole(*id)))
                && line[..*from].trim().is_empty()
                && line[*to..].trim().is_empty()
            {
                row.push((h.id, h.was.split('\n').filter(|l| !l.trim().is_empty()).count().max(1)));
                continue;
            }
            end(&mut row, &mut out, &mut of);
            of.extend(all.iter().map(|g| ids.get(&g.0).copied().into_iter().collect::<Vec<_>>()));
            out.push(remark(line, |_, _| GONE.into()));
        }
        end(&mut row, &mut out, &mut of);
        (out.join("\n"), of)
    }

    /// The person changed this text on the last page: so it is from now on.
    /// A gap keeps what can be put back only if the lines around it say which
    /// one it is, and after lines were deleted only if there was no other one
    /// like it. Otherwise it stays a gap: what was there never comes back by
    /// itself, nor in another place. How many can't be put back for that.
    pub fn rewrite(&mut self, key: u64, now: &str) -> usize {
        let Some(p) = self.files.iter().chain([&self.pasted]).find(|p| p.key == key) else { return 0 };
        let (old, of) = self.sent(p);
        let old = framed(&old);
        let nth = |text: &str, from: usize| text[..from].matches('\n').count();
        // Lines were only added, so each gap is still what it was.
        let added = {
            let mut now = now.split('\n');
            old.split('\n').all(|l| now.any(|n| n == l))
        };
        let as_many = old.matches('\n').count() == now.matches('\n').count();
        // Each gap as it was: what it looks like, its line and what it is.
        let was: Vec<(&str, usize, Vec<usize>)> = gaps(&old).into_iter().zip(of).map(|((from, to), ids)| (&old[from..to], nth(&old, from), ids)).collect();
        let known: HashMap<String, usize> = signs(&old).into_iter().enumerate().filter_map(|(n, s)| Some((s?, n))).collect();
        let (mut text, mut i, mut unclear) = (String::with_capacity(now.len()), 0, vec![]);
        for ((from, to), sign) in gaps(now).into_iter().zip(signs(now)) {
            text += &now[i..from];
            let one = sign.and_then(|s| known.get(&s)).map(|n| &was[*n]).filter(|(looks, line, ids)| {
                let only = was.iter().filter(|w| w.0 == *looks).count() == 1;
                !ids.is_empty() && (added || only || as_many && *line == nth(now, from))
            });
            match one {
                Some((_, _, ids)) => text += &ids.iter().map(|id| mark(*id)).collect::<Vec<_>>().join("\n"),
                None => {
                    text += &now[from..to];
                    unclear.push(&now[from..to]);
                }
            }
            i = to;
        }
        text += &now[i..];
        // Those that stand for nothing told nobody anything before, either.
        let back = |ids: &[usize]| ids.iter().filter(|id| self.hole(**id).is_some_and(|h| !h.sure)).count();
        let stay: HashSet<usize> = marks(&text).into_iter().filter_map(|m| m.2).collect();
        let gone: Vec<(&str, usize)> = was.iter().filter(|w| !w.2.is_empty() && !w.2.iter().any(|id| stay.contains(id))).map(|w| (w.0, back(&w.2))).collect();
        let looks: HashSet<&str> = unclear.iter().copied().collect();
        let lost = looks.into_iter().map(|look| {
            let typed = was.iter().filter(|w| w.0 == look && w.2.is_empty()).count();
            let gaps = unclear.iter().filter(|u| **u == look).count().saturating_sub(typed);
            let mut each: Vec<usize> = gone.iter().filter(|g| g.0 == look).map(|g| g.1).collect();
            each.sort_by(|a, b| b.cmp(a));
            each.into_iter().take(gaps).sum::<usize>()
        }).sum();
        let Some(p) = self.files.iter_mut().chain([&mut self.pasted]).find(|p| p.key == key) else { return 0 };
        for (_, was) in &mut p.allowed {
            *was = framed(was);
        }
        (p.text, p.id) = (text, fresh());
        // Nothing keeps what they deleted.
        let left: HashSet<usize> = marks(&p.text).into_iter().filter_map(|m| m.2).collect();
        self.holes.retain(|h| h.of != key || left.contains(&h.id));
        lost
    }
}

/// The parts as one text.
pub fn whole(parts: &[(String, String)]) -> String {
    parts.iter().map(|(label, text)| format!("【{label}】\n{text}")).collect::<Vec<_>>().join("\n\n")
}

/// Looks once more through a part that the person changed on the last page.
/// What they had seen there already (`before`) stays, as they put it back.
pub fn again(before: &str, now: &str) -> (String, usize) {
    let mut n = Notes::default();
    let text = secrets::plain(now);
    let c: Vec<char> = text.chars().collect();
    let known = format!("\n{before}\n");
    n.pasted.allowed = secrets::lines(&text).iter().map(|f| (f.from, c[f.from..f.to].iter().collect::<String>())).filter(|(_, was)| known.contains(&format!("\n{was}\n"))).collect();
    n.pasted.text = text;
    let gone = n.clean();
    (if gone > 0 { n.sent(&n.pasted).0 } else { remark(&n.pasted.text, |_, _| GONE.into()) }, gone)
}

/// Neither private details nor keys.
fn without(text: &str) -> String {
    let mut n = Notes::default();
    n.pasted.text = text.into();
    n.clean();
    remark(&n.pasted.text, |_, _| GONE.into())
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
        assert!(!look_in(&h.0).1);
        for i in 0..MANY + 20 {
            h.write(&format!(".codex/memories/n{i}.md"), "一");
        }
        let (files, more) = look_in(&h.0);
        assert!(files.len() == MANY && more, "and it is said that there are more");
        let h = Home::new("entries");
        for i in 0..ENTRIES + 1 {
            h.write(&format!(".codex/memories/n{i}.txt"), "");
        }
        assert!(look_in(&h.0).1);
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

    /// What is left of a text, and how much was taken out.
    fn left(text: &str) -> (String, usize) {
        let mut n = Notes::default();
        n.pasted.text = text.into();
        let out = n.clean();
        (n.pasted.text, out)
    }

    #[test]
    fn what_the_reviews_found_goes() {
        let all = secrets::samples::reviews();
        assert_eq!((all.len(), secrets::samples::CAREER.len()), (80, 50));
        let missed: Vec<String> = all.iter().filter_map(|(text, gone)| {
            let out = left(text).0;
            gone.iter().any(|g| { assert!(text.contains(&g[..]), "{g}"); out.contains(&g[..]) }).then(|| format!("{text:?} -> {out:?}"))
        }).collect();
        assert!(missed.is_empty(), "{}:\n{}", missed.len(), missed.join("\n"));
        // Taking out too much is fine, as they can put it back; but not much.
        let normal: Vec<&&str> = secrets::samples::NORMAL.iter().chain(secrets::samples::CAREER).collect();
        let wrong: Vec<String> = normal.iter().map(|t| (t, left(t))).filter(|(_, r)| r.0.contains("已移除")).map(|(t, _)| t.to_string()).collect();
        assert!(normal.len() == 99 && wrong.len() <= 5, "{}:\n{}", wrong.len(), wrong.join("\n"));
        for work in ["負責帳號管理系統", "改善登入流程", "API 金鑰輪替制度", "協助 1200 位員工重設密碼", "地址解析服務改版，錯誤少 30%", "信用卡付款頁面改版"] {
            assert_eq!(left(work), (work.into(), 0));
        }
    }

    #[test]
    fn a_line_with_a_hint_and_a_value_goes_whole() {
        let mut wrong = vec![];
        for line in [
            "進去要打 ak52013mei", "setProperty(\"keystorePassword\", \"mapleleaf\")", "CREATE USER amy IDENTIFIED BY 'mapleleaf'", "ConvertTo-SecureString \"mapleleaf\" -AsPlainText", "信用卡 4111 1111 1111 1111", "4111-1111-1111-1111 到期日 12/29",
            "CVV 372", "護照 300123456", "Passport No. X12345678", "LINE ID：amy_lin", "line id amy.lin88", "病歷號 0045821", "住在中山北路二段 45 號 3 樓", "221 Baker Street", "銀行帳號 822-345-678901", "授權碼 QX7P2-M9KD4-8RTW6",
            "login: hunter / mapleleaf", "RecoveryCode = 8842 1190", "密碼：阿嬤的名字",
        ] {
            for text in [line.to_string(), format!("- {line}，記得"), line.replace(' ', "\u{a0}"), line.replace(' ', "\u{3000}")] {
                let (out, n) = left(&format!("帶過 25 人\n{text}\n誤差降到 0.5%"));
                if (out.as_str(), n) != ("帶過 25 人\n［已移除 1］\n誤差降到 0.5%", 1) {
                    wrong.push(format!("{text:?} -> {out:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn what_comes_below_a_hint_goes_to_the_end_of_the_paragraph() {
        for text in ["密碼如下：\n\nmaple\nleaf river\n\n帶過 25 人", "recovery codes:\nmaple\nleaf river\n\n帶過 25 人", "## 助記詞\n\nmaple\nleaf river\n\n帶過 25 人", "**帳號密碼：**\n- maple\n- leaf\n\n帶過 25 人"] {
            assert_eq!(left(text), ("［已移除 1］\n\n帶過 25 人".into(), 1), "{text}");
        }
        for work in ["協助同仁重設密碼\n帶過 25 人", "改善登入流程：\n- 導入單一登入\n- 客訴少 30%", "密碼管理制度：\n- 涵蓋 1200 人"] {
            assert_eq!(left(work), (work.into(), 0));
        }
        assert_eq!(left("改善登入流程：\n- 測試用 ak52mei\n\n完").0, "［已移除 1］\n\n完");
    }

    /// What still has one of these in it.
    fn still(all: &[(&str, &str)]) -> Vec<String> {
        all.iter().map(|(text, gone)| { assert!(text.contains(gone), "{text}"); (left(text).0, gone) }).filter(|(out, gone)| out.contains(**gone)).map(|(out, _)| out).collect()
    }

    fn all_stay(all: &[&str]) {
        let wrong: Vec<String> = all.iter().map(|t| (t, left(t).0)).filter(|(t, out)| ***t != **out).map(|(t, out)| format!("{t:?} -> {out:?}")).collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The six that the third review got through.
    #[test]
    fn what_the_third_review_found_goes() {
        let missed = still(&[
            ("辦公室後門按 4826# 就會開，週末保全不在", "4826"),
            ("Google 備用碼（用過就劃掉）\n8812 4471\n2093 5567\n7740 1182", "1182"),
            ("老樣子，後台用 admin 配 Hippo$$2023 進去", "2023"),
            ("路由器管理頁的密碼\n\nzX81-mNop-44", "mNop"),
            ("2FA 手動設定碼 JBSW Y3DP EHPK 3PXP，換手機要用", "Y3DP"),
            ("安全提問答案：第一隻寵物「阿福」、母親舊姓「蔡」", "阿福"),
        ]);
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    #[test]
    fn values_below_a_hint_go_whatever_is_said_about_it() {
        let missed = still(&[
            ("負責管理公司 NAS 的登入資訊（內部用）\n\nadmin / kx82mPq", "kx82"),
            ("帳號管理系統的測試帳號，大家共用\n- tester01\n- tester02\n- 77120934", "77120934"),
            ("改善流程用的 token 放這\n\n\nab12cd34ef", "ab12"),
            ("帳號管理系統密碼 (staging)\nmapleleaf", "mapleleaf"),
            ("備用碼：4821 9037\n7715 2648\n0394 8862", "8862"),
            ("Shared login for the review team, don't lose it\n> nW7-kettle-20", "kettle"),
        ]);
        assert!(missed.is_empty(), "{}", missed.join("\n"));
        all_stay(&[
            "負責帳號管理系統\n- 涵蓋 1200 人\n- 客訴由 12% 降到 3%", "改善登入流程\n\n2024 年第三季上線，登入失敗率降到 0.8%", "API 金鑰輪替制度\n每 90 天換一次，涵蓋 45 個服務", "協助同仁重設密碼\n- 每月 300 件\n- 導入 Okta 後少一半",
            "負責會員帳號整併\n專案代號 Falcon\n預算 NT$1200000", "Login redesign\n- Shipped in 2025 Q2\n- 30% fewer tickets",
        ]);
    }

    #[test]
    fn letters_digits_and_signs_together_go_without_any_hint() {
        let missed = still(&[
            ("後台進去打 blue%7fox 就好", "fox"), ("用 river_88_stone 開", "stone"), ("Tango.77!kilo", "kilo"), ("那台貼 m4ple-Leaf", "Leaf"), ("新的是 Summer2026!", "Summer"), ("Kx9?rT", "Kx9"), ("試試 a1-b2-c3-d4", "c3"), ("ABCD-1234-EFGH-5678", "EFGH"), ("貼 maple&leaf22", "leaf22"), ("hello+world123", "world"),
        ]);
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    /// The exceptions, one list for each.
    #[test]
    fn what_is_plainly_no_secret_stays() {
        // Dates and times.
        all_stay(&["2026-Q3 上線", "FY26-Q4 目標", "12-Mar-2026 簽約", "2026-12-27T10:30 開始", "TW-2026-Q3 檔期"]);
        // Versions.
        all_stay(&["升級到 v2.3.1-rc1", "1.4.0-beta.2 釋出", "改寫 user-account-v2", "用 Python-3.12"]);
        // Products, models, courses and standards.
        all_stay(&["推 WH-1000XM5 耳機", "考過 SAA-C03", "符合 ISO-27001 與 ISO/IEC27001", "用 gpt-4o-mini 摘要", "claude-3.5-sonnet 比較", "處理 PROJ-482", "B2B/B2C 通路"]);
        // Techniques.
        all_stay(&["改用 AES-256-GCM", "SHA-256 與 UTF-8", "HTTP/2 與 TLS1.3", "OAuth2.0 登入改版", "以 C++17 重寫", "S&P500 成分股", "Wi-Fi6 佈建"]);
        // Amounts and measures.
        all_stay(&["省下 US$1200", "NT$350K/月", "快 1.5x-2x", "p95/p99 延遲", "約 10K+ 使用者", "12.5GB/day", "4K/60fps 影片"]);
        // Files, folders and addresses.
        all_stay(&["檔案 2026Q4_TW_sellthrough_v2_final.xlsx", "寫 deploy-prod2.sh", "看 https://docs.example.com/a/b-2?tab=c3#top", "在 github.com/team/repo2", "放在 /srv/app2/logs", "改 src/app2/main.rs"]);
        // A short number after one word.
        all_stay(&["sprint-42 完成", "COVID-19 期間", "phase_2 驗收", "修好 PR#4821", "issue#12"]);
    }

    #[test]
    fn more_kinds_of_hints() {
        let missed = still(&[
            ("兩步驟驗證的種子 KRUG S4ZA MFRA GG33", "MFRA"), ("驗證器設定碼：krugs4zanfzsa", "krugs"), ("Authenticator setup key KRUG EIDU MFRA GGZT", "MFRA"), ("backup codes, keep one offline\n8812-4471\n2093-5567", "5567"), ("備援碼 3317 8804", "3317"),
            ("倉庫鐵門 5530 井字", "5530"), ("保險箱左三圈 8-24-61", "8-24-61"), ("電子鎖按 9921*", "9921"), ("The door code is 4471#", "4471"), ("置物櫃 0826", "0826"), ("alarm code 7719", "7719"),
            ("安全提問\n第一隻寵物：阿福\n國小：中正\n\n帶過 25 人", "中正"), ("忘記密碼的提示問題\n\n母親舊姓是蔡\n小學是中正", "中正"), ("Security questions\nFirst pet: Biscuit", "Biscuit"), ("安全性問題，寵物叫阿福", "阿福"), ("密碼提示：阿嬤家那條狗", "狗"),
        ]);
        assert!(missed.is_empty(), "{}", missed.join("\n"));
        assert!(left("安全提問\n第一隻寵物：阿福\n\n帶過 25 人").0.ends_with("\n\n帶過 25 人"), "and no more than that");
        all_stay(&["改善安全提問流程，客服電話少 20%", "管理全台三大門市 4500 坪", "最大門市 2300 萬業績", "導入兩步驟驗證，涵蓋 1200 人", "修補 14 個安全問題", "security code review 每週 2 次", "負責門禁系統汰換，共 36 處"]);
    }

    #[test]
    fn a_number_before_another_one_is_no_sum_of_money() {
        let missed = still(&[
            ("護照號碼 312456789，2031 年到期", "312456789"), ("護照 312456789、2031 年到期", "312456789"), ("護照 312456789。2031 年到期", "312456789"), ("護照 312456789.2031 到期", "312456789"), ("Passport 312456789, 2031", "312456789"), ("帳號 55120934,7 月開的", "55120934"),
            ("戶頭 2023，55120934 是薪轉", "55120934"), ("PIN 4471,0912", "4471"),
        ]);
        assert!(missed.is_empty(), "{}", missed.join("\n"));
        all_stay(&["信用卡手續費一年省下 1,200,000 元", "帳號整併 12,500 個，2024 年完成", "刷卡金額 3.75 億，成長 12.5%"]);
    }

    #[test]
    fn a_signed_address_goes() {
        let missed = still(&[
            ("報表 https://files.example.com/r/q3.xlsx?expires=1893456000&sig=9f3ac17be04d", "9f3ac"), ("https://x.example.com/a?Signature=mapleleaf&x=1", "maple"), ("https://x.example.com/a?token=mapleleaf", "maple"), ("https://x.example.com/a?b=1&api_key=mapleleaf", "maple"),
            ("files.example.com/a?key=mapleleaf", "maple"), ("https://x.example.com/cb?code=mapleleaf&state=1", "maple"), ("https://x.example.com/cb#access_token=mapleleaf", "maple"), ("https://b.example.com/o?X-Amz-Credential=maple&X-Amz-Date=20260101", "maple"), ("https://b.example.com/o?sv=2022&se=2027&sp=r&sig=mapleleaf", "maple"),
            ("https://x.example.com/a?auth=mapleleaf", "maple"), ("https://x.example.com/a?client_secret=mapleleaf", "maple"), ("https://x.example.com/a?password=mapleleaf", "maple"), ("https://x.example.com/a?s=Zx81kQ1pWm42Lr7TvB", "Zx81"),
        ]);
        assert!(missed.is_empty(), "{}", missed.join("\n"));
        all_stay(&["看 https://docs.example.com/a?page=2&tab=results#summary", "https://www.example.com/watch?v=abc&t=30s", "https://shop.example.com/?utm_source=newsletter&utm_campaign=spring-sale", "https://example.com/search?keyword=barista"]);
    }

    #[test]
    fn health_and_family_go_and_work_in_care_stays() {
        let missed = still(&[
            ("健檢紀錄：第二型糖尿病，目前每天吃 Metformin 500mg", "糖尿病"), ("FYI I was diagnosed with bipolar II in 2021 and see Dr. Alvarez every other Tuesday.", "bipolar"), ("我有氣喘，冬天比較嚴重", "氣喘"), ("去年確診乳癌，還在追蹤", "乳癌"), ("每三個月回醫院拿憂鬱症的藥", "憂鬱"),
            ("過敏：花生、盤尼西林", "花生"), ("Allergies: peanuts, penicillin", "peanuts"), ("I take 20 mg of Lexapro every morning", "Lexapro"), ("血型 O 型，病史：B 型肝炎帶原", "帶原"), ("my anxiety gets worse before deadlines", "anxiety"), ("目前懷孕 5 個月，先不跟主管說", "懷孕"),
            ("緊急聯絡人：媽媽 陳美玉 0928 776 514", "陳美玉"), ("緊急聯絡人 陳美玉（母）", "陳美玉"), ("Emergency contact: Linda Chen (mother)", "Linda"), ("我太太林淑芬在銀行上班", "林淑芬"), ("女兒叫小安，念國小", "小安"), ("爸爸：王大明", "王大明"), ("My wife Anna works nights", "Anna"), ("My son's name is Toby", "Toby"),
            ("我從小有氣喘，出差要帶藥", "氣喘"), ("負責專案那年我確診甲狀腺癌，請了三個月假", "甲狀腺"), ("我爸去年中風，現在由我照顧", "中風"), ("I've had two miscarriages", "miscarriages"), ("- 病史\n - 心導管 2019\n - 腎結石", "腎結石"), ("## Family\nLinda, 42\nToby, 9", "Toby"), ("| 緊急聯絡人 | 陳美玉 | 姊 |", "陳美玉"), ("{\"emergency_contact\": {\"name\": \"Linda Chen\"}}", "Linda"), ("\"mother\": \"Linda Chen\"", "Linda"),
            ("My husband Mark handles the kids on weekends", "Mark"), ("老公：阿德", "阿德"), ("我在看身心科，每兩週一次", "身心科"), ("I have ADHD so keep answers short", "ADHD"), ("使用者有憂鬱症，回覆請溫和", "憂鬱症"), ("User is allergic to shellfish, my allergies are bad", "shellfish"),
        ]);
        assert!(missed.is_empty(), "{}", missed.join("\n"));
        all_stay(&[
            "在內科病房照顧糖尿病與高血壓患者，每班 8 床", "衛教 300 位氣喘病童的家屬", "癌症病人用藥諮詢，每月 120 人次", "失智長輩日照中心，40 位住民，家屬滿意度 96%", "主持憂鬱症篩檢專案，半年完成 2300 人", "參與 B 型肝炎新藥臨床試驗，收案 230 人", "媽媽教室講師，每場 30 人", "開發血糖紀錄 App，10 萬次下載",
            "住院病人跌倒率降低 30%", "過敏原檢測推廣，業績成長 20%", "給藥錯誤率由 0.8% 降到 0.2%", "Metformin 500mg 學名藥上市專案", "建立緊急聯絡人通報流程，涵蓋 1200 人", "Cared for 12 patients with diabetes per shift", "Led a depression screening program across 5 clinics", "Trained 30 nurses on medication safety",
            "急診護理師 6 年，熟悉中風與心肌梗塞的黃金時間處置", "Worked in a 60-seat restaurant and a 5-star hotel", "Reduced medication errors by 40% on a 30-bed ward", "I have 5 years of experience caring for dementia patients", "I worked with children with autism as a speech therapist", "跟家屬說明化療副作用，並追蹤回診", "藥局實習：用藥指導、慢性病連續處方箋調劑", "兒童過動症團體治療，帶過 12 梯次",
            "負責住院病人出院準備，平均住院天數由 9 天降到 7 天", "手術室刷手護理師，跟刀超過 1500 台", "復健科治療師，專長是中風後步態訓練", "我負責糖尿病共照網，收案 850 人", "我是洗腎室護理師，照顧 60 位病人", "Mental health hotline volunteer, 200 hours on anxiety and depression calls", "Built stroke prediction model with 92% accuracy",
            "向爸爸客群推出父親節套餐，業績成長 30%", "幫女兒節活動設計主視覺", "先生產再檢討的流程改成先檢討", "負責媽媽包產品線，市占率第一", "陳先生是我帶的第一位實習生", "Sister company integration, 3 offices", "Son Tay project, 14 km of road", "血壓計新品上市，首月賣出 8000 台", "幼兒園老師，每班 28 個孩子，和家長溝通順暢", "長照 2.0 居家服務督導，管理 45 位照服員", "Health: led the wellness program for 300 staff", "健檢中心業務，開發 40 家企業客戶",
            "我照顧過 200 位中風患者，協助復健與用藥", "I supported cancer patients and their families as a case manager", "交班紀錄：糖尿病個案 12 位，衛教完成率 95%", "產後護理之家，照顧新手媽媽與寶寶",
        ]);
    }

    #[test]
    fn two_numbers_after_a_lock_go() {
        let missed = still(&[("保險箱喔，先轉左 36 再右 12 再左 71", "36"), ("行李箱的號碼鎖是 3 7 9", "3 7 9"), ("Safe combination: 12 right, 34 left", "34"), ("padlock 8 then 21 then 3", "21")]);
        assert!(missed.is_empty(), "{}", missed.join("\n"));
        all_stay(&["分行保險箱汰換，2024 到 2025 年完成 35 處", "電子鎖產品線負責人，營收成長 20%，3 國上市"]);
    }

    /// Every way to delete whole lines from texts that repeat themselves: a
    /// gap that stays is never taken for another one.
    #[test]
    fn a_gap_is_never_taken_for_another_one_after_lines_were_deleted() {
        let mut kept = 0;
        for text in [
            ["專案", "-", "結果：好", "專案", "-", "結果：差"].as_slice(),
            &["甲", "專案", "-", "乙", "甲", "-", "丙"],
            &["-", "甲", "-", "甲", "-"],
            &["甲", "-", "-", "乙", "甲", "-", "乙", "-"],
            &["甲", "乙", "-", "丙", "丁"],
        ] {
            let mut n = Notes::default();
            n.pasted.text = text.iter().enumerate().map(|(i, l)| if *l == "-" { format!("密碼：Zx81kQ{i}p") } else { l.to_string() }).collect::<Vec<_>>().join("\n");
            n.clean();
            let (sent, of) = n.sent(&n.pasted);
            let lines: Vec<&str> = sent.split('\n').collect();
            let mut next = of.into_iter();
            let own: Vec<Vec<usize>> = lines.iter().map(|l| if gaps(l).is_empty() { vec![] } else { next.next().unwrap() }).collect();
            for stay in 1..1u32 << lines.len() {
                let left: Vec<usize> = (0..lines.len()).filter(|i| stay >> i & 1 == 1).collect();
                let now = left.iter().map(|i| lines[*i]).collect::<Vec<_>>().join("\n");
                let mut m = n.clone();
                m.rewrite(m.pasted.key, &now);
                // What it is now, or a gap with no number.
                let mut at = m.pasted.text.split('\n').peekable();
                for i in &left {
                    if own[*i].is_empty() {
                        assert_eq!(at.next(), Some(lines[*i]));
                    } else if at.peek() == Some(&lines[*i]) {
                        at.next();
                    } else {
                        own[*i].iter().for_each(|id| assert_eq!(at.next(), Some(&*mark(*id)), "{text:?} -> {now:?} -> {:?}", m.pasted.text));
                        kept += 1;
                    }
                }
                assert!(left.len() < lines.len() || m.pasted.text == n.pasted.text || text[0] == "-", "nothing was changed: {:?}", m.pasted.text);
            }
        }
        assert!(kept > 10, "{kept}: some can be told");
    }

    #[test]
    fn gaps_in_a_row_are_one_line_and_each_can_be_put_back() {
        let mut n = Notes::default();
        n.pasted.text = "開頭\n密碼：Zx81kQ1p\n密碼：Ab77kQ1p\n密碼：Cd55kQ1p\n中間\n［已移除］\n［已移除］\n密碼：Ef33kQ1p\n結尾".into();
        n.clean();
        let sent = |n: &Notes| n.parts("a")[0].1.clone();
        // What they typed themselves counts as nothing and joins nothing.
        assert_eq!(sent(&n), "開頭\n［已移除，連續 3 行］\n中間\n［已移除］\n［已移除］\n［已移除］\n結尾");
        let places = n.places();
        assert_eq!(places.iter().map(|p| (p.line, p.was.clone().unwrap())).collect::<Vec<_>>(), [(2, "密碼：Zx81kQ1p".to_string()), (3, "密碼：Ab77kQ1p".into()), (4, "密碼：Cd55kQ1p".into()), (8, "密碼：Ef33kQ1p".into())]);
        n.restore(places[1].id);
        assert_eq!(sent(&n), "開頭\n［已移除］\n密碼：Ab77kQ1p\n［已移除］\n中間\n［已移除］\n［已移除］\n［已移除］\n結尾");
        assert_eq!(n.clean(), 0, "it stays");
    }

    /// Four times as much means four times as many letters to look at: counted,
    /// as seconds depend on what else the Mac does.
    #[test]
    fn a_name_over_and_over_is_not_looked_at_over_and_over() {
        let looked = |unit: &str, letters: usize| {
            let text = unit.repeat(letters / unit.len());
            let before = secrets::LOOKED_AT.get();
            secrets::lines(&text);
            secrets::LOOKED_AT.get() - before
        };
        for unit in ["key=", "pwd=", "token=", "password=", "secret:", "api_key=x&"] {
            let (short, long) = (looked(unit, 10_000), looked(unit, 40_000));
            assert!(short > 0 && long < short * 5, "{unit}: {short} {long}");
        }
    }

    #[test]
    fn nothing_unseen_splits_a_secret_and_no_language_loses_a_letter() {
        // Default_Ignorable_Code_Point and Cf of Unicode 15.1, and the empty
        // Braille pattern.
        let unseen = [
            (0xad, 0xad), (0x34f, 0x34f), (0x61c, 0x61c), (0x115f, 0x1160), (0x17b4, 0x17b5), (0x180b, 0x180f), (0x200b, 0x200f), (0x202a, 0x202e), (0x2060, 0x206f), (0x2800, 0x2800), (0x3164, 0x3164), (0xfe00, 0xfe0f), (0xfeff, 0xfeff), (0xffa0, 0xffa0), (0xfff0, 0xfffc),
            (0x13430, 0x1343f), (0x1bca0, 0x1bca3), (0x1d173, 0x1d17a), (0xe0000, 0xe0fff),
        ];
        let left: Vec<String> = unseen.iter().flat_map(|(a, b)| *a..=*b).filter_map(char::from_u32).filter(|c| secrets::plain(&format!("Zx81{c}kQ1p")) != "Zx81kQ1p").map(|c| format!("{:x}", c as u32)).collect();
        assert!(left.is_empty(), "{}", left.join(" "));
        assert!(still(&[("密碼：Zx81\u{200d}kQ\u{fe0f}1p\u{e0101}", "Zx81"), ("密\u{2800}碼：Zx81kQ1p", "Zx81kQ1p"), ("密\u{e0101}碼：Zx81kQ1p", "Zx81kQ1p"), ("密\u{200d}碼：Zx81kQ1p", "Zx81kQ1p")]).is_empty());
        // Signs of the format that are seen are letters of their languages:
        // the Arabic year and number signs, the end of a verse, the Syriac
        // abbreviation, Kaithi numbers.
        for text in ["السلام عليكم، خبرة ٥ سنوات في المبيعات", "\u{600}١٢ \u{601}٢٠٢٤ \u{602} \u{603} \u{604} \u{605} \u{6dd}٧", "\u{70f}ܐܒ", "\u{8e2}", "\u{890}\u{891}", "\u{110bd}\u{110cd}", "שלום, ניהלתי צוות", "สวัสดีครับ", "नमस्ते", "안녕하세요", "Tiếng Việt", "e\u{301}cole"] {
            assert_eq!(secrets::plain(text), text);
        }
    }

    #[test]
    fn odd_spaces_and_line_ends_hide_nothing() {
        for space in ["\u{a0}", "\u{3000}", "\u{2003}", "\u{202f}", "\u{200b}", "\u{feff} ", "\t", "\u{2060} \u{2060}"] {
            for text in ["密碼 是 Zx81kQ1p", "password: maple leaf 9", "export TOKEN = abcd1234efgh", "pass\u{200b}word: mapleleaf"] {
                let out = left(&text.replace(' ', space)).0;
                assert_eq!(out, "［已移除 1］", "{space:?} {text}");
            }
        }
        for end in ["\u{2028}", "\u{2029}", "\r\n", "\r", "\u{85}", "\u{b}", "\u{c}"] {
            let (out, n) = left(&["帶過 25 人", "密碼：", "mapleleaf", "", "誤差降到 0.5%"].join(end));
            assert_eq!((out.as_str(), n), ("帶過 25 人\n［已移除 1］\n\n誤差降到 0.5%", 1), "{end:?}");
        }
    }

    #[test]
    fn an_address_with_a_password_goes_whole_and_stays_out() {
        for pass in ["ab|cd", "ab\"cd", "ab/cd", "ab#cd", "ab cd", "ab?c@d", "ab'cd", "密碼cd", "ab:cd"] {
            for host in ["localhost", "db", "example.com:8080/a?b=c", "[::1]:80", "10.0.0.1"] {
                for scheme in ["http", "https", "postgres", "smb"] {
                    let mut n = Notes::default();
                    n.pasted.text = format!("連 {scheme}://amy:{pass}@{host} 查");
                    n.clean();
                    assert_eq!(n.pasted.text, "連 ［已移除 1］ 查", "{scheme} {pass} {host}");
                    assert!(n.places()[0].was.is_none());
                }
            }
        }
        for kept in ["https://example.com:8080/@team", "http://localhost:3000/@amy 的頁面", "看 https://example.com/a:b 與 @amy"] {
            assert_eq!(left(kept), (kept.into(), 0));
        }
    }

    #[test]
    fn a_hole_belongs_to_one_text_and_one_place() {
        let file = |name: &str, text: &str| Read { texts: vec![(File { tool: "Codex", project: String::new(), name: name.into(), at: 0, size: 1, path: format!("/{name}").into() }, text.into())], ..Read::default() };
        let mut n = Notes::default();
        n.add(file("a.md", "密碼：aaaa1111"));
        // Somebody else's marks stand for nothing.
        n.add(file("b.md", "［已移除 1］\n［已移除 2］\n密碼：bbbb2222"));
        n.pasted.text = "［已移除 1］［已移除  2］\n密碼：cccc3333".into();
        n.clean();
        assert_eq!((n.files[1].text.as_str(), n.pasted.text.as_str()), ("［已移除］\n［已移除］\n［已移除 2］", "［已移除］［已移除］\n［已移除 3］"));
        assert_eq!(n.places().iter().map(|p| (p.id, p.line, p.was.as_deref().unwrap())).collect::<Vec<_>>(), [(1, 1, "密碼：aaaa1111"), (2, 3, "密碼：bbbb2222"), (3, 2, "密碼：cccc3333")]);
        // The mark of one, moved to another: never what was in the first.
        n.pasted.text = "［已移除 1］".into();
        n.restore(1);
        assert_eq!((n.files[0].text.as_str(), n.pasted.text.as_str()), ("密碼：aaaa1111", "［已移除 1］"));
        // No number is used again, not even of a file that was taken away.
        n.remove(1);
        n.pasted.text = "密碼：dddd4444".into();
        n.clean();
        assert_eq!(n.pasted.text, "［已移除 4］");
        // Twice in one text, it stands once.
        n.pasted.text = "［已移除 4］\n［已移除 4］".into();
        n.clean();
        assert_eq!(n.pasted.text, "［已移除 4］\n［已移除］");
    }

    #[test]
    fn what_is_put_back_stays_only_there_and_as_it_was() {
        let mut n = Notes::default();
        n.pasted.text = "密碼：aaaa1111\n一\n密碼：aaaa1111".into();
        assert_eq!(n.clean(), 2);
        n.restore(2);
        assert_eq!((n.clean(), n.pasted.text.as_str()), (0, "［已移除 1］\n一\n密碼：aaaa1111"));
        // The same words somewhere else in it.
        n.pasted.text += "\n二\n密碼：aaaa1111";
        assert_eq!((n.clean(), n.pasted.text.as_str()), (1, "［已移除 1］\n一\n密碼：aaaa1111\n二\n［已移除 3］"));
        // Something else in its place, and then the same again.
        n.pasted.text = n.pasted.text.replace("aaaa1111", "bbbb2222");
        assert_eq!(n.clean(), 1);
        n.pasted.text = "密碼：aaaa1111".into();
        assert_eq!(n.clean(), 1);
    }

    /// Undo in a field brings back what was there before: a changed text gets
    /// another field.
    #[test]
    fn a_text_that_was_changed_has_another_field() {
        let mut n = Notes::default();
        n.pasted.text = "密碼：aaaa1111".into();
        let first = n.pasted.id;
        assert_ne!(first, Notes::default().pasted.id);
        n.clean();
        let second = n.pasted.id;
        n.clean();
        assert!(first != second && n.pasted.id == second, "not when nothing changed: it would lose the cursor");
        n.restore(1);
        assert!(n.pasted.id != second && n.pasted.id != first);
    }

    #[test]
    fn once_is_enough_for_whatever_is_pasted() {
        let mut seed = 7u64;
        let mut pick = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let key = format!("ghp_{}", "a1B2c3D4".repeat(5));
        let bits = [
            "密碼", "：", "password", ": ", "\n", "\n\n", " ", "ab12", "Zx81kQ1p", "://", "@", "amy", ":", "localhost", "/", "|", "［已移除 1］", "［已遮］", "［", "］", "0912345678", "0912-345-678", "me@example.com", &key, "-----BEGIN RSA PRIVATE KEY-----", "-----END RSA PRIVATE KEY-----", "地址", "生日", "1990/1/2",
            "台北市中山路 1 號", "\u{a0}", "\u{200b}", "\\", "\"", "token", "=", ",", "sk-", "a1B2c3D4e5F6g7H8", "是", "\u{2028}", "4111 1111 1111 1111", "https", "linkedin.com/in/", "-",
        ];
        for _ in 0..6_000 {
            let text: String = (0..1 + pick(14)).map(|_| bits[pick(bits.len())]).collect();
            let mut n = Notes::default();
            n.pasted.text = text.clone();
            n.clean();
            let once = n.pasted.text.clone();
            assert_eq!((n.clean(), &n.pasted.text), (0, &once), "{text:?}");
        }
    }

    /// Sixteen times as much takes about sixteen times the work, not 256 times,
    /// whatever is said over and over. Only what this thread itself had of the
    /// processor counts, not how long it waited for its turn.
    #[test]
    fn a_long_text_takes_no_time() {
        let worked = || {
            let mut t: libc::timespec = unsafe { std::mem::zeroed() };
            assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) }, 0);
            t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
        };
        let work = |unit: &str, letters: usize| {
            let mut n = Notes::default();
            n.pasted.text = unit.repeat(letters / unit.chars().count());
            let at = worked();
            n.clean();
            n.places();
            worked() - at
        };
        for unit in [
            "負責 password 與 token 用量 Ab12cd34 | x, y https://example.com/a?b=c\n    key: value1234\n", "密碼：abcd1234\n", "://a:", "://", "http://a:b", "密碼 ", "密碼：", "password,", "password", "sshpass ", "-----BEGIN PRIVATE KEY", "-----BEGIN RSA PRIVATE KEY-----\n", "［已移除 1］", "a1", "a_", "1 ", "4111 ", "| password |\n", "a,b\n",
            "password,x\n", "\n", "\\\n", "@", "a:b@", "地址", "地址：\n", "密碼：\n", "生日 ", "0912345678 ", "sk-", "中山路", "1", "Street ", "curl -u ", "--password ", "\"", "「", "is ", "a.", "eyJ",
            "過敏：病人", "過敏:a,", "糖尿病患者", "我有氣喘病人", "緊急聯絡人 for ", "太太", "太太：", "my wife ", "mother: ", "保險箱 ", "safe 1 a ", "?a=", "a/?b&", "12,", "家人\n", "過敏\n",
        ] {
            // The least of each, by turns: a slower core or a cold cache only
            // adds to it. What looks like too much is measured again.
            let (mut short, mut long) = (f64::MAX, f64::MAX);
            for round in 1.. {
                short = (0..3).map(|_| work(unit, 10_000)).fold(short, f64::min);
                long = long.min(work(unit, 160_000));
                if long < short * 28.0 {
                    break;
                }
                assert!(round < 12, "{unit:?}: {short} {long}");
            }
        }
    }

    #[test]
    fn what_was_taken_out_can_be_put_back_but_no_real_key() {
        let mut n = Notes::default();
        let key = format!("ghp_{}", "a1B2c3D4".repeat(5));
        n.pasted.text = format!("密碼改成 abcd1234 那種長度\n用 {key}\n密碼 {key} 或 efgh5678，電話 0912345678");
        assert_eq!(n.clean(), 5);
        let places = n.places();
        assert_eq!(places.iter().map(|p| (p.id, p.line, p.was.as_deref())).collect::<Vec<_>>(), [(3, 1, Some("密碼改成 abcd1234 那種長度")), (1, 2, None), (4, 3, Some("密碼 ［已移除 2］ 或 efgh5678，電話 ［已遮］"))]);
        assert_eq!(places[1].around, "用 ［已移除 1］");
        for id in [1, 2, 3, 4, 99] {
            n.restore(id);
        }
        assert!(n.pasted.text.contains("改成 abcd1234 那種") && !n.pasted.text.contains("ghp_") && !n.pasted.text.contains("0912"), "{}", n.pasted.text);
        assert_eq!(n.clean(), 0, "what they put back stays");
        assert_eq!(n.places().iter().map(|p| (p.id, p.was.is_none())).collect::<Vec<_>>(), [(1, true), (2, true)]);
        assert!(whole(&n.parts("")).contains("用 ［已移除］\n"), "Claude gets no numbers");
        // Private by the line before it: that one stays out, too.
        n.pasted.text = "密碼：abcd1234".into();
        n.clean();
        n.pasted.text.insert_str(0, "地址：\n");
        n.restore(5);
        assert!(!n.pasted.text.contains("abcd1234"), "{}", n.pasted.text);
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
