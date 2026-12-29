//! The interview window: what was agreed and the cards before it starts; the
//! card that fits and the words while it runs. An ordinary window: whoever
//! sees the screen sees it too.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Button, Color32, CornerRadius, FontId, Label, Layout, Margin, RichText, ScrollArea, Sense, TextEdit, Ui, vec2};

use super::theme::{self, BODY, SECONDARY, TOOLBAR_H};
use super::ui::toolbar;
use super::widgets::{self as w};
use crate::i18n::{t, tf};
use crate::interview::budget::{Book, Model};
use crate::interview::cards::{self, Card};
use crate::interview::claude::KEY;
use crate::interview::coach::{self, Ai, Shown};
use crate::interview::import::{self, Organizer, Page};
use crate::interview::look::{self, Way};
use crate::interview::memory::{self, Notes, framed};
use crate::interview::coach::Setup;
use crate::interview::once::Running;
use crate::interview::past::{self, Past};
use crate::interview::practice;
use crate::interview::prefs::Prefs;
use crate::interview::review::{self, Review};
use crate::interview::score;
use crate::interview::secrets;
use crate::interview::service::{Backend, Kind, Trouble};
use crate::interview::vet::{self, Basic, Done, Finding, Vet};
use crate::interview::voice::{self, Pace, Tone, Trial, Voice};
use crate::interview::yours::{self, Ask, Choice, Desk, Offer, Pick, Place};
use crate::interview::{Agreed, Consent, Interview, Lang, Line, Log, Phase, Plan, Source, Who};
use crate::notice::{self, Now};
use crate::settings::Settings;
use crate::tcc::{self, Status};

mod account_view;
mod facts_view;
mod notice_view;
mod score_view;

const ORANGE: Color32 = Color32::from_rgb(0xff, 0x95, 0x00);
const GREEN: Color32 = Color32::from_rgb(0x28, 0xa7, 0x45);
const LANGS: [(Lang, &str, bool, &str); 2] = [(Lang::Chinese, "Chinese", true, ""), (Lang::English, "English", true, "")];
const PACES: [(Pace, &str, bool, &str); 3] = [(Pace::Slower, "Slower", true, ""), (Pace::Normal, "Normal", true, ""), (Pace::Faster, "Faster", true, "")];
const TONES: [(Tone, &str, bool, &str); 3] = [(Tone::Normal, "Normal", true, ""), (Tone::Calm, "Calm and slow", true, ""), (Tone::Low, "Low", true, "")];
const WATCHING: &str = "● Watching: a picture goes to Claude whenever it changes.";
const NO_MIC: &str = "OpenWhy may not use the microphone. Allow it in System Settings > Privacy & Security > Microphone.";
/// Quiet for this long after the start: something may be set up wrong.
const QUIET: Duration = Duration::from_secs(12);

/// What the window holds.
pub struct State {
    /// For the next interview only: cleared after each.
    pub consent: Consent,
    cards: Vec<Card>,
    /// Where they are kept.
    cards_file: std::path::PathBuf,
    /// The questions that only they can answer.
    yours: Desk,
    /// They are all filled in, and shown nevertheless.
    unfolded: bool,
    /// An answer was deleted, and another card has the same title.
    another: bool,
    reading: Option<Reading>,
    /// A self-test: scrolled to them, and this much further.
    jump: Option<f32>,
    /// The cards on disk differ.
    unsaved: bool,
    /// Why the cards can't be read or saved.
    problem: Option<String>,
    /// The file is there but unreadable: it must not be replaced.
    locked: bool,
    /// A self-test: nothing of the person's is written or deleted.
    testing: bool,
    live: Option<Interview>,
    /// What they speak; stays for the next interview.
    pub lang: Lang,
    prefs: Prefs,
    /// The card whose Remove was clicked once.
    removing: Option<usize>,
    /// The month's limit and costs, as read when the window last showed them
    /// anew; None if the file is broken.
    book: Option<Book>,
    has_key: bool,
    /// That a key saved in the previous version has to be saved here again, in
    /// English and in Chinese.
    key_again: [Option<String>; 2],
    /// The window is open.
    shown: bool,
    /// The service that this App was built for: see `account_view`.
    #[allow(dead_code)]
    backend: Option<Backend>,
    account: account_view::Desk,
    /// The privacy notice and the terms are in place of the pages: see `notice_view`.
    notice: Option<notice_view::Shown>,
    /// The key being typed in; gone once it is in the keychain.
    key: String,
    key_problem: Option<String>,
    removing_key: bool,
    /// What the job asks for.
    job: String,
    job_unsaved: bool,
    page: JobPage,
    import: Option<Importing>,
    /// The last check of the cards and a resume.
    vet: Vet,
    /// Its page is open.
    checking: Option<Checking>,
    /// Back was clicked once while there were drafts.
    leaving: bool,
    /// Claude thinks of questions for a practice interview.
    asking: Option<Running<Vec<String>>>,
    /// This Mac's voices, once they are known.
    voices: Vec<Voice>,
    finding: Option<Receiver<Vec<Voice>>>,
    /// The voice is being tried.
    trial: Option<Trial>,
    review: Option<Running<Review>>,
    /// The review is in the saved file.
    review_saved: bool,
    /// Of a practice, by itself.
    score: score::Auto,
    /// What the person confirmed about themselves.
    facts: facts_view::Desk,
    /// Interviews saved on this Mac, and how many can't be read.
    past: (Vec<(std::path::PathBuf, Past)>, usize),
    folder: std::path::PathBuf,
    /// Ones whose window was closed, on their last words.
    closing: Vec<JoinHandle<()>>,
    /// They are shown: all, or one.
    looking: Option<Option<usize>>,
    /// Delete was clicked once.
    deleting: bool,
    past_problem: Option<String>,
    /// What Claude reads on the screen.
    way: Option<Way>,
    /// An area is being marked.
    marking: Option<Marking>,
    /// In a low panel: why something isn't heard, in place of the words.
    why: bool,
}

/// A display's picture, to mark an area on.
struct Marking {
    display: u32,
    reading: Option<Receiver<anyhow::Result<look::Still>>>,
    picture: Option<egui::TextureHandle>,
    problem: Option<String>,
    /// Corners, as fractions of the picture.
    area: Option<[egui::Pos2; 2]>,
}

impl Marking {
    fn new(display: u32) -> Marking {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(objc2::rc::autoreleasepool(|_| Way::Display(display).still(2000)));
            super::wake();
        });
        Marking { display, reading: Some(rx), picture: None, problem: None, area: None }
    }
}

/// No more typing for this long: an address is complete.
const TYPING: Duration = Duration::from_millis(900);

/// The page behind an address in the field for this interview.
#[derive(Default)]
struct JobPage {
    typed: Option<Instant>,
    /// The address, and what comes of it.
    reading: Option<(String, Receiver<anyhow::Result<Page>>)>,
    problem: Option<String>,
}

/// The address in what was typed, if there is little else: a description that
/// mentions one is complete without it.
fn address(text: &str) -> Option<&str> {
    let at = ["https://", "http://", "www."].iter().filter_map(|p| text.find(p)).min()?;
    let url = &text[at..];
    let url = &url[..url.find(|c: char| c.is_whitespace() || !c.is_ascii()).unwrap_or(url.len())];
    let url = url.trim_end_matches(['.', ',', ';', ')', '>', '"']);
    (url.len() > 8 && text.chars().count() - url.len() <= 80).then_some(url)
}

/// The page's text in place of its address, with what else was typed first.
fn with_page(typed: &str, url: &str, page: &str) -> String {
    let rest = typed.replacen(url, "", 1);
    let all = if rest.trim().is_empty() { page.trim().to_string() } else { format!("{}\n{}", rest.trim(), page.trim()) };
    job_in_room(&all)
}

/// As much of a job as there is room for. What is clearly a secret goes first: a
/// half of a key is no longer known as one.
fn job_in_room(text: &str) -> String {
    secrets::written(&[text.trim()]).concat().chars().take(cards::JOB_ROOM).collect()
}

/// How much a field takes that has room for this much. What is pasted isn't cut
/// by the field, but by `job_in_room`.
fn takes(ui: &Ui, room: usize) -> usize {
    if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)))) { import::ROOM } else { room }
}

/// Where the text goes.
#[derive(Clone, Copy, PartialEq)]
enum Into {
    Cards,
    Job,
}

/// A resume, profile or job on its way in.
struct Importing {
    to: Into,
    address: String,
    text: String,
    reading: Option<Receiver<anyhow::Result<Page>>>,
    /// Things taken out of the text; Some once there is a text to look over.
    masked: Option<usize>,
    cut: bool,
    problem: Option<String>,
    /// Claude at work, and what the person did with each draft.
    drafts: Option<Organizer>,
    done: HashMap<usize, bool>,
    /// The text is an AI's memory, not a resume.
    memory: Option<Memory>,
}

/// What AIs remember, on its way in.
struct Memory {
    files: Vec<memory::File>,
    /// The ones they ticked; none at first.
    picked: HashSet<usize>,
    reading: Option<Receiver<anyhow::Result<memory::Read>>>,
    /// What was read and pasted, each by itself.
    notes: Notes,
    /// Where the drafts' words come from, as it was sent.
    parts: Vec<(String, String)>,
    copied: bool,
    show: bool,
    /// What was taken out is shown.
    reveal: bool,
    /// More files or entries than are listed.
    more: bool,
    /// How many of the places are listed.
    listed: usize,
    /// How many can't be put back since they changed the last page: in files,
    /// and in what was pasted.
    lost: [usize; 2],
    /// Something pasted went beyond what a field takes.
    cut: bool,
    /// What the window shows of the notes, until they change.
    seen: Option<Rc<Seen>>,
    /// Goes up with every change of the notes.
    version: u64,
    scan: Option<Scan>,
    /// The last page before it goes.
    goes: Option<Goes>,
}

/// Exactly what goes to Claude, for the person to read to its end and change.
/// It only goes once they said so of this very text.
struct Goes {
    parts: Vec<Part>,
    /// The parts as they were looked through, one by one.
    known: Vec<String>,
    /// Which texts of the notes they are, and how they were at first.
    first: Vec<(u64, String)>,
    /// Since when the button is there, by the window's clock, and whether it
    /// may be pressed: the second click of two was meant for another one.
    since: Option<f64>,
    armed: bool,
    /// Something was typed that may not be plain yet, and an input method is
    /// in the middle of a word.
    odd: bool,
    spelling: bool,
    /// What they said yes to, while it is looked through once more.
    agreed: Option<String>,
    looking: Option<(Receiver<Vec<(String, usize)>>, Halt)>,
    /// The whole text and its cost, until something changes.
    whole: Option<(Rc<str>, f64)>,
}

/// So long the button that sends is there before it takes a click, in seconds.
const CALM: f64 = 0.5;

/// One of the texts, with its name, which goes too.
struct Part {
    label: String,
    chunks: Vec<Chunk>,
}

struct Chunk {
    /// Of its field: another one when the program changed the text.
    id: u64,
    text: String,
    /// What was between it and the next one.
    then: &'static str,
}

/// Letters shown in one field, about: a page or two.
const CHUNK: usize = 1_500;

/// In pieces that end with a line, or in a very long one anywhere.
fn chunks(text: &str) -> Vec<Chunk> {
    let mut out = vec![];
    let mut rest = text;
    loop {
        let Some((most, _)) = rest.char_indices().nth(CHUNK) else {
            out.push(Chunk { id: memory::fresh(), text: rest.into(), then: "" });
            return out;
        };
        let (to, then) = rest[..most].rfind('\n').filter(|n| *n > 0).map_or((most, ""), |n| (n, "\n"));
        out.push(Chunk { id: memory::fresh(), text: rest[..to].into(), then });
        rest = &rest[to + then.len()..];
    }
}

impl Part {
    fn new(label: &str, text: &str) -> Part {
        Part { label: framed(label), chunks: chunks(&framed(text)) }
    }

    fn text(&self) -> String {
        self.chunks.iter().map(|c| c.text.clone() + c.then).collect()
    }

    fn empty(&self) -> bool {
        !self.chunks.iter().any(|c| c.text.chars().any(char::is_alphanumeric))
    }
}

impl Goes {
    fn new(keys: &[u64], parts: &[(String, String)]) -> Goes {
        let parts: Vec<Part> = parts.iter().map(|(l, t)| Part::new(l, t)).collect();
        let known: Vec<String> = parts.iter().map(Part::text).collect();
        Goes { first: keys.iter().copied().zip(known.iter().cloned()).collect(), known, parts, since: None, armed: false, odd: false, spelling: false, agreed: None, looking: None, whole: None }
    }

    /// Those that have something left.
    fn parts(&self) -> Vec<(String, String)> {
        self.parts.iter().filter(|p| !p.empty()).map(|p| (p.label.clone(), p.text())).collect()
    }

    fn whole(&mut self) -> (Rc<str>, f64) {
        if self.whole.is_none() {
            let text = memory::whole(&self.parts());
            let most = import::most(&text, true);
            self.whole = Some((text.into(), most));
        }
        self.whole.clone().unwrap()
    }

    /// They changed something: what they said yes to is another text.
    fn touched(&mut self) {
        (self.whole, self.agreed) = (None, None);
    }

    /// "I've looked it over": as it is now. What was changed here is looked
    /// through once more, not on the window's thread.
    fn agree(&mut self) {
        self.agreed = Some(self.whole().0.to_string());
        let (tx, rx) = channel();
        let work: Vec<(String, String)> = self.known.iter().cloned().zip(self.parts.iter().map(Part::text)).collect();
        let halt = Halt::default();
        let stop = halt.0.clone();
        std::thread::spawn(move || {
            let look = || work.iter().map(|(known, now)| if known == now { (now.clone(), 0) } else { memory::again(known, now) }).collect();
            if let Some(got) = secrets::until(stop, look) {
                let _ = tx.send(got);
            }
            drop(tx);
            super::wake();
        });
        self.looking = Some((rx, halt));
    }

    /// The button is there anew: a click counts once it was there for a moment
    /// and the mouse was let go since.
    fn calm(&mut self) {
        (self.since, self.armed) = (None, false);
    }

    /// The texts they changed here.
    fn changes(&self) -> Vec<(u64, String)> {
        self.first.iter().zip(&self.parts).map(|((key, was), p)| (key, was, p.text())).filter(|(_, was, now)| *was != now).map(|(key, _, now)| (*key, now)).collect()
    }

    /// Whether it may go now, or why not.
    fn looked(&mut self) -> Option<Result<(), &'static str>> {
        let got = self.looking.as_ref()?.0.try_recv();
        if matches!(got, Err(TryRecvError::Empty)) {
            return None;
        }
        self.looking = None;
        self.calm();
        let agreed = self.agreed.take();
        let Ok(got) = got else { return Some(Err("Looking through the text failed. Nothing was sent. Try again.")) };
        if agreed.as_deref() != Some(&*self.whole().0) {
            return Some(Err("The text changed after you pressed, so nothing was sent. Look it over and press again."));
        }
        let mut same = true;
        for ((p, known), (text, _)) in self.parts.iter_mut().zip(&mut self.known).zip(got) {
            // Another kind of space, or something unseen, is nothing they have
            // to look at again. What goes is what was looked through.
            let text = framed(&text);
            if p.text() != text {
                same &= secrets::plain(&p.text()) == text;
                p.chunks = chunks(&text);
            }
            *known = p.text();
        }
        self.whole = None;
        Some(if same { Ok(()) } else { Err("Something was taken out of what you changed here, so nothing was sent. Look it over again. If it is no secret, go back and put it in there.") })
    }
}

/// Looking for what is secret, which may take seconds: not on the window's
/// thread. It works on a copy, which only counts if nothing changed since.
struct Scan {
    version: u64,
    /// Files that were just read; none before it goes to Claude.
    read: Option<memory::Read>,
    /// The notes without what was taken out, and how much that was.
    done: Receiver<(Notes, usize)>,
    _halt: Halt,
}

/// Dropped when nobody waits for it any more, as when it is cancelled or the
/// window closes: then the work in the background ends, too.
#[derive(Default)]
struct Halt(Arc<AtomicBool>);

impl Drop for Halt {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Scan {
    fn start(m: &Memory, read: Option<memory::Read>) -> Scan {
        let (tx, done) = channel();
        let (mut notes, new) = (m.notes.clone(), read.clone());
        let halt = Halt::default();
        let stop = halt.0.clone();
        std::thread::spawn(move || {
            let n = secrets::until(stop, || match new {
                Some(r) => {
                    notes.add(r);
                    0
                }
                None => notes.clean(),
            });
            if let Some(n) = n {
                let _ = tx.send((notes, n));
            }
            // Also when it failed: then the window has to say so.
            drop(tx);
            super::wake();
        });
        Scan { version: m.version, read, done, _halt: halt }
    }
}

/// Looking through long texts takes too long for every frame.
struct Seen {
    long: usize,
    /// Enough to make cards from.
    enough: bool,
    most: f64,
    masked: usize,
    places: Vec<memory::Place>,
}

/// Letters a field takes: far beyond what may be sent.
const PASTE: usize = 400_000;
/// Places listed at first, and with each press.
const LISTED: usize = 100;
/// Letters shown of what was taken out.
const SHOWN: usize = 1_000;

fn enough(text: &str) -> bool {
    text.chars().filter(|c| c.is_alphanumeric()).count() >= 20
}

impl Memory {
    fn new(files: Vec<memory::File>) -> Memory {
        Memory { files, picked: HashSet::new(), reading: None, notes: Notes::default(), parts: vec![], copied: false, show: false, reveal: false, more: false, listed: LISTED, lost: [0; 2], cut: false, seen: None, version: 0, scan: None, goes: None }
    }

    /// The notes, to change them.
    fn change(&mut self) -> &mut Notes {
        self.changed();
        &mut self.notes
    }

    fn changed(&mut self) {
        (self.seen, self.version) = (None, self.version + 1);
    }

    /// Reading, or looking through what was read or is to go.
    fn busy(&self) -> bool {
        self.reading.is_some() || self.scan.is_some() || self.goes.as_ref().is_some_and(|g| g.looking.is_some())
    }

    fn seen(&mut self) -> Rc<Seen> {
        self.seen.clone().unwrap_or_else(|| {
            let sent = memory::whole(&self.all());
            let long = sent.chars().count();
            self.cut = self.notes.pasted.text.chars().count() >= PASTE || self.cut && !self.notes.pasted.text.is_empty();
            let seen = Rc::new(Seen { long, enough: enough(&sent), most: import::most(&sent, true), masked: self.notes.masked(), places: self.notes.places() });
            self.seen = Some(seen.clone());
            seen
        })
    }

    /// Ticked and not read yet.
    fn chosen(&self) -> Vec<memory::File> {
        self.files.iter().enumerate().filter(|(n, f)| self.picked.contains(n) && !f.too_big() && !self.notes.has(f)).map(|(_, f)| f.clone()).collect()
    }

    fn all(&self) -> Vec<(String, String)> {
        self.notes.parts(t("an answer you pasted"))
    }

}

impl Importing {
    fn new(to: Into) -> Importing {
        Importing { to, address: String::new(), text: String::new(), reading: None, masked: None, cut: false, problem: None, drafts: None, done: HashMap::new(), memory: None }
    }

    /// Lists the files; none of them is read yet.
    fn remembered() -> Importing {
        let (files, more) = memory::find();
        Importing { memory: Some(Memory { more, ..Memory::new(files) }), ..Importing::new(Into::Cards) }
    }

    /// Pasted text wasn't looked through yet: whether it may go as it is, or
    /// something was taken out of it just now.
    fn clean(&mut self) -> bool {
        let (text, masked) = import::sift(&self.text);
        if masked == 0 {
            return true;
        }
        (self.text, self.masked) = (text, Some(masked));
        false
    }

    /// The texts as they are now.
    #[cfg(test)]
    fn sent(&self) -> String {
        self.memory.as_ref().map_or_else(|| self.text.clone(), |m| memory::whole(&m.all()))
    }

    /// They are done with the text. A resume goes; an AI's memory is looked
    /// through and shown as it would go, and only `Goes` sends it.
    fn send(&mut self) {
        self.problem = None;
        if let Some(m) = &mut self.memory {
            m.lost = [0; 2];
            m.scan = Some(Scan::start(m, None));
        } else if self.clean() {
            self.go();
        } else {
            self.problem = Some("Private details or a password were taken out just now. Look it over and send it again.".into());
        }
    }

    /// What the scan found.
    fn scanned(&mut self) {
        let Some(m) = &mut self.memory else { return };
        let Some(got) = m.scan.as_ref().map(|s| s.done.try_recv()) else { return };
        if matches!(got, Err(TryRecvError::Empty)) {
            return;
        }
        let Some(scan) = m.scan.take() else { return };
        match got {
            Ok((notes, n)) if scan.version == m.version => {
                *m.change() = notes;
                match (scan.read, n) {
                    (Some(_), _) => {}
                    (None, 0) => m.goes = Some(Goes::new(&m.notes.keys(), &m.all())),
                    _ => self.problem = Some("Something was taken out just now. Look over what it was, below the text, and press again.".into()),
                }
            }
            // They went on typing: files are added to what is there now, but
            // only they say that it goes.
            Ok(_) if scan.read.is_some() => m.scan = Some(Scan::start(m, scan.read)),
            Ok(_) => self.problem = Some("The text changed while OpenWhy looked through it, so nothing was sent. Press again.".into()),
            Err(_) => self.problem = Some("Looking through the text failed. Nothing was sent, and no file was added. Try again.".into()),
        }
    }

    /// What was read goes beside what is there, once it was looked through.
    fn take_notes(&mut self, r: anyhow::Result<memory::Read>) {
        let Some(m) = &mut self.memory else { return };
        match r {
            Ok(r) => {
                m.lost[0] = 0;
                m.scan = Some(Scan::start(m, Some(r)));
            }
            Err(e) => self.problem = Some(e.to_string()),
        }
    }

    /// They said that this very text may go: it does once that is sure.
    fn agreed(&mut self) {
        match self.memory.as_mut().and_then(|m| m.goes.as_mut()).and_then(Goes::looked) {
            Some(Ok(())) => self.go(),
            Some(Err(e)) => self.problem = Some(e.into()),
            None => {}
        }
    }

    /// They don't want to wait: nothing is sent or added.
    fn cancel(&mut self) {
        let Some(m) = &mut self.memory else { return };
        m.scan = None;
        if let Some(g) = &mut m.goes {
            (g.looking, g.agreed) = (None, None);
            g.calm();
        }
        self.problem = Some("Stopped. Nothing was sent, and no file was added.".into());
    }

    /// Back from the last page, with what they changed there.
    fn back(&mut self) {
        self.problem = None;
        let Some(m) = &mut self.memory else { return };
        let Some(g) = m.goes.take() else { return };
        for (key, now) in g.changes() {
            let lost = m.change().rewrite(key, &now);
            m.lost[(key == m.notes.pasted.key) as usize] += lost;
        }
    }

    /// Waits for it, in tests.
    fn settle(&mut self) {
        while self.memory.as_ref().is_some_and(Memory::busy) {
            self.agreed();
            std::thread::sleep(Duration::from_millis(5));
            self.scanned();
        }
    }

    /// Off to Claude.
    fn go(&mut self) {
        (self.problem, self.done) = (None, HashMap::new());
        let text = match &mut self.memory {
            // Never anything but what the last page showed.
            Some(m) => {
                let Some(g) = &mut m.goes else { return };
                m.parts = g.parts();
                g.calm();
                g.whole().0.to_string()
            }
            None => self.text.clone(),
        };
        self.drafts = Some(Organizer::start(text, self.memory.is_some(), Arc::new(super::wake)));
    }

    /// Drafts that were neither added nor left out, or are still to come.
    fn undecided(&self) -> bool {
        self.drafts.as_ref().map(Organizer::found).is_some_and(|f| f.state == import::State::Working || f.drafts.len() > self.done.len())
    }

    /// Reading may take a while: not on the window's thread.
    fn read(&mut self, how: impl FnOnce() -> anyhow::Result<Page> + Send + 'static) {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(objc2::rc::autoreleasepool(|_| how()));
            super::wake();
        });
        (self.reading, self.problem) = (Some(rx), None);
    }

    fn poll(&mut self) {
        if let Some(r) = self.memory.as_mut().and_then(|m| {
            let r = m.reading.as_ref()?.try_recv().ok()?;
            m.reading = None;
            Some(r)
        }) {
            self.take_notes(r);
        }
        self.scanned();
        self.agreed();
        let Some(r) = self.reading.as_ref().and_then(|r| r.try_recv().ok()) else { return };
        self.reading = None;
        match r {
            Ok(p) => (self.text, self.masked, self.cut) = (p.text, Some(p.masked), p.cut),
            // The first words say what to do; the rest is for programmers.
            Err(e) => self.problem = Some(e.to_string()),
        }
    }
}

/// The page where the person's own material is checked.
#[derive(Default)]
struct Checking {
    /// A resume that was just read; it is never saved.
    resume: String,
    running: Option<Running<Vet>>,
    problem: Option<String>,
    /// What goes to Claude and its cost, until something changes.
    sent: Option<(String, f64)>,
    show: bool,
    /// Answers being typed, by finding.
    answers: HashMap<usize, String>,
    /// Cards being corrected.
    fixes: HashMap<usize, String>,
    /// Cards picked for them; None is a new one.
    to: HashMap<usize, Option<usize>>,
    deleting: bool,
}

impl Checking {
    fn new(resume: &str) -> Checking {
        Checking { resume: import::sift(resume).0, ..Checking::default() }
    }

    /// Something was typed that isn't on a card yet.
    fn typing(&self, cards: &[Card]) -> bool {
        self.answers.values().any(|a| !a.trim().is_empty()) || self.fixes.iter().any(|(i, f)| cards.get(*i).is_some_and(|c| c.points != *f))
    }
}

impl State {
    pub fn new() -> State {
        let (cards, problem) = match cards::load(&cards::path()) {
            Ok(c) => (c, None),
            Err(e) => (vec![], Some(format!("{e:#}"))),
        };
        let (job, problem) = match cards::load_job(&cards::job_path()) {
            Ok(j) => (j, problem),
            Err(e) => (String::new(), problem.or(Some(format!("{e:#}")))),
        };
        let prefs = Prefs::load(&Prefs::path());
        State {
            consent: Consent::default(),
            cards,
            cards_file: cards::path(),
            yours: Desk::default(),
            unfolded: false,
            another: false,
            reading: None,
            jump: None,
            unsaved: false,
            locked: problem.is_some(),
            testing: false,
            problem,
            live: None,
            lang: prefs.lang,
            prefs,
            removing: None,
            book: None,
            has_key: false,
            key_again: [None, None],
            shown: false,
            backend: Backend::real(),
            account: account_view::Desk::default(),
            notice: (to_ask() != Now::Agreed).then(Default::default),
            key: String::new(),
            key_problem: None,
            removing_key: false,
            job,
            job_unsaved: false,
            page: JobPage::default(),
            import: None,
            vet: vet::load(&vet::path()).unwrap_or_default(),
            checking: None,
            leaving: false,
            asking: None,
            voices: vec![],
            finding: None,
            trial: None,
            review: None,
            review_saved: false,
            score: score::Auto::default(),
            facts: facts_view::Desk::new(crate::interview::facts::Store::real()),
            past: past::list(&past::dir()),
            folder: past::dir(),
            closing: vec![],
            looking: None,
            deleting: false,
            past_problem: None,
            way: None,
            marking: None,
            why: false,
        }
    }

    /// It is listening, or about to.
    pub fn running(&self) -> bool {
        self.live.as_ref().is_some_and(|l| !l.is_over())
    }

    /// An interview runs or its text is still there: an update must wait.
    pub fn open(&self) -> bool {
        self.live.is_some() || self.ending()
    }

    /// A closed one still writes down its last words.
    fn ending(&self) -> bool {
        self.closing.iter().any(|c| !c.is_finished())
    }

    /// Pictures of the screen may be taken now.
    pub fn may_look(&self) -> bool {
        self.live.as_ref().is_some_and(|l| {
            let log = l.log();
            log.look.on && log.phase == Phase::Listening && matches!(log.coach.ai, Ai::Ready | Ai::Failed(_))
        })
    }

    /// Have Claude read the screen: the button and the hotkey.
    pub fn look(&mut self) {
        if !self.may_look() {
            return;
        }
        self.guess();
        if let (Some(l), Some(way)) = (&self.live, &self.way) {
            l.look(way.clone(), Arc::new(super::wake));
        }
    }

    fn guess(&mut self) {
        if self.way.is_none() {
            self.way = look::guess(&crate::screen::list_windows());
        }
    }

    /// For the window's self-test: what to read instead of the screen.
    pub fn way_for_test(&mut self, file: std::path::PathBuf, watch: bool) {
        self.way = Some(Way::File(file));
        if let Some(l) = &self.live {
            l.watch(self.way.clone().filter(|_| watch));
        }
    }

    /// The microphone to listen to, if it is wanted: the one for recordings.
    fn mic(&self, source: &Source) -> Option<Option<String>> {
        match source {
            Source::System | Source::Practice(_, true) if (self.prefs.mic || matches!(source, Source::Practice(..))) && tcc::mic_status() == Status::Granted => {
                let s = Settings::load();
                Some(s.mic.as_deref().and_then(|m| crate::camera::pick_mic(m, s.mic_name.as_deref()).id))
            }
            Source::Both(..) => Some(None),
            _ => None,
        }
    }

    /// The window is open, or something is still there that is saved nowhere:
    /// drafts, or a check that isn't finished.
    pub fn holds(&self) -> bool {
        self.shown || self.open() || self.import.is_some() || self.checking.is_some()
    }

    /// Everything that can be saved is.
    pub fn saved(&mut self) -> bool {
        self.save();
        self.locked || !(self.unsaved || self.job_unsaved)
    }

    fn save(&mut self) {
        if self.unsaved && !self.locked {
            match cards::save(&self.cards_file, &self.cards) {
                Ok(()) => (self.unsaved, self.problem) = (false, None),
                Err(e) => self.problem = Some(format!("{e:#}")),
            }
        }
        if self.job_unsaved && !self.locked {
            match cards::save_job(&cards::job_path(), &self.job) {
                Ok(()) => self.job_unsaved = false,
                Err(e) => self.problem = Some(format!("{e:#}")),
            }
        }
    }

    fn read_job(&mut self) {
        let Some(url) = address(&self.job).map(String::from) else { return };
        if import::is_linkedin(&url) {
            self.page.problem = Some("LinkedIn doesn't let apps read its pages. Copy the job's text there and paste it here.".into());
            return;
        }
        let (tx, rx) = channel();
        let at = url.clone();
        std::thread::spawn(move || {
            let _ = tx.send(objc2::rc::autoreleasepool(|_| import::read_url(&at)));
            super::wake();
        });
        self.page.reading = Some((url, rx));
    }

    fn take_page(&mut self) {
        let Some((url, r)) = self.page.reading.as_ref().and_then(|(u, rx)| Some((u.clone(), rx.try_recv().ok()?))) else { return };
        self.page.reading = None;
        // They may have changed it meanwhile.
        if !self.job.contains(&url) {
            return;
        }
        match r {
            Ok(p) => (self.job, self.job_unsaved) = (with_page(&self.job, &url, &p.text), true),
            Err(e) => self.page.problem = Some(e.to_string()),
        }
    }

    pub fn start(&mut self, source: Source) {
        self.trial = None;
        self.save();
        if self.running() || super::updater::installing() {
            return;
        }
        if let Some(agreed) = self.consent.agreed() {
            let mic = self.mic(&source);
            let denied = self.prefs.mic && mic.is_none() && matches!(source, Source::System);
            self.live = Some(Interview::start(agreed, source, Plan { cards: self.facts.material(&self.cards, &self.job), job: self.job.clone(), lang: self.lang, mic, say: self.prefs.say.clone() }, Arc::new(super::wake)));
            if denied && let Some(l) = &self.live {
                l.log().mine.problem = Some(NO_MIC.into());
                ask_for_mic();
            }
        }
    }

    /// A practice interview with these questions.
    pub fn practice(&mut self, questions: Vec<String>, aloud: bool) {
        self.trial = None;
        self.save();
        if self.running() || super::updater::installing() {
            return;
        }
        let source = Source::Practice(questions, aloud);
        let mic = self.mic(&source);
        let denied = mic.is_none() && aloud;
        self.live = Some(Interview::start(Agreed::practice(), source, Plan { cards: self.facts.material(&self.cards, &self.job), job: self.job.clone(), lang: self.lang, mic, say: self.prefs.say.clone() }, Arc::new(super::wake)));
        if denied && let Some(l) = &self.live {
            l.log().mine.problem = Some(NO_MIC.into());
            ask_for_mic();
        }
    }

    /// Saved ones, for the window's self-test.
    pub fn past_for_test(&mut self, one: Option<usize>) {
        for p in past::samples() {
            past::save(&past::new_path(&self.folder), &p).expect("saved");
        }
        self.refresh();
        self.looking = Some(one);
    }

    /// Delete a saved interview, or all of them.
    fn delete(&mut self, one: Option<&std::path::Path>) {
        // It would be written once more.
        if self.ending() {
            (self.past_problem, self.deleting) = (Some(t("The last interview is still being saved. Try again in a moment.").into()), false);
            return;
        }
        let r = one.map_or_else(|| past::remove_all(&self.folder), past::remove);
        self.past_problem = r.err().map(|e| format!("{e:#}"));
        (self.past, self.deleting) = (past::list(&self.folder), false);
    }

    /// The review button, pressed as soon as it is over (self-test).
    pub fn review_at_end(&mut self) {
        let Some(lines) = self.live.as_ref().filter(|l| l.is_over() && self.review.is_none()).map(|l| l.log().lines.clone()) else { return };
        self.review = Some(review::start(prep(&self.backend), &lines, self.facts.anew(&self.cards, &self.job), &self.job, Arc::new(super::wake)));
    }

    /// For the window's self-test.
    pub fn review_for_test(&mut self) {
        let lines = [Line { text: "你怎麼處理幻覺".into(), ..Line::default() }];
        self.review = Some(review::start(prep(&self.backend), &lines, self.facts.anew(&self.cards, &self.job), &self.job, Arc::new(super::wake)));
    }

    /// The window closes: nothing goes on listening unseen, and the text and
    /// the consent are gone.
    pub fn closed(&mut self) {
        self.save();
        if let Some(l) = self.live.take() {
            // It waits for the transcriber to end.
            self.closing.push(std::thread::spawn(move || {
                drop(l);
                super::wake();
            }));
        }
        // Drafts were paid for: they are still there next time.
        self.import = self.import.take().filter(|i| i.drafts.is_some());
        self.checking = self.checking.take().filter(|c| c.running.is_some() || c.typing(&self.cards));
        self.again();
        // Without ticks.
        self.notice = self.notice.take().map(|_| Default::default());
        self.shown = false;
    }

    /// The app quits: what must end first (it may take a moment).
    pub fn take(&mut self) -> (Option<Interview>, Vec<JoinHandle<()>>) {
        // Silent at once.
        self.trial = None;
        self.save();
        (self.live.take(), std::mem::take(&mut self.closing))
    }

    /// The window opens, or shows the time before an interview again.
    pub fn refresh(&mut self) {
        self.shown = true;
        self.book = Book::load(&Book::path()).ok();
        self.has_key = match &self.backend {
            Some(b) => self.account.refresh(b),
            None => crate::interview::coach::has_key(),
        };
        let old = crate::moving::Places::real().filter(|_| self.backend.is_none() && !self.has_key);
        self.key_again = [false, true].map(|zh| crate::moving::key_words(old.as_ref()?, false, zh));
        self.past = past::list(&self.folder);
        self.facts.refresh();
        // One may have been downloaded meanwhile.
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let found = voice::voices().unwrap_or_else(|e| {
                eprintln!("rec: interview: {e:#}");
                vec![]
            });
            let _ = tx.send(found);
            super::wake();
        });
        self.finding = Some(rx);
    }

    /// Change the limit or the model.
    fn set_book(&mut self, change: impl FnOnce(&mut Book)) {
        self.book = Book::update(&Book::path(), change).ok().map(|b| b.0);
    }

    /// Ready for the next one, which needs its own consent.
    fn again(&mut self) {
        self.live = None;
        self.score = score::Auto::default();
        self.facts.again();
        (self.marking, self.asking, self.review, self.trial) = (None, None, None, None);
        (self.review_saved, self.looking, self.deleting, self.past_problem, self.why) = (false, None, false, None, false);
        self.key.clear();
        self.refresh();
        self.consent = Consent::default();
    }

    /// Example cards for the window's self-test; they are not saved.
    pub fn for_test(&mut self, cards: Vec<Card>) {
        (self.locked, self.testing) = (true, true);
        self.vet = Vet::default();
        self.cards = cards;
    }

    /// The window of a build for the service, without one. Nothing is asked.
    pub fn account_for_test(&mut self, how: &str) {
        self.backend = Some(Backend::nowhere());
        self.account.for_test(how);
        self.refresh();
    }

    /// What the one on now shows, for the window's self-test: "over", its session is,
    /// and they may have another; "taken", they want it; "scored", it was a practice.
    pub fn shows_for_test(&mut self, how: &str) {
        use crate::interview::{Line as Said, Who::Me, score};
        let Some(l) = &self.live else { return };
        let mut log = l.log();
        if how != "scored" {
            log.coach.ai = Ai::Stopped(crate::interview::service::Trouble::Conflict.text().into());
            (log.coach.free, log.coach.offer) = (true, if how == "taken" { coach::Offer::Taken } else { coach::Offer::Open });
            return;
        }
        if log.practice.is_some() || !matches!(log.phase, Phase::Ended(_)) {
            return;
        }
        let question = "請你介紹一個跟這個職位最相關的專案，你負責什麼，結果怎麼樣？".to_string();
        let answer = "我負責門市的排班系統，先看前四週的來客數再排人，離職率降到一成。";
        (log.cloud, log.mine.on) = (true, true);
        log.lines = vec![Said { who: Me, text: answer.into(), start: 2.0, end: 9.0, ..Said::default() }];
        log.practice = Some(practice::Shown { questions: vec![question.clone()], asked: vec![0.0], ..practice::Shown::default() });
        let note = |text: &str, quote: &str| Some(score::Note { text: text.into(), quote: quote.into() });
        let marks = vec![(4, note("先講你負責的事，有回到題目", "我負責門市的排班系統")), (4, note("說了怎麼做", "先看前四週的來客數再排人")), (3, None), (4, note("有結果，可以再說花了多久", "離職率降到一成")), (3, None)];
        let item = score::Item { question, points: Some(80), gist: "負責排班系統，用來客數排人，讓離職率下降。".into(), marks, ..score::Item::default() };
        self.score.for_test(score::Score { items: vec![item], total: Some(80), next: vec!["先用一句話說結論，再說做法。".into()], ..score::Score::default() });
    }

    /// The page that checks the cards and this resume, asking the stand-in;
    /// `last` is what the check before found.
    pub fn check_for_test(&mut self, file: std::path::PathBuf, last: Option<Vet>) {
        self.vet = last.unwrap_or_default();
        let mut c = Checking::new(&import::read_file(&file).map(|p| p.text).unwrap_or_default());
        if crate::interview::coach::stand_in().is_some() {
            c.running = Some(vet::start(prep(&self.backend), &self.cards, &c.resume, &self.job, &self.vet, Arc::new(super::wake)));
        }
        self.checking = Some(c);
    }

    /// What went wrong, if it did.
    fn save_vet(&self) -> Option<String> {
        if self.testing { None } else { vet::save(&vet::path(), &self.vet).err().map(|e| format!("{e:#}")) }
    }

    /// The six questions as `Desk::for_test` fills them, scrolled this far.
    /// What is saved goes to a file that isn't the person's.
    pub fn yours_for_test(&mut self, how: &str, down: f32) {
        self.for_test(vec![]);
        (self.locked, self.unsaved, self.jump) = (false, false, Some(down));
        self.cards_file = std::env::temp_dir().join(format!("openwhy-yours-{}", std::process::id())).join("cards.json");
        // "often:1": the second place is open.
        let (how, place) = how.split_once(':').map_or((how, None), |(how, k)| (how, k.parse().ok()));
        self.yours.for_test(how, &mut self.cards);
        self.unfolded = how == "unfolded";
        if let (Some(k), yours::Offer::Choices(c)) = (place, self.yours.offer(self.yours.at)) {
            self.reading = Some(Reading { places: c[0].places.clone(), at: k, fresh: true });
        }
    }

    /// The import page with this file read; with Claude's stand-in, its drafts.
    pub fn import_for_test(&mut self, file: std::path::PathBuf) {
        let mut i = Importing::new(Into::Cards);
        match import::read_file(&file) {
            Ok(p) => {
                if crate::interview::coach::stand_in().is_some() {
                    i.drafts = Some(Organizer::start(p.text.clone(), false, Arc::new(super::wake)));
                }
                (i.text, i.masked, i.cut) = (p.text, Some(p.masked), p.cut);
            }
            Err(e) => i.problem = Some(e.to_string()),
        }
        self.import = Some(i);
    }

    /// The page for AI memory with the first `pick` files read; with Claude's
    /// stand-in and `send`, its drafts.
    /// `busy`: as if it were still being looked through. `lost`: with places
    /// that can't be put back any more.
    pub fn memory_for_test(&mut self, pick: usize, how: &str) {
        let mut i = Importing::remembered();
        if let Some(m) = &mut i.memory {
            m.picked = (0..pick).collect();
            let chosen = m.chosen();
            if pick > 0 {
                i.take_notes(memory::read(&chosen, import::ROOM));
                i.settle();
            }
        }
        if let Some(m) = i.memory.as_mut().filter(|_| how == "busy") {
            let (tx, done) = channel();
            std::mem::forget(tx);
            m.scan = Some(Scan { version: m.version, read: None, done, _halt: Halt::default() });
        }
        if ["last", "send"].contains(&how) && crate::interview::coach::stand_in().is_some() {
            i.send();
            i.settle();
            if how == "send" && let Some(g) = i.memory.as_mut().and_then(|m| m.goes.as_mut()) {
                g.agree();
            }
            i.settle();
        }
        // Back from the last page, where all between two gaps was deleted.
        if how == "lost" && let Some(m) = &mut i.memory {
            m.change().pasted.text = "我負責的專案\n密碼：Zx81kQ1p\n結果是客訴變少了\n我負責的專案\n密碼：Ab77kQ1p\n結果是業績變好了".into();
            m.change().clean();
            i.send();
            i.settle();
            if let Some(g) = i.memory.as_mut().and_then(|m| m.goes.as_mut()) {
                for c in g.parts.iter_mut().flat_map(|p| &mut p.chunks) {
                    if let (Some(a), Some(b)) = (c.text.find(secrets::GONE), c.text.rfind(secrets::GONE)) {
                        c.text.replace_range(a..b, "");
                    }
                }
                g.touched();
            }
            i.back();
        }
        self.import = Some(i);
    }
}

pub fn window(ui: &mut Ui, st: &mut State) {
    let p = theme::pal(ui);
    account(st);
    if !st.closing.is_empty() && !st.ending() {
        st.closing.clear();
        st.past = past::list(&st.folder);
    }
    let log = st.live.as_ref().map(|l| l.log().clone());
    egui::Panel::top("interview-toolbar")
        .exact_size(TOOLBAR_H)
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(12, 0)))
        .show(ui, |ui| {
            toolbar(ui, |ui| {
                ui.label(RichText::new(t("Interview")).font(theme::semibold(BODY)));
                ui.add_space(6.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    match log.as_ref().map(|l| &l.phase) {
                        None if st.checking.is_some() => {
                            // Leaving stops it, but it was paid for.
                            let busy = st.checking.as_ref().is_some_and(|c| c.running.is_some());
                            let ask = busy || st.checking.as_ref().is_some_and(|c| c.typing(&st.cards));
                            let sure = st.leaving && ask;
                            let b = ui.button(if sure { RichText::new(t(if busy { "Stop the check?" } else { "Leave without your answers?" })).color(ORANGE) } else { t("Back").into() });
                            if b.clicked() && (sure || !ask) {
                                (st.checking, st.leaving) = (None, false);
                                st.refresh();
                            } else if b.clicked() {
                                st.leaving = true;
                            } else if b.clicked_elsewhere() {
                                st.leaving = false;
                            }
                        }
                        None if st.import.is_some() => {
                            let left = st.import.as_ref().is_some_and(Importing::undecided);
                            let sure = st.leaving && left;
                            let b = ui.button(if sure { RichText::new(t("Discard the drafts?")).color(ORANGE) } else { t("Back").into() });
                            if b.clicked() && (sure || !left) {
                                (st.import, st.leaving) = (None, false);
                                st.refresh();
                            } else if b.clicked() {
                                st.leaving = true;
                            } else if b.clicked_elsewhere() {
                                st.leaving = false;
                            }
                        }
                        None if st.looking.is_some() => {
                            if ui.button(t("Back")).clicked() {
                                st.looking = st.looking.flatten().map(|_| None);
                                (st.deleting, st.past_problem) = (false, None);
                            }
                        }
                        None if st.facts.open => {
                            if ui.button(t("Back")).clicked() {
                                st.facts.close();
                            }
                        }
                        None => {}
                        Some(Phase::Ended(_)) => {
                            if ui.button(t("New Interview")).on_hover_text(t("Clears this one's text. The next one needs its own consent.")).clicked() {
                                st.again();
                            }
                        }
                        Some(Phase::Stopping) => {
                            ui.add_enabled(false, Button::new(t("End")));
                        }
                        Some(_) => {
                            if ui.button(t("End")).clicked()
                                && let Some(l) = &st.live
                            {
                                l.stop();
                            }
                        }
                    }
                    // What the button leaves, in two lines if one is too short.
                    if let Some(log) = &log {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| status(ui, log));
                    }
                });
            });
        });
    if log.as_ref().is_some_and(|l| l.phase != Phase::Listening) {
        st.marking = None;
    }
    if log.is_none() && noticed(ui, st) {
        return;
    }
    // A practice that was being thought of doesn't begin behind another page.
    if log.is_some() || st.import.is_some() || st.looking.is_some() || st.checking.is_some() || st.facts.open {
        (st.asking, st.trial) = (None, None);
    }
    match &log {
        _ if st.marking.is_some() => marking(ui, st),
        Some(log) => running(ui, st, log),
        None if st.checking.is_some() => checking(ui, st),
        None if st.import.is_some() => importing(ui, st),
        None if st.looking.is_some() => saved(ui, st),
        None if st.facts.open => {
            st.facts.free = st.backend.is_some();
            body(ui, "facts", |ui| facts_view::list(ui, &mut st.facts, &st.cards));
        }
        None => prepare(ui, st),
    }
}

/// Whether they have agreed, as far as the window goes: one of a script only asks if
/// it is told to.
fn to_ask() -> Now {
    if super::scripted() && notice::made_up().is_none() { Now::Agreed } else { notice::now() }
}

/// The privacy notice and the terms, in place of all else: then it returns true. Or that
/// nothing goes without them.
fn noticed(ui: &mut Ui, st: &mut State) -> bool {
    let now = to_ask();
    let Some(shown) = &mut st.notice else {
        if now != Now::Agreed {
            let frame = egui::Frame::NONE.fill(theme::pal(ui).sidebar).inner_margin(Margin { left: 16, right: 16, top: 4, bottom: 8 });
            if egui::Panel::top("interview-notice").frame(frame).show(ui, |ui| notice_view::strip(ui, now)).inner {
                st.notice = Some(Default::default());
            }
        }
        return false;
    };
    // They agreed to these, and it is used: nothing has changed.
    let now = if now == Now::Agreed { Now::Ask { again: false } } else { now };
    let real = notice::real();
    match notice_view::page(ui, shown, now, &real.texts()) {
        Some(notice_view::Click::Agree) => {
            let signed_in = st.backend.as_ref().filter(|b| b.account().signed_in());
            match real.agree(shown.ticked, signed_in.is_some()) {
                Ok(()) => {
                    if let Some(b) = signed_in {
                        b.tell_agreed();
                    }
                    st.notice = None;
                    st.refresh();
                }
                Err(e) => {
                    eprintln!("rec: agreement.json can't be written: {e:#}");
                    shown.unsaved = true;
                }
            }
        }
        Some(notice_view::Click::NotNow) => st.notice = None,
        None => {}
    }
    true
}

fn status(ui: &mut Ui, log: &Log) {
    let gray = theme::pal(ui).secondary;
    let (text, color) = match &log.phase {
        Phase::Starting => (t("Starting…").to_string(), gray),
        Phase::Downloading => (t("Downloading Apple's speech model…").to_string(), gray),
        Phase::Listening => {
            let s = log.since.map_or(0, |s| s.elapsed().as_secs());
            ui.ctx().request_repaint_after(Duration::from_millis(500));
            (tf("● Listening  {}", &[&format!("{}:{:02}", s / 60, s % 60)]), GREEN)
        }
        Phase::Stopping => (t("Stopping…").to_string(), gray),
        Phase::Ended(None) => (t("Ended").to_string(), gray),
        Phase::Ended(Some(_)) => (t("Stopped by a problem").to_string(), ORANGE),
    };
    ui.add(Label::new(RichText::new(text).font(theme::semibold(SECONDARY + 1.0)).color(color)).wrap());
}

/// For whatever the window asks Claude itself.
fn prep(backend: &Option<Backend>) -> Setup {
    backend.as_ref().map_or_else(|| Setup::of(Kind::Prep), |b| Setup::through(b, Kind::Prep))
}

/// What it says before they press it. The first of `says` has a place for what it
/// costs at most, after those for `args`; the second has none, for when it is
/// `free`, as it isn't their money.
/// Then it also says which way it goes: see `by_way`.
fn priced(free: bool, says: [&str; 2], args: &[&dyn std::fmt::Display], most: impl FnOnce() -> f64) -> String {
    if free {
        return by_way(true, &tf(says[1], args));
    }
    let most = format!("{:.2}", most() + 0.005);
    tf(says[0], &[args, &[&most]].concat())
}

/// Not in a window of a script: see `scripted`.
fn ask_for_mic() {
    if !super::scripted() {
        tcc::request_all(false, true, false, Duration::ZERO);
    }
}

/// What says that something goes to Claude, and with a service (`free`) that this has
/// it on the way.
fn by_way(free: bool, says: &str) -> String {
    let by = if free { t("It goes to OpenWhy's service first, then to Claude. The service doesn't keep your questions, answers or resume.") } else { return says.into() };
    [says, by].join(if says.ends_with('。') { "" } else { " " })
}

/// Why there is no answer. What the service is about says all of it.
fn silent(why: &str) -> String {
    if Trouble::says(why) { t(why).into() } else { tf("Claude didn't answer: {}", &[&t(why)]) }
}

/// What is missing for Claude to be asked.
fn to_start(st: &State) -> &'static str {
    if st.backend.is_some() { "To start, sign in above." } else { "To start, save a Claude API key above." }
}

/// `id`: what is shown, each with its own scroll position.
fn body(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut Ui)) {
    let p = theme::pal(ui);
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(p.sidebar)).show(ui, |ui| {
        ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
            egui::Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 0, bottom: 16 }).show(ui, add);
        });
    });
}

/// A heading above a card.
fn heading(ui: &mut Ui, title: &str) {
    ui.add_space(16.0);
    ui.label(RichText::new(t(title)).font(theme::semibold(BODY)));
    ui.add_space(6.0);
}

/// Practice for this job, with Claude's questions.
fn practicing(ui: &mut Ui, st: &mut State) {
    heading(ui, "Practice first");
    let now = st.asking.as_ref().map(Running::now);
    let mut problem = None;
    match &now {
        Some((q, import::State::Done(_))) if !q.is_empty() => {
            st.asking = None;
            st.practice(q.clone(), true);
            return;
        }
        Some((_, import::State::Done(_))) => problem = Some(t("Claude had no questions. Try again.").to_string()),
        Some((_, import::State::Failed(e))) => problem = Some(silent(e)),
        _ => {}
    }
    let working = matches!(now, Some((_, import::State::Working)));
    let cards = st.facts.cards(&st.cards, &st.job).iter().any(|c| !c.points.trim().is_empty());
    let some = !st.job.trim().is_empty() || cards;
    w::card(ui, |ui| {
        w::row(ui, "A short interview for this job", |ui| {
            if working {
                if ui.button(t("Cancel")).clicked() {
                    st.asking = None;
                }
            } else if ui.add_enabled(some && st.has_key, Button::new(t("Practice"))).clicked() {
                if tcc::mic_status() != Status::Granted {
                    ask_for_mic();
                }
                st.asking = Some(practice::questions(prep(&st.backend).for_a_practice(), &st.facts.material(&st.cards, &st.job), &st.job, st.lang, Arc::new(super::wake)));
            }
        });
        if working {
            ui.label(RichText::new(t("Claude is thinking of questions…")).size(SECONDARY + 1.0).color(theme::accent()));
        } else {
            let says = [
                "Claude thinks of {} questions, this Mac says them aloud, and you answer. The questions cost at most US${}; suggestions while you practice cost what they do in an interview.",
                "Claude thinks of {} questions, this Mac says them aloud, and you answer.",
            ];
            let cost = || practice::most(&st.facts.cards(&st.cards, &st.job), &st.job, st.lang);
            let what = match st.backend.is_some() {
                false => priced(false, says, &[&practice::QUESTIONS], cost),
                // What is below says which way it goes, unless there will be no score.
                true => by_way(matches!(tcc::mic_status(), Status::Denied | Status::Restricted), &tf(says[1], &[&practice::QUESTIONS])),
            };
            w::hint(ui, &what);
        }
        score_view::ahead(ui, tcc::mic_status(), &st.job, st.backend.is_some());
        w::divider(ui);
        voicing(ui, st);
        // Why it can't start, or what will be missing.
        let why = if !st.has_key {
            to_start(st)
        } else if !some {
            "To start, paste the job above or add an experience card below."
        } else if !cards {
            "Without experience cards there are questions and a review, but no suggestions."
        } else {
            ""
        };
        if !why.is_empty() {
            ui.add(Label::new(RichText::new(t(why)).size(SECONDARY + 1.0).color(ORANGE)).wrap());
        }
        if let Some(e) = &problem {
            ui.add(Label::new(RichText::new(e).size(SECONDARY + 1.0).color(ORANGE)).wrap());
        }
    });
}

/// A voice's name, and how good it is.
fn voice_name(v: &Voice, lang: Lang) -> String {
    let name = tf(match v.quality() {
        3 => "{} (Premium)",
        2 => "{} (Enhanced)",
        _ => "{} (plain)",
    }, &[&t(v.name())]);
    if v.lang == lang.locale() { name } else { [&name, "·", &v.lang].join(" ") }
}

/// Another voice had to step in.
fn changed_voice(c: &voice::Changed, lang: Lang) -> String {
    let now = c.to.as_ref().map_or_else(|| t("The Mac's own voice").to_string(), |v| voice_name(v, lang));
    match &c.from {
        Some(v) => tf("{} didn't answer. This is another voice: {}", &[&voice_name(v, lang), &now]),
        None => tf("The voice didn't answer. This is another one: {}", &[&now]),
    }
}

/// Who asks the questions, and how they speak.
fn voicing(ui: &mut Ui, st: &mut State) {
    if let Some(v) = st.finding.as_ref().and_then(|r| r.try_recv().ok()) {
        (st.voices, st.finding) = (v, None);
    }
    let lang = st.lang;
    let all = voice::choices(&st.voices, lang);
    let mut say = st.prefs.say.clone();
    let auto = match all.first() {
        Some(v) => tf("Best one here: {}", &[&voice_name(v, lang)]),
        None => t(if st.finding.is_some() { "Looking for voices…" } else { "The Mac's own voice" }).into(),
    };
    let now = say.chosen(&all, lang).cloned();
    let label = 76.0;
    w::field(ui, "Voice", label, |ui| {
        let shown = now.as_ref().map_or(auto.clone(), |v| voice_name(v, lang));
        egui::ComboBox::from_id_salt("voice").width(ui.available_width()).wrap().icon(w::popup_chevrons).selected_text(shown).show_ui(ui, |ui| {
            ui.set_max_width(320.0);
            if ui.add(Button::selectable(now.is_none(), auto.as_str()).truncate()).clicked() {
                *say.picked(lang) = None;
            }
            for v in &all {
                if ui.add(Button::selectable(now.as_ref() == Some(v), voice_name(v, lang)).truncate()).clicked() {
                    *say.picked(lang) = Some(v.id.clone());
                }
            }
        });
    });
    w::field(ui, "Speed", label, |ui| ui.push_id("pace", |ui| w::segmented(ui, &mut say.pace, &PACES)));
    w::field(ui, "Manner", label, |ui| ui.push_id("tone", |ui| w::segmented(ui, &mut say.tone, &TONES)));
    if say != st.prefs.say {
        // What is being said is no longer what they picked.
        (st.trial, st.prefs.say) = (None, say);
        if !st.locked {
            st.prefs.save(&Prefs::path());
        }
    }
    let end = st.trial.as_ref().and_then(Trial::end);
    let on = st.trial.is_some() && end.is_none();
    if ui.button(t(if on { "Stop" } else { "Hear It" })).clicked() {
        st.trial = (!on).then(|| Trial::start(st.prefs.say.clone(), lang, Arc::new(super::wake)));
    } else if let Some(Some(e)) = end {
        ui.add(Label::new(RichText::new(tf("The voice can't be heard: {}", &[&e])).size(SECONDARY + 1.0).color(ORANGE)).wrap());
    }
    if let Some(c) = st.trial.as_ref().and_then(Trial::changed) {
        ui.add(Label::new(RichText::new(changed_voice(&c, lang)).size(SECONDARY + 1.0).color(ORANGE)).wrap());
    }
    if st.finding.is_none() && all.first().is_none_or(|v| v.quality() < 2) {
        w::hint(ui, "This Mac only has a plain voice, which sounds like a machine. For a natural one, open System Settings > Accessibility > Spoken Content > System voice, choose Manage Voices and download one marked Premium or Enhanced. OpenWhy can't download it for you, but uses it once it is there: open this window again.");
    }
}

/// Deleting can't be undone: a second click.
fn delete_button(ui: &mut Ui, sure: &mut bool, text: &str, really: &str) -> bool {
    let b = ui.button(if *sure { RichText::new(t(really)).color(ORANGE) } else { t(text).into() });
    let yes = b.clicked() && *sure;
    if b.clicked() {
        *sure = !*sure;
    } else if b.clicked_elsewhere() {
        *sure = false;
    }
    yes
}

fn past_title(p: &Past) -> String {
    match (p.title.is_empty(), p.practice) {
        (true, true) => t("Practice interview").into(),
        (true, false) => t("Interview").into(),
        (false, true) => tf("{} (practice)", &[&p.title]),
        (false, false) => p.title.clone(),
    }
}

/// The interviews saved on this Mac, or one of them.
fn saved(ui: &mut Ui, st: &mut State) {
    let one = st.looking.flatten().and_then(|i| st.past.0.get(i).cloned());
    body(ui, ("past", st.looking), |ui| {
        ui.add_space(14.0);
        if let Some(e) = &st.past_problem {
            ui.add(Label::new(RichText::new(tf("It couldn't be deleted: {}", &[e])).size(SECONDARY + 1.0).color(ORANGE)).wrap());
        }
        let Some((path, p)) = one else {
            st.facts.along = None;
            let mut open = None;
            for (i, (_, p)) in st.past.0.iter().enumerate() {
                w::card(ui, |ui| {
                    ui.add(Label::new(RichText::new(past_title(p)).font(theme::semibold(BODY))).wrap());
                    ui.allocate_ui_with_layout(vec2(ui.available_width(), 26.0), Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t("View")).clicked() {
                            open = Some(i);
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            let text = format!("{} · {}", p.date(), tf("{} min", &[&p.secs.div_ceil(60).to_string()]));
                            let color = if p.is_old() { ORANGE } else { theme::pal(ui).secondary };
                            ui.add(Label::new(RichText::new(text).size(SECONDARY + 1.0).color(color)).truncate());
                        });
                    });
                });
                ui.add_space(8.0);
            }
            if open.is_some() {
                st.looking = Some(open);
            }
            if st.past.1 > 0 {
                w::hint(ui, &tf("{} can't be read. Delete All removes them too.", &[&st.past.1.to_string()]));
            }
            if st.past.0.is_empty() && st.past.1 == 0 {
                w::hint(ui, "Nothing is saved.");
                return;
            }
            let mut sure = st.deleting;
            if delete_button(ui, &mut sure, "Delete All…", "Delete all for good?") {
                st.delete(None);
                return;
            }
            st.deleting = sure;
            if sure {
                facts_view::stays(ui, &st.facts, None);
            }
            return;
        };
        ui.add(Label::new(RichText::new(past_title(&p)).font(theme::semibold(BODY + 1.0))).wrap());
        w::hint(ui, &p.date());
        ui.add_space(6.0);
        let mut on = st.facts.along == Some((p.at, p.practice));
        let its = facts_view::also(ui, &st.facts, p.at, p.practice, &mut on);
        st.facts.along = on.then_some((p.at, p.practice));
        let mut sure = st.deleting;
        if delete_button(ui, &mut sure, "Delete…", "Delete for good?") {
            st.delete(Some(&path));
            if st.past_problem.is_none() {
                st.looking = Some(None);
                if !its.is_empty() {
                    st.past_problem = st.facts.forget(&its);
                }
            }
            return;
        }
        st.deleting = sure;
        if sure && its.is_empty() {
            facts_view::stays(ui, &st.facts, Some((p.at, p.practice)));
        }
        ui.add_space(8.0);
        if let Some(s) = &p.score {
            score_view::show(ui, &score::State::Done(s.clone()), None, 0.0);
        }
        if let Some(r) = &p.review {
            label(ui, "Review");
            review_items(ui, r);
        }
        for l in &p.lines {
            ui.add_space(4.0);
            let me = l.who == Who::Me;
            ui.label(RichText::new(t(if me { "Me" } else { "Them" })).size(SECONDARY).color(if me { theme::accent() } else { theme::pal(ui).secondary }));
            ui.add(Label::new(RichText::new(&l.text).size(BODY)).wrap().selectable(true));
        }
    });
}

/// Whether the text of the interview that just ended is saved.
fn kept(ui: &mut Ui, st: &mut State, log: &Log) {
    let mut now = None;
    if let Some(e) = &st.past_problem {
        ui.add(Label::new(RichText::new(tf("It couldn't be deleted: {}", &[e])).size(SECONDARY + 1.0).color(ORANGE)).wrap());
    }
    if let Some(e) = &log.not_saved {
        ui.add(Label::new(RichText::new(tf("The text couldn't be saved: {}", &[e])).size(SECONDARY + 1.0).color(ORANGE)).wrap());
    }
    if let Some(path) = &log.saved {
        w::card(ui, |ui| {
            w::row(ui, "The text is saved on this Mac", |ui| {
                let mut sure = st.deleting;
                if delete_button(ui, &mut sure, "Delete…", "Delete for good?") {
                    st.delete(Some(path));
                    now = st.past_problem.is_none().then_some(None);
                } else {
                    st.deleting = sure;
                }
            });
            if st.deleting {
                facts_view::stays(ui, &st.facts, Some((log.at, log.practice.is_some())));
            }
        });
        ui.add_space(10.0);
    } else if log.practice.is_some() && !log.lines.is_empty() {
        w::card(ui, |ui| {
            w::row(ui, "Keep this practice on this Mac", |ui| {
                if ui.button(t("Save")).clicked() {
                    let path = past::new_path(&st.folder);
                    let r = past::save(&path, &log.past(past::title(&st.job), log.at));
                    if let Some(l) = &st.live {
                        l.log().not_saved = r.as_ref().err().map(|e| format!("{e:#}"));
                    }
                    now = Some(r.ok().map(|_| path));
                }
            });
        });
        ui.add_space(10.0);
    }
    if let (Some(to), Some(l)) = (now, &st.live) {
        l.log().saved = to;
        st.review_saved = false;
    }
    // With its review, once that is done.
    if !st.review_saved
        && let (Some(path), Some((r, import::State::Done(_)))) = (&log.saved, st.review.as_ref().map(Running::now))
    {
        if let (Err(e), Some(l)) = (past::reviewed(path, &r), &st.live) {
            l.log().not_saved = Some(format!("{e:#}"));
        }
        st.review_saved = true;
    }
}

/// Where a practice interview is.
fn question(ui: &mut Ui, st: &State, p: &practice::Shown) {
    let pal = theme::pal(ui);
    egui::Panel::top("interview-question").frame(egui::Frame::NONE.fill(pal.window).inner_margin(Margin::symmetric(16, 8))).show(ui, |ui| {
        let (n, of) = (p.at + 1, p.questions.len());
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 26.0), Layout::right_to_left(Align::Center), |ui| {
            if ui.button(t(if n < of { "Next Question" } else { "Finish" })).clicked()
                && let Some(l) = &st.live
            {
                l.next();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let text = tf("Practice: question {} of {}", &[&n.to_string(), &of.to_string()]);
                ui.add(Label::new(RichText::new(text).font(theme::semibold(SECONDARY + 1.0)).color(pal.secondary)).truncate());
            });
        });
        if let Some(q) = p.questions.get(p.at) {
            ScrollArea::vertical().id_salt(("question", p.at)).max_height(88.0).show(ui, |ui| {
                ui.add(Label::new(RichText::new(q).size(BODY)).wrap());
            });
        }
        if let Some(c) = &p.changed {
            ui.add(Label::new(RichText::new(changed_voice(c, st.lang)).size(SECONDARY).color(ORANGE)).wrap());
        }
    });
}

/// The score of a practice that is over; a real interview has none.
fn scored(ui: &mut Ui, st: &mut State, log: &Log) {
    if log.practice.is_none() {
        return;
    }
    let over = || score::Over { agreed: Agreed::practice(), log, job: &st.job };
    let backend = &st.backend;
    st.score.step(over(), || prep(backend), Arc::new(super::wake));
    let now = st.score.now();
    let more = if matches!(now, score::State::Failed(_)) { score::most(&over()) } else { 0.0 };
    if score_view::show(ui, &now, Some(st.score.cost()), st.backend.is_none().then_some(more)) {
        st.score.again();
    }
}

/// After an interview: how it went.
fn reviewed(ui: &mut Ui, st: &mut State, log: &Log) {
    let Some(r) = &st.review else {
        // Of a practice without an answer there is nothing to say.
        if !log.cloud || log.lines.is_empty() || log.practice.is_some() && !score::any_answer(log) {
            return;
        }
        w::card(ui, |ui| {
            w::row(ui, "How did each answer go?", |ui| {
                if ui.add_enabled(st.has_key, Button::new(t("Review"))).clicked() {
                    st.review = Some(review::start(prep(&st.backend), &log.lines, st.facts.anew(&st.cards, &st.job), &st.job, Arc::new(super::wake)));
                }
            });
            let cost = || review::most(&log.lines, &st.facts.cards(&st.cards, &st.job), &st.job);
            w::hint(ui, &priced(st.backend.is_some(), ["Sends the whole text and your cards to Claude. It costs at most US${}.", "Sends the whole text and your cards to Claude."], &[], cost));
        });
        ui.add_space(10.0);
        return;
    };
    let (r, state) = r.now();
    label(ui, "Review");
    review_items(ui, &r);
    match &state {
        import::State::Working => {
            ui.label(RichText::new(t("Claude is going through it…")).color(theme::accent()));
        }
        import::State::Done(true) if r.items.is_empty() => w::hint(ui, "Claude found no questions in the text."),
        import::State::Done(true) => {}
        import::State::Done(false) => w::hint(ui, "The answer was too long, so the last questions may be missing."),
        import::State::Failed(e) => {
            ui.add(Label::new(RichText::new(silent(e)).size(SECONDARY + 1.0).color(ORANGE)).wrap());
        }
    }
    if matches!(state, import::State::Failed(_)) && ui.button(t("Try Again")).clicked() {
        st.review = None;
    }
    ui.add_space(12.0);
}

fn review_items(ui: &mut Ui, r: &Review) {
    let p = theme::pal(ui);
    for i in &r.items {
        w::card(ui, |ui| {
            ui.add(Label::new(RichText::new(&i.question).font(theme::semibold(BODY + 1.0))).wrap());
            let missed: Vec<String> = i.missed.iter().map(|(text, card)| format!("{text}\n{}", tf("From: {}", &[card]))).collect();
            for (title, color, points) in [("Went well", GREEN, &i.good), ("Could be better", ORANGE, &i.better), ("You could have said", theme::accent(), &missed)] {
                if points.is_empty() {
                    continue;
                }
                ui.add_space(4.0);
                ui.label(RichText::new(t(title)).font(theme::semibold(SECONDARY)).color(color));
                for point in points {
                    ui.add(Label::new(RichText::new(point).size(BODY)).wrap());
                }
            }
        });
        ui.add_space(8.0);
    }
    if !r.next.is_empty() {
        w::card(ui, |ui| {
            ui.label(RichText::new(t("Practice next")).font(theme::semibold(BODY + 1.0)));
            for n in &r.next {
                bullet(ui, 24.0, RichText::new(n).size(BODY), |_| {});
            }
        });
        ui.add_space(8.0);
    }
    facts_view::not_sent(ui, r.private);
    if r.cut {
        w::hint(ui, "The interview was very long, so its beginning isn't in the review.");
    }
    if r.dropped > 0 {
        ui.label(RichText::new(tf("{} lines were left out: their numbers or cards don't exist.", &[&r.dropped.to_string()])).size(SECONDARY).color(p.secondary));
    }
}

fn prepare(ui: &mut Ui, st: &mut State) {
    let p = theme::pal(ui);
    egui::Panel::bottom("interview-start")
        .exact_size(64.0)
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(16, 10)))
        .show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let installing = super::updater::installing();
                let ready = st.consent.agreed().is_some() && !installing;
                let text = RichText::new(t("Start Listening")).font(theme::semibold(BODY));
                let text = if ready { text.color(Color32::WHITE) } else { text };
                let mut button = Button::new(text).min_size(vec2(120.0, 32.0));
                if ready {
                    button = button.fill(theme::accent());
                }
                if ui.add_enabled(ready, button).clicked() {
                    st.start(Source::System);
                }
                let why = if installing {
                    "Installing an update; OpenWhy reopens in a moment."
                } else if !ready {
                    "Turn on the first two to start."
                } else if !st.consent.suggestions {
                    "Only the text: cards stay hidden without consent to suggestions."
                } else {
                    "Listens to everything this Mac plays, so mute other sounds."
                };
                ui.add_space(8.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| w::hint(ui, why));
            });
        });
    body(ui, "prepare", |ui| {
        let mut editing = false;
        if st.past.0.len() + st.past.1 > 0 {
            heading(ui, "Past interviews");
            w::card(ui, |ui| {
                w::row(ui, &tf("{} saved on this Mac", &[&(st.past.0.len() + st.past.1).to_string()]), |ui| {
                    if ui.button(t("View")).clicked() {
                        st.looking = Some(None);
                    }
                });
                let old = st.past.0.iter().filter(|(_, p)| p.is_old()).count();
                if old > 0 {
                    let text = tf("{} are more than 30 days old. Delete what you no longer need.", &[&old.to_string()]);
                    ui.add(Label::new(RichText::new(text).size(SECONDARY + 1.0).color(ORANGE)).wrap());
                }
            });
        }
        editing |= this_job(ui, st);
        heading(ui, "What did they agree to this time?");
        w::card(ui, |ui| {
            let (c, free) = (&mut st.consent, st.backend.is_some());
            for (label, tip, on) in [
                ("AI-assisted notes and transcript (they were told)", "Only for key points, the transcript and a summary of the interview. It takes no part in the hiring decision.", &mut c.told),
                ("Turning their words into text", "Done on this Mac. The text is gone when you close it, unless you save it (last item).", &mut c.transcript),
                ("Suggestions during the interview", "Your own cards show up when they fit the question.", &mut c.suggestions),
                ("Sending the text to a cloud AI", "The latest words and your cards go to Claude, which picks your points. Needs suggestions too.", &mut c.cloud),
                ("Reading what they show on the screen", "Pictures of a window or area you choose go to Claude when you press the button. They aren't saved. Needs the cloud AI too.", &mut c.screen),
                ("Saving the text on this Mac", "For you to read again. Only on this Mac, not in Time Machine, until you delete it.", &mut c.keep),
            ] {
                let tip = by_way(free && ["Sending the text to a cloud AI", "Reading what they show on the screen"].contains(&label), t(tip));
                w::row(ui, label, |ui| w::switch(ui, on, true)).on_hover_text(&tip);
                w::hint(ui, &tip);
            }
        });
        if st.consent.cloud && !st.consent.suggestions {
            ui.add_space(6.0);
            w::hint(ui, "Claude stays off: turn on suggestions as well.");
        }
        if st.consent.agreed().is_some_and(|a| a.screen()) {
            st.guess();
            heading(ui, "What should Claude read on the screen?");
            w::card(ui, |ui| {
                if let Some(name) = ways(ui, st, ui.available_width()) {
                    long_name(ui, &name);
                }
                w::hint(ui, "During the interview press Read Screen or ⌃⌥S. You can change this then, too.");
            });
        }
        heading(ui, "What do they speak?");
        w::card(ui, |ui| {
            if w::segmented(ui, &mut st.lang, &LANGS) && !st.locked {
                st.prefs.lang = st.lang;
                st.prefs.save(&Prefs::path());
            }
            w::hint(ui, "Chinese also hears English words in between. For whole English sentences choose English. You can change it while they talk.");
        });
        heading(ui, "My own words");
        w::card(ui, |ui| {
            let mut on = st.prefs.mic;
            if w::row(ui, "Turn my microphone into text too", |ui| w::switch(ui, &mut on, true)).changed() {
                st.prefs.mic = on;
                if !st.locked {
                    st.prefs.save(&Prefs::path());
                }
                if on {
                    ask_for_mic();
                }
            }
            w::hint(ui, "Ticks off the points you've made. Works without headphones: what your loudspeakers play is left out.");
            if st.prefs.mic && matches!(tcc::mic_status(), Status::Denied | Status::Restricted) {
                ui.add(Label::new(RichText::new(t(NO_MIC)).size(SECONDARY + 1.0).color(ORANGE)).wrap());
            }
        });
        heading(ui, "Claude");
        claude(ui, st);
        practicing(ui, st);
        editing |= only_you(ui, st);
        still_open(ui, st);
        heading(ui, "My experience cards");
        w::hint(ui, "The card whose keywords come up shows its first three points. Use only what you really did.");
        ui.add_space(6.0);
        if let Some(e) = &st.problem {
            ui.add(Label::new(RichText::new(tf("The cards can't be read or saved: {}", &[e])).size(SECONDARY + 1.0).color(ORANGE)).wrap());
            ui.add_space(6.0);
        }
        let mut gone = None;
        ui.add_enabled_ui(!st.locked, |ui| {
            for (i, c) in st.cards.iter_mut().enumerate() {
                w::card(ui, |ui| {
                    let mut edit = |ui: &mut Ui, text: &mut String, hint: &str, rows: usize| {
                        let e = if rows > 1 { TextEdit::multiline(text).desired_rows(rows) } else { TextEdit::singleline(text) };
                        let r = ui.add(e.hint_text(t(hint)).char_limit(600).margin(vec2(8.0, 4.0)).desired_width(ui.available_width()));
                        st.unsaved |= r.changed();
                        editing |= r.has_focus();
                    };
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // It can't be undone: a second click.
                            let sure = st.removing == Some(i);
                            let b = ui.button(if sure { RichText::new(t("Remove?")).color(ORANGE) } else { t("Remove").into() });
                            if b.clicked() && sure {
                                gone = Some(i);
                            } else if b.clicked() {
                                st.removing = Some(i);
                            } else if sure && b.clicked_elsewhere() {
                                st.removing = None;
                            }
                            edit(ui, &mut c.title, "Title, such as Handling a complaint", 1);
                        });
                    });
                    edit(ui, &mut c.keywords, "Keywords, separated by commas", 1);
                    edit(ui, &mut c.points, "Points, one a line", cards::POINTS);
                    if coach::card_keeps_back(c) {
                        w::hint(ui, KEPT_BACK);
                    }
                    if !c.from.is_empty() {
                        w::hint(ui, &tf("From AI memory, which may be wrong: {}", &[&c.from]));
                    }
                    if !c.missing.is_empty() {
                        missing(ui, &c.missing);
                        if ui.button(t("I've Added These")).clicked() {
                            c.missing.clear();
                            st.unsaved = true;
                        }
                    }
                });
                ui.add_space(8.0);
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("Add Card")).clicked() {
                    st.cards.push(Card::default());
                }
                if ui.button(t("From a Resume or LinkedIn…")).clicked() {
                    st.import = Some(Importing::new(Into::Cards));
                }
                if ui.button(t("From an AI's Memory…")).clicked() {
                    st.import = Some(Importing::remembered());
                }
                if ui.button(t("Check My Material…")).clicked() {
                    st.checking = Some(Checking::new(""));
                }
            });
            let first = st.vet.findings.iter().filter(|f| f.first && f.done == Done::Open).count();
            if first > 0 {
                ui.label(RichText::new(tf("The last check left {} to settle first.", &[&first.to_string()])).size(SECONDARY + 1.0).color(ORANGE));
            }
        });
        if let Some(i) = gone {
            st.cards.remove(i);
            st.removing = None;
            st.unsaved = true;
        }
        facts_view::row(ui, &mut st.facts);
        // Once the typing in a field is done.
        if !editing {
            st.save();
        }
    });
}

/// The questions that only they can answer, one at a time: choices, a field and
/// the button that saves. Returns whether it is being typed in.
fn only_you(ui: &mut Ui, st: &mut State) -> bool {
    st.yours.poll();
    if let Some(y) = st.jump {
        ui.scroll_to_rect(egui::Rect::from_min_size(ui.cursor().min + vec2(0.0, y), vec2(1.0, 1.0)), Some(Align::Min));
    }
    heading(ui, "Six questions only you can answer");
    if yours::open(&st.cards).is_empty() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("All six are filled in")).size(SECONDARY + 1.0));
            st.unfolded ^= ui.button(t(if st.unfolded { "Less" } else { "Open to Change" })).clicked();
        });
        if !st.unfolded {
            return false;
        }
        ui.add_space(6.0);
    } else {
        st.unfolded = false;
    }
    warning(ui, &by_way(st.backend.is_some(), t("What you fill in here goes to Claude when you practice and in the interview.")));
    ui.add_space(8.0);
    making(ui, st);
    ui.add_space(8.0);
    let p = theme::pal(ui);
    let ask = st.yours.at;
    let n = ask as usize;
    let answered = yours::answer(ask, &st.cards).map(|c| c.points.trim().to_string());
    let mut typing = false;
    w::card(ui, |ui| {
        let mut to = None;
        // Over the question, where nothing moves them: whoever clicks on and
        // on hits nothing else.
        ui.horizontal(|ui| {
            ui.label(RichText::new(tf("Question {} of {}", &[&(n + 1).to_string(), &Ask::ALL.len().to_string()])).font(theme::semibold(SECONDARY + 1.0)).color(p.secondary));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut go = |there: bool, text: &str| ui.add_visible(there, Button::new(t(text)).min_size(vec2(68.0, 0.0))).clicked();
                if go(n + 1 < Ask::ALL.len(), if answered.is_some() { "Next" } else { "Skip" }) {
                    to = Some(n + 1);
                }
                if go(n > 0, "Previous") {
                    to = Some(n - 1);
                }
            });
        });
        ui.add(Label::new(RichText::new(t(ask.question())).font(theme::semibold(BODY + 2.0))).wrap());
        let mut pick = None;
        let now = st.yours.picked(ask);
        let mut choose = |ui: &mut Ui, this: Pick, text: &str, choice: Option<&Choice>| {
            if option(ui, (n, this), now == Some(this), text, choice) {
                pick = Some(this);
            }
        };
        let offer = st.yours.offer(ask);
        let theirs = matches!(offer, Offer::Choices(_));
        match offer {
            Offer::Choices(all) => {
                for (i, c) in all.iter().enumerate() {
                    choose(ui, Pick::Choice(i), c.text(), Some(c));
                    if c.more() {
                        ui.push_id(("whole", n, i), |ui| whole_text(ui, c, &mut st.reading));
                    }
                }
            }
            Offer::Directions(all) => {
                warning(ui, t("Not from what you gave: a direction only"));
                for (i, text) in all.iter().enumerate() {
                    choose(ui, Pick::Direction(i), t(text), None);
                }
            }
            Offer::Hints(all) => {
                ui.label(RichText::new(t("Only you know this one. Things to think about:")).size(SECONDARY + 1.0));
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for text in all {
                        bullet(ui, 20.0, RichText::new(t(text)).size(BODY).line_height(Some(20.0)), |_| {});
                    }
                });
            }
        }
        choose(ui, Pick::Own, t("Write It Myself"), None);
        let id = egui::Id::new(("yours", n));
        if let Some(pick) = pick {
            st.yours.pick(ask, pick);
            if pick == Pick::Own {
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
        let text = st.yours.field(ask, &st.cards);
        typing = ui.add(TextEdit::multiline(text).id(id).hint_text(t("Your answer: only what is true")).char_limit(600).desired_rows(3).margin(vec2(8.0, 4.0)).desired_width(ui.available_width())).has_focus();
        let some = text.chars().any(char::is_alphanumeric);
        let saved = answered.as_deref() == Some(text.trim());
        if st.yours.bare(ask) {
            warning(ui, t("Add a sentence about your own situation."));
        }
        if st.yours.gone(ask) {
            warning(ui, t("This sentence isn't in what you gave any more. Change it into your own words to save it."));
        }
        if saved {
            ui.label(RichText::new(t("Saved as an experience card")).font(theme::semibold(SECONDARY + 1.0)));
        }
        if st.another || st.cards.iter().filter(|c| Ask::of(c) == Some(ask)).count() > 1 {
            ui.add(Label::new(RichText::new(t("There is another card with this title. What shows here is the first one under “My experience cards”.")).size(SECONDARY + 1.0).color(p.text)).wrap());
        }
        let look = if theirs { "Please read what is around it, and make sure that you did this yourself." } else { "Write only what you really did." };
        ui.add(Label::new(RichText::new(t(look)).size(SECONDARY + 1.0).color(p.text)).wrap());
        let mut changed = large(ui, some && !saved && !st.locked && !st.yours.withdrawn(ask), true, "This Is True, Save It") && st.yours.save(ask, &mut st.cards);
        if changed {
            st.another = false;
        }
        if answered.is_some() && !st.locked && delete_button(ui, &mut st.deleting, "Delete This Answer", "Really Delete It?") && st.yours.remove(ask, &mut st.cards) {
            (changed, st.another) = (true, yours::answer(ask, &st.cards).is_some());
        }
        if let Some(to) = to {
            (st.yours.at, st.deleting, st.another, st.reading) = (Ask::ALL[to], false, false, None);
        }
        if changed {
            (st.unsaved, st.removing, typing) = (true, None, false);
        }
    });
    typing
}

/// Has Claude make choices from what they sent, at a price that is said first.
fn making(ui: &mut Ui, st: &mut State) {
    let Some(most) = st.yours.most() else {
        w::hint(ui, "To pick from sentences of your own, use “From an AI's Memory…” below first. OpenWhy forgets what you sent when it quits: after that, import it again.");
        return;
    };
    w::card(ui, |ui| {
        if st.yours.busy() {
            ui.label(RichText::new(t("Claude is making choices…")).size(SECONDARY + 1.0).color(theme::accent()));
            if ui.button(t("Cancel")).clicked() {
                st.yours.cancel();
            }
            return;
        }
        let again = Ask::ALL.iter().any(|a| matches!(st.yours.offer(*a), Offer::Choices(_)));
        // One question to Claude at a time.
        let ready = st.has_key && st.asking.is_none();
        if large(ui, ready, false, if again { "Make New Choices" } else { "Make Choices" }) {
            st.yours.make(Arc::new(super::wake));
        }
        let says = ["The text you looked over and sent goes to Claude once more. It costs at most US${}.", "The text you looked over and sent goes to Claude once more."];
        w::hint(ui, &priced(st.backend.is_some(), says, &[], || most));
        let why = if st.has_key { st.yours.problem().map(|e| tf("There are no new choices: {}", &[&t(e)])) } else { Some(t(to_start(st)).into()) };
        if let Some(why) = why {
            ui.add(Label::new(RichText::new(why).size(SECONDARY + 1.0).color(ORANGE)).wrap());
        }
    });
}

/// A large button; `main` is what to do next. True when clicked.
fn large(ui: &mut Ui, on: bool, main: bool, text: &str) -> bool {
    let words = RichText::new(t(text)).font(theme::semibold(BODY));
    let b = if on && main { Button::new(words.color(Color32::WHITE)).fill(theme::accent()) } else { Button::new(words) };
    // In a column its words would be at the left.
    ui.horizontal(|ui| ui.add_enabled(on, b.min_size(vec2(120.0, 32.0))).clicked()).inner
}

/// The whole text that is open, at one of the places of a choice.
struct Reading {
    places: Arc<[Place]>,
    at: usize,
    /// Not drawn yet: it starts where the sentence is.
    fresh: bool,
}

/// A part of a text around a sentence, to the letter, with that marked; and how
/// many letters are before it.
fn around(ui: &Ui, before: &str, sentence: &str, after: &str) -> (LayoutJob, usize) {
    let p = theme::pal(ui);
    let plain = TextFormat::simple(FontId::proportional(SECONDARY + 1.0), p.text);
    let mark = TextFormat { background: theme::accent().gamma_multiply(0.18), expand_bg: 0.0, ..TextFormat::simple(theme::semibold(BODY + 1.0), p.text) };
    // The line ends of Windows have a letter that can't be drawn.
    let [before, after] = [before, after].map(|s| s.replace('\r', ""));
    let mut job = LayoutJob::default();
    for (text, format) in [(before.as_str(), plain.clone()), (sentence, mark), (after.as_str(), plain)] {
        job.append(text, 0.0, format);
    }
    (job, before.chars().count())
}

/// The headings over a place.
fn headings<'a>(ui: &mut Ui, all: impl Iterator<Item = &'a str>) {
    for h in all {
        ui.add(Label::new(RichText::new(h).font(theme::semibold(SECONDARY + 1.0)).color(theme::pal(ui).text)).selectable(false).wrap());
    }
}

/// How much of its text is above what shows.
fn above(at: &Place) -> Option<String> {
    (at.above > 0).then(|| tf("More lines above: {}", &[&at.above.to_string()]))
}

/// The text that a place is from.
fn source(ui: &mut Ui, at: &Place) {
    ui.add(Label::new(RichText::new(tf("From: {}", &[&at.from])).size(SECONDARY).color(theme::pal(ui).secondary)).selectable(false).wrap());
}

/// A large card to pick, with the mouse or the keyboard; what they sent always
/// with what is around it. True when it is picked.
fn option(ui: &mut Ui, id: (usize, Pick), on: bool, text: &str, choice: Option<&Choice>) -> bool {
    let r = ui.scope_builder(egui::UiBuilder::new().id_salt(id).sense(Sense::click()), |ui| {
        let (p, r) = (theme::pal(ui), ui.response());
        let fill = if on { theme::accent().gamma_multiply(0.12) } else if r.hovered() { p.hover } else { p.control };
        let line = if on || r.has_focus() { egui::Stroke::new(2.0, theme::accent()) } else { egui::Stroke::new(1.0, p.separator) };
        egui::Frame::new().fill(fill).stroke(line).corner_radius(8).inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let Some(c) = choice else {
                ui.add(Label::new(RichText::new(text).font(theme::semibold(BODY + 1.0)).color(p.text)).selectable(false).wrap());
                return;
            };
            let at = &c.places[0];
            headings(ui, at.farther());
            if let Some(more) = above(at) {
                ui.add(Label::new(RichText::new(more).size(SECONDARY).color(p.secondary)).selectable(false).wrap());
            }
            ui.add(Label::new(around(ui, at.before(), text, at.after()).0).selectable(false).wrap());
            source(ui, at);
            if c.places.len() > 1 {
                ui.add(Label::new(RichText::new(tf("It is in your texts {} times", &[&c.places.len().to_string()])).font(theme::semibold(SECONDARY + 1.0)).color(p.text)).selectable(false).wrap());
            }
        });
    });
    r.response.widget_info(|| {
        let said = choice.map_or(text.to_string(), |c| {
            let at = &c.places[0];
            at.farther().map(str::to_string).chain(above(at)).chain([at.whole[at.near.clone()].to_string()]).collect::<Vec<_>>().join("\n")
        });
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, said)
    });
    r.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The button that opens all of the text that a choice is from, one place after
/// the other, and that text. It picks nothing.
fn whole_text(ui: &mut Ui, c: &Choice, reading: &mut Option<Reading>) {
    let open = reading.as_mut().filter(|r| Arc::ptr_eq(&r.places, &c.places));
    let clicked = ui.button(t(if open.is_some() { "Close the Whole Text" } else { "See the Whole Text" })).clicked();
    let Some(r) = open else {
        if clicked {
            *reading = Some(Reading { places: c.places.clone(), at: 0, fresh: true });
        }
        return;
    };
    if c.places.len() > 1 {
        ui.label(RichText::new(tf("Place {} of {}", &[&(r.at + 1).to_string(), &c.places.len().to_string()])).font(theme::semibold(SECONDARY + 1.0)));
        let now = r.at;
        ui.horizontal(|ui| {
            let mut go = |there: bool, text: &str, to: usize| {
                if ui.add_enabled(there, Button::new(t(text))).clicked() {
                    (r.at, r.fresh) = (to, true);
                }
            };
            go(now > 0, "Previous Place", now.saturating_sub(1));
            go(now + 1 < c.places.len(), "Next Place", now + 1);
        });
    }
    let at = &c.places[r.at];
    headings(ui, at.headings());
    source(ui, at);
    let p = theme::pal(ui);
    egui::Frame::new().stroke(egui::Stroke::new(1.0, p.separator)).corner_radius(8).inner_margin(Margin::same(8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let (mut job, before) = around(ui, &at.whole[..at.at.start], at.text(), &at.whole[at.at.end..]);
        // Beside it is the bar.
        job.wrap.max_width = ui.available_width() - 12.0;
        let text = ui.fonts_mut(|f| f.layout_job(job));
        let mut area = ScrollArea::vertical().id_salt("text").min_scrolled_height(300.0).max_height(300.0).auto_shrink([false, true]);
        if std::mem::take(&mut r.fresh) {
            area = area.vertical_scroll_offset((text.pos_from_cursor(egui::text::CCursor::new(before + 1)).top() - 120.0).max(0.0));
        }
        area.show(ui, |ui| ui.add(Label::new(text).selectable(false)));
    });
    if clicked {
        *reading = None;
    }
}

/// How many of them are still open, before it starts. It never holds it up.
fn still_open(ui: &mut Ui, st: &State) {
    let n = yours::open(&st.cards).len();
    if n > 0 {
        ui.add_space(8.0);
        warning(ui, &tf("{} of the six questions only you can answer are still open. You can start anyway.", &[&n.to_string()]));
    }
}

/// Under a card or a job that something is taken out of before it goes.
const KEPT_BACK: &str = "Some of this looks like a password or private details. That part isn't sent to the AI.";

/// What this interview is for: an address, the job's text or just its name.
/// Returns whether it is being typed in.
fn this_job(ui: &mut Ui, st: &mut State) -> bool {
    heading(ui, "This interview (optional)");
    let mut editing = false;
    ui.add_enabled_ui(!st.locked, |ui| {
        w::card(ui, |ui| {
            ScrollArea::vertical().id_salt("job").max_height(120.0).show(ui, |ui| {
                let r = ui.add(TextEdit::multiline(&mut st.job).hint_text(t("The job's address, description or just its title")).char_limit(takes(ui, cards::JOB_ROOM)).desired_rows(3).margin(vec2(8.0, 4.0)).desired_width(ui.available_width()));
                if r.changed() {
                    if st.job.chars().count() > cards::JOB_ROOM {
                        st.job = job_in_room(&st.job);
                    }
                    (st.job_unsaved, st.page.problem) = (true, None);
                    st.page.typed = Some(Instant::now());
                }
                editing = r.has_focus();
            });
            // A page is read once the typing stops.
            if let Some(at) = st.page.typed {
                let left = TYPING.saturating_sub(at.elapsed());
                if left.is_zero() {
                    st.page.typed = None;
                    st.read_job();
                } else {
                    ui.ctx().request_repaint_after(left);
                }
            }
            st.take_page();
            if st.page.reading.is_some() {
                ui.label(RichText::new(t("Reading the page. Wait for it before you start.")).size(SECONDARY + 1.0).color(theme::accent()));
            } else if let Some(e) = &st.page.problem {
                ui.add(Label::new(RichText::new(t(e)).size(SECONDARY + 1.0).color(ORANGE)).wrap());
            }
            if coach::job_keeps_back(&st.job) {
                w::hint(ui, KEPT_BACK);
            }
            w::hint(ui, &by_way(st.backend.is_some(), t("Claude gets it along with each question, so answers fit this job. It is never taken for your own experience.")));
            ui.horizontal(|ui| {
                if ui.button(t("From a File…")).clicked() {
                    st.import = Some(Importing::new(Into::Job));
                }
                if !st.job.is_empty() && ui.button(t("Clear")).clicked() {
                    st.job.clear();
                    (st.page, st.job_unsaved) = (JobPage::default(), true);
                }
            });
        });
    });
    editing
}

/// What would make a card stronger.
fn missing(ui: &mut Ui, what: &[String]) {
    ui.label(RichText::new(t("They may ask about this. Add it if you know:")).size(SECONDARY + 1.0).color(ORANGE));
    for m in what {
        ui.add(Label::new(RichText::new(format!("• {m}")).size(SECONDARY + 1.0)).wrap());
    }
}

/// Where a resume or a job is: a file or a public page.
fn whereabouts(ui: &mut Ui, i: &mut Importing) {
    let job = i.to == Into::Job;
    heading(ui, if job { "Where is the job description?" } else { "Where is your experience?" });
    w::card(ui, |ui| {
        let busy = i.reading.is_some();
        w::row(ui, "PDF, Word or text file", |ui| {
            if ui.add_enabled(!busy, Button::new(t("Choose File…"))).clicked()
                && let Some(f) = rfd::FileDialog::new().add_filter("PDF, Word, TXT", &["pdf", "docx", "doc", "rtf", "odt", "txt", "md"]).pick_file()
            {
                i.read(move || import::read_file(&f));
            }
        });
        w::divider(ui);
        let linkedin = import::is_linkedin(&i.address);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ok = !busy && !i.address.trim().is_empty();
                let text = if linkedin { "Open LinkedIn" } else { "Read Page" };
                if ui.add_enabled(ok, Button::new(t(text))).clicked() {
                    let a = i.address.trim().to_string();
                    if linkedin {
                        super::macos::open_url(&if a.contains("://") { a } else { format!("https://{a}") });
                    } else {
                        i.read(move || import::read_url(&a));
                    }
                }
                ui.add(TextEdit::singleline(&mut i.address).hint_text(t("Address of a public page, or your LinkedIn")).char_limit(1000).margin(vec2(8.0, 4.0)).desired_width(ui.available_width()));
            });
        });
        if linkedin && job {
            w::hint(ui, "LinkedIn doesn't let apps read its pages. Copy the job's text there and paste it below.");
        } else if linkedin {
            w::hint(ui, "LinkedIn doesn't let apps read profiles. On your profile choose Resources (or More), then Save to PDF, and choose that file here.");
        }
    });
}

/// Beside the files and beside the button: where they look. True: they don't
/// want to wait.
fn busy(ui: &mut Ui) -> bool {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(14.0));
        ui.add(Label::new(RichText::new(t("Looking for what may be secret or private. You can send it once that is done.")).size(SECONDARY + 1.0)).wrap());
    });
    ui.add_space(4.0);
    ui.button(t("Cancel")).clicked()
}

/// From a file, page or pasted text to cards, or to the job.
fn importing(ui: &mut Ui, st: &mut State) {
    let Some(mut i) = st.import.take() else { return };
    i.poll();
    let mut over = false;
    let job = i.to == Into::Job;
    let last = i.memory.as_ref().is_some_and(|m| m.goes.is_some());
    body(ui, ("import", i.drafts.is_some(), last), |ui| {
        let problem = |ui: &mut Ui, text: &str| {
            ui.add_space(6.0);
            ui.add(Label::new(RichText::new(text).size(SECONDARY + 1.0).color(ORANGE)).wrap());
        };
        if i.drafts.is_some() {
            // What they just sent, and only that, may make choices as well.
            if let Some(m) = &i.memory {
                st.yours.approve(&m.parts);
            }
            drafts(ui, st, &mut i, &mut over);
            return;
        }
        if last {
            goes(ui, st.has_key, st.backend.is_some(), &mut i);
            return;
        }
        let mut cancel = false;
        if let Some(m) = &mut i.memory {
            remembered(ui, m);
        } else {
            whereabouts(ui, &mut i);
        }
        if i.memory.as_ref().is_some_and(|m| m.scan.is_some()) {
            ui.add_space(6.0);
            cancel = busy(ui);
        }
        if i.reading.is_some() || i.memory.as_ref().is_some_and(|m| m.reading.is_some()) {
            ui.add_space(6.0);
            w::hint(ui, "Reading…");
        }
        if i.memory.is_none() && let Some(e) = &i.problem {
            problem(ui, t(e));
        }
        heading(ui, "The text");
        let room = if job { cards::JOB_ROOM } else { import::ROOM };
        if let Some(m) = &mut i.memory {
            noted(ui, m);
        } else {
            w::card(ui, |ui| {
                ScrollArea::vertical().id_salt("text").max_height(260.0).show(ui, |ui| {
                    ui.add(TextEdit::multiline(&mut i.text).hint_text(t("Or paste it here")).char_limit(takes(ui, room)).desired_rows(8).margin(vec2(8.0, 4.0)).desired_width(ui.available_width()));
                });
                if let Some(n) = i.masked.filter(|n| *n > 0) {
                    w::hint(ui, &tf("Taken out: {} (e-mail, phone, birthday, ID or passport number, address, LinkedIn link, card number, password, key).", &[&n.to_string()]));
                }
                if i.cut || i.text.chars().count() > room {
                    problem(ui, &tf("Only the first {} letters are used.", &[&room.to_string()]));
                }
            });
        }
        ui.add_space(10.0);
        // Nothing is cut off here: what is too long has to be made shorter.
        let (enough, most) = match &mut i.memory {
            Some(m) => (m.seen().long <= room && m.seen().enough, m.seen().most),
            None => (enough(&i.text), import::most(&i.text, false)),
        };
        let main = |ui: &mut Ui, text: &str, on: bool| {
            let text = RichText::new(t(text)).font(theme::semibold(BODY));
            let b = if on { Button::new(text.color(Color32::WHITE)).fill(theme::accent()) } else { Button::new(text) };
            ui.add_enabled(on, b.min_size(vec2(120.0, 32.0))).clicked()
        };
        if job {
            if main(ui, "Use This Text", enough && !st.locked) {
                st.job = job_in_room(&i.text);
                st.job_unsaved = true;
                st.save();
                over = true;
            }
            return;
        }
        if i.memory.is_some() {
            w::hint(ui, "Nothing is sent yet: next you see the whole text as it would go.");
        } else {
            let says = ["Look it over first: the text above goes to Claude, which makes drafts of cards from it. It costs at most US${}.", "Look it over first: the text above goes to Claude, which makes drafts of cards from it."];
            w::hint(ui, &priced(st.backend.is_some(), says, &[], || most));
        }
        ui.add_space(6.0);
        if !st.has_key {
            problem(ui, t(if st.backend.is_some() { "Sign in first, or add the cards by hand." } else { "Save a Claude API key first, or add the cards by hand." }));
            ui.add_space(6.0);
        }
        // Where they look when they press it.
        if i.memory.is_some() && let Some(e) = &i.problem {
            problem(ui, t(e));
            ui.add_space(6.0);
        }
        let waits = i.memory.as_ref().is_some_and(Memory::busy);
        if i.memory.as_ref().is_some_and(|m| m.scan.is_some()) {
            cancel |= busy(ui);
            ui.add_space(6.0);
        }
        if cancel {
            i.cancel();
        }
        if main(ui, if i.memory.is_some() { "See All That Would Go" } else { "Send to Claude" }, enough && st.has_key && !waits) {
            i.send();
        }
        ui.add_space(6.0);
        // An AI's rules and settings are no material to check.
        if i.memory.is_some() {
            return;
        }
        if ui.add_enabled(enough, Button::new(t("Check My Material…"))).on_hover_text(t("Whether it is clear and agrees with your cards.")).clicked() {
            st.checking = Some(Checking::new(&i.text));
        }
    });
    if !over {
        st.import = Some(i);
    } else {
        st.refresh();
    }
}

/// The last page before an AI's memory goes to Claude: all of it, letter for
/// letter, and the button below its end.
fn goes(ui: &mut Ui, has_key: bool, free: bool, i: &mut Importing) {
    let p = theme::pal(ui);
    let Some(m) = &mut i.memory else { return };
    let Some(g) = &mut m.goes else { return };
    let problem = |ui: &mut Ui, text: &str| {
        ui.add_space(6.0);
        ui.add(Label::new(RichText::new(text).size(SECONDARY + 1.0).color(ORANGE)).wrap());
    };
    let warn = "OpenWhy's own check misses things, most of all names and illnesses in ordinary sentences, and details of family, colleagues, customers or patients. Please read it yourself.";
    let (whole, most) = g.whole();
    let long = whole.chars().count();
    let all: usize = g.parts.iter().filter(|p| !p.empty()).map(|p| p.chunks.len()).sum();
    heading(ui, "All that would go to Claude");
    w::hint(ui, &tf("{} letters in {} sections, nothing left out. Read down to the end. You can delete and change anything right here.", &[&long.to_string(), &all.to_string()]));
    warning(ui, t(warn));
    let (mut n, mut touched) = (0, false);
    for part in &mut g.parts {
        // What is empty doesn't go, and neither does its name.
        if !part.empty() {
            ui.add_space(12.0);
            ui.add(Label::new(RichText::new(format!("【{}】", part.label)).font(theme::semibold(SECONDARY + 1.0))).wrap());
        }
        let empty = part.empty();
        for c in &mut part.chunks {
            let letters = c.text.chars().count();
            if letters > 0 && !empty {
                n += 1;
                ui.add_space(6.0);
                ui.label(RichText::new(tf("Section {} of {}, {} letters", &[&n.to_string(), &all.max(n).to_string(), &letters.to_string()])).size(SECONDARY).color(p.secondary));
            }
            ui.add_space(4.0);
            // As high as its text: nothing is hidden in a field that scrolls.
            let id = egui::Id::new(("goes", c.id));
            if ui.add(TextEdit::multiline(&mut c.text).id(id).desired_rows(1).margin(vec2(8.0, 4.0)).desired_width(ui.available_width())).changed() {
                (c.text, touched) = (framed(&c.text), true);
            }
        }
    }
    if touched {
        g.odd = true;
        g.touched();
    }
    // What the field shows is what goes: plain at once, but never in the
    // middle of a word that an input method still spells.
    ui.input(|i| {
        for e in &i.events {
            match e {
                egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => g.spelling = !text.is_empty(),
                egui::Event::Ime(egui::ImeEvent::Commit(_)) => g.spelling = false,
                _ => {}
            }
        }
    });
    let focus = ui.memory(|m| m.focused());
    g.spelling &= g.parts.iter().flat_map(|p| &p.chunks).any(|c| focus == Some(egui::Id::new(("goes", c.id))));
    if g.odd && !g.spelling {
        g.odd = false;
        if g.parts.iter_mut().flat_map(|p| &mut p.chunks).fold(false, |any, c| made_plain(ui.ctx(), c) || any) {
            touched = true;
            g.touched();
            ui.ctx().request_repaint();
        }
    }
    ui.add_space(12.0);
    w::hint(ui, &priced(free, ["This is the end of the text. It costs at most US${}.", "This is the end of the text."], &[], || most));
    warning(ui, t(warn));
    if long > import::ROOM {
        problem(ui, &tf("It is {} letters long, and {} fit. Shorten it or take a file away before you send it: OpenWhy doesn't cut anything off.", &[&long.to_string(), &import::ROOM.to_string()]));
    }
    if let Some(e) = &i.problem {
        problem(ui, t(e));
    }
    let looking = g.looking.is_some();
    let mut cancel = false;
    if looking {
        ui.add_space(6.0);
        cancel = busy(ui);
    }
    ui.add_space(8.0);
    let (now, down) = ui.input(|i| (i.time, i.pointer.any_down()));
    // Never later than now, by whichever clock.
    let since = g.since.map_or(now, |s| s.min(now));
    g.since = Some(since);
    let on = has_key && g.armed && !g.odd && !looking && !touched && long <= import::ROOM && enough(&whole);
    let text = RichText::new(t("I've Looked It Over, Send")).font(theme::semibold(BODY));
    let b = if on { Button::new(text.color(Color32::WHITE)).fill(theme::accent()) } else { Button::new(text) };
    if ui.add_enabled(on, b.min_size(vec2(120.0, 32.0))).clicked() {
        i.problem = None;
        g.agree();
    }
    // From the next frame on: the end of a click that began too early is none.
    if !g.armed && !looking {
        g.armed = now - since >= CALM && !down;
        ui.ctx().request_repaint_after(Duration::from_secs_f64((since + CALM - now).clamp(0.02, CALM)));
    }
    ui.add_space(6.0);
    let back = ui.add_enabled(!looking, Button::new(t("Back to the Files and Texts"))).clicked();
    if cancel {
        i.cancel();
    } else if back {
        i.back();
    }
}

/// The text of a field as it goes, with the cursor between the same letters.
/// True if that changed anything.
fn made_plain(ctx: &egui::Context, c: &mut Chunk) -> bool {
    let plain = secrets::plain(&c.text);
    if plain == c.text {
        return false;
    }
    let id = egui::Id::new(("goes", c.id));
    if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, id)
        && let Some(mut range) = state.cursor.char_range()
    {
        for at in [&mut range.primary, &mut range.secondary] {
            let before: String = c.text.chars().take(at.index.0).collect();
            at.index.0 = secrets::plain(&before).chars().count();
        }
        state.cursor.set_char_range(Some(range));
        state.store(ctx, id);
    }
    c.text = plain;
    true
}

/// What a warning is written with, and on what: it has to be easy to read.
fn warning_colors(dark: bool) -> (Color32, Color32) {
    let fill = if dark { Color32::from_rgb(0x46, 0x36, 0x1c) } else { Color32::from_rgb(0xff, 0xf0, 0xd9) };
    (theme::palette(dark).text, fill)
}

/// The one sentence nobody should miss.
fn warning(ui: &mut Ui, text: &str) {
    let (color, fill) = warning_colors(ui.visuals().dark_mode);
    ui.add_space(6.0);
    let r = egui::Frame::new().fill(fill).corner_radius(CornerRadius::same(6)).inner_margin(Margin { left: 14, right: 10, top: 8, bottom: 8 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(Label::new(RichText::new(text).font(theme::semibold(SECONDARY + 2.0)).color(color)).wrap());
    });
    let mut bar = r.response.rect;
    bar.max.x = bar.min.x + 4.0;
    ui.painter().rect_filled(bar, CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }, ORANGE);
}

/// The texts from AI memory, each to look over and change, and what was taken
/// out of them.
fn noted(ui: &mut Ui, m: &mut Memory) {
    let p = theme::pal(ui);
    let problem = |ui: &mut Ui, text: &str| {
        ui.add_space(6.0);
        ui.add(Label::new(RichText::new(text).size(SECONDARY + 1.0).color(ORANGE)).wrap());
    };
    // Undo never brings back what was taken out: then it is another field.
    let field = |id: u64| egui::Id::new(("noted", id));
    let mut changed = false;
    let said = [
        "{} places can't be put back any more, as the text around them was changed. The file itself is as it was: you can read it again if you need them.",
        "{} places in what you pasted can't be put back any more, as the text around them was changed. There is no file of it: paste it again if you need them.",
    ];
    for (n, text) in m.lost.iter().zip(said).filter(|(n, _)| **n > 0) {
        warning(ui, &tf(text, &[&n.to_string()]));
        ui.add_space(8.0);
    }
    w::card(ui, |ui| {
        ui.label(RichText::new(t("An AI's answer from the web")).font(theme::semibold(SECONDARY + 1.0)));
        ScrollArea::vertical().id_salt("pasted").max_height(180.0).show(ui, |ui| {
            let id = field(m.notes.pasted.id);
            changed |= ui.add(TextEdit::multiline(&mut m.notes.pasted.text).id(id).hint_text(t("Paste it here")).char_limit(PASTE).desired_rows(4).margin(vec2(8.0, 4.0)).desired_width(ui.available_width())).changed();
        });
        if m.cut {
            problem(ui, &tf("What you pasted is too long: only the first {} letters are here, the rest is missing.", &[&PASTE.to_string()]));
        }
        let mut gone = None;
        for (n, f) in m.notes.files.iter_mut().enumerate() {
            w::divider(ui);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t("Take Away")).on_hover_text(t("Only from here. The file itself stays as it is.")).clicked() {
                        gone = Some(n);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(RichText::new(&f.label).font(theme::semibold(SECONDARY + 1.0))).wrap());
                    });
                });
            });
            if !f.about.is_empty() {
                ui.add(Label::new(RichText::new(tf("Project (stays on this Mac): {}", &[&f.about])).size(SECONDARY).color(p.secondary)).wrap());
            }
            ScrollArea::vertical().id_salt(("noted", &f.label)).max_height(180.0).show(ui, |ui| {
                let id = field(f.id);
                changed |= ui.add(TextEdit::multiline(&mut f.text).id(id).char_limit(PASTE).desired_rows(3).margin(vec2(8.0, 4.0)).desired_width(ui.available_width())).changed();
            });
        }
        if let Some(n) = gone {
            // Ticked again, it is read again.
            let read: Vec<usize> = m.picked.iter().copied().filter(|i| m.notes.has(&m.files[*i])).collect();
            m.change().remove(n);
            read.iter().filter(|i| !m.notes.has(&m.files[**i])).for_each(|i| {
                m.picked.remove(i);
            });
        }
        if changed {
            m.changed();
        }
        let long = m.seen().long;
        if long > import::ROOM {
            problem(ui, &tf("It is {} letters long, and {} fit. Shorten it or take a file away before you send it: OpenWhy doesn't cut anything off.", &[&long.to_string(), &import::ROOM.to_string()]));
        }
        if !m.notes.left.is_empty() {
            problem(ui, &tf("There was no room for these, so they weren't read: {}", &[&m.notes.left.join(", ")]));
        }
        if !m.notes.failed.is_empty() {
            problem(ui, &tf("These couldn't be read or are empty: {}", &[&m.notes.failed.join(", ")]));
        }
        warning(ui, t("OpenWhy can't tell what is a company secret, and may miss a key. Read it through and delete what must not leave this Mac."));
        let masked = m.seen().masked;
        if masked > 0 {
            w::hint(ui, &tf("Taken out: {} (e-mail, phone, birthday, ID number, address, LinkedIn link).", &[&masked.to_string()]));
        }
    });
    let seen = m.seen();
    let places = &seen.places;
    if places.is_empty() {
        return;
    }
    heading(ui, "Taken out as secret or private");
    w::card(ui, |ui| {
        w::hint(ui, &tf("{} places. OpenWhy takes out whole lines that look like a password, a key or private details. It misses some, so please read the text yourself. What is no secret can be put back, except real keys by their form and addresses with a password.", &[&places.len().to_string()]));
        if places.iter().any(|p| p.was.is_some()) && ui.button(t(if m.reveal { "Hide What It Was" } else { "Show What It Was" })).clicked() {
            m.reveal = !m.reveal;
        }
        // Where a name takes two lines, as many places show as elsewhere.
        let room = if ui.available_width() < 380.0 { 300.0 } else { 260.0 };
        ScrollArea::vertical().id_salt("places").max_height(room).show(ui, |ui| {
            for place in places.iter().take(m.listed) {
                w::divider(ui);
                let label = if place.label.is_empty() { t("an answer you pasted") } else { &place.label };
                ui.add(Label::new(RichText::new(tf("{}, line {}", &[&label, &place.line.to_string()])).size(SECONDARY).color(p.secondary)).wrap());
                ui.add(Label::new(RichText::new(&place.around).size(SECONDARY + 1.0)).wrap());
                let Some(was) = &place.was else {
                    ui.add(Label::new(RichText::new(t("A real key by its form, or an address with a password: it can't be put back.")).size(SECONDARY).color(p.secondary)).wrap());
                    continue;
                };
                if m.reveal {
                    let shown: String = was.chars().take(SHOWN).collect();
                    ui.add(Label::new(RichText::new(tf("It was: {}", &[&shown])).size(SECONDARY + 1.0).color(ORANGE)).wrap());
                    let all = was.chars().count();
                    if all > SHOWN {
                        w::hint(ui, &tf("Only the first {} of {} letters are shown.", &[&SHOWN.to_string(), &all.to_string()]));
                    }
                }
                if ui.push_id(place.id, |ui| ui.button(t("No Secret, Put It Back")).clicked()).inner {
                    m.change().restore(place.id);
                }
            }
        });
        let more = places.len().saturating_sub(m.listed);
        if more > 0 {
            w::divider(ui);
            w::hint(ui, &tf("{} more places aren't listed yet.", &[&more.to_string()]));
            if ui.button(t("Show More")).clicked() {
                m.listed += LISTED;
            }
        }
    });
}

/// The AI memory on this Mac to pick from, and how to get one from the web.
fn remembered(ui: &mut Ui, m: &mut Memory) {
    let p = theme::pal(ui);
    let busy = m.busy();
    heading(ui, "AI memory on this Mac");
    if m.files.is_empty() {
        w::card(ui, |ui| w::hint(ui, "Claude Code, Codex and Gemini have no memory files on this Mac. Ask an AI on the web instead, as described below."));
    } else {
        w::hint(ui, "Tick what is about your work. Only these files are read, and nothing in them is changed.");
        if m.more {
            let [files, entries] = [memory::MANY, memory::ENTRIES].map(|n| n.to_string());
            ui.add(Label::new(RichText::new(tf("There are too many files to list them all: at most {} files, from the first {} entries that were found. If one is missing, paste its text below.", &[&files, &entries])).size(SECONDARY + 1.0).color(ORANGE)).wrap());
        }
        ui.add_space(6.0);
        w::card(ui, |ui| {
            ScrollArea::vertical().id_salt("files").max_height(232.0).show(ui, |ui| {
                for (n, f) in m.files.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let read = m.notes.has(f);
                        let mut on = read || m.picked.contains(&n);
                        let ok = !f.too_big() && !read && !busy;
                        let mut changed = ui.add_enabled(ok, egui::Checkbox::without_text(&mut on)).changed();
                        let r = ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add(Label::new(RichText::new(&f.name).size(BODY)).selectable(false).wrap());
                            let kb = f.size.div_ceil(1000).to_string();
                            let size = tf(if f.too_big() { "{} KB, too big" } else { "{} KB" }, &[&kb]);
                            let mut about = [f.source().as_str(), &past::date(f.at), &size].join(" · ");
                            if read {
                                about = [t("Read, see below"), &about].join(" · ");
                            }
                            ui.add(Label::new(RichText::new(about).size(SECONDARY).color(p.secondary)).selectable(false).wrap());
                        });
                        // The words too, as anywhere on a Mac.
                        if ok && r.response.interact(Sense::click()).clicked() {
                            (on, changed) = (!on, true);
                        }
                        if changed && on {
                            m.picked.insert(n);
                        } else if changed {
                            m.picked.remove(&n);
                        }
                    });
                    ui.add_space(4.0);
                }
            });
            w::divider(ui);
            let chosen = m.chosen();
            if ui.add_enabled(!chosen.is_empty() && !m.busy(), Button::new(tf("Read What I Ticked ({})", &[&chosen.len().to_string()]))).clicked() {
                let (tx, rx) = channel();
                let room = import::ROOM.saturating_sub(m.seen().long);
                std::thread::spawn(move || {
                    let _ = tx.send(objc2::rc::autoreleasepool(|_| memory::read(&chosen, room)));
                    super::wake();
                });
                m.reading = Some(rx);
            }
        });
    }
    heading(ui, "AI on the web");
    w::card(ui, |ui| {
        w::hint(ui, "ChatGPT, Claude, Gemini and others keep what they remember on their own sites, where OpenWhy can't read it. Copy this prompt, paste it into a new chat there, then copy the answer and paste it into the text below.");
        ui.horizontal_wrapped(|ui| {
            if ui.button(t("Copy the Prompt")).clicked() {
                ui.ctx().copy_text(t(memory::PROMPT).into());
                m.copied = true;
            }
            if ui.button(t(if m.show { "Hide the Prompt" } else { "Show the Prompt" })).clicked() {
                m.show = !m.show;
            }
        });
        if m.copied {
            ui.label(RichText::new(t("Copied. Paste it into a chat with that AI.")).size(SECONDARY + 1.0).color(theme::accent()));
        }
        if m.show {
            ui.add(Label::new(RichText::new(t(memory::PROMPT)).size(SECONDARY).color(p.secondary)).wrap().selectable(true));
        }
    });
}

/// Claude's drafts, for the person to add or leave out one by one.
fn drafts(ui: &mut Ui, st: &mut State, i: &mut Importing, over: &mut bool) {
    let Some(f) = i.drafts.as_ref().map(Organizer::found) else { return };
    let p = theme::pal(ui);
    heading(ui, "Drafts of cards");
    w::hint(ui, "Add only what is true. You can change a card after adding it.");
    if i.memory.is_some() {
        ui.add(Label::new(RichText::new(t("These come from AI memory, which may be wrong or about someone else. Compare each one with what really happened.")).size(SECONDARY + 1.0).color(ORANGE)).wrap());
    }
    ui.add_space(8.0);
    let mut open = 0;
    for (n, d) in f.drafts.iter().enumerate() {
        let card = i.memory.as_ref().map_or_else(|| d.card.clone(), |m| memory::card(d, &m.parts, t("unclear from which one")));
        if let Some(added) = i.done.get(&n) {
            let title = if d.card.title.is_empty() { t("No title") } else { &d.card.title };
            let text = if *added { tf("Added: {}", &[&title]) } else { tf("Left out: {}", &[&title]) };
            ui.add(Label::new(RichText::new(text).size(SECONDARY + 1.0).color(p.secondary)).wrap());
            ui.add_space(6.0);
            continue;
        }
        open += 1;
        w::card(ui, |ui| {
            let title = if d.card.title.is_empty() { t("No title") } else { &d.card.title };
            ui.add(Label::new(RichText::new(title).font(theme::semibold(BODY + 1.0))).wrap());
            if !d.card.keywords.is_empty() {
                ui.add(Label::new(RichText::new(&d.card.keywords).size(SECONDARY).color(p.secondary)).wrap());
            }
            if !card.from.is_empty() {
                ui.add(Label::new(RichText::new(tf("From AI memory: {}", &[&card.from])).size(SECONDARY).color(theme::accent())).wrap());
            }
            for (point, quote) in d.card.points.lines().zip(&d.quotes) {
                bullet(ui, 24.0, RichText::new(point).size(BODY), |ui| {
                    ui.add(Label::new(RichText::new(tf("In your text: {}", &[quote])).size(SECONDARY).color(p.secondary)).wrap());
                });
            }
            if !d.card.missing.is_empty() {
                missing(ui, &d.card.missing);
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!st.locked, Button::new(t("Add This Card"))).clicked() {
                    st.cards.push(card.clone());
                    st.unsaved = true;
                    st.save();
                    i.done.insert(n, true);
                }
                if ui.button(t("Leave Out")).clicked() {
                    i.done.insert(n, false);
                }
            });
        });
        ui.add_space(8.0);
    }
    if f.dropped > 0 {
        w::hint(ui, &tf("{} points were left out: they aren't in your text.", &[&f.dropped.to_string()]));
        ui.add_space(6.0);
    }
    let trouble = match &f.state {
        import::State::Working => {
            ui.label(RichText::new(t("Claude is reading your text…")).color(theme::accent()));
            None
        }
        import::State::Done(true) if f.drafts.is_empty() && i.memory.is_some() => Some(t("There is no experience in this AI memory that a card could be made from.").to_string()),
        import::State::Done(true) if f.drafts.is_empty() => Some(t("Claude found no experience in this text.").to_string()),
        import::State::Done(true) => None,
        import::State::Done(false) => Some(t("The answer was too long, so some experience may be missing.").to_string()),
        import::State::Failed(e) => Some(silent(e)),
    };
    if let Some(e) = trouble {
        ui.add(Label::new(RichText::new(e).size(SECONDARY + 1.0).color(ORANGE)).wrap());
    }
    if f.state != import::State::Working {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if (open == 0 || f.drafts.is_empty()) && ui.button(t("Back to the Text")).clicked() {
                (i.drafts, i.done) = (None, HashMap::new());
            }
            if open == 0 && ui.button(t("Done")).clicked() {
                *over = true;
            }
            if open == 0 && ui.button(t("Check My Material…")).clicked() {
                st.checking = Some(Checking::new(if i.memory.is_some() { "" } else { &i.text }));
            }
        });
    }
}

/// What Claude calls a kind of finding, for people.
fn kind(k: &str) -> &'static str {
    t(match k {
        "角色" => "Your part",
        "成果" => "Result",
        "數字" => "Number",
        "不一致" => "Doesn't agree",
        "追問" => "They will ask",
        _ => "Clarity",
    })
}

/// Where the person's own material is unclear, and what to add.
fn checking(ui: &mut Ui, st: &mut State) {
    let Some(mut c) = st.checking.take() else { return };
    let mut now = None;
    if let Some((v, state)) = c.running.as_ref().map(Running::now) {
        if state == import::State::Working {
            now = Some(v);
        } else {
            c.running = None;
            c.problem = match state {
                import::State::Failed(e) => Some(silent(&e)),
                _ if !v.whole => Some(t("Claude didn't finish, so something may be missing.").into()),
                _ => None,
            };
            let kept = vet::kept(v, &st.vet);
            if kept != st.vet {
                st.vet = kept;
                (c.answers, c.fixes, c.to) = (HashMap::new(), HashMap::new(), HashMap::new());
                c.problem = st.save_vet().or(c.problem);
            }
            st.refresh();
        }
    }
    let busy = now.is_some();
    let mut changed = false;
    body(ui, "checking", |ui| {
        let p = theme::pal(ui);
        heading(ui, "Check my material");
        w::hint(ui, "It looks for what is unclear, doesn't agree, or will be asked about. It can't tell whether something is true, and it is no score.");
        ui.add_space(8.0);
        w::card(ui, |ui| {
            let typing = c.typing(&st.cards);
            let (text, cost) = c.sent.get_or_insert_with(|| vet::sent(&st.cards, &c.resume, &st.job));
            let what = if c.resume.trim().is_empty() {
                ["Sends your cards and this interview's job to Claude. It costs at most US${}.", "Sends your cards and this interview's job to Claude."]
            } else {
                ["Sends your cards, the resume you just read and this interview's job to Claude. It costs at most US${}.", "Sends your cards, the resume you just read and this interview's job to Claude."]
            };
            w::hint(ui, &priced(st.backend.is_some(), what, &[], || *cost));
            let some = c.resume.chars().chain(st.cards.iter().flat_map(|c| c.points.chars())).filter(|c| c.is_alphanumeric()).count() >= 10;
            ui.horizontal_wrapped(|ui| {
                let on = some && st.has_key && !busy && !typing;
                let label = RichText::new(t(if st.vet.at > 0 { "Check Again with Claude" } else { "Check with Claude" })).font(theme::semibold(BODY));
                let b = if on { Button::new(label.color(Color32::WHITE)).fill(theme::accent()) } else { Button::new(label) };
                if ui.add_enabled(on, b).clicked() {
                    c.problem = None;
                    c.running = Some(vet::start(prep(&st.backend), &st.cards, &c.resume, &st.job, &st.vet, Arc::new(super::wake)));
                }
                if ui.button(t(if c.show { "Hide the Text" } else { "Show What Is Sent" })).clicked() {
                    c.show = !c.show;
                }
            });
            if c.show {
                ScrollArea::vertical().id_salt("sent").max_height(180.0).show(ui, |ui| ui.add(Label::new(RichText::new(text.as_str()).size(SECONDARY).color(p.secondary)).wrap()));
            }
            if busy {
                ui.label(RichText::new(t("Claude is reading your material…")).color(theme::accent()));
            } else if !some {
                w::hint(ui, "Add an experience card or read a resume first.");
            } else if typing {
                w::hint(ui, "Add or clear what you typed before checking again.");
            } else if !st.has_key {
                w::hint(ui, if st.backend.is_some() { "Sign in for the full check. What is below was found on this Mac." } else { "Save a Claude API key for the full check. What is below was found on this Mac." });
            }
            for e in [&c.problem, &st.problem].into_iter().flatten() {
                ui.add(Label::new(RichText::new(e).size(SECONDARY + 1.0).color(ORANGE)).wrap());
            }
        });
        let v = now.as_ref().unwrap_or(&st.vet).clone();
        // Claude has looked at the rest, on the cards that are as they were.
        let seen: Vec<bool> = st.cards.iter().map(|c| busy || v.seen.contains(&vet::mark(c))).collect();
        let basics: Vec<Basic> = vet::basics(&st.cards).into_iter().filter(|b| b.first || !seen[b.card]).collect();
        let mut act = None;
        for first in [true, false] {
            let found: Vec<_> = v.findings.iter().enumerate().filter(|(_, f)| f.first == first && f.done == Done::Open).collect();
            let plain: Vec<_> = basics.iter().filter(|b| b.first == first).collect();
            if found.is_empty() && plain.is_empty() {
                continue;
            }
            heading(ui, if first { "Settle these first" } else { "These would make it stronger" });
            for b in plain {
                w::card(ui, |ui| {
                    ui.add(Label::new(RichText::new(named(&st.cards, b.card)).font(theme::semibold(BODY))).wrap());
                    ui.add(Label::new(RichText::new(t(b.text)).size(SECONDARY + 1.0)).wrap());
                });
                ui.add_space(8.0);
            }
            for (n, f) in found {
                w::card(ui, |ui| act = finding(ui, &mut st.cards, st.locked, &mut c, n, f, busy).map(|a| (n, a)).or(act.take()));
                ui.add_space(8.0);
            }
        }
        if !v.needs.is_empty() {
            heading(ui, "What this job asks for");
            w::card(ui, |ui| {
                for n in &v.needs {
                    ui.add(Label::new(RichText::new(&n.need).font(theme::semibold(BODY))).wrap());
                    let (text, color) = if n.shown { (tf("You have: {}", &[&n.have]), p.secondary) } else { (tf("Nothing shows it yet. {}", &[&n.have]), ORANGE) };
                    ui.add(Label::new(RichText::new(text).size(SECONDARY + 1.0).color(color)).wrap());
                    ui.add_space(4.0);
                }
            });
        }
        let ready: Vec<String> = (0..st.cards.len())
            .filter(|i| !st.cards[*i].is_empty() && !basics.iter().any(|b| b.card == *i))
            .filter(|i| !v.findings.iter().any(|f| f.done == Done::Open && [(&f.at, &f.quote), (&f.other_at, &f.other)].iter().any(|(at, q)| vet::locate(&st.cards, at, q) == Some(*i))))
            .map(|i| named(&st.cards, i))
            .collect();
        if !busy && !ready.is_empty() {
            heading(ui, "Fine as they are");
            w::card(ui, |ui| {
                for r in &ready {
                    ui.add(Label::new(RichText::new(format!("✓ {r}")).size(SECONDARY + 1.0)).wrap());
                }
            });
        }
        if busy || v.at == 0 {
            return;
        }
        let settled: Vec<_> = v.findings.iter().enumerate().filter(|(_, f)| f.done != Done::Open).collect();
        if !settled.is_empty() {
            heading(ui, "Settled");
            w::card(ui, |ui| {
                for (n, f) in settled {
                    ui.allocate_ui_with_layout(vec2(ui.available_width(), 26.0), Layout::right_to_left(Align::Center), |ui| {
                        if f.done == Done::Skipped && ui.button(t("Undo")).clicked() {
                            act = Some((n, Done::Open));
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            let text = if f.done == Done::Added { tf("Added: {}", &[&f.quote]) } else { tf("Left as it is: {}", &[&f.quote]) };
                            ui.add(Label::new(RichText::new(text).size(SECONDARY + 1.0).color(p.secondary)).wrap());
                        });
                    });
                }
            });
        }
        if let Some((n, done)) = act {
            st.vet.findings[n].done = done;
            st.unsaved |= done == Done::Added;
            changed = true;
        }
        ui.add_space(8.0);
        if v.dropped > 0 {
            w::hint(ui, &tf("{} remarks were left out: they didn't quote your material.", &[&v.dropped.to_string()]));
        }
        w::hint(ui, "The resume itself isn't saved. This check is, on this Mac only.");
        ui.add_space(6.0);
        if delete_button(ui, &mut c.deleting, "Delete This Check", "Delete for good?") {
            c.deleting = false;
            match if st.testing { Ok(()) } else { past::remove(&vet::path()) } {
                Ok(()) => st.vet = Vet::default(),
                Err(e) => c.problem = Some(format!("{e:#}")),
            }
            (c.answers, c.fixes, c.to) = (HashMap::new(), HashMap::new(), HashMap::new());
        }
    });
    if changed {
        c.sent = None;
        st.save();
    }
    if changed {
        c.problem = st.save_vet().or(c.problem);
    }
    st.checking = Some(c);
}

/// A card's title, or what stands for it.
fn named(cards: &[Card], i: usize) -> String {
    match cards[i].title.trim() {
        "" => tf("Card {} (no title)", &[&(i + 1).to_string()]),
        s if cards.iter().filter(|c| c.title.trim() == s).count() > 1 => format!("{s} ({})", i + 1),
        s => s.into(),
    }
}

/// One finding with room for the answer; returns what was done about it. A
/// card only changes with that click.
fn finding(ui: &mut Ui, cards: &mut Vec<Card>, locked: bool, c: &mut Checking, n: usize, f: &Finding, busy: bool) -> Option<Done> {
    let p = theme::pal(ui);
    let (one, two) = (vet::locate(cards, &f.at, &f.quote), vet::locate(cards, &f.other_at, &f.other));
    let from = |at: &Option<String>, card: Option<usize>| match (at, card) {
        (None, _) => t("From your resume").to_string(),
        (_, Some(i)) => tf("From: {}", &[&named(cards, i)]),
        _ => t("This card was changed or deleted since").to_string(),
    };
    let small = |ui: &mut Ui, text: String, color| {
        ui.add(Label::new(RichText::new(text).size(SECONDARY + 1.0).color(color)).wrap());
    };
    small(ui, format!("{} · {}", kind(&f.kind), from(&f.at, one)), p.secondary);
    ui.add(Label::new(RichText::new(format!("「{}」", f.quote)).font(theme::semibold(BODY))).wrap());
    if !f.other.is_empty() {
        small(ui, from(&f.other_at, two), p.secondary);
        ui.add(Label::new(RichText::new(format!("「{}」", f.other)).font(theme::semibold(BODY))).wrap());
    }
    if !f.why.is_empty() {
        small(ui, f.why.clone(), p.secondary);
    }
    ui.add(Label::new(RichText::new(&f.ask).size(BODY).color(theme::accent())).wrap());
    if busy {
        return None;
    }
    let mut done = None;
    let field = |ui: &mut Ui, text: &mut String, hint: &str| {
        ui.add(TextEdit::multiline(text).hint_text(t(hint)).char_limit(600).desired_rows(2).margin(vec2(8.0, 4.0)).desired_width(ui.available_width()));
    };
    if f.other.is_empty() {
        field(ui, c.answers.entry(n).or_default(), "Your answer: only what is true");
        let mut to = c.to.get(&n).copied().unwrap_or(one).filter(|i| *i < cards.len());
        let name = |i: Option<usize>| i.map_or(t("A new card").to_string(), |i| named(cards, i));
        egui::ComboBox::from_id_salt(("to", n)).width(ui.available_width()).truncate().icon(w::popup_chevrons).selected_text(tf("Onto: {}", &[&name(to)])).show_ui(ui, |ui| {
            ui.set_max_width(320.0);
            for i in (0..cards.len()).map(Some).chain([None]) {
                if ui.add(Button::selectable(to == i, name(i)).truncate()).clicked() {
                    to = i;
                }
            }
        });
        c.to.insert(n, to);
        let answer = c.answers[&n].clone();
        ui.horizontal_wrapped(|ui| {
            let ok = !locked && answer.chars().any(char::is_alphanumeric);
            if ui.add_enabled(ok, Button::new(t("Add to Card"))).clicked() && vet::add(cards, to, &f.quote, &answer) {
                // A correction under way on that card must not undo it.
                if let Some(fix) = to.and_then(|i| c.fixes.get_mut(&i)) {
                    *fix = format!("{}\n{}", fix.trim_end(), answer.split_whitespace().collect::<Vec<_>>().join(" "));
                }
                done = Some(Done::Added);
            }
            if ui.button(t("No Change Needed")).clicked() {
                done = Some(Done::Skipped);
            }
        });
        if done.is_some() {
            c.answers.remove(&n);
        }
        return done;
    }
    // Two places: the wrong one is corrected where it is.
    let mut places: Vec<usize> = one.into_iter().chain(two).collect();
    places.dedup();
    for i in &places {
        small(ui, tf("On the card “{}”:", &[&named(cards, *i)]), p.secondary);
        field(ui, c.fixes.entry(*i).or_insert_with(|| cards[*i].points.clone()), "Points, one a line");
    }
    if places.is_empty() && f.at.is_none() && f.other_at.is_none() {
        small(ui, t("Correct it in your resume file.").into(), p.secondary);
    }
    ui.horizontal_wrapped(|ui| {
        let differs = places.iter().any(|i| c.fixes[i] != cards[*i].points);
        if !places.is_empty() && ui.add_enabled(!locked && differs, Button::new(t("Save the Correction"))).clicked() {
            for i in &places {
                cards[*i].points = c.fixes[i].clone();
            }
            c.fixes.retain(|i, _| !places.contains(i));
            done = Some(Done::Added);
        }
        if ui.button(t("No Change Needed")).clicked() {
            c.fixes.retain(|i, _| !places.contains(i));
            done = Some(Done::Skipped);
        }
    });
    done
}

/// Choose what Claude reads. Returns the name of it if the box is too narrow for that.
fn ways(ui: &mut Ui, st: &mut State, width: f32) -> Option<String> {
    let displays = look::displays();
    let name = |id: u32| displays.iter().position(|d| d.0 == id).map_or(t("a lost screen").to_string(), |i| tf("Screen {}", &[&(i + 1).to_string()]));
    let current = match &st.way {
        None => t("Pick what to read…").to_string(),
        Some(Way::Window(_, label)) => label.clone(),
        Some(Way::Area(id, _)) => tf("Part of {}", &[&name(*id)]),
        Some(Way::Display(id)) => tf("All of {}", &[&name(*id)]),
        Some(Way::File(f)) => f.file_name().unwrap_or_default().to_string_lossy().into_owned(),
    };
    let was = st.way.clone();
    ui.allocate_ui_with_layout(vec2(width, 24.0), Layout::top_down(Align::Min), |ui| {
        egui::ComboBox::from_id_salt("ways").width(width).truncate().icon(w::popup_chevrons).selected_text(&current).show_ui(ui, |ui| {
            ui.set_max_width(320.0);
            let item = |ui: &mut Ui, on: bool, text: String| ui.add(Button::selectable(on, text).truncate()).clicked();
            for (id, _) in &displays {
                if item(ui, st.way == Some(Way::Display(*id)), tf("All of {}", &[&name(*id)])) {
                    st.way = Some(Way::Display(*id));
                }
                if item(ui, false, tf("Mark a part of {}…", &[&name(*id)])) {
                    st.marking = Some(Marking::new(*id));
                }
            }
            for l in crate::screen::list_windows() {
                let way = Way::Window(l.id, l.label());
                if item(ui, st.way.as_ref() == Some(&way), l.label()) {
                    st.way = Some(way);
                }
            }
        }).response.on_hover_text(&current);
    });
    if st.way != was {
        changed(st);
    }
    let s = ui.spacing();
    let room = width - 2.0 * s.button_padding.x - s.icon_spacing - s.icon_width;
    let long = ui.painter().layout_no_wrap(current.clone(), egui::TextStyle::Button.resolve(ui.style()), Color32::PLACEHOLDER).size().x > room;
    long.then_some(current)
}

/// The name of what is read, below its box: in two lines, without its middle if that is
/// still too long. Names of windows often differ at the end.
fn long_name(ui: &mut Ui, name: &str) {
    let color = theme::pal(ui).secondary;
    let fits = |s: &str| ui.painter().layout(s.into(), egui::FontId::proportional(SECONDARY), color, ui.available_width()).rows.len() <= 2;
    let all: Vec<char> = name.chars().collect();
    let part = |n: usize| all[..n.div_ceil(2)].iter().chain(&['…']).chain(&all[all.len() - n / 2..]).collect::<String>();
    let name = if fits(name) { name.into() } else { part((1..all.len()).collect::<Vec<_>>().partition_point(|n| fits(&part(*n)))) };
    ui.add(Label::new(RichText::new(name).size(SECONDARY).color(color)).wrap());
}

/// What is watched is another thing now.
fn changed(st: &State) {
    if let Some(l) = &st.live {
        l.moved(st.way.clone());
    }
}

/// Reading the screen, during an interview.
fn reader(ui: &mut Ui, st: &mut State, log: &Log) {
    let p = theme::pal(ui);
    egui::Panel::top("interview-screen").frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(16, 8))).show(ui, |ui| {
        let ready = st.may_look();
        let long = ui.horizontal(|ui| {
            let b = Button::new(t(if log.look.busy { "Reading…" } else { "Read Screen" }));
            if ui.add_enabled(ready && !log.look.busy, b).on_hover_text("⌃⌥S").clicked() {
                st.look();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut on = log.look.auto.is_some();
                let may = ready || on;
                if w::switch(ui, &mut on, may).changed() {
                    st.guess();
                    if let Some(l) = &st.live {
                        l.watch(st.way.clone().filter(|_| on));
                    }
                }
                let auto = RichText::new(t("Auto")).size(SECONDARY + 1.0).color(if on { ORANGE } else { p.text });
                ui.label(auto).on_hover_text(t("Reads it by itself when it changes, at most every 10 seconds. Off again after each interview."));
                ways(ui, st, ui.available_width())
            }).inner
        }).inner;
        if let Some(name) = long {
            long_name(ui, &name);
        }
        let say = |ui: &mut Ui, text: String, color: Color32| {
            ui.add_space(2.0);
            ui.add(Label::new(RichText::new(text).size(SECONDARY).color(color)).wrap());
        };
        if log.look.auto.is_some() {
            say(ui, by_way(log.coach.free, t(WATCHING)), ORANGE);
        }
        if let Some(e) = &log.look.problem {
            say(ui, tf("The screen isn't read: {}", &[&t(e)]), ORANGE);
        } else if st.way.is_none() {
            say(ui, t("Choose the call's window first.").into(), p.secondary);
        } else if log.look.empty {
            say(ui, t("Claude found no question there.").into(), p.secondary);
        }
    });
}

/// Mark an area on a picture of the display.
fn marking(ui: &mut Ui, st: &mut State) {
    let Some(mut m) = st.marking.take() else { return };
    if let Some(r) = m.reading.as_ref().and_then(|r| r.try_recv().ok()) {
        m.reading = None;
        match r {
            Ok(s) => {
                let image = egui::ColorImage::from_rgba_unmultiplied([s.size.0, s.size.1], &s.rgba);
                m.picture = Some(ui.ctx().load_texture("marking", image, egui::TextureOptions::LINEAR));
            }
            Err(e) => m.problem = Some(e.to_string()),
        }
    }
    let big = m.area.filter(|[a, b]| (a.x - b.x).abs() > 0.02 && (a.y - b.y).abs() > 0.02);
    let (mut over, p) = (false, theme::pal(ui));
    egui::Panel::bottom("interview-mark").exact_size(56.0).frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(16, 10))).show(ui, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add_enabled(big.is_some(), Button::new(t("Use This Area"))).clicked()
                && let Some([a, b]) = big
            {
                let r = egui::Rect::from_two_pos(a, b);
                st.way = Some(Way::Area(m.display, [r.min.x, r.min.y, r.width(), r.height()].map(f64::from)));
                changed(st);
                over = true;
            }
            over |= ui.button(t("Cancel")).clicked();
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(p.sidebar).inner_margin(Margin::same(16))).show(ui, |ui| {
        if st.live.as_ref().is_some_and(|l| l.log().look.auto.is_some()) {
            ui.add(Label::new(RichText::new(by_way(st.backend.is_some(), t(WATCHING))).size(SECONDARY).color(ORANGE)).wrap());
            ui.add_space(4.0);
        }
        w::hint(ui, "Drag over the part to read. A larger window makes it easier.");
        ui.add_space(8.0);
        if let Some(e) = &m.problem {
            ui.add(Label::new(RichText::new(tf("The screen isn't read: {}", &[&t(e)])).color(ORANGE)).wrap());
        } else if let Some(tex) = &m.picture {
            let (room, size) = (ui.available_size(), tex.size_vec2());
            let by = (room.x / size.x).min(room.y / size.y);
            let (rect, r) = ui.allocate_exact_size(size * by, Sense::drag());
            ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
            let part = |at: egui::Pos2| ((at - rect.min) / rect.size()).clamp(vec2(0.0, 0.0), vec2(1.0, 1.0)).to_pos2();
            if r.drag_started()
                && let Some(at) = ui.input(|i| i.pointer.press_origin())
            {
                m.area = Some([part(at); 2]);
            }
            if r.dragged()
                && let (Some(at), Some(a)) = (r.interact_pointer_pos(), &mut m.area)
            {
                a[1] = part(at);
            }
            if let Some([a, b]) = m.area {
                let on = |p: egui::Pos2| rect.min + p.to_vec2() * rect.size();
                let r = egui::Rect::from_two_pos(on(a), on(b));
                ui.painter().rect(r, CornerRadius::ZERO, theme::accent().gamma_multiply(0.2), egui::Stroke::new(2.0, theme::accent()), egui::StrokeKind::Inside);
            }
        } else {
            w::hint(ui, "Reading…");
        }
    });
    if !over {
        st.marking = Some(m);
    }
}

/// The conversation's part of `tall`: as they dragged it, and both parts stay
/// readable.
fn talk_height(tall: f32, share: Option<f32>, low: bool) -> f32 {
    // What they said last, in two lines.
    if low && share.is_none() {
        return 88.0f32.min(tall / 2.0);
    }
    let least = 110.0f32.min(tall / 2.0);
    let h = share.filter(|s| s.is_finite()).map_or((tall * 0.34).max(110.0), |s| tall * s);
    h.clamp(least, (tall - least).max(least))
}

/// Drag it to give the answer or the conversation more room; a double click
/// puts it back. Returns whether to keep it.
fn divider(ui: &mut Ui, share: &mut Option<f32>, room: egui::Rect, height: f32) -> bool {
    let low = low(ui);
    let y = room.bottom() - height;
    let area = egui::Rect::from_x_y_ranges(room.x_range(), y - 5.0..=y + 9.0);
    // Above both parts, or they take the drag.
    egui::Area::new(ui.id().with("interview-divider")).order(egui::Order::Foreground).fixed_pos(area.min).constrain(false).show(ui.ctx(), |ui| {
        let (rect, r) = ui.allocate_exact_size(area.size(), Sense::click_and_drag());
        let r = r.on_hover_cursor(egui::CursorIcon::ResizeVertical).on_hover_text(t("Drag to resize. Double-click to reset."));
        let busy = r.hovered() || r.dragged();
        let grip = egui::Rect::from_center_size(egui::pos2(rect.center().x, y + 5.0), vec2(36.0, 4.0));
        ui.painter().rect_filled(grip, CornerRadius::same(2), if busy { theme::accent() } else { theme::pal(ui).secondary.gamma_multiply(0.5) });
        if r.dragged()
            && let Some(at) = r.interact_pointer_pos()
        {
            // The grip stays under the pointer.
            *share = Some(talk_height(room.height(), Some((room.bottom() - at.y + 5.0) / room.height()), low) / room.height());
        }
        if r.double_clicked() {
            *share = None;
        }
        r.drag_stopped() || r.double_clicked()
    })
    .inner
}

fn running(ui: &mut Ui, st: &mut State, log: &Log) {
    // The next interview starts in the one that works.
    st.lang = log.lang;
    let p = theme::pal(ui);
    if let Some(p) = log.practice.as_ref().filter(|_| matches!(log.phase, Phase::Listening)) {
        question(ui, st, p);
    }
    if log.look.on && log.phase == Phase::Listening {
        reader(ui, st, log);
    }
    let (room, tall) = (ui.available_rect_before_wrap(), ui.available_height());
    let height = talk_height(tall, st.prefs.talk, low(ui));
    if divider(ui, &mut st.prefs.talk, room, height) {
        st.prefs.save(&Prefs::path());
    }
    egui::Panel::bottom("interview-text")
        .resizable(false)
        .exact_size(height)
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(16, 10)))
        .show(ui, |ui| {
            let why: Vec<(&str, String)> = [
                log.mine.problem.as_ref().map(|e| ("Your microphone isn't heard", tf("Your microphone isn't heard: {}", &[&t(e)]))),
                log.lang_problem.as_ref().map(|e| ("The language didn't change", tf("The language stays as it was: {}", &[&t(e)]))),
            ].into_iter().flatten().collect();
            // A low panel only names them, in place of its title.
            let named = height < 140.0 && !why.is_empty();
            st.why &= named;
            // It scrolls if it is longer than its room, and shows that it does.
            let say_why = |ui: &mut Ui, room: f32| {
                ui.spacing_mut().scroll.dormant_handle_opacity = 0.6;
                ScrollArea::vertical().id_salt("why").auto_shrink([false, true]).max_height(room).min_scrolled_height(0.0).show(ui, |ui| {
                    // Beside its bar, not under it.
                    ui.set_max_width(ui.available_width() - 8.0);
                    for (_, e) in &why {
                        ui.add(Label::new(RichText::new(e).size(SECONDARY).color(ORANGE)).wrap());
                    }
                });
            };
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), Layout::right_to_left(Align::Center), |ui| {
                if log.phase == Phase::Listening {
                    ui.allocate_ui_with_layout(vec2(132.0, 28.0), Layout::left_to_right(Align::Center), |ui| {
                        let mut lang = log.want;
                        if w::segmented(ui, &mut lang, &LANGS)
                            && let Some(l) = &st.live
                        {
                            l.speak(lang);
                        }
                    });
                }
                let changes = log.want != log.lang;
                let text = match changes {
                    true if log.fetching => "Downloading the language…",
                    true => "Changing the language…",
                    false if log.mine.on => "The conversation",
                    false => "What they say",
                };
                if named {
                    // As narrow as leaves the longest of these whole in the smallest window.
                    (ui.spacing_mut().button_padding.x, ui.spacing_mut().item_spacing.x) = (4.0, 3.0);
                    if ui.button(RichText::new(t(if st.why { "Hide" } else { "Why?" })).size(SECONDARY)).clicked() {
                        st.why = !st.why;
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let lines: Vec<_> = why.iter().map(|(short, _)| (*short, ORANGE)).chain(changes.then_some((text, p.secondary))).collect();
                        // One or two, in the middle.
                        ui.add_space(14.0 - 7.0 * lines.len() as f32);
                        for (line, color) in lines {
                            ui.add(Label::new(RichText::new(t(line)).size(SECONDARY).color(color)).truncate());
                        }
                    });
                    return;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(RichText::new(t(text)).font(theme::semibold(SECONDARY)).color(p.secondary)).truncate());
                });
            });
            ui.add_space(4.0);
            if named && st.why {
                let room = ui.available_height();
                return say_why(ui, room);
            }
            if !named && !why.is_empty() {
                // Two lines of the words stay below it.
                let room = ui.available_height() - 40.0;
                ui.scope(|ui| say_why(ui, room));
            }
            // However low it is, it stays inside the panel.
            ScrollArea::vertical().auto_shrink(false).min_scrolled_height(0.0).stick_to_bottom(true).show(ui, |ui| {
                let say = |ui: &mut Ui, who: Who, text: &str, settled: bool| {
                    let mut job = egui::text::LayoutJob::default();
                    let color = if settled { p.text } else { p.secondary };
                    if log.mine.on {
                        let (name, c) = if who == Who::Me { ("Me", theme::accent()) } else { ("Them", p.secondary) };
                        job.append(&format!("{}  ", t(name)), 0.0, egui::TextFormat { font_id: theme::semibold(SECONDARY), color: c, ..Default::default() });
                    }
                    job.append(text, 0.0, egui::TextFormat { font_id: egui::FontId::proportional(BODY), color, ..Default::default() });
                    ui.add(Label::new(job).wrap());
                };
                for l in &log.lines {
                    say(ui, l.who, &l.text, true);
                }
                for (who, text) in [(Who::Them, &log.partial), (Who::Me, &log.mine.partial)] {
                    if !text.is_empty() {
                        say(ui, who, text, false);
                    }
                }
                if log.lines.is_empty() && log.partial.is_empty() {
                    let quiet = log.since.is_some_and(|s| s.elapsed() > QUIET) && !log.heard_sound;
                    let text = match log.phase {
                        Phase::Ended(_) => "Nothing was heard.",
                        _ if quiet => "No sound yet. Check that the call plays on this Mac and isn't muted.",
                        _ => "Their words appear here.",
                    };
                    w::hint(ui, text);
                }
            });
        });
    body(ui, ("card", log.shown.as_ref().map(|s| s.at)), |ui| {
        if let Phase::Ended(Some(why)) = &log.phase {
            ui.add_space(12.0);
            ui.add(Label::new(RichText::new(tf("Listening stopped: {}", &[&t(why)])).color(ORANGE)).wrap());
        }
        ui.add_space(if low(ui) { 4.0 } else { 14.0 });
        if matches!(log.phase, Phase::Ended(_)) {
            kept(ui, st, log);
            scored(ui, st, log);
            reviewed(ui, st, log);
            let agreed = if log.practice.is_some() { Some(Agreed::practice()) } else { st.consent.agreed() };
            st.facts.free = st.backend.is_some();
            let backend = &st.backend;
            facts_view::after(ui, &mut st.facts, agreed, log, &st.cards, st.has_key, || prep(backend));
            // What comes below helps while they talk.
            if log.practice.is_some() {
                return;
            }
        }
        let c = &log.coach;
        ui.scope(|ui| {
            // Too long a line is hard to read at a glance.
            ui.set_max_width(ui.available_width().min(680.0));
            if suggests(ui, c, &st.facts.sent)
                && let Some(l) = &st.live
            {
                l.go_on();
            }
        });
        match &log.shown {
            Some(s) if in_the_way(c, s.at.as_secs_f64()) => {}
            Some(s) => {
                if c.ai != Ai::Off {
                    label(ui, "My experience cards");
                }
                // The question stays the largest.
                card(ui, &s.card, c.ai == Ai::Off);
            }
            None if c.answer.is_some() => {}
            None if st.consent.suggestions || log.practice.is_some() => w::hint(ui, "The card that fits the question appears here."),
            None => w::hint(ui, "Suggestions are off: they didn't agree to them."),
        }
    });
}

/// Whether a card that came up `at` is from before the answer that shows, or
/// is on its way. Without one it is all there is.
fn in_the_way(c: &Shown, at: f64) -> bool {
    c.answer.as_ref().is_some_and(|a| (c.thinking || (c.ai == Ai::Ready && !a.points.is_empty())) && a.from.is_some_and(|f| at <= f))
}

/// What the account's threads have found out meanwhile.
fn account(st: &mut State) {
    if let Some(b) = &st.backend
        && let Some(signed_in) = st.account.poll(b)
    {
        st.has_key = signed_in;
    }
}

/// The key, the model and the money; with a service the account, and no money.
fn claude(ui: &mut Ui, st: &mut State) {
    account(st);
    if st.backend.is_some() && notice::real().left_behind() {
        warning(ui, t(notice::LEFT_BEHIND));
        ui.add_space(6.0);
    }
    w::card(ui, |ui| {
        if let Some(b) = &st.backend {
            match account_view::show(ui, &mut st.account.shown) {
                Some(account_view::Click::SignIn) if notice::at_the_door() != Now::Agreed => st.notice = Some(Default::default()),
                click => {
                    if let Some(signed_in) = click.and_then(|c| st.account.act(c, b)) {
                        st.has_key = signed_in;
                    }
                }
            }
        } else if st.has_key {
            w::row(ui, "API key: in the keychain", |ui| {
                let b = ui.button(if st.removing_key { RichText::new(t("Remove?")).color(ORANGE) } else { t("Remove").into() });
                if b.clicked() && st.removing_key {
                    st.key_problem = KEY.remove().err().map(|e| format!("{e:#}"));
                    (st.has_key, st.removing_key) = (crate::interview::coach::has_key(), false);
                } else if b.clicked() {
                    st.removing_key = true;
                } else if b.clicked_elsewhere() {
                    st.removing_key = false;
                }
            });
        } else {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ok = !st.key.trim().is_empty();
                    if ui.add_enabled(ok, Button::new(t("Save Key"))).clicked() {
                        match KEY.save(st.key.trim()) {
                            Ok(()) => {
                                st.key.clear();
                                (st.has_key, st.key_problem) = (true, None);
                            }
                            Err(e) => st.key_problem = Some(format!("{e:#}")),
                        }
                    }
                    ui.add(TextEdit::singleline(&mut st.key).password(true).hint_text(t("Claude API key")).char_limit(300).margin(vec2(8.0, 4.0)).desired_width(ui.available_width()));
                });
            });
            if let Some(again) = &st.key_again[crate::i18n::chinese() as usize] {
                ui.add(Label::new(RichText::new(again).size(SECONDARY + 1.0).color(ORANGE)).wrap());
            }
            w::hint(ui, "Kept only in this Mac's keychain. Without a key, the cards work by themselves.");
        }
        if let Some(e) = &st.key_problem {
            ui.add(Label::new(RichText::new(tf("The key can't be saved or removed: {}", &[e])).size(SECONDARY + 1.0).color(ORANGE)).wrap());
        }
        ui.add_space(4.0);
        let Some(mut b) = st.book.clone() else {
            ui.add(Label::new(RichText::new(t("claude.json can't be read, so Claude stays off.")).color(ORANGE)).wrap());
            return;
        };
        let models = [(Model::Sonnet, "Sonnet 5.6", true, "Understands more, takes longer"), (Model::Haiku, "Haiku 5.5", true, if st.backend.is_some() { "Faster, understands less" } else { "Faster, and a twentieth of the price" })];
        if w::segmented(ui, &mut b.model, &models) {
            let m = b.model;
            st.set_book(|b| b.model = m);
        }
        if st.backend.is_some() {
            return;
        }
        for (name, value, limit) in [("Limit a month", b.limit, true), ("Tell me from", b.warn, false)] {
            w::row(ui, name, |ui| {
                let mut v = value;
                let r = ui.add(egui::DragValue::new(&mut v).prefix("US$").range(0.0..=1000.0).max_decimals(0).speed(1.0).update_while_editing(false));
                if r.changed() {
                    st.set_book(|b| if limit { b.limit = v } else { b.warn = v });
                }
            });
        }
        w::row(ui, "OpenWhy used this month", |ui| ui.label(format!("US${:.2}", b.spent())));
        w::hint(ui, "Only what OpenWhy used. Set the limit for the whole account in Claude Console.");
    });
}

fn label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(t(text)).font(theme::semibold(SECONDARY)).color(theme::pal(ui).secondary));
    ui.add_space(4.0);
}

/// So low a window that all but the answer makes room for it.
fn low(ui: &Ui) -> bool {
    ui.ctx().content_rect().height() < 540.0
}

#[cfg(test)]
use crate::interview::coach::Answer;

/// Of cards only.
#[cfg(test)]
fn ai(ui: &mut Ui, c: &Shown) {
    suggested(ui, c, &[]);
}

#[cfg(test)]
fn suggested(ui: &mut Ui, c: &Shown, sent: &[Card]) {
    suggests(ui, c, sent);
}

/// Claude's points, or why there are none. Returns whether they want to go on for one
/// more interview.
fn suggests(ui: &mut Ui, c: &Shown, sent: &[Card]) -> bool {
    let (p, low) = (theme::pal(ui), low(ui));
    let trouble = |ui: &mut Ui, text: String| {
        ui.add(Label::new(RichText::new(text).size(SECONDARY + 1.0).color(ORANGE)).wrap());
    };
    if c.ai == Ai::Off {
        return false;
    }
    if c.warn && c.ai != Ai::Limit {
        trouble(ui, t("This month's costs have reached the amount you set to be told.").into());
    }
    ui.add_space(4.0);
    match &c.ai {
        Ai::Off | Ai::Ready => {}
        Ai::NoKey => trouble(ui, t("Claude is off: there is no API key.").into()),
        Ai::NoCards => trouble(ui, t("Claude is off: there are no cards with points.").into()),
        Ai::Limit => trouble(ui, t("The month's limit is reached, so Claude is off. Text and cards go on.").into()),
        // It is trying again.
        Ai::Failed(_) if c.thinking => {}
        Ai::Failed(e) => trouble(ui, silent(e)),
        Ai::Stopped(e) if Trouble::says(e) => trouble(ui, t(notice::while_it_runs(e)).into()),
        Ai::Stopped(e) => trouble(ui, tf("Claude is off: {}", &[&t(e)])),
    }
    let mut more = false;
    if c.offer != coach::Offer::No {
        ui.add_space(4.0);
        let waits = c.offer == coach::Offer::Taken;
        let label = if waits { "Opening another one…" } else { "Keep Going (Uses 1 More Interview)" };
        more = ui.add_enabled(!waits, Button::new(t(label))).clicked();
        ui.add_space(4.0);
    }
    let small = |text: String, color| Label::new(RichText::new(text).size(SECONDARY).color(color)).wrap();
    ui.horizontal(|ui| {
        label(ui, if c.answer.is_some() { "Their question" } else { "Suggested answer" });
        if c.thinking {
            ui.label(RichText::new(t("Thinking…")).size(SECONDARY).color(theme::accent()));
        }
    });
    if let Some(a) = &c.answer {
        // What they asked, what is behind it, what to say; where it is from
        // comes last.
        if low {
            // The words are under the answer too, or show when pointed at.
            let mut job = egui::text::LayoutJob::simple(a.question.clone(), theme::semibold(17.0), p.text, f32::INFINITY);
            job.wrap.max_rows = 2;
            if !a.question.is_empty() {
                ui.add(Label::new(job).wrap());
            }
            if !a.parts.is_empty() {
                ui.add(Label::new(RichText::new(format!("{}  {}", t("What they want to know"), a.parts)).size(SECONDARY + 1.0).color(theme::accent())).truncate());
            }
            ui.add_space(4.0);
        }
        if !a.question.is_empty() && !low {
            ui.add(Label::new(RichText::new(&a.question).font(theme::semibold(22.0)).line_height(Some(30.0)).color(p.text)).wrap());
            ui.add_space(6.0);
        }
        if !a.parts.is_empty() && !low {
            egui::Frame::NONE.fill(theme::accent().gamma_multiply(0.1)).corner_radius(8).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("What they want to know")).font(theme::semibold(SECONDARY)).color(theme::accent()));
                for part in a.parts.split('／').map(str::trim).filter(|s| !s.is_empty()) {
                    ui.add(Label::new(RichText::new(part).size(15.0).line_height(Some(22.0)).color(p.text)).wrap());
                }
            });
            ui.add_space(12.0);
        }
        if !a.points.is_empty() {
            label(ui, "Suggested answer");
        }
        if a.nothing || (a.points.is_empty() && a.dropped > 0 && !c.thinking) {
            let why = if a.nothing { "Your cards have nothing on this. Say so, and how you would go about it." } else { "Left out: the points didn't match your cards." };
            ui.add(Label::new(RichText::new(t(why)).color(p.text)).wrap());
            ui.add_space(6.0);
        }
        if a.opening && (c.thinking || !a.points.is_empty()) {
            // Before they begin to say the rest, so also while it is written.
            warning(ui, &left_out(1, true));
            ui.add_space(8.0);
        }
        for (i, point) in a.points.iter().enumerate() {
            step(ui, i + 1, point.made, |ui| {
                let color = if point.made { p.secondary } else { p.text };
                let mut job = egui::text::LayoutJob::default();
                let quotes: Vec<_> = a.quotes.iter().filter(|q| q.point == i).collect();
                let mark = if quotes.iter().any(|q| q.missing) { "Your card doesn't say this. Say it if it is true" } else if point.guess { "Only a guess. Say it if it is true" } else if quotes.iter().any(|q| !q.found) { "Not found on your card. Say it if it is true" } else { "" };
                let kind = if point.idea { "Approach" } else if point.screen { "On their screen" } else { "" };
                let line = |font_id, color, height| egui::TextFormat { font_id, color, line_height: Some(height), ..Default::default() };
                if !mark.is_empty() {
                    marked(ui, t(mark));
                } else if !kind.is_empty() {
                    // Lower in the line, so it is level with the larger words:
                    // how high a character sits is up to the Mac's font.
                    let middle = |font| ui.painter().layout_job(egui::text::LayoutJob::single_section("中".into(), line(font, color, 25.0))).mesh_bounds.center().y;
                    let down = middle(egui::FontId::proportional(17.0)) - middle(theme::semibold(SECONDARY));
                    job.append(&format!("{}  ", t(kind)), 0.0, line(theme::semibold(SECONDARY), theme::accent(), 25.0 - down));
                }
                job.append(&point.text, 0.0, line(egui::FontId::proportional(17.0), color, 25.0));
                ui.add(Label::new(job).wrap());
                for q in quotes {
                    let own = if crate::interview::facts::from_of(sent, q.card).is_some() { "From your memory: {}" } else { "Your card: {}" };
                    card_says(ui, (&a.question, i), own, &point.text, &q.text);
                }
            });
        }
        let rest = a.dropped - (a.opening as usize).min(a.dropped);
        if rest > 0 && !a.points.is_empty() && !c.thinking {
            ui.add(small(left_out(rest, false), ORANGE));
            ui.add_space(4.0);
        }
        if !a.gap.is_empty() {
            ui.add(Label::new(RichText::new(tf("Add this yourself: {}", &[&a.gap])).size(SECONDARY + 2.0).color(ORANGE)).wrap());
            ui.add_space(4.0);
        }
        let from = facts_view::sources(a, sent);
        if !from.is_empty() {
            ui.add_space(8.0);
            ui.separator();
            for (n, title) in from {
                ui.add(small(tf("From {}: {}", &[&n, &title]), p.secondary));
            }
        }
        if a.points.iter().any(|p| p.idea) {
            ui.add(small(t("Approaches are not your experience.").into(), p.secondary));
        }
        if a.points.iter().any(|p| p.screen) {
            ui.add(small(t("On their screen: check it there").into(), p.secondary));
        }
    }
    ui.add_space(4.0);
    if c.private {
        // Once, and below all there is to read.
        ui.add(small(t("Something looked like a password or private details and wasn't sent to the AI.").into(), p.secondary));
    }
    if !c.free {
        ui.add(small(tf("US${} · month US${}", &[&format!("{:.3}", c.cost), &format!("{:.2}", c.month)]), if c.warn { ORANGE } else { p.secondary }));
    }
    ui.add_space(14.0);
    more
}

/// What is said about sentences that aren't shown. `opening`: the first one is
/// among them, so the rest has no beginning.
fn left_out(n: usize, opening: bool) -> String {
    let rest = |n: usize| tf("Left out: {} that didn't match your cards. The answer may have a gap.", &[&n.to_string()]);
    match (opening, t("The opening sentence isn't shown. Answer in your own words first, then go on with this.")) {
        (false, _) => rest(n),
        (true, first) if n > 1 => [first, &rest(n - 1)].join(" "),
        (true, first) => first.into(),
    }
}

/// What to know before saying a sentence, over it, in a box that fits it.
fn marked(ui: &mut Ui, text: &str) {
    const PAD: egui::Vec2 = vec2(6.0, 4.0);
    let (color, fill) = warning_colors(ui.visuals().dark_mode);
    let g = ui.painter().layout(text.into(), theme::semibold(SECONDARY + 1.0), color, ui.available_width() - 2.0 * PAD.x);
    // A font leaves more room under the words than over them.
    let ink = g.mesh_bounds;
    // The sentence's number is in the middle of the first 25 points.
    ui.add_space(2.0);
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x, ink.height()) + 2.0 * PAD, Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
    ui.painter().galley(rect.min + PAD - vec2(0.0, ink.top()), g, color);
    ui.add_space(2.0);
}

/// What their card or their memory says (`own` is the text around it), to hold the sentence `said` against: the line of it
/// that the sentence is from, and the rest with a click or a key. A line is
/// never cut, as what is left out may be what limits it: without room for it
/// all of them show, and there is nothing to close. Of a very long one nothing
/// shows until it is opened.
fn card_says(ui: &mut Ui, of: (&str, usize), own: &str, said: &str, text: &str) {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    // Quieter than the sentence, and still easy to read.
    let color = theme::pal(ui).text.lerp_to_gamma(ui.visuals().panel_fill, 0.25);
    let (font, bold) = (egui::FontId::proportional(SECONDARY + 1.0), theme::semibold(SECONDARY + 1.0));
    let wide = |s: String, font: &egui::FontId| ui.painter().layout_no_wrap(s, font.clone(), color).size().x;
    let whole = tf(own, &[&lines.join("／")]);
    let long = crate::interview::coach::long(text);
    let short = if long {
        t("It is long. Open it to compare").to_string()
    } else {
        let n = crate::interview::coach::near(said, &lines);
        let dots = |more: bool| if more { "…" } else { "" };
        format!("{}{}{}", dots(n > 0), lines.get(n).unwrap_or(&""), dots(n + 1 < lines.len()))
    };
    let short = tf(own, &[&short]);
    let room = ui.available_width() - 1.0;
    if !long && (wide(whole.clone(), &font) <= room || lines.len() < 2 || wide(short.clone(), &font) + wide(format!("  {}", t("More")), &bold) > room) {
        ui.add(Label::new(RichText::new(whole).font(font).color(color)).wrap());
        return;
    }
    let id = egui::Id::new(("card-says", of, text));
    let open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_else(crate::interview::coach::opened);
    let mut job = egui::text::LayoutJob::default();
    job.append(if open { &whole } else { &short }, 0.0, egui::TextFormat { font_id: font, color, ..Default::default() });
    job.append(&format!("  {}", t(if open { "Less" } else { "More" })), 0.0, egui::TextFormat { font_id: bold, color: theme::pal(ui).text, ..Default::default() });
    let label = Label::new(job).sense(Sense::click());
    let r = ui.add(label.wrap()).on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &whole));
    ui.ctx().accesskit_node_builder(r.id, |n| n.set_expanded(open));
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand2(vec2(3.0, 1.0)), CornerRadius::same(3), egui::Stroke::new(1.5, theme::accent()), egui::StrokeKind::Outside);
    }
    if r.clicked() {
        ui.data_mut(|d| d.insert_temp(id, !open));
    }
}

/// A sentence with its place in the answer, or a tick once it is said.
fn step(ui: &mut Ui, n: usize, made: bool, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(20.0, 25.0), Sense::hover());
        if made {
            ticked(ui, r.center());
        } else {
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, n, theme::semibold(15.0), theme::accent());
        }
        ui.vertical(add);
    });
    ui.add_space(8.0);
}

fn ticked(ui: &Ui, c: egui::Pos2) {
    ui.painter().add(egui::Shape::line(vec![c + vec2(-5.0, 0.0), c + vec2(-1.5, 4.0), c + vec2(5.0, -4.5)], egui::Stroke::new(2.0, GREEN)));
}

/// Text with a dot in front, and what belongs below it. At least `line` high.
fn bullet(ui: &mut Ui, line: f32, text: RichText, below: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(14.0, line), Sense::hover());
        let middle = ui.vertical(|ui| {
            let text = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Wrap), ui.available_width(), egui::TextStyle::Body);
            // Where the letters of its first line are drawn: each font puts
            // them somewhere else in the line.
            let drawn = text.rows.first().map(|l| l.pos.y + l.visuals.mesh_bounds.center().y).filter(|y| y.is_finite());
            let top = ui.add(Label::new(text)).rect.top();
            below(ui);
            top + drawn.unwrap_or(line / 2.0)
        });
        let dot = egui::pos2(r.center().x, (middle.inner * 2.0).round() / 2.0);
        ui.painter().rect_filled(egui::Rect::from_center_size(dot, vec2(6.0, 6.0)), CornerRadius::same(3), theme::accent());
    });
    ui.add_space(4.0);
}

/// A card to glance at while talking.
fn card(ui: &mut Ui, c: &Card, large: bool) {
    let p = theme::pal(ui);
    let (title, text) = if large { (20.0, 17.0) } else { (16.0, 15.0) };
    if !c.title.trim().is_empty() {
        ui.add(Label::new(RichText::new(c.title.trim()).font(theme::semibold(title)).color(p.text)).wrap());
        ui.add_space(8.0);
    }
    for point in c.shown_points() {
        bullet(ui, 24.0, RichText::new(point).size(text).color(p.text), |_| {});
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interview::yours::stand::{Stand, until};
    use crate::interview::yours::{Ask, Pick};

    mod fits;

    #[test]
    fn an_address_is_told_from_a_description() {
        assert_eq!(address("https://example.com/job/1"), Some("https://example.com/job/1"));
        assert_eq!(address("AI 架構師 www.example.com/job?id=2，下週一"), Some("www.example.com/job?id=2"));
        assert_eq!(address("AI 架構師"), None);
        assert_eq!(address(&format!("{}https://example.com", "負責規劃 AI 平台。".repeat(12))), None, "a description");
        assert_eq!(with_page("https://a.example/1", "https://a.example/1", " 職缺內容 "), "職缺內容");
        assert_eq!(with_page("AI 架構師 https://a.example/1", "https://a.example/1", "職缺內容"), "AI 架構師\n職缺內容");
    }

    /// Cards as full as they get, and a job: most of it made up, two with a secret.
    fn full(mark: &str) -> (Vec<Card>, String) {
        let fill = |i: usize, n: usize| format!("{mark}{i}，負責排班和盤點，把等候時間從 {i} 分鐘降到 7 分鐘，共 1,200 人使用 CRM2.0。").chars().cycle().take(n).collect::<String>();
        let mut cards: Vec<Card> = (0..20).map(|i| Card { title: fill(i, 60), keywords: fill(i, 600), points: fill(i, 600), ..Card::default() }).collect();
        cards[3].points = "後台密碼：Sunny2024!，帶 8 人維運".into();
        (cards, fill(99, cards::JOB_ROOM - 40) + "測試站密碼：Star5566!，會盤點")
    }

    /// The page before an interview, this many frames of it.
    fn prepared(st: &mut State, frames: usize) -> String {
        crate::i18n::CHINESE_HERE.set(true);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut found = vec![];
        for _ in 0..frames {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 9000.0));
            let out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| prepare(ui, st));
            found.clear();
            out.shapes.iter().for_each(|s| texts(&s.shape, &mut found));
        }
        found.iter().map(|(_, g)| g.text().to_string()).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn what_goes_is_looked_through_once_not_with_every_frame() {
        let mut st = State::new();
        let (cards, job) = full("畫面");
        st.for_test(cards);
        (st.job, st.past) = (job, Default::default());
        let done = |st: &mut State, frames| {
            let before = secrets::WRITTEN.get();
            prepared(st, frames);
            secrets::WRITTEN.get() - before
        };
        assert!((1..=22).contains(&done(&mut st, 100)), "each card and the job once");
        assert_eq!(done(&mut st, 100), 0);
        st.cards[5].points.push('改');
        assert!((1..=2).contains(&done(&mut st, 100)), "only the one that was changed");
        // The page after an interview says a price, too.
        let lines = vec![Line { who: Who::Me, text: "我帶 8 個人。".into(), start: 0.0, end: 2.0 }];
        let before = secrets::WRITTEN.get();
        for _ in 0..100 {
            review::most(&lines, &st.cards, &st.job);
        }
        assert_eq!(secrets::WRITTEN.get() - before, 0);
    }

    #[test]
    fn it_says_what_is_kept_back_only_where_something_is() {
        let says = "看起來像密碼或個資";
        let mut st = State::new();
        let card = |points: &str| Card { title: "維運".into(), points: points.into(), ..Card::default() };
        st.for_test(vec![card("帶 8 人維運"), card("錯誤率由 12% 降到 3%")]);
        (st.job, st.past) = ("需要會排班，專線 02-2765-4321".into(), Default::default());
        assert_eq!(prepared(&mut st, 3).matches(says).count(), 0);
        st.cards[0].points = "後台密碼：Sunny2024!，帶 8 人維運".into();
        assert_eq!(prepared(&mut st, 3).matches(says).count(), 1);
        st.job = "測試站密碼：Star5566!，會盤點".into();
        assert_eq!(prepared(&mut st, 3).matches(says).count(), 2);
    }

    #[test]
    fn a_key_at_the_edge_of_a_long_job_isnt_cut_in_two() {
        let long = format!("{}\nAPI_KEY=stg_key_Lm4Nq8Rv2Tx6Wz0Bd\n{}", "字".repeat(cards::JOB_ROOM - 20), "尾".repeat(500));
        for job in [job_in_room(&long), with_page("https://a.example/1", "https://a.example/1", &long)] {
            assert!(!job.contains("stg") && job.chars().count() <= cards::JOB_ROOM, "{} letters", job.chars().count());
        }
        // Pasted into the field, which has room for no more either.
        crate::i18n::CHINESE_HERE.set(true);
        let mut st = State::new();
        st.for_test(vec![]);
        (st.locked, st.job) = (false, String::new());
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut frame = |events: Vec<egui::Event>| {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 600.0));
            let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, focused: true, ..Default::default() }, |ui| { this_job(ui, &mut st); });
        };
        let button = |pressed| egui::Event::PointerButton { pos: egui::pos2(100.0, 70.0), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        for e in [vec![], vec![egui::Event::PointerMoved(egui::pos2(100.0, 70.0))], vec![button(true)], vec![button(false)], vec![egui::Event::Paste(long.clone())], vec![], vec![egui::Event::Text("多".into())], vec![]] {
            frame(e);
        }
        assert!(st.job.starts_with("字字") && !st.job.contains("stg") && st.job.chars().count() <= cards::JOB_ROOM, "{} letters", st.job.chars().count());
    }

    #[test]
    fn a_card_from_before_makes_room_for_the_answer() {
        let point = crate::interview::coach::Point { text: "一句".into(), source: "卡".into(), made: false, screen: false, idea: false, guess: false };
        let shown = |ai, thinking, points: usize| Shown { ai, thinking, answer: Some(Answer { from: Some(10.0), points: vec![point.clone(); points], ..Answer::default() }), ..Shown::default() };
        assert!(in_the_way(&shown(Ai::Ready, false, 1), 5.0) && in_the_way(&shown(Ai::Failed(String::new()), true, 0), 5.0));
        assert!(!in_the_way(&shown(Ai::Ready, false, 1), 12.0), "a newer one");
        for c in [shown(Ai::Ready, false, 0), shown(Ai::Failed(String::new()), false, 1), shown(Ai::Limit, false, 1), Shown::default()] {
            assert!(!in_the_way(&c, 5.0));
        }
    }

    #[test]
    fn dragging_the_divider_moves_it_and_a_double_click_puts_it_back() {
        let ctx = egui::Context::default();
        let (mut share, mut keep, mut time) = (None, 0, 0.0);
        let mut frame = |share: &mut Option<f32>, events: Vec<egui::Event>| {
            time += 0.05;
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 1000.0));
            let input = egui::RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() };
            let _ = ctx.run_ui(input, |ui| keep += divider(ui, share, screen, talk_height(1000.0, *share, false)) as i32);
        };
        let to = |y: f32| egui::Event::PointerMoved(egui::pos2(200.0, y));
        let button = |y: f32, pressed| egui::Event::PointerButton { pos: egui::pos2(200.0, y), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut share, vec![]);
        for e in [vec![to(665.0)], vec![button(665.0, true)], vec![to(500.0)], vec![to(405.0)], vec![button(405.0, false)], vec![]] {
            frame(&mut share, e);
        }
        assert!((share.unwrap() - 0.6).abs() < 0.001, "{share:?}");
        for _ in 0..2 {
            frame(&mut share, vec![button(405.0, true)]);
            frame(&mut share, vec![button(405.0, false)]);
        }
        frame(&mut share, vec![]);
        assert_eq!(share, None);
        assert_eq!(keep, 2, "kept once each");
    }

    #[test]
    fn a_card_only_changes_with_the_click() {
        let card = |title: &str, points: &str| Card { title: title.into(), points: points.into(), ..Card::default() };
        // Where the button is that does it, found by clicking down the page.
        let run = |f: &Finding, prepare: &dyn Fn(&mut Checking), locked: bool, click: bool| {
            let (mut cards, mut c) = (vec![card("團隊", "帶 25 人"), card("別的", "不變")], Checking::default());
            prepare(&mut c);
            let (ctx, mut done, mut time) = (egui::Context::default(), None, 0.0);
            theme::install_fonts(&ctx);
            let mut frame = |events: Vec<egui::Event>| {
                time += 0.05;
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 600.0));
                let input = egui::RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() };
                let _ = ctx.run_ui(input, |ui| done = done.or(finding(ui, &mut cards, locked, &mut c, 0, f, false)));
                done
            };
            frame(vec![]);
            for y in (0..600).step_by(6).filter(|_| click) {
                let pos = egui::pos2(24.0, y as f32);
                let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                if frame(vec![egui::Event::PointerMoved(pos)]).or(frame(vec![button(true)])).or(frame(vec![button(false)])).is_some() {
                    break;
                }
            }
            (done, cards.iter().map(|c| c.points.clone()).collect::<Vec<_>>())
        };
        let before = vec!["帶 25 人".to_string(), "不變".into()];
        let one = Finding { quote: "帶 25 人".into(), at: Some("團隊".into()), ask: "怎麼帶".into(), ..Finding::default() };
        let typed = |c: &mut Checking| drop(c.answers.insert(0, "我排班".into()));
        assert_eq!(run(&one, &typed, false, false), (None, before.clone()), "typing alone changes nothing");
        assert_eq!(run(&one, &typed, true, true).1, before, "nor when they can't be saved");
        assert_eq!(run(&one, &typed, false, true), (Some(Done::Added), vec!["帶 25 人\n我排班".into(), "不變".into()]));
        let two = Finding { quote: "管理 30 人".into(), other: "帶 25 人".into(), other_at: Some("團隊".into()), ..one.clone() };
        let two = Finding { at: None, ..two };
        let fixed = |c: &mut Checking| drop(c.fixes.insert(0, "帶 30 人".into()));
        assert_eq!(run(&two, &fixed, false, false), (None, before));
        assert_eq!(run(&two, &fixed, false, true), (Some(Done::Added), vec!["帶 30 人".into(), "不變".into()]));
    }

    #[test]
    fn both_parts_stay_readable_wherever_it_is_dragged() {
        assert_eq!(talk_height(1000.0, None, false), 340.0);
        assert_eq!(talk_height(1000.0, Some(0.6), false), 600.0);
        for tall in [120.0, 300.0, 900.0] {
            for share in [None, Some(-1.0), Some(0.0), Some(0.5), Some(9.0), Some(f32::NAN)] {
                let h = talk_height(tall, share, false);
                assert!(h >= 60.0 && tall - h >= 60.0, "{tall} {share:?}: {h}");
            }
        }
    }

    #[test]
    fn closing_the_window_ends_it_and_forgets_the_consent() {
        let mut st = State::new();
        st.for_test(vec![]);
        st.start(Source::File("/none".into()));
        assert!(st.live.is_none(), "not without consent");
        st.consent = Consent { told: true, transcript: true, suggestions: true, cloud: false, screen: false, keep: false };
        st.start(Source::File("/none".into()));
        assert!(st.open(), "an update waits");
        st.closed();
        assert!(st.live.is_none() && !st.running());
        st.take().1.into_iter().for_each(|c| c.join().unwrap());
        assert!(!st.open());
        assert_eq!(st.consent, Consent::default());
    }

    /// Its last words take a moment: quitting, updates and deleting wait.
    #[test]
    fn what_was_agreed_to_is_saved_after_the_window_closes() {
        let dir = std::env::temp_dir().join(format!("openwhy-closing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::new();
        st.for_test(vec![]);
        st.folder = dir.clone();
        st.live = Some(Interview::slow_for_test(dir.clone()));
        std::thread::sleep(Duration::from_millis(700));
        st.closed();
        assert!(st.open() && past::list(&dir).0.is_empty());
        st.delete(None);
        assert!(st.past_problem.is_some());
        let (live, closing) = st.take();
        assert!(live.is_none());
        closing.into_iter().for_each(|c| c.join().unwrap());
        assert_eq!(past::list(&dir).0[0].1.lines[0].text, "最後一句");
        st.delete(None);
        assert!(st.past_problem.is_none() && past::list(&dir).0.is_empty());
    }

    /// What `add` shows in a window this wide, in Chinese. Nothing may stick
    /// out on the right or be squeezed into a column of single letters.
    fn drawn(width: f32, add: impl FnMut(&mut Ui)) -> String {
        pressed(width, "", add)
    }

    fn texts(s: &egui::Shape, out: &mut Vec<(egui::Rect, Arc<egui::Galley>)>) {
        match s {
            egui::Shape::Text(t) => out.push((t.visual_bounding_rect(), t.galley.clone())),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
            _ => {}
        }
    }

    /// The same after a click on this text, if any.
    fn pressed(width: f32, press: &str, add: impl FnMut(&mut Ui)) -> String {
        clicked(width, press, |text| text == press, add)
    }

    /// The same after a click on the first text that is the one.
    fn clicked(width: f32, press: &str, is: impl Fn(&str) -> bool, mut add: impl FnMut(&mut Ui)) -> String {
        crate::i18n::CHINESE_HERE.set(true);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 6000.0));
        let mut found = vec![];
        for n in 0..9 {
            let mut events = vec![];
            if let (3..=5, false) = (n, press.is_empty()) {
                let pos = found.iter().find(|(_, g): &&(egui::Rect, Arc<egui::Galley>)| is(g.text())).unwrap_or_else(|| panic!("no {press}")).0.center();
                events.push(if n == 3 { egui::Event::PointerMoved(pos) } else { egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: n == 4, modifiers: Default::default() } });
            }
            let input = egui::RawInput { screen_rect: Some(screen), time: Some(n as f64 * 0.3), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| body(ui, "drawn", &mut add));
            out.textures_delta.clear();
            found.clear();
            out.shapes.iter().for_each(|s| texts(&s.shape, &mut found));
        }
        for (rect, g) in found.iter().filter(|(_, g)| !g.text().is_empty()) {
            let text = g.text();
            assert!(rect.left() >= 0.0 && rect.right() <= width - 16.0 + 1.0, "sticks out at {rect:?}: {text}");
            // The lines that it has itself aside.
            let rows = g.rows.len() - text.matches('\n').count();
            assert!(rows < 3 || text.chars().count() / rows >= 8, "squeezed into {rows} rows: {text}");
        }
        found.iter().map(|(_, g)| g.text().to_string() + "\n").collect()
    }

    #[test]
    fn the_voices_fit_the_smallest_window_and_say_where_better_ones_are() {
        let voice = |id: &str, name: &str, quality: u8| -> Voice { serde_json::from_value(serde_json::json!({"id": id, "name": name, "lang": "zh-TW", "quality": quality})).unwrap() };
        let mut st = State::new();
        st.for_test(vec![]);
        st.prefs = Prefs::default();
        st.lang = Lang::Chinese;
        st.voices = vec![voice("a.compact", "Meijia", 1)];
        let plain = drawn(360.0, |ui| w::card(ui, |ui| voicing(ui, &mut st)));
        for text in ["自動選最好的：美佳（基本）", "沉穩慢速", "低沉", "慢一點", "試聽", "系統設定 > 輔助使用 > 語音內容 > 系統聲音", "不能代你下載"] {
            assert!(plain.contains(text), "{text}\n{plain}");
        }
        st.voices.push(voice("a.premium", &format!("{} (Premium)", "A Very Long Name ".repeat(6)), 3));
        st.prefs.say.chinese = Some("a.premium".into());
        let better = drawn(360.0, |ui| w::card(ui, |ui| voicing(ui, &mut st)));
        assert!(!better.contains("系統設定") && better.contains("A Very Long"), "{better}");
        // The one they picked is gone: the best one again.
        st.voices.pop();
        assert!(drawn(360.0, |ui| w::card(ui, |ui| voicing(ui, &mut st))).contains("自動選最好的：美佳"));
        st.voices.clear();
        assert!(drawn(360.0, |ui| w::card(ui, |ui| voicing(ui, &mut st))).contains("這台 Mac 預設的聲音"));
    }

    /// A made-up home folder with this many files of memory.
    fn memories(name: &str, files: usize) -> (std::path::PathBuf, Vec<memory::File>) {
        let home = std::env::temp_dir().join(format!("openwhy-memories-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for n in 0..files {
            let d = home.join(format!(".claude/projects/a-project-with-a-rather-long-name-{}/memory", n % 7));
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(format!("a-file-with-a-long-name-about-the-work-{n}.md")), format!("第 {n} 個檔案：我帶過 25 人的團隊，把盤點誤差由 3% 降到 0.5%，金鑰 ghp_a1B2c3D4e5F6g7H8a1B2")).unwrap();
        }
        std::fs::create_dir_all(&home).unwrap();
        let found = memory::find_in(&home);
        (home, found)
    }

    #[test]
    fn ai_memory_is_only_read_once_it_is_ticked() {
        let (home, files) = memories("ticked", 60);
        let name = files[1].name.clone();
        let mut m = Memory::new(files);
        assert!(m.chosen().is_empty(), "none at first");
        let shown = drawn(360.0, |ui| remembered(ui, &mut m));
        for text in ["這台 Mac 上的 AI 記憶", "讀取勾選的檔案（0）", "網頁版的 AI", "複製提示詞", name.as_str()] {
            assert!(shown.contains(text), "{text}\n{shown}");
        }
        assert!(!shown.contains("25 人") && m.reading.is_none(), "names only");
        assert!(pressed(360.0, &name, |ui| remembered(ui, &mut m)).contains("讀取勾選的檔案（1）"));
        assert_eq!(m.chosen().iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), [name.as_str()]);
        assert!(pressed(360.0, "看提示詞", |ui| remembered(ui, &mut m)).contains("只列我本人做過的事"));
        std::fs::remove_dir_all(home).unwrap();
        // Nothing here: straight to the web.
        let mut m = Memory::new(vec![]);
        let shown = pressed(360.0, "複製提示詞", |ui| remembered(ui, &mut m));
        assert!(shown.contains("沒有找到") && shown.contains("改用下面的方法") && shown.contains("已複製") && !shown.contains("讀取勾選"), "{shown}");
    }

    #[test]
    fn ai_memory_is_looked_over_before_anything_is_sent() {
        let (home, files) = memories("sent", 2);
        let mut st = State::new();
        st.for_test(vec![]);
        (st.has_key, st.import) = (true, Some(Importing { memory: Some(Memory::new(files.clone())), ..Importing::new(Into::Cards) }));
        let real = home.canonicalize().unwrap();
        let read = |files: &[memory::File]| memory::read_in(&real, files, import::ROOM);
        fn at(st: &mut State) -> &mut Importing {
            st.import.as_mut().unwrap()
        }
        fn notes(st: &mut State) -> &mut Notes {
            at(st).memory.as_mut().unwrap().change()
        }
        // The web's answer first, then files: both stay.
        notes(&mut st).pasted.text = "網頁版記得：我寫過銷售報表，密碼：hunter22".into();
        for (n, files) in [&files[..1], &files].into_iter().enumerate() {
            at(&mut st).take_notes(read(files));
            assert_eq!(at(&mut st).sent().matches("【Claude Code").count(), n, "not there before it was looked through");
            at(&mut st).settle();
        }
        let sent = at(&mut st).sent();
        assert!(sent.contains("第 0 個") && sent.contains("第 1 個") && sent.matches("【Claude Code · a-file").count() == 2 && sent.contains("銷售報表") && !sent.contains("ghp_") && !sent.contains("a-project"), "{sent}");
        let shown = drawn(360.0, |ui| importing(ui, &mut st));
        for text in ["共 2 處", "看起來像密碼、金鑰或個資的行，OpenWhy 會先整行拿掉。它會漏，請自己看過", "可以放回", "不能放回", "第 1 行", "公司機密", "現在還不會送出", "看要送出的全文", "已讀入", "只給你看，不會送出"] {
            assert!(shown.contains(text), "{text}\n{shown}");
        }
        assert!(!shown.contains("審查素材"), "no check for an AI's rules");
        pressed(360.0, "看要送出的全文", |ui| importing(ui, &mut st));
        at(&mut st).settle();
        let sent = drawn(360.0, |ui| importing(ui, &mut st));
        assert!(at(&mut st).drafts.is_none() && sent.contains("還沒送出") && !sent.contains("hunter22"), "what was pasted is looked through before it goes: {sent}");
        assert!(pressed(360.0, "顯示原本的內容", |ui| importing(ui, &mut st)).contains("原本是：網頁版記得：我寫過銷售報表，密碼：hunter22"));
        assert!(pressed(360.0, "不是機密，放回", |ui| importing(ui, &mut st)).contains("密碼：hunter22"));
        assert_eq!(notes(&mut st).clean(), 0, "then it may go, with what they put back");
        assert!(at(&mut st).memory.as_ref().unwrap().goes.is_none());
        // Too long: said, not cut.
        notes(&mut st).pasted.text = "帶過 25 人。".repeat(5000);
        let shown = drawn(360.0, |ui| importing(ui, &mut st));
        assert!(shown.contains("最多只能送 30000 字") && at(&mut st).sent().chars().count() > import::ROOM, "{shown}");
        pressed(360.0, "看要送出的全文", |ui| importing(ui, &mut st));
        assert!(at(&mut st).drafts.is_none());
        notes(&mut st).remove(0);
        let room = import::ROOM.saturating_sub(at(&mut st).memory.as_mut().unwrap().seen().long);
        at(&mut st).take_notes(memory::read_in(&real, &files, room));
        at(&mut st).settle();
        assert!(drawn(360.0, |ui| importing(ui, &mut st)).contains("放不下，沒有讀進來"));
        std::fs::remove_dir_all(home).unwrap();
    }

    /// The last page, with this pasted; what the person put back is known.
    fn last_page(text: &str) -> State {
        let mut st = State::new();
        st.for_test(vec![]);
        let mut i = Importing { memory: Some(Memory::new(vec![])), ..Importing::new(Into::Cards) };
        i.memory.as_mut().unwrap().change().pasted.text = text.into();
        (st.has_key, st.import) = (true, Some(i));
        pressed(360.0, "看要送出的全文", |ui| importing(ui, &mut st));
        st.import.as_mut().unwrap().settle();
        st
    }

    fn goes_of(st: &mut State) -> &mut Goes {
        st.import.as_mut().unwrap().memory.as_mut().unwrap().goes.as_mut().unwrap()
    }

    const SEND: &str = "我看過了，送出";

    #[test]
    fn all_that_goes_is_shown_and_nothing_goes_before_they_say_so() {
        let text: String = (0..160).map(|n| format!("第 {n} 件事：我帶過 25 人的門市團隊，把 <盤點> 誤差降低。\n")).collect();
        let mut st = last_page(&text);
        let shown = drawn(360.0, |ui| importing(ui, &mut st));
        assert!(st.import.as_ref().unwrap().drafts.is_none(), "shown, not sent");
        let whole = goes_of(&mut st).whole().0.to_string();
        // Letter for letter what is asked: also in the frame around it.
        let asked = import::request(&whole, true)["messages"][0]["content"].as_str().unwrap().to_string();
        assert_eq!(asked, format!("<AI記憶>\n{whole}\n</AI記憶>"));
        let fields: Vec<String> = goes_of(&mut st).parts[0].chunks.iter().map(|c| c.text.clone() + c.then).collect();
        assert_eq!(whole, format!("【{}】\n{}", goes_of(&mut st).parts[0].label, fields.concat()));
        assert!(fields.len() >= 3 && fields.iter().all(|f| shown.contains(f.trim_end())), "{shown}");
        for text in [&format!("全文共 {} 字，分成 {} 段", whole.chars().count(), fields.len()), "第 1 段，共", "第 159 件事", "全文到這裡結束", SEND] {
            assert!(shown.contains(text), "{text}\n{shown}");
        }
        assert_eq!(shown.matches("自動檢查會漏，尤其是一般句子裡的人名、病情，以及家人、同事、客戶或病人的資料，請自己看過").count(), 2, "above it and at the button");
        assert!(shown.find("第 159 件事") < shown.find(SEND), "the button is below the end");
        pressed(360.0, SEND, |ui| importing(ui, &mut st));
        let i = st.import.as_mut().unwrap();
        i.settle();
        assert!(i.drafts.is_some());
        assert_eq!(memory::whole(&i.memory.as_ref().unwrap().parts), whole, "that very text");
    }

    #[test]
    fn a_change_after_they_said_so_needs_them_to_say_it_again() {
        let mut st = last_page(&format!("{LONG}\n我女朋友很支持我換工作"));
        // Changed while it is looked through once more.
        goes_of(&mut st).agree();
        let g = goes_of(&mut st);
        g.parts[0].chunks[0].text = LONG.into();
        g.touched();
        st.import.as_mut().unwrap().settle();
        let shown = drawn(360.0, |ui| importing(ui, &mut st));
        assert!(st.import.as_ref().unwrap().drafts.is_none() && shown.contains("按下之後內容又改了"), "{shown}");
        // Said again, it goes as it is now. Back from the drafts, once more.
        for _ in 0..2 {
            pressed(360.0, SEND, |ui| importing(ui, &mut st));
            let i = st.import.as_mut().unwrap();
            i.settle();
            let sent = memory::whole(&i.memory.as_ref().unwrap().parts);
            assert!(i.drafts.take().is_some() && sent.contains("25 人") && !sent.contains("女朋友"), "{sent}");
            drawn(360.0, |ui| importing(ui, &mut st));
            assert!(st.import.as_ref().unwrap().drafts.is_none(), "not by itself");
        }
    }

    /// As on the keyboard, in the field itself.
    #[test]
    fn what_goes_can_be_deleted_right_there() {
        let mut st = last_page(LONG);
        let id = goes_of(&mut st).parts[0].chunks[0].id;
        let ctx = egui::Context::default();
        crate::i18n::CHINESE_HERE.set(true);
        theme::install_fonts(&ctx);
        let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        for (n, events) in [vec![], vec![], vec![key(egui::Key::A, egui::Modifiers::COMMAND)], vec![egui::Event::Text("我寫過 <12> 份銷售報表，都準時交出，主管很滿意。".into())]].into_iter().enumerate() {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 900.0))), time: Some(n as f64), events, focused: true, ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                ui.memory_mut(|m| m.request_focus(egui::Id::new(("goes", id))));
                importing(ui, &mut st);
            });
        }
        let whole = goes_of(&mut st).whole().0;
        assert!(whole.ends_with("我寫過 ＜12＞ 份銷售報表，都準時交出，主管很滿意。") && !whole.contains("25 人") && goes_of(&mut st).changes().len() == 1, "{whole}");
    }

    #[test]
    fn what_is_typed_on_the_last_page_is_looked_through_too() {
        let mut st = last_page(LONG);
        let g = goes_of(&mut st);
        let old = g.parts[0].chunks[0].id;
        g.parts[0].chunks[0].text += "\n密碼：Zx81kQ1p";
        g.touched();
        pressed(360.0, SEND, |ui| importing(ui, &mut st));
        st.import.as_mut().unwrap().settle();
        let shown = drawn(360.0, |ui| importing(ui, &mut st));
        assert!(st.import.as_ref().unwrap().drafts.is_none() && shown.contains("又被拿掉一些") && !shown.contains("Zx81kQ1p") && shown.contains("25 人"), "{shown}");
        assert_ne!(goes_of(&mut st).parts[0].chunks[0].id, old, "Undo doesn't bring it back");
        pressed(360.0, SEND, |ui| importing(ui, &mut st));
        st.import.as_mut().unwrap().settle();
        assert!(st.import.as_ref().unwrap().drafts.is_some());
    }

    #[test]
    fn what_was_put_back_goes_and_a_text_too_long_does_not() {
        let mut st = last_page(LONG);
        let i = st.import.as_mut().unwrap();
        let m = i.memory.as_mut().unwrap();
        m.goes = None;
        let n = m.change();
        n.pasted.text = format!("{LONG}\n密碼：Zx81kQ1p\n最後一行");
        n.clean();
        let id = n.places()[0].id;
        n.restore(id);
        i.send();
        i.settle();
        let g = goes_of(&mut st);
        g.parts[0].chunks[0].text = g.parts[0].chunks[0].text.replace("最後一行", "改過的一行");
        g.touched();
        pressed(360.0, SEND, |ui| importing(ui, &mut st));
        let i = st.import.as_mut().unwrap();
        i.settle();
        let sent = memory::whole(&i.memory.as_ref().unwrap().parts);
        assert!(i.drafts.take().is_some() && sent.contains("Zx81kQ1p") && sent.contains("改過的一行"), "{sent}");
        let g = goes_of(&mut st);
        g.parts[0] = Part::new("a", &"帶過 25 人。\n".repeat(5000));
        g.touched();
        let whole = g.whole().0;
        assert!(whole.chars().count() > import::ROOM);
        // Too tall for the test's window: the button's own page is enough.
        g.parts[0].chunks.truncate(1);
        g.whole = Some((whole, 0.1));
        pressed(360.0, SEND, |ui| importing(ui, &mut st));
        assert!(goes_of(&mut st).looking.is_none() && st.import.as_ref().unwrap().drafts.is_none());
        assert!(pressed(360.0, "回上一頁", |ui| importing(ui, &mut st)).contains("看要送出的全文"));
    }

    /// Two quick clicks on the page before: the second one lands on the button
    /// that sends, which wasn't there when they began.
    #[test]
    fn the_second_of_two_clicks_sends_nothing() {
        let mut st = last_page(LONG);
        // It may have been drawn already, by another clock.
        goes_of(&mut st).calm();
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let frame =|st: &mut State, time: f64,events: Vec<egui::Event>| {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 1500.0))), time: Some(time), events, ..Default::default() };
            let out = ctx.run_ui(input, |ui| importing(ui, st));
            let mut found = vec![];
            out.shapes.iter().for_each(|s| texts(&s.shape, &mut found));
            found.iter().find(|(_, g)| g.text() == SEND).map(|f| f.0.center())
        };
        frame(&mut st, 10.0, vec![]);
        let pos = frame(&mut st, 10.02, vec![]).expect(SEND);
        let mouse = |pressed| vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
        // At once; and pressed too early but let go later.
        for (down, up) in [(10.05, 10.1), (10.15, 10.2), (10.4, 10.7)] {
            frame(&mut st, down, mouse(true));
            frame(&mut st, (down + up) / 2.0, vec![]);
            frame(&mut st, up, mouse(false));
            assert!(goes_of(&mut st).looking.is_none() && goes_of(&mut st).agreed.is_none(), "{down} to {up}");
        }
        for (n, time) in [10.8, 10.85, 10.9].into_iter().enumerate() {
            frame(&mut st, time, if n == 0 { vec![] } else { mouse(n == 1) });
        }
        assert!(goes_of(&mut st).looking.is_some(), "a click of its own does");
    }

    /// Looked through twice: the first time, something is taken out.
    fn second_look(text: &str) -> State {
        let mut st = last_page(text);
        assert!(st.import.as_ref().unwrap().memory.as_ref().unwrap().goes.is_none());
        pressed(360.0, "看要送出的全文", |ui| importing(ui, &mut st));
        st.import.as_mut().unwrap().settle();
        st
    }

    #[test]
    fn what_they_changed_on_the_last_page_is_still_so_on_the_page_before() {
        let mut st = second_look(&format!("{LONG}\n密碼：Zx81kQ1p\n我帶過三個實習生\n女朋友很支持我\n結尾"));
        let g = goes_of(&mut st);
        let c = &mut g.parts[0].chunks[0];
        c.text = c.text.replace("女朋友很支持我\n", "").replace("結尾", "新的結尾");
        g.touched();
        assert!(pressed(360.0, "回上一頁", |ui| importing(ui, &mut st)).contains("看要送出的全文"));
        let i = st.import.as_mut().unwrap();
        let m = i.memory.as_ref().unwrap();
        assert!(m.goes.is_none() && !m.notes.pasted.text.contains("女朋友") && !m.notes.pasted.text.contains("Zx81kQ1p") && m.notes.pasted.text.contains("新的結尾"), "{}", m.notes.pasted.text);
        // What was taken out can still be put back, where it was.
        let places = m.notes.places();
        assert!(places.len() == 1 && places[0].was.as_deref() == Some("密碼：Zx81kQ1p"), "{places:?}");
        pressed(360.0, "看要送出的全文", |ui| importing(ui, &mut st));
        st.import.as_mut().unwrap().settle();
        let whole = goes_of(&mut st).whole().0;
        assert!(whole.contains("三個實習生\n新的結尾") && !whole.contains("女朋友") && !whole.contains("Zx81kQ1p"), "{whole}");
    }

    #[test]
    fn another_kind_of_space_is_nothing_that_was_taken_out() {
        let mut st = last_page(LONG);
        let g = goes_of(&mut st);
        g.parts[0].chunks[0].text += "\n我也\t帶過\u{a0}三個\u{200b}新人";
        g.touched();
        pressed(360.0, SEND, |ui| importing(ui, &mut st));
        let i = st.import.as_mut().unwrap();
        i.settle();
        let sent = memory::whole(&i.memory.as_ref().unwrap().parts);
        assert!(i.drafts.is_some() && i.problem.is_none() && sent.ends_with("我也 帶過 三個新人"), "{:?} {sent}", i.problem);
    }

    #[test]
    fn a_row_of_gaps_is_one_line_and_what_is_shown_is_what_goes() {
        let secrets: String = (0..30).map(|n| format!("密碼：Zx{n}81kQ1p\n")).collect();
        let mut st = second_look(&format!("{LONG}\n{secrets}我帶過三個實習生\n［已移除，連續 9 行］\n密碼：Ab77kQ1p\n結尾"));
        let whole = goes_of(&mut st).whole().0;
        let label = goes_of(&mut st).parts[0].label.clone();
        assert_eq!(&*whole, format!("【{label}】\n{LONG}\n［已移除，連續 30 行］\n我帶過三個實習生\n［已移除，連續 9 行］\n［已移除］\n結尾"));
        let shown = drawn(360.0, |ui| importing(ui, &mut st));
        for text in [whole.split_once('\n').unwrap().1, &format!("全文共 {} 字，分成 1 段", whole.chars().count()), &format!("這段 {} 字", whole.chars().count() - label.chars().count() - 3)] {
            assert!(shown.contains(text), "{text}\n{shown}");
        }
        // Changed elsewhere, a row is still one that can be put back.
        let g = goes_of(&mut st);
        g.parts[0].chunks[0].text = g.parts[0].chunks[0].text.replace("結尾", "新的結尾");
        g.touched();
        pressed(360.0, SEND, |ui| importing(ui, &mut st));
        let i = st.import.as_mut().unwrap();
        i.settle();
        assert!(i.drafts.take().is_some(), "{:?}", i.problem);
        assert!(memory::whole(&i.memory.as_ref().unwrap().parts).contains("［已移除，連續 30 行］"));
        pressed(360.0, "回上一頁", |ui| importing(ui, &mut st));
        assert_eq!(st.import.as_ref().unwrap().memory.as_ref().unwrap().notes.places().len(), 30);
    }

    /// A page with this pasted, and the scan in the test's hands.
    fn scanning(text: &str) -> (State, std::sync::mpsc::Sender<(Notes, usize)>) {
        let mut st = State::new();
        st.for_test(vec![]);
        let mut i = Importing { memory: Some(Memory::new(vec![])), ..Importing::new(Into::Cards) };
        let m = i.memory.as_mut().unwrap();
        m.change().pasted.text = text.into();
        let (tx, done) = channel();
        m.scan = Some(Scan { version: m.version, read: None, done, _halt: Halt::default() });
        (st.has_key, st.import) = (true, Some(i));
        (st, tx)
    }

    const LONG: &str = "我帶過 25 人的門市團隊，把盤點誤差由 3% 降到 0.5%。";

    #[test]
    fn nothing_goes_while_it_is_looked_through() {
        let (mut st, tx) = scanning(LONG);
        let shown = pressed(360.0, "看要送出的全文", |ui| importing(ui, &mut st));
        let i = st.import.as_ref().unwrap();
        assert!(shown.matches("正在找可能是機密或個資的內容").count() == 2 && i.drafts.is_none() && i.memory.as_ref().unwrap().scan.is_some(), "{shown}");
        // It fails: said, nothing sent, and the button is back.
        drop(tx);
        let shown = drawn(360.0, |ui| importing(ui, &mut st));
        let i = st.import.as_ref().unwrap();
        assert!(shown.contains("沒有送出") && !shown.contains("正在找") && i.drafts.is_none() && i.memory.as_ref().unwrap().scan.is_none(), "{shown}");
        assert!(!shown.contains("已移除所有"), "never promised");
    }

    fn said(s: &str) {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open("/tmp/probe.txt").unwrap();
        writeln!(f, "{s}").unwrap();
    }

    /// The thread in the background holds the other end of the flag.
    fn ends(halt: Arc<AtomicBool>) -> Duration {
        let at = Instant::now();
        let mut polls = vec![];
        while Arc::strong_count(&halt) > 1 && at.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(2));
            polls.push(at.elapsed().as_micros());
        }
        let took = at.elapsed();
        polls.truncate(12);
        said(&format!("  ended {took:?} polls(us) {polls:?}"));
        took
    }

    #[test]
    fn a_scan_can_be_cancelled_and_ends_with_the_window() {
        let naps: Vec<u128> = (0..6).map(|_| { let a = Instant::now(); std::thread::sleep(Duration::from_millis(2)); a.elapsed().as_micros() }).collect();
        said(&format!("naps of 2 ms (us): {naps:?}"));
        for lines in [3_000, 3_000, 30_000] {
        let long = "我帶過 25 人的門市團隊，負責 a1 b2 c3 的盤點 key=。\n".repeat(lines);
        let start = |st: &mut State| {
            let i = st.import.as_mut().unwrap();
            i.send();
            i.memory.as_ref().unwrap().scan.as_ref().unwrap()._halt.0.clone()
        };
        let page = |text: &str| {
            let mut st = State::new();
            st.for_test(vec![]);
            let mut i = Importing { memory: Some(Memory::new(vec![])), ..Importing::new(Into::Cards) };
            i.memory.as_mut().unwrap().change().pasted.text = text.into();
            (st.has_key, st.import) = (true, Some(i));
            st
        };
        // How long it takes when nobody stops it: long enough that a Mac which
        // stands still for a moment doesn't look like a scan that goes on.
        let mut st = page(&long);
        let at = Instant::now();
        start(&mut st);
        st.import.as_mut().unwrap().settle();
        let whole = at.elapsed();
        said(&format!("lines {lines} whole {whole:?}"));
        // Cancelled: said, and the text is as it was.
        let mut st = page(&long);
        let halt = start(&mut st);
        st.import.as_mut().unwrap().cancel();
        let took = ends(halt);
        let _ = (took, whole);
        let i = st.import.as_ref().unwrap();
        assert!(i.memory.as_ref().unwrap().scan.is_none() && i.memory.as_ref().unwrap().notes.pasted.text == long && i.problem.as_deref().is_some_and(|p| p.starts_with("Stopped")));
        // The window closes.
        let halt = start(&mut st);
        st.closed();
        assert!(st.import.is_none());
        let took = ends(halt);
        let _ = (took, whole);
        }
        said("END");
        // The button, on either page.
        let (mut st, _tx) = scanning(LONG);
        let shown = pressed(360.0, "取消", |ui| importing(ui, &mut st));
        assert!(st.import.as_ref().unwrap().memory.as_ref().unwrap().scan.is_none() && shown.contains("已取消。內容沒有送出") && !shown.contains("正在找"), "{shown}");
        let mut st = last_page(LONG);
        let g = goes_of(&mut st);
        let (_tx, rx) = channel();
        (g.looking, g.agreed) = (Some((rx, Halt::default())), Some("x".into()));
        let shown = pressed(360.0, "取消", |ui| importing(ui, &mut st));
        assert!(goes_of(&mut st).looking.is_none() && goes_of(&mut st).agreed.is_none() && shown.contains("已取消。內容沒有送出"), "{shown}");
    }

    const FROM_CARD: &str = "我把盤點分成每週一區，帳料不符從 4% 降到 1.2%。";
    const ON_CARD: &str = "我把一年一次的大盤點改成每週盤一區，每區排固定的兩個人\n帳料不符從 4% 降到 1.2%";
    const NOT_THERE: &str = "原文沒有這一點，確認是真的才能說";
    const GUESS: &str = "推測，確認是真的才能說";
    const NOT_FOUND: &str = "找不到對應的原文，確認是真的才能說";

    /// One of each, the first `n`.
    fn mixed(n: usize) -> Shown {
        use crate::interview::coach::{Point, Quote};
        let point = |text: &str, source: &str, idea, guess| Point { text: text.into(), source: source.into(), made: false, screen: false, idea, guess };
        let mut points = vec![point(FROM_CARD, "盤點改成分區", false, false), point("我做這件事時，人力也少了一半。", "盤點改成分區", false, true), point("我會先看最近三個月的帳，再決定從哪一區開始。", "", true, false), point("冷藏倉我還沒有做過。", "", false, true)];
        let mut quotes = vec![Quote { point: 0, card: 1, text: ON_CARD.into(), missing: false, found: true }, Quote { point: 1, card: 1, text: "每區排固定的兩個人".into(), missing: true, found: true }];
        points.truncate(n);
        quotes.retain(|q| q.point < n);
        Shown { ai: Ai::Ready, answer: Some(Answer { question: "你怎麼處理庫存誤差？".into(), points, quotes, ..Answer::default() }), ..Shown::default() }
    }

    /// What is written, and where.
    fn written(width: f32, dark: bool, c: &Shown) -> Vec<(egui::Rect, Arc<egui::Galley>)> {
        with_boxes(width, dark, c).0
    }

    fn boxes(s: &egui::Shape, out: &mut Vec<(egui::Rect, Color32)>) {
        match s {
            egui::Shape::Rect(r) => out.push((r.rect, r.fill)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| boxes(s, out)),
            _ => {}
        }
    }

    fn with_boxes(width: f32, dark: bool, c: &Shown) -> (Vec<(egui::Rect, Arc<egui::Galley>)>, Vec<(egui::Rect, Color32)>) {
        crate::i18n::CHINESE_HERE.set(true);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        ctx.set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
        let (mut found, mut behind) = (vec![], vec![]);
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 3000.0))), ..Default::default() };
            let out = ctx.run_ui(input, |ui| ai(ui, c));
            found.clear();
            behind.clear();
            out.shapes.iter().for_each(|s| texts(&s.shape, &mut found));
            out.shapes.iter().for_each(|s| boxes(&s.shape, &mut behind));
        }
        (found, behind)
    }

    #[test]
    fn a_sentence_has_its_cards_words_under_it_and_one_mark() {
        for width in [360.0, 460.0] {
            let all = written(width, false, &mixed(4));
            let at = |text: &str| all.iter().position(|(_, g)| g.text().contains(text)).unwrap_or_else(|| panic!("no {text}"));
            let (said, quote) = (&all[at(FROM_CARD)], &all[at("你的經歷卡：")]);
            assert!(quote.0.top() >= said.0.bottom() - 1.0 && quote.0.bottom() < all[at("人力也少了一半")].0.top(), "right under it");
            assert!(quote.1.rows.len() == 1 && quote.0.right() <= width, "one line: {:?}", quote.0);
            let size = |g: &egui::Galley| g.job.sections.iter().map(|s| s.format.font_id.size).fold(0.0, f32::max);
            assert!(size(&quote.1) + 4.0 <= size(&said.1), "the sentence is what stands out");
            for (text, mark) in [("人力也少了一半", NOT_THERE), ("冷藏倉我還沒有做過", GUESS)] {
                assert_eq!(all[at(text) - 1].1.text(), mark);
            }
            assert_eq!(all.iter().filter(|(_, g)| [NOT_THERE, GUESS].contains(&g.text())).count(), 2);
            assert!(all[at("我會先看最近")].1.text().starts_with("思路"));
        }
    }

    #[test]
    fn a_mark_sits_in_the_middle_of_its_box_and_off_the_sentence() {
        for (width, dark) in [(360.0, false), (460.0, true)] {
            let (all, behind) = with_boxes(width, dark, &mixed(4));
            for (mark, text) in [(NOT_THERE, "人力也少了一半"), (GUESS, "冷藏倉我還沒有做過")] {
                let ink = all.iter().find(|(_, g)| g.text() == mark).unwrap().0;
                let said = laid_out(all.iter().find(|(_, g)| g.text().contains(text)).unwrap());
                let (r, _) = behind.iter().find(|(r, c)| *c == warning_colors(dark).1 && r.contains_rect(ink)).expect("a box around it");
                let (over, under) = (ink.top() - r.top(), r.bottom() - ink.bottom());
                assert!((over - under).abs() <= 1.0 && (3.0..=6.0).contains(&over), "{over} {under}");
                assert!(said.top() - r.bottom() >= 5.0, "{r:?} {said:?}");
            }
        }
    }

    /// The same character in both, however the Mac's font draws it.
    #[test]
    fn approach_is_level_with_the_first_line() {
        let mut c = mixed(3);
        c.answer.as_mut().unwrap().points[2].text = "思考過最近三個月的帳，再決定從哪一區開始。".into();
        let all = written(460.0, false, &c);
        let g = &all.iter().find(|(_, g)| g.text().starts_with("思路")).unwrap().1;
        let middles: Vec<f32> = g.rows[0].glyphs.iter().filter(|g| g.chr == '思').map(|g| g.pos.y + g.uv_rect.offset.y + g.uv_rect.size.y / 2.0).collect();
        assert!(middles.len() == 2 && (middles[0] - middles[1]).abs() <= theme::tests::level(), "{middles:?}");
    }

    /// Where a text is, with the room its lines take: not only what is drawn
    /// of its letters, which differ between versions of macOS.
    fn laid_out((r, g): &(egui::Rect, Arc<egui::Galley>)) -> egui::Rect {
        g.rect.translate(r.min - g.mesh_bounds.min)
    }

    /// The frames of the answer, and what each shows of the card's words;
    /// `events` gets the frame's number and where those are.
    fn card_lines(width: f32, c: &Shown, frames: usize, mut events: impl FnMut(usize, egui::Rect) -> Vec<egui::Event>) -> Vec<(String, usize)> {
        crate::i18n::CHINESE_HERE.set(true);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let (mut place, mut out) = (egui::Rect::NOTHING, vec![]);
        for n in 0..frames {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 3000.0))), time: Some(n as f64 * 0.3), events: events(n, place), focused: true, ..Default::default() };
            let shapes = ctx.run_ui(input, |ui| ai(ui, c)).shapes;
            let mut found = vec![];
            shapes.iter().for_each(|s| texts(&s.shape, &mut found));
            let (rect, g) = found.iter().find(|(_, g)| g.text().starts_with("你的經歷卡：")).unwrap();
            assert!(rect.right() <= width, "{rect:?}");
            place = *rect;
            out.push((g.text().to_string(), g.rows.len()));
        }
        out
    }

    const WHOLE: &str = "你的經歷卡：我把一年一次的大盤點改成每週盤一區，每區排固定的兩個人／帳料不符從 4% 降到 1.2%";

    #[test]
    fn the_cards_words_open_with_a_click_or_a_key() {
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        for width in [360.0, 460.0] {
            let clicked = card_lines(width, &mixed(4), 14, |n, r| {
                let pos = r.left_center() + vec2(20.0, 0.0);
                match n {
                    3 | 9 => vec![egui::Event::PointerMoved(pos)],
                    4 | 10 => vec![button(pos, true)],
                    5 | 11 => vec![button(pos, false)],
                    _ => vec![],
                }
            });
            let by_key = card_lines(width, &mixed(4), 14, |n, _| match n {
                3 => vec![key(egui::Key::Tab, true), key(egui::Key::Tab, false)],
                5 => vec![key(egui::Key::Enter, true), key(egui::Key::Enter, false)],
                10 => vec![key(egui::Key::Space, true), key(egui::Key::Space, false)],
                _ => vec![],
            });
            for lines in [clicked, by_key] {
                assert!(lines[2].1 == 1 && lines[2].0.ends_with("展開"), "{lines:?}");
                assert!(lines[8].1 > 1 && lines[8].0 == format!("{WHOLE}  收合"), "{lines:?}");
                assert_eq!(lines[13], lines[2]);
            }
        }
    }

    /// What shows of the card's words for `said`, closed.
    fn closed(width: f32, said: &str, on: &str) -> (String, usize) {
        let mut c = mixed(1);
        let a = c.answer.as_mut().unwrap();
        (a.points[0].text, a.quotes[0].text) = (said.into(), on.into());
        card_lines(width, &c, 3, |_, _| vec![]).pop().unwrap()
    }

    /// A line of the card that shows is whole, or all of them show: with a part
    /// of one left out, what they did may read as more than it was.
    #[test]
    fn what_shows_of_a_card_is_never_cut_within_a_line() {
        for (said, on, number, meant) in [
            ("我把一年一次的大盤點改成每週盤一區、每區固定兩個人，帳料不符從 4% 降到 1.2%，之後三季都沒有再超過 1.5%。", "我把一年一次的大盤點改成每週盤一區，每區排固定的兩個人\n帳料不符從 4% 降到 1.2%，之後三季都沒有再超過 1.5%", "4% 降到 1.2%", "1.5%"),
            ("我重新和兩家貨運公司談一次合約、合併一週兩趟的配送路線，運費從 120 萬元降到 85 萬元。", "重新和兩家貨運公司談一次合約，合併一週兩趟的配送路線\n運費從 120 萬元降到 85 萬元", "120 萬元降到 85 萬元", ""),
            ("我帶一個兩人小組重做新品上架的檢查表，上架時間從 14 天縮到 3 天。", "帶一個兩人小組重做新品上架的檢查表，每一個品項都有一張\n上架時間從 14 天縮到 3 天", "14 天縮到 3 天", ""),
            ("我整理盤點報表，帳料不符降到 1.2%。", "協助主管整理每週的盤點報表，並且跟各部門逐一確認每一筆差異的原因之後，帳料不符降到 1.2%", "1.2%", "協助主管"),
            ("我重新談合約，運費降到 85 萬元。", "只有北區的配送由我和兩家貨運公司重新談合約並合併一週兩趟的路線之後每月運費降到 85 萬元", "85 萬元", "只有北區"),
            ("我重訂抽驗標準，退貨率降到 3%。", "我協助主管重訂抽驗標準並且跟供應商逐一開會確認每一批的狀況，但最後還是未能讓退貨率降到 3%\n每週開會", "3%", "未能讓退貨率降到 3%"),
            ("我讓退貨率降到 3%。", "每週和供應商開會，逐一確認每一批的狀況\n原訂目標是讓退貨率降到 3%", "3%", "原訂目標是讓"),
            ("帳料不符降到 1.2%。", "每週和各區的店長開會，逐一確認差異\n帳料不符降到 1.2%，但不是我主導的", "1.2%", "但不是我主導的"),
            // Theirs, not where a line ends.
            ("帳料不符降到 1.2%。", "每週和各區的店長開會，逐一確認差異\n帳料不符降到 1.2%／但不是我主導的", "1.2%", "但不是我主導的"),
        ] {
            for width in [320.0, 360.0, 460.0] {
                let (shown, rows) = closed(width, said, on);
                assert!(shown.contains(number) && shown.contains(meant), "{width}: {shown}");
                let text = shown.trim_start_matches("你的經歷卡：");
                if let Some(text) = text.strip_suffix("  展開") {
                    let (first, last) = (on.lines().next().unwrap(), on.lines().last().unwrap());
                    let line = text.trim_matches('…');
                    assert!(rows == 1 && on.lines().any(|l| l == line), "{width}: {shown}");
                    assert_eq!((text.starts_with('…'), text.ends_with('…')), (line != first, line != last), "{shown}");
                } else {
                    assert_eq!(text, on.replace('\n', "／"));
                }
            }
        }
        // It still is one line where there is room.
        assert_eq!(closed(360.0, FROM_CARD, ON_CARD), ("你的經歷卡：…帳料不符從 4% 降到 1.2%  展開".into(), 1));
        // No number: where most of the words are.
        assert_eq!(closed(360.0, "我每區都排固定的兩個人。", "每週五開會\n每區排固定的兩個人\n帳料不符從 4% 降到 1.2%").0, "你的經歷卡：…每區排固定的兩個人…  展開");
    }

    /// Too long to be there at once: nothing of it shows until it is opened.
    #[test]
    fn a_long_line_shows_nothing_of_it_or_all() {
        let notice = "你的經歷卡：原文較長，請展開對照  展開";
        for (many, place) in [80, 150, 300].into_iter().flat_map(|n| [(n, 0), (n, 1), (n, 2)]) {
            let on = crate::interview::coach::tests::long_line(many, place);
            let mut c = mixed(1);
            let a = c.answer.as_mut().unwrap();
            (a.points[0].text, a.quotes[0].text) = ("我改了排班表，客訴降到 12 件。".into(), on.clone());
            for width in [320.0, 360.0, 460.0] {
                let button = |pos, pressed| vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
                let lines = card_lines(width, &c, 14, |n, r| match n {
                    3 | 9 => vec![egui::Event::PointerMoved(r.left_top() + vec2(20.0, 5.0))],
                    4 | 10 => button(r.left_top() + vec2(20.0, 5.0), true),
                    5 | 11 => button(r.left_top() + vec2(20.0, 5.0), false),
                    _ => vec![],
                });
                assert_eq!((lines[2].0.as_str(), lines[2].1, lines[13].0.as_str()), (notice, 1, notice));
                assert!(lines[8].0 == format!("你的經歷卡：{on}  收合") && lines[8].1 > 3, "{}", lines[8].0);
            }
        }
        // In English there is room for it too.
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let notice = "Your card: It is long. Open it to compare  More";
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            // Less the margins and the sentence's number.
            assert!(ui.painter().layout_no_wrap(notice.into(), theme::semibold(SECONDARY + 1.0), Color32::BLACK).size().x < 360.0 - 32.0 - 26.0);
        });
    }

    #[test]
    fn words_that_have_no_room_in_a_line_are_not_to_be_closed() {
        let on = "每週開會\n我協助主管重訂抽驗標準並且跟供應商逐一開會確認每一批的狀況，但最後還是未能讓退貨率降到 3%";
        let mut c = mixed(1);
        let a = c.answer.as_mut().unwrap();
        (a.points[0].text, a.quotes[0].text) = ("我讓退貨率降到 3%。".into(), on.into());
        let lines = card_lines(360.0, &c, 10, |n, r| match n {
            3 => vec![egui::Event::PointerMoved(r.center())],
            4 | 5 => vec![egui::Event::PointerButton { pos: r.center(), button: egui::PointerButton::Primary, pressed: n == 4, modifiers: Default::default() }],
            _ => vec![],
        });
        assert!(lines.iter().all(|l| l.0 == format!("你的經歷卡：{}", on.replace('\n', "／")) && l.1 > 1), "{lines:?}");
    }

    #[test]
    fn the_longest_mark_stays_in_the_window() {
        let mut c = mixed(1);
        let a = c.answer.as_mut().unwrap();
        (a.quotes[0].found, a.question) = (false, LONG_QUESTION.into());
        for size in [vec2(360.0, 420.0), vec2(360.0, 680.0)] {
            let all = listening(size, c.clone());
            let (r, g, clip) = all.iter().find(|(_, g, _)| g.text() == NOT_FOUND).unwrap();
            assert!(g.rows.len() == 1 && r.right() <= size.x - 16.0 - 6.0 && clip.contains_rect(r.expand(4.0)), "{r:?} in {clip:?}");
        }
    }

    #[test]
    fn a_line_that_is_whole_has_nothing_to_open() {
        let mut c = mixed(1);
        c.answer.as_mut().unwrap().quotes[0].text = "帳料不符從 4% 降到 1.2%".into();
        let lines = card_lines(360.0, &c, 10, |n, r| {
            let pos = r.center();
            match n {
                3 => vec![egui::Event::PointerMoved(pos)],
                4 | 5 => vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: n == 4, modifiers: Default::default() }],
                _ => vec![],
            }
        });
        assert!(lines.iter().all(|l| *l == ("你的經歷卡：帳料不符從 4% 降到 1.2%".into(), 1)), "{lines:?}");
    }

    /// The window while it listens: each text, where it is, and what of the
    /// window it may be drawn in.
    fn listening(size: egui::Vec2, c: Shown) -> Vec<(egui::Rect, Arc<egui::Galley>, egui::Rect)> {
        crate::i18n::CHINESE_HERE.set(true);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut st = State::new();
        st.for_test(vec![]);
        st.prefs = Prefs::default();
        let line = |text: &str| crate::interview::Line { text: text.into(), ..Default::default() };
        let mut log = Log::default();
        (log.phase, log.coach) = (Phase::Listening, c);
        log.lines = vec![line("我們先從你的上一份工作開始聊，你可以簡單說明一下嗎？"), line(LONG_QUESTION)];
        let mut found = vec![];
        for n in 0..4 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), time: Some(n as f64 * 0.3), ..Default::default() };
            let out = ctx.run_ui(input, |ui| {
                egui::Panel::top("bar").exact_size(TOOLBAR_H).show(ui, |_| {});
                running(ui, &mut st, &log);
            });
            found.clear();
            for s in &out.shapes {
                let mut all = vec![];
                texts(&s.shape, &mut all);
                found.extend(all.into_iter().map(|(r, g)| (r, g, s.clip_rect)));
            }
        }
        found
    }

    const LONG_QUESTION: &str = "如果倉庫的庫存和系統上的數字一直對不起來，你會怎麼找出原因並且讓它不要再發生？";

    #[test]
    fn the_first_sentence_shows_in_the_smallest_window() {
        let on = "協助主管整理每週的盤點報表，並且跟各部門逐一確認每一筆差異的原因之後，帳料不符降到 1.2%";
        for (first, mark, on) in [(0, "", on.to_string()), (0, "", on.repeat(4)), (1, NOT_THERE, on.repeat(4)), (3, GUESS, String::new())] {
            let mut c = mixed(4);
            let a = c.answer.as_mut().unwrap();
            (a.question, a.parts) = (LONG_QUESTION.into(), "能不能從帳上找到真正的原因／會不會持續追蹤／有沒有和現場的人一起改過做法".into());
            a.points.drain(..first);
            a.quotes.retain(|q| q.point == first);
            a.quotes.iter_mut().for_each(|q| q.point = 0);
            if let Some(q) = a.quotes.first_mut() {
                q.text = on;
            }
            // As long as one can be.
            a.points[0].text = "我把一年一次的大盤點改成每週盤一區、每區固定兩個人，帳料不符從 4% 降到 1.2%，之後三季都沒有再超過 1.5%。".into();
            let said = a.points[0].text.clone();
            let all = listening(vec2(360.0, 420.0), c);
            for text in [said.as_str(), mark, "如果倉庫的庫存", "能不能從帳上找到"].iter().filter(|t| !t.is_empty()) {
                let (r, _, clip) = all.iter().find(|(_, g, _)| g.text().contains(text)).unwrap_or_else(|| panic!("no {text}"));
                assert!(clip.contains_rect(*r), "{text}: {r:?} in {clip:?}");
            }
            // What they say last is still there.
            let (r, _, clip) = all.iter().rfind(|(_, g, _)| g.text() == LONG_QUESTION).unwrap();
            assert!(clip.height() >= 28.0 && r.bottom() <= clip.bottom() + 1.0, "{r:?} in {clip:?}");
        }
    }

    #[test]
    fn a_window_of_the_usual_height_is_as_it_was() {
        let mut c = mixed(4);
        c.answer.as_mut().unwrap().parts = "能不能找到原因／會不會持續追蹤".into();
        for size in [vec2(360.0, 680.0), vec2(460.0, 680.0), vec2(460.0, 960.0)] {
            let all = listening(size, c.clone());
            let find = |text: &str| all.iter().find(|(_, g, _)| g.text() == text).unwrap_or_else(|| panic!("no {text}"));
            assert_eq!(find("你怎麼處理庫存誤差？").1.job.sections[0].format.font_id.size, 22.0);
            assert!(find("會不會持續追蹤").0.top() > find("能不能找到原因").0.bottom());
            let label = find("對方說的話");
            let (tall, talk) = (size.y - TOOLBAR_H, laid_out(&(label.0, label.1.clone())).center().y - 24.0);
            assert!((size.y - talk - (tall * 0.34).max(110.0)).abs() < 3.0, "{talk}");
        }
    }

    #[test]
    fn what_is_there_stays_where_it_is_as_more_comes() {
        let place = |c: &Shown| written(360.0, false, c).iter().map(|(r, g)| (g.text().to_string(), *r)).collect::<Vec<_>>();
        let all = place(&mixed(4));
        for n in 1..4 {
            let some = place(&mixed(n));
            // The sentences, their marks and what the cards say.
            let own = |t: &str| t.contains("你的經歷卡") || [NOT_THERE, GUESS].contains(&t) || t.contains("庫存誤差") || mixed(n).answer.unwrap().points.iter().any(|p| t.contains(&p.text));
            assert_eq!(some.iter().filter(|(t, _)| own(t)).count(), 1 + n + n.min(2) + n / 2);
            assert!(some.iter().filter(|(t, _)| own(t)).all(|s| all.contains(s)), "{n}");
        }
    }

    #[test]
    fn the_marks_are_easy_to_read_in_light_and_dark() {
        for dark in [false, true] {
            let all = written(360.0, dark, &mixed(4));
            for mark in [NOT_THERE, GUESS] {
                let g = &all.iter().find(|(_, g)| g.text() == mark).unwrap().1;
                let (color, behind) = warning_colors(dark);
                assert!(g.job.sections.iter().all(|s| s.format.color == color) && contrast(color, behind) >= 4.5);
            }
            let quote = &all.iter().find(|(_, g)| g.text().starts_with("你的經歷卡")).unwrap().1;
            assert!(quote.job.sections.iter().all(|s| contrast(s.format.color, theme::palette(dark).window) >= 4.5), "{dark}");
        }
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let light = |c: Color32| {
            let part = |v: u8| {
                let v = v as f64 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b()) + 0.05
        };
        (light(a) / light(b)).max(light(b) / light(a))
    }

    #[test]
    fn the_warning_is_easy_to_read_in_light_and_dark() {
        for dark in [false, true] {
            let (text, fill) = warning_colors(dark);
            assert!(contrast(text, fill) >= 4.5, "{dark}: {}", contrast(text, fill));
        }
        // As it was.
        assert!(contrast(ORANGE, theme::palette(false).window) < 4.5);
        // Neither of the two is written in orange any more.
        let mut st = last_page(LONG);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut found = vec![];
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 1500.0))), ..Default::default() };
            let out = ctx.run_ui(input, |ui| importing(ui, &mut st));
            found.clear();
            out.shapes.iter().for_each(|s| texts(&s.shape, &mut found));
        }
        let warnings: Vec<_> = found.iter().filter(|(_, g)| g.text().starts_with("自動檢查會漏")).collect();
        assert_eq!(warnings.len(), 2);
        assert!(warnings.iter().all(|(_, g)| g.job.sections.iter().all(|s| s.format.color != ORANGE)));
    }

    #[test]
    fn the_warning_on_the_first_page_is_easy_to_read_too() {
        let mut st = State::new();
        st.for_test(vec![]);
        (st.has_key, st.import) = (true, Some(Importing { memory: Some(Memory::new(vec![])), ..Importing::new(Into::Cards) }));
        crate::i18n::CHINESE_HERE.set(true);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut found = vec![];
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 3000.0))), ..Default::default() };
            let out = ctx.run_ui(input, |ui| importing(ui, &mut st));
            found.clear();
            out.shapes.iter().for_each(|s| texts(&s.shape, &mut found));
        }
        let warning = &found.iter().find(|(_, g)| g.text().starts_with("OpenWhy 分不出哪些是公司機密")).unwrap().1;
        assert!(warning.job.sections.iter().all(|s| [false, true].map(|dark| warning_colors(dark).0).contains(&s.format.color)));
    }

    #[test]
    fn what_can_no_longer_be_put_back_is_said() {
        let text = "我負責的專案有這些內容\n密碼：Zx81kQ1p\n結果是門市的客訴變少了\n我負責的專案有這些內容\n密碼：Ab77kQ1p\n結果是門市的業績變好了";
        // The first gap and the last line stay.
        let change = |st: &mut State| {
            let g = goes_of(st);
            let c = &mut g.parts[0].chunks[0];
            c.text = c.text.replace("結果是門市的客訴變少了\n我負責的專案有這些內容\n［已移除］\n", "");
            g.touched();
            pressed(360.0, "回上一頁", |ui| importing(ui, st))
        };
        let pasted = "貼上的內容有 1 處因為附近的內容改過，不能再放回。貼上的內容沒有原檔，需要時請重新貼上。";
        let file = "有 1 處因為附近的內容改過，不能再放回。原本的檔案沒有變，需要時可以重新讀取。";
        let mut st = second_look(text);
        let shown = change(&mut st);
        let m = st.import.as_ref().unwrap().memory.as_ref().unwrap();
        assert!(shown.contains(pasted) && !shown.contains(file) && m.notes.places().is_empty(), "{shown}");
        // Pressed again, it was read.
        pressed(360.0, "看要送出的全文", |ui| importing(ui, &mut st));
        st.import.as_mut().unwrap().settle();
        assert!(!pressed(360.0, "回上一頁", |ui| importing(ui, &mut st)).contains("不能再放回。"));
        // From a file.
        let (home, _) = memories("lost", 1);
        std::fs::write(home.join(".claude/projects/a-project-with-a-rather-long-name-0/memory/a-file-with-a-long-name-about-the-work-0.md"), text).unwrap();
        let mut st = State::new();
        st.for_test(vec![]);
        let files = memory::find_in(&home);
        let mut i = Importing { memory: Some(Memory::new(files.clone())), ..Importing::new(Into::Cards) };
        i.take_notes(memory::read_in(&home.canonicalize().unwrap(), &files, import::ROOM));
        i.settle();
        i.send();
        i.settle();
        (st.has_key, st.import) = (true, Some(i));
        let shown = change(&mut st);
        assert!(shown.contains(file) && !shown.contains("重新貼上"), "{shown}");
        std::fs::remove_dir_all(home).unwrap();
        // A gap they deleted themselves is nothing to tell.
        let mut st = second_look(text);
        let g = goes_of(&mut st);
        g.parts[0].chunks[0].text = "我負責的專案有這些內容\n結果是門市的客訴變少了\n我負責的專案有這些內容\n結果是門市的業績變好了".into();
        g.touched();
        let shown = pressed(360.0, "回上一頁", |ui| importing(ui, &mut st));
        assert!(!shown.contains("附近的內容改過"), "{shown}");
    }

    /// As on the keyboard: what the field shows is what goes, the cursor stays
    /// where it was, and a word being spelled is left alone.
    #[test]
    fn odd_spaces_are_plain_in_the_field_at_once() {
        crate::i18n::CHINESE_HERE.set(true);
        let mut st = last_page(LONG);
        let id = egui::Id::new(("goes", goes_of(&mut st).parts[0].chunks[0].id));
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut time = 20.0;
        let mut frame = |st: &mut State, events: Vec<egui::Event>| {
            time += 0.3;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 1500.0))), time: Some(time), events, focused: true, ..Default::default() };
            let _ = ctx.run_ui(input, |ui| importing(ui, st));
        };
        let text = |st: &mut State| goes_of(st).parts[0].chunks[0].text.clone();
        let spelled = |s: &str| vec![egui::Event::Ime(egui::ImeEvent::Preedit { text: s.into(), active_range_chars: None })];
        ctx.memory_mut(|m| m.request_focus(id));
        frame(&mut st, vec![]);
        frame(&mut st, vec![]);
        // After "我帶過".
        let mut state = egui::text_edit::TextEditState::load(&ctx, id).unwrap();
        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(3))));
        state.store(&ctx, id);
        frame(&mut st, vec![egui::Event::Paste("\t\u{200b}甲\u{a0}\u{200d}乙\u{3000}".into())]);
        assert!(text(&mut st).starts_with("我帶過 甲 乙  25 人"), "{:?}", text(&mut st));
        frame(&mut st, vec![egui::Event::Text("丙".into())]);
        assert!(text(&mut st).starts_with("我帶過 甲 乙 丙 25 人"), "the cursor is where it was: {:?}", text(&mut st));
        // Spelled in Chinese: as the input method has it, until it is chosen.
        for s in ["ㄋ", "ㄋ\u{a0}", "ㄋ\u{a0}ㄧ"] {
            frame(&mut st, spelled(s));
            assert!(text(&mut st).starts_with(&format!("我帶過 甲 乙 丙{s} 25 人")), "{:?}", text(&mut st));
        }
        frame(&mut st, vec![egui::Event::Ime(egui::ImeEvent::Commit("你\u{a0}".into()))]);
        frame(&mut st, vec![egui::Event::Text("好".into())]);
        assert!(text(&mut st).starts_with("我帶過 甲 乙 丙你 好 25 人"), "{:?}", text(&mut st));
        // Left while it was spelled: plain, too.
        frame(&mut st, spelled("ㄋ\u{a0}"));
        ctx.memory_mut(|m| m.surrender_focus(id));
        frame(&mut st, vec![]);
        frame(&mut st, vec![]);
        let shown = text(&mut st);
        assert_eq!(secrets::plain(&shown), shown);
        // Undo still goes back.
        ctx.memory_mut(|m| m.request_focus(id));
        (0..6).for_each(|_| frame(&mut st, vec![]));
        let command = egui::Modifiers { mac_cmd: true, command: true, ..Default::default() };
        for _ in 0..12 {
            for pressed in [true, false] {
                frame(&mut st, vec![egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed, repeat: false, modifiers: command }]);
            }
        }
        assert_eq!(text(&mut st), LONG);
    }

    #[test]
    fn a_scan_of_what_has_changed_since_counts_for_nothing() {
        let (mut st, tx) = scanning(LONG);
        let m = st.import.as_mut().unwrap().memory.as_mut().unwrap();
        let old = m.notes.clone();
        m.change().pasted.text += "\n密碼：Zx81kQ1p";
        tx.send((old, 0)).unwrap();
        let shown = drawn(360.0, |ui| importing(ui, &mut st));
        let i = st.import.as_mut().unwrap();
        assert!(i.drafts.is_none() && shown.contains("內容又改了") && i.sent().contains("Zx81kQ1p"), "neither sent nor lost: {shown}");
        // Files that were read meanwhile are looked through again and added.
        let (home, files) = memories("stale", 1);
        i.take_notes(memory::read_in(&home.canonicalize().unwrap(), &files, import::ROOM));
        i.memory.as_mut().unwrap().change().pasted.text = "後來才寫的".into();
        i.settle();
        let sent = i.sent();
        assert!(sent.contains("後來才寫的") && sent.contains("第 0 個檔案") && !sent.contains("ghp_"), "{sent}");
        std::fs::remove_dir_all(home).unwrap();
    }

    /// The window goes on while it is looked through.
    #[test]
    fn a_long_text_is_not_looked_through_on_the_windows_thread() {
        let (mut st, _tx) = scanning(&("://a:".repeat(40_000) + "\n密碼：Zx81kQ1p"));
        let i = st.import.as_mut().unwrap();
        let at = Instant::now();
        i.send();
        let started = at.elapsed();
        i.settle();
        assert!(started * 5 < at.elapsed(), "{started:?} of {:?}", at.elapsed());
    }

    /// As on the keyboard: typed, taken out, and then Undo in the same field.
    #[test]
    fn undo_does_not_bring_back_what_was_taken_out() {
        crate::i18n::CHINESE_HERE.set(true);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut m = Memory::new(vec![]);
        let mut time = 0.0;
        let mut frame = |m: &mut Memory, events: Vec<egui::Event>| {
            time += 0.6;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 900.0))), time: Some(time), events, focused: true, ..Default::default() };
            let id = egui::Id::new(("noted", m.notes.pasted.id));
            let _ = ctx.run_ui(input, |ui| {
                ui.memory_mut(|m| m.request_focus(id));
                body(ui, "undo", |ui| noted(ui, m));
            });
        };
        let command = egui::Modifiers { mac_cmd: true, command: true, ..Default::default() };
        let undo = || vec![egui::Event::ModifiersChanged(command), egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: command }];
        let let_go = || vec![egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: false, repeat: false, modifiers: command }, egui::Event::ModifiersChanged(Default::default())];
        frame(&mut m, vec![]);
        frame(&mut m, vec![]);
        for text in ["帶過 25 人\n", "密碼：Zx81kQ1p", "\n完"] {
            frame(&mut m, vec![egui::Event::Paste(text.into())]);
            (0..4).for_each(|_| frame(&mut m, vec![]));
        }
        assert_eq!(m.notes.pasted.text, "帶過 25 人\n密碼：Zx81kQ1p\n完");
        // It does undo what was typed.
        frame(&mut m, undo());
        frame(&mut m, let_go());
        assert_eq!(m.notes.pasted.text, "帶過 25 人\n密碼：Zx81kQ1p");
        assert_eq!(m.change().clean(), 1);
        for _ in 0..6 {
            frame(&mut m, undo());
            frame(&mut m, let_go());
            assert!(!m.notes.pasted.text.contains("Zx81"), "{}", m.notes.pasted.text);
        }
        // Nor the other way round: put back and undone, or done again.
        let id = m.notes.places()[0].id;
        m.change().restore(id);
        let back = m.notes.pasted.text.clone();
        frame(&mut m, undo());
        assert!(back.contains("Zx81") && m.notes.pasted.text == back);
    }

    #[test]
    fn what_is_cut_off_or_not_listed_is_said() {
        let mut m = Memory::new(memories("more", 1).1);
        assert!(!drawn(360.0, |ui| remembered(ui, &mut m)).contains("沒有全部列出"));
        m.more = true;
        assert!(drawn(360.0, |ui| remembered(ui, &mut m)).contains("沒有全部列出：最多列 500 份"));
        m.change().pasted.text = "密碼：Zx81kQ1p\n".repeat(230);
        m.change().clean();
        let shown = drawn(360.0, |ui| noted(ui, &mut m));
        assert!(shown.contains("共 230 處") && shown.contains("還有 130 處沒有列出") && !shown.contains("貼上的內容太長"), "{shown}");
        assert!(pressed(360.0, "再多看一些", |ui| noted(ui, &mut m)).contains("還有 30 處沒有列出"));
        assert!(!pressed(360.0, "再多看一些", |ui| noted(ui, &mut m)).contains("沒有列出"));
        m.change().pasted.text = "帶".repeat(PASTE);
        assert!(m.seen().long > PASTE && m.cut);
        // Still said once some of it was deleted.
        m.change().pasted.text = "帶過 25 人".into();
        assert!(drawn(360.0, |ui| noted(ui, &mut m)).contains("只留下前 400000 字"));
        m.change().pasted.text.clear();
        m.seen();
        assert!(!m.cut);
    }

    #[test]
    fn another_voice_is_said_and_quitting_ends_the_trial() {
        let v = |name: &str, quality: u8| -> Voice { serde_json::from_value(serde_json::json!({"id": name, "name": name, "lang": "zh-TW", "quality": quality})).unwrap() };
        let mut st = State::new();
        st.for_test(vec![]);
        let p = practice::Shown { questions: vec!["第一題？".into()], changed: Some(voice::Changed { from: Some(v("A Very Long Name Of A Voice", 3)), to: Some(v("Meijia", 1)) }), ..Default::default() };
        let shown = drawn(360.0, |ui| question(ui, &st, &p));
        assert!(shown.contains("沒有反應，改用另一個聲音：美佳（基本）"), "{shown}");
        st.trial = Some(Trial::start(Default::default(), Lang::Chinese, Arc::new(|| {})));
        st.take();
        assert!(st.trial.is_none());
    }

    #[test]
    fn drafts_from_ai_memory_say_so() {
        let draft = |quote: &str| import::Draft { card: Card { title: "帶團隊".into(), keywords: "團隊".into(), points: "帶 25 人".into(), ..Card::default() }, quotes: vec![quote.into()] };
        let mut st = State::new();
        st.for_test(vec![Card { title: "舊卡".into(), from: "Codex · b.md".into(), ..Card::default() }]);
        let mut show = |drafts_: Vec<import::Draft>, memory: bool| {
            let mut i = Importing::new(Into::Cards);
            i.memory = memory.then(|| Memory { parts: vec![("Claude Code · a.md".into(), "我帶 25 人的團隊".into())], ..Memory::new(vec![]) });
            i.drafts = Some(Organizer::with_found(import::Found { drafts: drafts_, dropped: 0, state: import::State::Done(true) }));
            drawn(360.0, |ui| drafts(ui, &mut st, &mut i, &mut false))
        };
        let shown = show(vec![draft("帶 25 人的團隊"), draft("別的 25 人")], true);
        for text in ["來自 AI 記憶：Claude Code · a.md", "來自 AI 記憶：分不出是哪一份", "內容可能有錯", "加入這張"] {
            assert!(shown.contains(text), "{text}\n{shown}");
        }
        assert!(!show(vec![draft("帶 25 人的團隊")], false).contains("AI 記憶"), "a resume doesn't");
        assert!(show(vec![], true).contains("沒有找到可以做成卡片的經歷"));
    }

    // The six questions that only the person can answer.

    const YES: &str = "這是真的，存起來";
    const OWN: &str = "自己寫";
    const MAKE: &str = "產生選項";
    const AGAIN: &str = "重新產生選項";
    const TITLE: &str = "只有你知道的 6 題";
    const NOT_YOURS: &str = "不是從你的資料來的";
    const GOES: &str = "填了的內容，面試和練習時會送給 Claude";
    const FROM: &str = "來源：Claude Code · a.md";
    const MINE: &str = "- 我想帶更大的團隊\n\n# 工作\n我在門市帶過 25 人的團隊，想帶更大的團隊。\n三年後想負責整個北區的門市營運。\n我想離家近一點，也想固定休週末。";
    const ANSWER: &str = "- [1] 我想帶更大的團隊\n- [1] 我想離家近一點，也想固定休週末。\n- [5] 三年後想負責整個北區的門市營運。";
    const LOOK: &str = "請看前後文，確認是你自己做過的事";
    /// The same where nothing is from their texts.
    const ONLY: &str = "只寫你真的做過的事";
    const WITHDRAWN: &str = "這句已不在你的資料裡";
    const SEE_ALL: &str = "看完整原文";
    const CLOSE: &str = "收起完整原文";
    /// All six in one line, the button that opens it, and the one that closes it.
    const DONE: &str = "6 題都填好了";
    const OPEN_UP: &str = "展開修改";
    const FOLD: &str = "收合";

    /// A window whose cards may be saved: in a folder of its own.
    fn asked(s: &Stand) -> State {
        let mut st = State::new();
        st.for_test(vec![Card { title: "帶團隊".into(), points: "帶 25 人".into(), ..Card::default() }]);
        (st.locked, st.unsaved, st.problem, st.has_key) = (false, false, None, true);
        st.cards_file = std::env::temp_dir().join(format!("openwhy-only-you-{}-{}", std::process::id(), memory::fresh())).join("cards.json");
        (st.job, st.job_unsaved) = ("職缺裡才有的字".into(), false);
        st.yours = Desk::with(s.setup());
        st
    }

    /// After an import, with what Claude made of it.
    fn chosen(s: &Stand, text: &str) -> State {
        let mut st = asked(s);
        st.yours.approve(&[("Claude Code · a.md".into(), text.into())]);
        assert!(st.yours.make(Arc::new(|| {})), "Claude is asked");
        answered(&mut st);
        st
    }

    fn answered(st: &mut State) {
        until("the answer", || {
            st.yours.poll();
            !st.yours.busy()
        });
    }

    fn clean_up(st: State) {
        let _ = std::fs::remove_dir_all(st.cards_file.parent().unwrap());
    }

    fn page(ui: &mut Ui, st: &mut State) {
        only_you(ui, st);
    }

    /// What is on the screen: each text with where it is and where it is cut
    /// off, and the color it is on.
    struct OnScreen {
        rect: egui::Rect,
        clip: egui::Rect,
        text: Arc<egui::Galley>,
        color: Color32,
        on: Color32,
    }

    fn window(dark: bool) -> egui::Context {
        crate::i18n::CHINESE_HERE.set(true);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        ctx.options_mut(|o| o.theme_preference = if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
        ctx
    }

    /// Draws a page in a window of its own, a frame for each of the events.
    fn screen(size: egui::Vec2, dark: bool, events: Vec<Vec<egui::Event>>, add: impl FnMut(&mut Ui)) -> Vec<OnScreen> {
        screen_in(&window(dark), size, dark, events, add)
    }

    /// The same in a window that may have been there before.
    fn screen_in(ctx: &egui::Context, size: egui::Vec2, dark: bool, events: Vec<Vec<egui::Event>>, mut add: impl FnMut(&mut Ui)) -> Vec<OnScreen> {
        let start = ctx.input(|i| i.time) + 0.3;
        let mut out = vec![];
        for (n, events) in vec![vec![]; 3].into_iter().chain(events).chain(vec![vec![]; 2]).enumerate() {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), time: Some(start + n as f64 * 0.3), events, focused: true, ..Default::default() };
            out = ctx.run_ui(input, &mut add).shapes;
        }
        let mut fills: Vec<(egui::Rect, Color32)> = vec![(egui::Rect::EVERYTHING, theme::palette(dark).sidebar)];
        let mut seen = vec![];
        fn walk(s: &egui::Shape, clip: egui::Rect, fills: &mut Vec<(egui::Rect, Color32)>, seen: &mut Vec<OnScreen>) {
            match s {
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, fills, seen)),
                egui::Shape::Rect(r) if r.fill.a() > 0 => {
                    let under = fills.iter().rev().find(|f| f.0.contains(r.rect.center())).unwrap().1;
                    fills.push((r.rect, theme::blend(under, r.fill)));
                }
                egui::Shape::Text(t) if !t.galley.text().trim().is_empty() => {
                    let rect = t.visual_bounding_rect();
                    let on = fills.iter().rev().find(|f| f.0.contains(rect.center())).unwrap().1;
                    let own = t.galley.job.sections[0].format.color;
                    let color = t.override_text_color.unwrap_or(if own == Color32::PLACEHOLDER { t.fallback_color } else { own });
                    seen.push(OnScreen { rect, clip, text: t.galley.clone(), color: theme::blend(on, color), on });
                }
                _ => {}
            }
        }
        for s in &out {
            walk(&s.shape, s.clip_rect, &mut fills, &mut seen);
        }
        seen
    }

    fn key(key: egui::Key) -> Vec<egui::Event> {
        [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }).into()
    }

    #[test]
    fn what_was_sent_from_the_last_page_and_only_that_makes_choices() {
        let s = Stand::new(&[ANSWER]);
        let mut st = last_page(&format!("{MINE}\n我女朋友很支持我"));
        st.yours = Desk::with(s.setup());
        drawn(360.0, |ui| importing(ui, &mut st));
        assert!(st.yours.approved().is_empty(), "shown isn't sent");
        let g = goes_of(&mut st);
        g.parts[0].chunks[0].text = MINE.into();
        g.touched();
        pressed(360.0, SEND, |ui| importing(ui, &mut st));
        st.import.as_mut().unwrap().settle();
        drawn(360.0, |ui| importing(ui, &mut st));
        let sent = st.import.as_ref().unwrap().memory.as_ref().unwrap().parts.clone();
        assert!(!sent.is_empty() && st.yours.approved() == sent, "{:?}", st.yours.approved());
        assert!(!memory::whole(&sent).contains("女朋友"));
        assert!(s.asked().is_empty(), "no second call by itself");
    }

    #[test]
    fn a_choice_only_counts_once_they_say_it_is_true() {
        let s = Stand::new(&[ANSWER]);
        let mut st = chosen(&s, MINE);
        let before = st.cards.clone();
        let shown = drawn(360.0, |ui| page(ui, &mut st));
        for text in [TITLE, GOES, "第 1 題，共 6 題", t(Ask::Leaving.question()), "我想帶更大的團隊", FROM, OWN, YES] {
            assert!(!text.is_empty() && shown.contains(text), "{text}\n{shown}");
        }
        assert!(!shown.contains(NOT_YOURS) && st.yours.picked(Ask::Leaving).is_none());
        pressed(360.0, YES, |ui| page(ui, &mut st));
        assert_eq!(st.cards, before, "there is nothing to save yet");
        assert!(!shown.contains("出現"), "it is there once: {shown}");
        clicked(360.0, "the choice", |x| x.contains("我想帶更大的團隊"), |ui| page(ui, &mut st));
        assert_eq!(st.yours.picked(Ask::Leaving), Some(Pick::Choice(0)));
        assert!(st.cards == before && !st.unsaved, "picked, not saved");
        assert_eq!(st.yours.field(Ask::Leaving, &before), "我想帶更大的團隊", "nothing of what is around it");
        let shown = drawn(360.0, |ui| page(ui, &mut st));
        assert!(shown.contains("我在門市帶過 25 人的團隊") && shown.contains(LOOK) && !shown.contains(ONLY), "that still shows beside it: {shown}");
        *st.yours.field(Ask::Leaving, &before) += "，也想學新東西";
        pressed(360.0, YES, |ui| page(ui, &mut st));
        assert_eq!(st.cards.len(), 2);
        assert_eq!(st.cards[1].points, "我想帶更大的團隊，也想學新東西");
        // Saved at once, or as the other cards are.
        st.save();
        assert_eq!(cards::load(&st.cards_file).unwrap(), st.cards);
        st.yours.at = Ask::Leaving;
        assert!(drawn(360.0, |ui| page(ui, &mut st)).contains("已存成經歷卡"));
        clean_up(st);
    }

    #[test]
    fn an_answer_can_be_changed_and_deleted_on_the_page() {
        let s = Stand::new(&[ANSWER]);
        let mut st = asked(&s);
        st.yours.at = Ask::Failure;
        let old = st.cards.clone();
        for text in ["排錯過班", "排錯過一次班，後來先給組員確認"] {
            *st.yours.field(Ask::Failure, &old) = text.into();
            pressed(360.0, YES, |ui| page(ui, &mut st));
            st.yours.at = Ask::Failure;
            assert!(st.cards.len() == 2 && st.cards[1].points == text, "{:?}", st.cards);
        }
        assert!(pressed(360.0, "刪除這題的回答", |ui| page(ui, &mut st)).contains("確定刪除？") && st.cards.len() == 2, "a second click");
        pressed(360.0, "確定刪除？", |ui| page(ui, &mut st));
        assert_eq!(st.cards, old);
        clean_up(st);
    }

    #[test]
    fn each_question_can_be_skipped_and_gone_back_to() {
        let s = Stand::new(&[ANSWER]);
        let mut st = asked(&s);
        let before = st.cards.clone();
        for (n, ask) in Ask::ALL.into_iter().enumerate().take(5) {
            assert_eq!(st.yours.at, ask);
            assert!(drawn(360.0, |ui| page(ui, &mut st)).contains(&format!("第 {} 題，共 6 題", n + 1)));
            pressed(360.0, "跳過", |ui| page(ui, &mut st));
        }
        assert_eq!(st.yours.at, Ask::WhyYou);
        pressed(360.0, "上一題", |ui| page(ui, &mut st));
        assert_eq!(st.yours.at, Ask::Future);
        assert!(st.cards == before && s.asked().is_empty());
        clean_up(st);
    }

    #[test]
    fn a_direction_says_that_it_isnt_theirs_and_a_hint_is_no_answer() {
        let s = Stand::new(&[ANSWER]);
        let mut st = asked(&s);
        for ask in Ask::ALL {
            st.yours.at = ask;
            let shown = drawn(360.0, |ui| page(ui, &mut st));
            let (texts, happened) = if ask.happened() { (ask.hints(), true) } else { (ask.directions(), false) };
            assert!(!texts.is_empty() && texts.iter().all(|x| shown.contains(t(x))), "{ask:?}: {shown}");
            assert!(shown.contains(OWN) && !shown.contains("來源：") && shown.contains(NOT_YOURS) != happened, "{ask:?}: {shown}");
            assert!(shown.contains(ONLY) && !shown.contains(LOOK), "{ask:?}, there is nothing around it: {shown}");
            if happened {
                pressed(360.0, t(texts[0]), |ui| page(ui, &mut st));
                assert!(st.yours.picked(ask).is_none() && st.yours.field(ask, &[]).is_empty(), "{ask:?}: only to think about");
            } else {
                let shown = pressed(360.0, t(texts[0]), |ui| page(ui, &mut st));
                assert!(st.yours.picked(ask) == Some(Pick::Direction(0)) && shown.contains("請補一句你自己的情況"), "{ask:?}: {shown}");
                assert_eq!(st.yours.field(ask, &[]), t(texts[0]));
            }
        }
        assert_eq!(st.cards.len(), 1);
        clean_up(st);
    }

    #[test]
    #[cfg_attr(service, ignore = "only of a build with one's own key")]
    fn claude_is_only_asked_by_the_button_that_says_what_it_costs() {
        let s = Stand::slow("", ANSWER, "- [1] 我想離家近一點，也想固定休週末。");
        let mut st = asked(&s);
        assert!(!drawn(360.0, |ui| page(ui, &mut st)).contains(MAKE), "there is nothing to make them from");
        st.yours.approve(&[("Claude Code · a.md".into(), MINE.into())]);
        *st.yours.field(Ask::Failure, &[]) = "還沒存的話".into();
        let price = format!("最多花費 US${:.2}", st.yours.most().expect("a price") + 0.005);
        let shown = drawn(360.0, |ui| page(ui, &mut st));
        assert!(shown.contains(&price) && shown.contains(MAKE) && s.asked().is_empty(), "{shown}");
        // While it works: no second button, and a way out.
        let shown = pressed(360.0, MAKE, |ui| page(ui, &mut st));
        until("the call", || !s.asked().is_empty());
        assert!(st.yours.busy() && shown.contains("Claude 正在整理選項") && shown.contains("取消") && !shown.contains(MAKE) && shown.contains(OWN), "{shown}");
        let shown = pressed(360.0, "取消", |ui| page(ui, &mut st));
        assert!(!st.yours.busy() && shown.contains(MAKE) && shown.contains(&price), "{shown}");
        s.go();
        until("the old answer", || s.over() == 1);
        assert!(!drawn(360.0, |ui| page(ui, &mut st)).contains("來源："), "what was cancelled doesn't come back");
        pressed(360.0, MAKE, |ui| page(ui, &mut st));
        answered(&mut st);
        let shown = drawn(360.0, |ui| page(ui, &mut st));
        assert!(shown.contains("我想離家近一點") && shown.contains(AGAIN) && shown.contains(&price), "{shown}");
        assert_eq!(s.asked().len(), 2, "looking at it costs nothing");
        // Only what they had sent: no card, no job, nothing typed.
        for r in s.asked() {
            let r = r.to_string();
            assert!(r.contains("固定休週末") && !["帶 25 人", "職缺裡才有的字", "還沒存的話"].iter().any(|w| r.contains(w)), "{r}");
        }
        // Without a key there is no button that works.
        st.has_key = false;
        pressed(360.0, AGAIN, |ui| page(ui, &mut st));
        assert!(!st.yours.busy() && s.asked().len() == 2);
        clean_up(st);
    }

    /// Another question to Claude is under way: this one waits.
    #[test]
    fn it_waits_for_the_practice_questions() {
        let (s, other) = (Stand::new(&[ANSWER]), Stand::slow("", "- 第一題是什麼呢", ""));
        let mut st = asked(&s);
        st.yours.approve(&[("a".into(), MINE.into())]);
        st.asking = Some(practice::questions(other.setup()(), &st.cards, "", Lang::Chinese, Arc::new(|| {})));
        let shown = drawn(360.0, |ui| page(ui, &mut st));
        if shown.contains(MAKE) {
            pressed(360.0, MAKE, |ui| page(ui, &mut st));
        }
        assert!(shown.contains(OWN) && !st.yours.busy() && s.asked().is_empty(), "{shown}");
        other.go();
        st.asking = None;
        pressed(360.0, MAKE, |ui| page(ui, &mut st));
        assert!(st.yours.busy());
        clean_up(st);
    }

    #[test]
    fn how_many_are_open_is_said_before_the_start_and_holds_nothing_up() {
        let s = Stand::new(&[ANSWER]);
        let mut st = asked(&s);
        st.consent = Consent { told: true, transcript: true, suggestions: true, cloud: false, screen: false, keep: false };
        let look = |st: &mut State| screen(vec2(460.0, 6000.0), false, vec![], |ui| prepare(ui, st));
        let all = |seen: &[OnScreen]| seen.iter().map(|s| s.text.text().to_string() + "\n").collect::<String>();
        let seen = look(&mut st);
        let text = all(&seen);
        assert!(text.contains(TITLE) && text.matches("還有 6 題沒填").count() == 1, "{text}");
        let start = seen.iter().find(|s| s.text.text() == "開始聆聽").unwrap();
        assert!(start.on == theme::accent(), "the button is on");
        for (n, ask) in Ask::ALL.into_iter().enumerate() {
            *st.yours.field(ask, &[]) = "我自己的回答".into();
            assert!(st.yours.save(ask, &mut st.cards));
            let text = all(&look(&mut st));
            assert_eq!(text.contains("題沒填"), n < 5, "{text}");
            assert!(n == 5 || text.contains(&format!("還有 {} 題沒填", 5 - n)), "{text}");
        }
        clean_up(st);
    }

    #[test]
    fn the_keyboard_gets_to_every_choice() {
        let s = Stand::new(&[ANSWER]);
        for confirm in [egui::Key::Space, egui::Key::Enter] {
            let mut st = chosen(&s, MINE);
            let calls = s.asked().len();
            let mut got = vec![];
            for tabs in 1..20 {
                st.yours.at = Ask::Leaving;
                let before = st.yours.picked(Ask::Leaving);
                let events = (0..tabs).map(|_| key(egui::Key::Tab)).chain([key(confirm)]).collect();
                screen(vec2(360.0, 3000.0), false, events, |ui| body(ui, "keys", |ui| page(ui, &mut st)));
                let now = st.yours.picked(Ask::Leaving);
                if now != before {
                    got.extend(now);
                }
                // Another button may have been the one: make, skip.
                st.yours.cancel();
            }
            for want in [Pick::Choice(0), Pick::Choice(1), Pick::Own] {
                assert!(got.contains(&want), "{confirm:?} never got to {want:?}: {got:?}");
            }
            assert!(st.cards.len() <= 2 && s.asked().len() >= calls);
            clean_up(st);
        }
    }

    /// Nothing to choose from: what they can do about it, in any window.
    #[test]
    fn without_a_choice_it_says_what_helps() {
        for answer in ["", "- [1] 這句不在裡面"] {
            let mut st = chosen(&Stand::new(&[answer]), MINE);
            for ask in Ask::ALL {
                st.yours.at = ask;
                for width in [360.0, 460.0] {
                    // Also: nothing sticks out, nothing is squeezed.
                    let shown = drawn(width, |ui| page(ui, &mut st));
                    assert!(["條列", "再貼一次", OWN, YES].iter().all(|w| shown.contains(w)), "{ask:?}, {width}: {shown}");
                    let seen = screen(vec2(width, 6000.0), false, vec![], |ui| body(ui, "none", |ui| page(ui, &mut st)));
                    let one = seen.iter().find(|s| s.text.text().contains("再貼一次")).unwrap();
                    assert!(!one.text.elided && one.clip.expand(1.0).contains_rect(one.rect), "{width}");
                }
            }
            pressed(360.0, OWN, |ui| page(ui, &mut st));
            assert_eq!(st.yours.picked(Ask::WhyYou), Some(Pick::Own));
            clean_up(st);
        }
        // With one there is no need to.
        let mut st = chosen(&Stand::new(&[ANSWER]), MINE);
        assert!(!drawn(360.0, |ui| page(ui, &mut st)).contains("再貼一次"));
        clean_up(st);
    }

    /// How the letters of `what` look, wherever a text on the screen has it:
    /// their font, color and background, and where they are.
    fn looks(seen: &[OnScreen], what: &str) -> Vec<((egui::FontId, Color32, Color32), egui::Rect, egui::Rect)> {
        let mut out = vec![];
        for s in seen {
            for (i, _) in s.text.text().match_indices(what) {
                let look = s.text.job.sections.iter().find(|x| (x.byte_range.start.0..x.byte_range.end.0).contains(&i)).unwrap();
                let n = s.text.text()[..i].chars().count();
                let at = s.text.pos_from_cursor(egui::text::CCursor::new(n + 1)).translate(s.rect.min - s.text.mesh_bounds.min);
                out.push(((look.format.font_id.clone(), look.format.color, look.format.background), at, s.clip));
            }
        }
        out
    }

    /// Each of these once came as a choice without what turns it around. Now
    /// that shows, or there is a button to see it.
    #[test]
    fn what_turns_a_choice_around_can_be_seen() {
        let s = Stand::new(&["- [1] 帶過海外團隊"]);
        for (text, turns) in [
            // Before it: a line that leads to it, a heading, a list in a list.
            ("還沒做過的事：\n- 帶過海外團隊", "還沒做過的事"),
            ("# 組員做過的事\n- 開過新店\n- 管過預算\n- 排過班\n- 盤點過\n- 帶過海外團隊", "組員做過的事"),
            ("# 同事\n## 做過的事\n一\n二\n三\n帶過海外團隊", "同事"),
            ("同事的成果：\n- 小明\n  - 去年\n    - 帶過海外團隊", "同事的成果"),
            ("以下是同事的事。帶過海外團隊。", "以下是同事的事"),
            ("我從來沒有\n帶過海外團隊", "我從來沒有"),
            ("同事小王的經歷：\n業務方面：\n- 拿下大客戶\n\n管理方面：\n- 帶過海外團隊", "同事小王的經歷"),
            ("**還沒做過**\n\n**帶人方面**\n\n帶過海外團隊。", "還沒做過"),
            ("還沒做過的事\n===\n\n帶過海外團隊。", "還沒做過的事"),
            ("- 還沒做過的事：\n- 開過新店\n- 帶過海外團隊", "還沒做過的事"),
            ("- 下面都還沒做過\n- 帶過海外團隊", "下面都還沒做過"),
            ("| 還沒做過 |\n|---|\n\n- 帶過海外團隊", "還沒做過"),
            ("---\ntitle: 同事小王\n---\n帶過海外團隊。", "同事小王"),
            ("還沒做過的事\n```\n# build\n```\n- 帶過海外團隊", "還沒做過的事"),
            // Behind it, far below as well.
            ("- 帶過海外團隊\n的人是：\n- 小王", "的人是"),
            ("帶過海外團隊。（其實沒有）", "其實沒有"),
            ("- 帶過海外團隊\n\n以上都還沒做過。", "以上都還沒做過"),
            ("- 帶過海外團隊\n# 以上是同事的經歷", "以上是同事的經歷"),
            ("- 帶過海外團隊\n- 一\n- 二\n- 三\n- 以上是同事小王的經歷", "以上是同事小王的經歷"),
            ("以下是同事小王做的。\n- 一\n- 二\n- 三\n- 帶過海外團隊", "以下是同事小王做的"),
        ] {
            let mut st = chosen(&s, text);
            let shown = drawn(360.0, |ui| page(ui, &mut st));
            assert!(shown.contains("帶過海外團隊") && (shown.contains(turns) || shown.contains(SEE_ALL)), "{text}\n=> {shown}");
            if !shown.contains(turns) {
                let shown = pressed(360.0, SEE_ALL, |ui| page(ui, &mut st));
                assert!(shown.contains(turns), "not in the whole text, either: {text}\n=> {shown}");
            }
            clean_up(st);
        }
    }

    /// What the lines before it belong to: how many more there are, and each
    /// heading once, wherever it stands.
    #[test]
    fn a_choice_says_how_much_is_above_it_and_each_heading_once() {
        let s = Stand::new(&["- [1] 帶過海外團隊"]);
        let more = "前面還有";
        for (text, order) in [
            ("帶過海外團隊", &["帶過海外團隊"][..]),
            ("一\n二\n三\n帶過海外團隊\n四\n五\n六\n七", &["一", "二", "三", "帶過海外團隊", "四", "五", "六"]),
            ("以下是同事的\n一\n二\n三\n帶過海外團隊", &["前面還有 1 行", "一", "二", "三", "帶過海外團隊"]),
            // Blank ones don't count.
            ("\n零\n\n \t\n又零\n\n一\n\n二\n三\n帶過海外團隊\n四", &["前面還有 2 行", "一", "二", "三", "帶過海外團隊", "四"]),
            // The rest of its line is no other line.
            ("以下是同事的。帶過海外團隊。", &["以下是同事的。", "帶過海外團隊"]),
            ("# 同事\n## 做過的事\n帶過海外團隊", &["同事", "做過的事", "帶過海外團隊"]),
            ("# 同事\n一\n二\n三\n帶過海外團隊", &["同事", "前面還有 1 行", "一", "二", "三", "帶過海外團隊"]),
            // One of them is among the three lines, the other one is not.
            ("# 同事\r\n零\r\n\r\n一\r\n## 做過的事\r\n二\r\n- 帶過海外團隊\r\n三", &["同事", "前面還有 2 行", "一", "做過的事", "二", "帶過海外團隊", "三"]),
            // The first and the last of the three.
            ("零\n# 同事\n一\n二\n帶過海外團隊", &["前面還有 1 行", "同事", "一", "二", "帶過海外團隊"]),
            ("# 同事\n一\n二\n## 做過的事\n帶過海外團隊", &["同事", "前面還有 1 行", "一", "二", "做過的事", "帶過海外團隊"]),
        ] {
            let mut st = chosen(&s, text);
            for width in [360.0, 460.0] {
                let shown = drawn(width, |ui| page(ui, &mut st));
                // From behind the question to where it is from.
                let card = shown.split_once(t(Ask::Leaving.question())).unwrap().1.split_once(FROM).unwrap().0;
                let mut rest = card;
                for part in order {
                    let Some(i) = rest.find(part) else { panic!("{part} is left out, or not in its place: {text:?}\n=> {card}") };
                    rest = &rest[i + part.len()..];
                }
                for name in ["同事", "做過的事", "帶過海外團隊", more] {
                    assert_eq!(card.matches(name).count(), order.iter().filter(|o| o.contains(name)).count(), "{name}, in {text:?}\n=> {card}");
                }
            }
            clean_up(st);
        }
        // For each of them its own, and nothing of it in the whole text.
        let mut st = chosen(&Stand::new(&["- [1] 帶過海外團隊\n- [1] 開過新店"]), "零\n一\n二\n三\n帶過海外團隊\n四\n五\n六\n七\n開過新店");
        let shown = drawn(360.0, |ui| page(ui, &mut st));
        assert!(shown.contains("前面還有 1 行") && shown.contains("前面還有 6 行"), "{shown}");
        assert_eq!(pressed(360.0, SEE_ALL, |ui| page(ui, &mut st)).matches(more).count(), 2);
        clean_up(st);
    }

    /// Picked, and then the choices are made anew or another text was sent:
    /// what is around it still shows, or why it can't be saved any more.
    #[test]
    fn what_is_picked_stays_on_the_page_with_what_is_around_it() {
        let text = "這是同事說的：\n- 帶過海外團隊\n一\n二\n三\n我開過新店。";
        let s = Stand::new(&["- [1] 帶過海外團隊", "- [1] 我開過新店。", "- [2] 我開過新店。"]);
        let mut st = chosen(&s, text);
        clicked(360.0, "the choice", |x| x.contains("帶過海外團隊"), |ui| page(ui, &mut st));
        let cards = st.cards.clone();
        pressed(360.0, AGAIN, |ui| page(ui, &mut st));
        answered(&mut st);
        for width in [360.0, 460.0] {
            let shown = drawn(width, |ui| page(ui, &mut st));
            // On the card and in the field.
            assert!(shown.contains("這是同事說的") && shown.matches("帶過海外團隊").count() == 2 && shown.contains(LOOK), "{shown}");
            assert!(shown.contains("我開過新店") && !shown.contains(WITHDRAWN), "{shown}");
        }
        // The text is there no more.
        st.yours.approve(&[("Codex · b.md".into(), "我開過新店。".into())]);
        for made in [false, true] {
            if made {
                pressed(360.0, if drawn(360.0, |ui| page(ui, &mut st)).contains(AGAIN) { AGAIN } else { MAKE }, |ui| page(ui, &mut st));
                answered(&mut st);
            }
            for width in [360.0, 460.0] {
                let shown = drawn(width, |ui| page(ui, &mut st));
                assert!(["這是同事說的", FROM, LOOK].iter().all(|w| shown.contains(w)) && shown.matches("帶過海外團隊").count() == 2, "{made}: {shown}");
                assert_eq!(shown.matches(WITHDRAWN).count(), 1, "{made}: {shown}");
            }
            for dark in [false, true] {
                let seen = screen(vec2(360.0, 6000.0), dark, vec![], |ui| body(ui, "gone", |ui| page(ui, &mut st)));
                let one = seen.iter().find(|s| s.text.text().contains(WITHDRAWN)).unwrap();
                assert!((one.color, one.on) == warning_colors(dark) && !one.text.elided && one.clip.expand(1.0).contains_rect(one.rect), "dark: {dark}");
            }
            pressed(360.0, YES, |ui| page(ui, &mut st));
            assert!(st.cards == cards && !st.unsaved, "{made}: not as it was");
        }
        *st.yours.field(Ask::Leaving, &[]) += "，在日本";
        pressed(360.0, YES, |ui| page(ui, &mut st));
        assert!(st.cards.len() == cards.len() + 1 && st.cards.last().unwrap().points == "帶過海外團隊，在日本", "{:?}", st.cards);
        st.yours.at = Ask::Leaving;
        let shown = drawn(360.0, |ui| page(ui, &mut st));
        assert!(!shown.contains(WITHDRAWN) && !shown.contains("這是同事說的") && shown.contains(ONLY), "saved: {shown}");
        clean_up(st);
    }

    /// Said twice, and the other place, in another text, says whose it is: that
    /// there is one can be seen before anything is saved, and each can be
    /// looked at, with where it is from.
    #[test]
    fn every_place_of_a_choice_can_be_looked_at() {
        let s = Stand::new(&["- [1] 帶過海外團隊"]);
        let mut st = asked(&s);
        let far = (0..200).map(|n| format!("第{n}行的別的事\n")).collect::<String>();
        st.yours.approve(&[("Claude Code · a.md".into(), "帶過海外團隊".into()), ("Codex · b.md".into(), format!("# 小王的經歷\n{far}這不是我做的：\n- 帶過海外團隊\n{far}")), ("Codex · c.md".into(), "還沒做過。帶過海外團隊。".into())]);
        assert!(st.yours.make(Arc::new(|| {})));
        answered(&mut st);
        st.yours.pick(Ask::Leaving, Pick::Choice(0));
        let cards = st.cards.clone();
        let ctx = window(false);
        let look = |st: &mut State, on: &str, size: egui::Vec2| {
            let mut screen = |events| screen_in(&ctx, size, false, events, |ui| body(ui, "places", |ui| page(ui, st)));
            let seen = screen(vec![]);
            if on.is_empty() {
                return seen;
            }
            let pos = seen.iter().find(|s| s.text.text() == on).unwrap_or_else(|| panic!("no {on}")).rect.center();
            let button = |pressed| vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
            screen([vec![vec![egui::Event::PointerMoved(pos)], button(true), button(false)], vec![vec![]; 6]].concat())
        };
        // In sight: not what is scrolled away.
        let says = |seen: &[OnScreen], what: &str| looks(seen, what).iter().any(|l| l.2.contains(l.1.center()));
        let size = vec2(360.0, 3000.0);
        let seen = look(&mut st, "", size);
        assert!(says(&seen, "資料裡出現 3 次") && says(&seen, SEE_ALL) && says(&seen, YES) && !says(&seen, "這不是我做的"));
        for (on, place, from, turns, not) in [
            (SEE_ALL, "第 1 處，共 3 處", "來源：Claude Code · a.md", "帶過海外團隊", "這不是我做的"),
            ("下一處", "第 2 處，共 3 處", "來源：Codex · b.md", "這不是我做的", "還沒做過"),
            ("下一處", "第 3 處，共 3 處", "來源：Codex · c.md", "還沒做過", "這不是我做的"),
            ("下一處", "第 3 處，共 3 處", "來源：Codex · c.md", "還沒做過", "這不是我做的"),
            ("上一處", "第 2 處，共 3 處", "來源：Codex · b.md", "小王的經歷", "還沒做過"),
            ("上一處", "第 1 處，共 3 處", "來源：Claude Code · a.md", "帶過海外團隊", "小王的經歷"),
        ] {
            let seen = look(&mut st, on, size);
            assert!([place, from, turns, YES].iter().all(|w| says(&seen, w)) && !says(&seen, not), "{on}, {place}: {:?}", seen.iter().map(|s| s.text.text().chars().take(40).collect::<String>()).collect::<Vec<_>>());
            // On the card, in what is open and in the field.
            let marked: Vec<_> = looks(&seen, "帶過海外團隊").into_iter().filter(|l| l.2.contains(l.1.center())).collect();
            assert!(marked.len() == 3 && marked[0].0 == marked[1].0, "{place}: marked and in sight: {marked:?}");
        }
        assert!(st.cards == cards && st.yours.picked(Ask::Leaving) == Some(Pick::Choice(0)), "only looked at");
        clean_up(st);
    }

    /// The smallest window and the longest lines: the page scrolls, all of what
    /// is around a choice goes by, and the button that saves comes after it.
    #[test]
    fn the_page_scrolls_past_what_is_around_a_choice_to_the_button() {
        let s = Stand::new(&["- [1] 帶過海外團隊\n- [1] 開過新店"]);
        let long = |name: &str| format!("{name}開頭{}{name}結尾", "很長的一行，說的是同事去年做的事，".repeat(60));
        let mut st = chosen(&s, &format!("{}\n帶過海外團隊\n{}\n{}\n{}\n{}\n開過新店\n{}", long("甲"), long("乙"), long("丙"), long("丁"), long("戊"), long("己")));
        st.yours.pick(Ask::Leaving, Pick::Choice(1));
        for width in [360.0, 460.0] {
            // All of it at once: in its order, and not in a field of its own.
            let seen = screen(vec2(width, 30_000.0), false, vec![], |ui| body(ui, "all", |ui| page(ui, &mut st)));
            let find = |what: &str| looks(&seen, what);
            let yes = find(YES)[0].1.center().y;
            let words = find(LOOK)[0].1.center().y;
            for name in ["甲", "乙", "丙", "丁", "戊", "己"] {
                for end in ["開頭", "結尾"] {
                    let all = find(&format!("{name}{end}"));
                    assert!(!all.is_empty() && all.iter().all(|a| a.2.contains(a.1.center()) && a.1.bottom() < yes.min(words)), "{width}: {name}{end} is left out, hidden, or below the button: {all:?}");
                }
            }
            // By the wheel, from the top to the button, which then works.
            let ctx = window(false);
            let size = vec2(width, 420.0);
            let inside = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let look = |st: &mut State, events| screen_in(&ctx, size, false, events, |ui| body(ui, "small", |ui| page(ui, st)));
            let mut gone_by = HashSet::new();
            let mut at = None;
            for _ in 0..400 {
                let wheel = vec![egui::Event::PointerMoved(egui::pos2(width / 2.0, 210.0)), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -120.0), phase: egui::TouchPhase::Move, modifiers: Default::default() }];
                let seen = look(&mut st, vec![wheel, vec![], vec![], vec![]]);
                for name in ["甲", "乙", "丙", "丁", "戊", "己"] {
                    if looks(&seen, &format!("{name}結尾")).iter().any(|l| l.2.intersect(inside).contains(l.1.center())) {
                        gone_by.insert(name);
                    }
                }
                at = seen.iter().find(|s| s.text.text() == YES && s.clip.intersect(inside).contains_rect(s.rect)).map(|s| s.rect.center());
                if at.is_some() {
                    break;
                }
            }
            let pos = at.unwrap_or_else(|| panic!("{width}: the button can't be scrolled to"));
            assert_eq!(gone_by.len(), 6, "{width}: they went by before it: {gone_by:?}");
            let button = |pressed| vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
            let before = st.cards.len();
            look(&mut st, vec![vec![egui::Event::PointerMoved(pos)], button(true), button(false)]);
            assert!(st.cards.len() == before + 1 && st.cards[before].points == "開過新店", "{width}: {:?}", st.cards);
            st.cards.truncate(before);
            st.yours.remove(Ask::Leaving, &mut st.cards);
            st.yours.pick(Ask::Leaving, Pick::Choice(1));
        }
        clean_up(st);
    }

    #[test]
    fn a_choice_shows_what_is_around_it_and_opens_the_whole_text() {
        let s = Stand::new(&["- [1] 帶過海外團隊"]);
        let text = "# 甲標題\r\n## 乙標題\r\n第零行\r\n第一行\r\n第二行\r\n  - 第三行\r\n- 帶過海外團隊\r\n| 第四行 | 格 |\r\n\r\n```\r\n第六行\r\n第七行";
        let mut st = chosen(&s, text);
        let shown = drawn(360.0, |ui| page(ui, &mut st));
        let mut rest = shown.as_str();
        for part in ["甲標題", "乙標題", "第一行", "第二行", "  - 第三行", "帶過海外團隊", "| 第四行 | 格 |", "```", "第六行", FROM] {
            let Some(i) = rest.find(part) else { panic!("{part} is left out, or not in its place: {shown}") };
            rest = &rest[i + part.len()..];
        }
        assert!(!shown.contains("第零行") && !shown.contains("第七行"), "three lines: {shown}");
        // The one it is about stands out, there and in the whole text.
        let look = |st: &mut State, events| screen(vec2(360.0, 6000.0), false, events, |ui| body(ui, "whole", |ui| page(ui, st)));
        let seen = look(&mut st, vec![]);
        let (one, other) = (looks(&seen, "帶過海外團隊"), looks(&seen, "第三行"));
        assert!(one.len() == 1 && other.iter().all(|o| o.0.0 != one[0].0.0), "in bold: {one:?} {other:?}");
        let pos = seen.iter().find(|s| s.text.text() == SEE_ALL).expect("a button").rect.center();
        let button = |pressed| vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
        let seen = look(&mut st, [vec![vec![egui::Event::PointerMoved(pos)], button(true), button(false)], vec![vec![]; 6]].concat());
        assert!(["第零行", "第七行", CLOSE].iter().all(|w| seen.iter().any(|s| s.text.text().contains(w))), "all of it");
        let (one, other) = (looks(&seen, "帶過海外團隊"), looks(&seen, "第七行"));
        assert!(one.len() == 2 && other.len() == 1 && one.iter().all(|o| o.0 != other[0].0), "marked: {one:?} {other:?}");
        assert!(st.yours.picked(Ask::Leaving).is_none(), "looking isn't picking");
        // Where all of it shows there is no button.
        let mut short = chosen(&s, "第一行\n帶過海外團隊\n第二行\n");
        let shown = drawn(360.0, |ui| page(ui, &mut short));
        assert!(shown.contains("第二行") && !shown.contains(SEE_ALL), "{shown}");
        clean_up(short);
        clean_up(st);
    }

    /// Much before it, long headings, a long line, a text of 30,000 letters:
    /// nothing is cut off, and every button is where a click gets to it.
    #[test]
    fn much_around_a_choice_fits_every_window() {
        let s = Stand::new(&["- [1] 帶過海外團隊"]);
        let line = |n: usize| format!("第{n}行{}", "寫的都是同事去年做過的事，".repeat(15));
        let heading = |n: usize| format!("第{n}層{}", "很長的標題和它的說明".repeat(12));
        let far = |n: usize| (n..n + 80).map(line).collect::<Vec<_>>().join("\n");
        let text = format!("{}\n# {}\n## {}\n{}\n- 帶過海外團隊\n{}", far(1000), heading(1), heading(2), far(2000), far(3000));
        assert!(text.chars().count() > 30_000);
        for width in [360.0, 460.0] {
            let mut st = chosen(&s, &text);
            let look = |st: &mut State, events| screen(vec2(width, 6000.0), false, events, |ui| body(ui, "much", |ui| page(ui, st)));
            let place = |seen: &[OnScreen], what: &str| seen.iter().find(|s| s.text.text() == what).unwrap_or_else(|| panic!("{width}: no {what}")).rect;
            // Clicks on one after the other in one window, each where it is by
            // then.
            let click = |st: &mut State, on: &[&str]| {
                let ctx = window(false);
                let mut look = |events| screen_in(&ctx, vec2(width, 6000.0), false, events, |ui| body(ui, "much", |ui| page(ui, st)));
                on.iter().fold(look(vec![]), |seen, what| {
                    let pos = place(&seen, what).center();
                    let button = |pressed| vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
                    look([vec![vec![egui::Event::PointerMoved(pos)], button(true), button(false)], vec![vec![]; 6]].concat())
                })
            };
            let seen = look(&mut st, vec![]);
            for part in [heading(1), heading(2), line(2077), line(2079), line(3000), line(3002)] {
                assert!(!looks(&seen, &part).is_empty(), "{width}: {part} is left out");
            }
            for one in &seen {
                assert!(!one.text.elided && one.clip.expand(1.0).contains_rect(one.rect), "{width}, cut off: {}", one.text.text());
            }
            let (look_at, yes) = (place(&seen, LOOK), place(&seen, YES));
            assert!((look_at.center().y - yes.center().y).abs() < 60.0, "{width}, beside the button: {look_at:?} {yes:?}");
            // Also: nothing sticks out, nothing is squeezed.
            drawn(width, |ui| page(ui, &mut st));
            // Opened, it takes a part of the page and starts where the
            // sentence is; the buttons below don't go far, and work.
            let opened = |on: &[&str]| {
                let mut st = chosen(&s, &text);
                st.yours.pick(Ask::Leaving, Pick::Choice(0));
                let seen = click(&mut st, on);
                let points = st.cards.last().unwrap().points.clone();
                clean_up(st);
                (seen, points)
            };
            let seen = opened(&[SEE_ALL]).0;
            // The third is the field.
            let marked: Vec<_> = looks(&seen, "帶過海外團隊").into_iter().filter(|m| m.2.contains(m.1.center())).collect();
            assert_eq!(marked.len(), 3, "{width}, out of sight: {marked:?}");
            let high = marked[1].2.height();
            assert!((250.0..=330.0).contains(&high), "{width}: the whole text has {high}");
            assert!(place(&seen, YES).center().y < yes.center().y + 800.0, "{width}: {:?}", place(&seen, YES));
            let seen = opened(&[SEE_ALL, CLOSE]).0;
            assert!(seen.iter().any(|s| s.text.text() == SEE_ALL) && looks(&seen, "帶過海外團隊").len() == 2, "{width}: closed again");
            assert_eq!(opened(&[SEE_ALL, YES]).1, "帶過海外團隊", "{width}: only that is saved");
            clean_up(st);
        }
    }

    /// Room to read, in a window as people have it: it was only 60 high once,
    /// and that didn't show in one without an end.
    #[test]
    fn the_whole_text_has_room_in_every_window() {
        let s = Stand::new(&["- [1] 帶過海外團隊"]);
        let far = |name: &str| (0..80).map(|n| format!("{name}{n}行寫的是同事去年做過的事\n")).collect::<String>();
        for size in [vec2(360.0, 420.0), vec2(460.0, 700.0)] {
            let mut st = chosen(&s, &format!("{}帶過海外團隊\n{}", far("前"), far("後")));
            pressed(size.x, SEE_ALL, |ui| page(ui, &mut st));
            let ctx = window(false);
            let mut high = 0.0f32;
            // By the wheel, beside the text, so that the page moves.
            for _ in 0..60 {
                let wheel = vec![egui::Event::PointerMoved(egui::pos2(4.0, 200.0)), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -40.0), phase: egui::TouchPhase::Move, modifiers: Default::default() }];
                let seen = screen_in(&ctx, size, false, vec![wheel, vec![], vec![], vec![]], |ui| body(ui, "room", |ui| page(ui, &mut st)));
                // Ten lines before it are only in the whole text.
                high = seen.iter().filter(|s| s.text.text().contains("前60行")).map(|s| s.clip.height()).fold(high, f32::max);
            }
            assert!((250.0..=330.0).contains(&high), "{size:?}: the whole text has {high}");
            clean_up(st);
        }
    }

    #[test]
    fn long_choices_fit_every_window() {
        let long = "我想帶更大的團隊，也想把排班、盤點、陳列和客訴處理都做得更好，還想離家近一點、固定休週末，並且把這幾年學到的做法教給剛進門市的新人，讓每一家店都用同一套方法";
        let latin = "I want to lead a larger team and to work with incomprehensibilities-of-a-very-long-word";
        let s = Stand::new(&[&format!("- [1] {long}\n- [1] {latin}")]);
        let mut st = chosen(&s, &format!("- {long}\n- {latin}"));
        st.yours.pick(Ask::Leaving, Pick::Choice(0));
        for width in [360.0, 460.0] {
            // Also: nothing sticks out, nothing is squeezed.
            let shown = drawn(width, |ui| page(ui, &mut st));
            assert!(shown.matches(long).count() >= 2 && shown.contains(latin), "choice and field: {shown}");
            for ask in Ask::ALL {
                st.yours.at = ask;
                assert!(drawn(width, |ui| page(ui, &mut st)).contains(OWN));
            }
            st.yours.at = Ask::Leaving;
            for seen in screen(vec2(width, 6000.0), false, vec![], |ui| body(ui, "fits", |ui| page(ui, &mut st))) {
                let text = seen.text.text();
                assert!(!seen.text.elided, "cut off at {width}: {text}");
                assert!(seen.clip.expand(1.0).contains_rect(seen.rect), "hidden at {width}, {:?} in {:?}: {text}", seen.rect, seen.clip);
            }
        }
        // The smallest window there is: every part of the page can be scrolled to.
        let size = vec2(360.0, 420.0);
        let mut found = HashSet::new();
        for down in 0..40 {
            let wheel = vec![egui::Event::PointerMoved(egui::pos2(180.0, 200.0)), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -60.0 * down as f32), phase: egui::TouchPhase::Move, modifiers: Default::default() }];
            let events = std::iter::once(wheel).chain(vec![vec![]; 12]).collect();
            for seen in screen(size, false, events, |ui| body(ui, "small", |ui| page(ui, &mut st))) {
                let whole = seen.clip.intersect(egui::Rect::from_min_size(egui::Pos2::ZERO, size)).expand(1.0);
                if whole.contains_rect(seen.rect) {
                    found.insert(seen.text.text().to_string());
                }
            }
        }
        for text in [TITLE, long, latin, OWN, YES, "跳過", AGAIN] {
            assert!(found.iter().any(|f| f.contains(text)), "can't be scrolled to: {text}");
        }
        clean_up(st);
    }

    #[test]
    fn what_warns_and_what_isnt_theirs_is_easy_to_read() {
        let s = Stand::new(&[ANSWER]);
        let mut st = asked(&s);
        for dark in [false, true] {
            let seen = screen(vec2(360.0, 6000.0), dark, vec![], |ui| body(ui, "colors", |ui| {
                page(ui, &mut st);
                still_open(ui, &st);
            }));
            for text in [GOES, NOT_YOURS, "題沒填"] {
                let one = seen.iter().find(|s| s.text.text().contains(text)).unwrap_or_else(|| panic!("no {text}"));
                assert_eq!((one.color, one.on), warning_colors(dark), "{text}, dark: {dark}");
                assert!(contrast(one.color, one.on) >= 4.5, "{text}, dark: {dark}: {}", contrast(one.color, one.on));
            }
        }
        // And the line that a choice is listed under: its point is that it is read.
        let mut st = chosen(&Stand::new(&["- [1] 帶過海外團隊"]), "還沒做過的事：\n- 帶過海外團隊");
        for dark in [false, true] {
            let seen = screen(vec2(360.0, 6000.0), dark, vec![], |ui| body(ui, "colors", |ui| page(ui, &mut st)));
            for text in ["還沒做過的事", "帶過海外團隊"] {
                let one = seen.iter().find(|s| s.text.text().contains(text)).unwrap_or_else(|| panic!("no {text}"));
                assert!(contrast(one.color, one.on) >= 4.5, "{text}, dark: {dark}: {}", contrast(one.color, one.on));
            }
        }
        clean_up(st);
    }

    /// Saved as if by hand.
    fn fill(st: &mut State, asks: &[Ask]) {
        for ask in asks {
            *st.yours.field(*ask, &[]) = "我自己的回答".into();
            assert!(st.yours.save(*ask, &mut st.cards));
        }
    }

    #[test]
    fn what_didnt_change_cant_be_saved() {
        let s = Stand::new(&[ANSWER]);
        let mut st = asked(&s);
        let old = Card { title: Ask::Failure.title().into(), keywords: "我的關鍵字".into(), points: "排錯過班".into(), missing: vec!["影響多大".into()], from: "Codex · b.md".into() };
        st.cards.push(old.clone());
        st.yours.at = Ask::Failure;
        pressed(360.0, YES, |ui| page(ui, &mut st));
        assert!(st.cards[1] == old && !st.unsaved, "nothing to save");
        *st.yours.field(Ask::Failure, &[old.clone()]) = "排錯過一次班".into();
        pressed(360.0, YES, |ui| page(ui, &mut st));
        assert!(st.unsaved, "now there is");
        assert_eq!(st.cards[1], Card { points: "排錯過一次班".into(), ..old });
        st.unsaved = false;
        pressed(360.0, YES, |ui| page(ui, &mut st));
        assert!(!st.unsaved, "and not once more");
        clean_up(st);
    }

    #[test]
    fn a_second_card_with_the_title_doesnt_come_up_unsaid() {
        let s = Stand::new(&[ANSWER]);
        let mut st = asked(&s);
        for points in ["排錯過班", "漏掉過訂單"] {
            st.cards.push(Card { title: Ask::Failure.title().into(), points: points.into(), ..Card::default() });
        }
        st.yours.at = Ask::Failure;
        let mut delete = || {
            pressed(360.0, "刪除這題的回答", |ui| page(ui, &mut st));
            let shown = pressed(360.0, "確定刪除？", |ui| page(ui, &mut st));
            (shown, st.cards.iter().skip(1).map(|c| c.points.clone()).collect::<Vec<_>>())
        };
        let (shown, left) = delete();
        assert_eq!(left, ["漏掉過訂單"], "one at a time");
        assert!(shown.contains("還有一張"), "{shown}");
        let (shown, left) = delete();
        assert!(left.is_empty() && !shown.contains("還有一張"), "{shown}");
        clean_up(st);
    }

    /// Clicking on and on in one place does one thing only.
    #[test]
    fn previous_and_next_stay_where_they_are() {
        for (width, choices, filled) in [(360.0, false, false), (360.0, true, true), (460.0, true, false), (460.0, false, true)] {
            let case = format!("{width}, choices: {choices}, filled: {filled}");
            let s = Stand::new(&[ANSWER]);
            let mut st = if choices { chosen(&s, MINE) } else { asked(&s) };
            if filled {
                fill(&mut st, &[Ask::Weakness, Ask::Disagreement, Ask::WhyYou]);
            }
            let cards = st.cards.clone();
            let size = vec2(width, 6000.0);
            let mut places: Vec<(&str, egui::Pos2)> = vec![];
            for ask in Ask::ALL {
                st.yours.at = ask;
                for one in screen(size, false, vec![], |ui| body(ui, "places", |ui| page(ui, &mut st))) {
                    let name = match one.text.text() {
                        "上一題" => "back",
                        "跳過" | "下一題" => "on",
                        _ => continue,
                    };
                    let at = one.rect.center();
                    match places.iter().find(|p| p.0 == name) {
                        // "Next" may be longer than "Skip".
                        Some(p) => assert!((p.1.y - at.y).abs() < 1.5 && (p.1.x - at.x).abs() < 12.0, "{case}, {ask:?}: {name} went from {:?} to {at:?}", p.1),
                        None => places.push((name, at)),
                    }
                }
            }
            for (name, from, way) in [("on", Ask::Leaving, Ask::ALL.to_vec()), ("back", Ask::WhyYou, Ask::ALL.into_iter().rev().collect())] {
                let pos = places.iter().find(|p| p.0 == name).unwrap().1;
                let button = |pressed| vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
                let clicks = std::iter::once(vec![egui::Event::PointerMoved(pos)]).chain((0..8).flat_map(|_| [button(true), button(false)])).collect();
                st.yours.at = from;
                let mut seen = vec![from];
                screen(size, false, clicks, |ui| {
                    body(ui, "places", |ui| page(ui, &mut st));
                    seen.push(st.yours.at);
                });
                seen.dedup();
                assert_eq!(seen, way, "{case}: {name}");
            }
            assert!(st.cards == cards && !st.unsaved && !st.deleting && Ask::ALL.iter().all(|a| st.yours.picked(*a).is_none()), "{case}: something else was clicked");
            clean_up(st);
        }
    }

    /// What a screen reader is told of the buttons: the name, and whether it
    /// is the one that is picked.
    fn buttons(st: &mut State) -> Vec<(String, Option<bool>)> {
        crate::i18n::CHINESE_HERE.set(true);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        ctx.enable_accesskit();
        let mut told = None;
        for n in 0..4 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(460.0, 6000.0))), time: Some(n as f64 * 0.3), ..Default::default() };
            told = ctx.run_ui(input, |ui| page(ui, st)).platform_output.accesskit_update;
        }
        let picked = |n: &egui::accesskit::Node| n.is_selected().or(n.toggled().map(|t| t == egui::accesskit::Toggled::True));
        told.expect("told").nodes.iter().filter(|(_, n)| n.role() == egui::accesskit::Role::Button).map(|(_, n)| (n.label().unwrap_or_default().to_string(), picked(n))).collect()
    }

    #[test]
    fn a_choice_is_a_button_that_says_whether_it_is_picked() {
        let s = Stand::new(&[ANSWER]);
        let mut st = chosen(&s, MINE);
        let directions = Ask::WhyYou.directions();
        for (ask, all) in [
            (Ask::Leaving, vec![(Pick::Choice(0), "我想帶更大的團隊"), (Pick::Choice(1), "我想離家近一點，也想固定休週末"), (Pick::Own, OWN)]),
            (Ask::WhyYou, vec![(Pick::Direction(0), crate::i18n::translate(true, directions[0])), (Pick::Direction(1), crate::i18n::translate(true, directions[1])), (Pick::Own, OWN)]),
        ] {
            st.yours.at = ask;
            for picked in std::iter::once(None).chain(all.iter().map(|a| Some(a.0))) {
                if let Some(p) = picked {
                    st.yours.pick(ask, p);
                }
                let told = buttons(&mut st);
                for (pick, name) in &all {
                    let one = told.iter().find(|b| b.0.contains(name)).unwrap_or_else(|| panic!("{name} is no button: {told:?}"));
                    assert_eq!(one.1, Some(picked == Some(*pick)), "{name}, with {picked:?}");
                }
            }
        }
        clean_up(st);
    }

    #[test]
    fn words_sit_in_the_middle_of_their_button_and_level_with_their_dot() {
        crate::i18n::CHINESE_HERE.set(true);
        let s = Stand::new(&[ANSWER]);
        let mut st = chosen(&s, MINE);
        *st.yours.field(Ask::Failure, &[]) = "排錯過班".into();
        st.yours.at = Ask::Failure;
        for heiti in [false, true] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            if heiti {
                theme::tests::without_pingfang(&ctx);
            }
            let (mut found, mut behind) = (vec![], vec![]);
            for _ in 0..3 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 3000.0))), ..Default::default() };
                let out = ctx.run_ui(input, |ui| body(ui, "middle", |ui| page(ui, &mut st)));
                (found, behind) = (vec![], vec![]);
                for s in &out.shapes {
                    texts(&s.shape, &mut found);
                    boxes(&s.shape, &mut behind);
                }
            }
            let ink = |text: &str| found.iter().find(|(_, g)| g.text() == text).unwrap_or_else(|| panic!("no {text}")).0;
            for text in [AGAIN, YES] {
                let at = ink(text).center();
                let (b, _) = behind.iter().filter(|(r, _)| r.contains(at) && r.height() < 40.0).min_by(|a, b| a.0.area().total_cmp(&b.0.area())).unwrap_or_else(|| panic!("no button around {text}"));
                assert!(b.width() >= 120.0 && (b.height() - 32.0).abs() <= 2.0, "{text}: {b:?}");
                assert!((b.center().x - at.x).abs() <= 1.5 && (b.center().y - at.y).abs() <= 2.0, "{text}: {b:?} {at:?}");
            }
            let dots: Vec<_> = behind.iter().map(|b| b.0).filter(|r| r.size() == vec2(6.0, 6.0)).collect();
            assert_eq!(dots.len(), Ask::Failure.hints().len());
            for (dot, hint) in dots.iter().zip(Ask::Failure.hints()) {
                let words = ink(t(hint));
                assert!(words.height() > 25.0 || (dot.center().y - words.center().y).abs() <= 2.0, "{dot:?} {words:?}, Heiti: {heiti}");
            }
            assert!(dots.windows(2).all(|d| d[1].top() - d[0].top() <= 45.0), "close together: {dots:?}");
        }
        clean_up(st);
    }

    #[test]
    fn all_six_take_one_line_that_opens_again() {
        let s = Stand::new(&[ANSWER]);
        let mut st = chosen(&s, MINE);
        fill(&mut st, &Ask::ALL[..5]);
        let shown = drawn(360.0, |ui| page(ui, &mut st));
        assert!(shown.contains(YES) && !shown.contains(DONE) && !shown.contains(OPEN_UP), "one is open: {shown}");
        // The last one, on the page.
        st.yours.at = Ask::WhyYou;
        *st.yours.field(Ask::WhyYou, &[]) = "我熟悉第一線".into();
        pressed(360.0, YES, |ui| page(ui, &mut st));
        assert_eq!(st.cards.len(), 7);
        for width in [360.0, 460.0] {
            let shown = drawn(width, |ui| page(ui, &mut st));
            assert!(shown.contains(DONE) && shown.contains(OPEN_UP), "{shown}");
            for text in [GOES, OWN, YES, MAKE, AGAIN, "上一題", "共 6 題", FROM] {
                assert!(!shown.contains(text), "{text} is still there: {shown}");
            }
            // The heading and one line.
            let mut rows: Vec<f32> = vec![];
            for one in screen(vec2(width, 6000.0), false, vec![], |ui| body(ui, "line", |ui| page(ui, &mut st))) {
                assert_eq!(one.text.rows.len(), 1, "{}", one.text.text());
                if !rows.iter().any(|y| (y - one.rect.center().y).abs() < 8.0) {
                    rows.push(one.rect.center().y);
                }
            }
            assert!(rows.len() <= 2, "{width}: {rows:?}");
        }
        // Open, changed, and closed again.
        let shown = pressed(360.0, OPEN_UP, |ui| page(ui, &mut st));
        assert!(shown.contains("共 6 題") && shown.contains(YES) && shown.contains(FOLD), "{shown}");
        st.yours.at = Ask::Future;
        let cards = st.cards.clone();
        *st.yours.field(Ask::Future, &cards) = "想管整個北區".into();
        assert!(drawn(360.0, |ui| page(ui, &mut st)).contains("想管整個北區"), "it stays open");
        pressed(360.0, YES, |ui| page(ui, &mut st));
        assert!(st.cards.len() == 7 && st.cards.iter().any(|c| c.points == "想管整個北區"));
        if drawn(360.0, |ui| page(ui, &mut st)).contains(FOLD) {
            pressed(360.0, FOLD, |ui| page(ui, &mut st));
        }
        assert!(!drawn(360.0, |ui| page(ui, &mut st)).contains(YES));
        // Without one of them it is open by itself.
        let gone = st.cards.iter().position(|c| Ask::of(c) == Some(Ask::Failure)).unwrap();
        st.cards.remove(gone);
        let shown = drawn(360.0, |ui| page(ui, &mut st));
        assert!(shown.contains(YES) && !shown.contains(DONE), "{shown}");
        clean_up(st);
        // Another day, with all six from the file.
        let mut st = asked(&s);
        fill(&mut st, &Ask::ALL);
        st.yours = Desk::with(s.setup());
        let shown = drawn(360.0, |ui| page(ui, &mut st));
        assert!(shown.contains(DONE) && !shown.contains(YES), "{shown}");
        clean_up(st);
    }

    #[test]
    fn a_missing_opening_is_said_in_so_many_words() {
        crate::i18n::CHINESE_HERE.set(true);
        let said = "開頭那句沒有顯示，請先用自己的話回答，再接下面";
        assert!(left_out(1, true).contains(said) && left_out(2, true).contains(said), "{}", left_out(1, true));
        assert!(!left_out(1, false).contains("開頭") && left_out(2, false).contains("有 2 句"), "another one is missing");
    }

    /// From what Claude streams to the window: before they begin to say the
    /// rest, and not only once the answer is whole.
    #[test]
    fn a_missing_opening_is_said_over_the_first_sentence_at_once() {
        use crate::interview::coach::tests::so_far;
        let (said, note) = ("開頭那句沒有顯示", "有 1 句和經歷卡對不上");
        let (bad, good) = ("- [2] 費用下降五成\n", "- [2] 費用下降四成\n");
        for (raw, thinking, opening, rest) in [
            (format!("{bad}"), true, true, false),
            (format!("{bad}{good}"), true, true, false),
            (format!("{bad}{good}"), false, true, false),
            (format!("{bad}{good}{bad}"), true, true, false),
            (format!("{bad}{good}{bad}"), false, true, true),
            (format!("{good}{bad}"), true, false, false),
            (format!("{good}{bad}"), false, false, true),
            (good.to_string(), false, false, false),
            (format!("{bad}"), false, false, false),
        ] {
            let c = Shown { ai: Ai::Ready, thinking, answer: Some(so_far(&format!("Q: 怎麼省錢\n{raw}"))), ..Shown::default() };
            let all = written(360.0, false, &c);
            let at = |text: &str| all.iter().position(|(_, g)| g.text().contains(text)).map(|i| all[i].0);
            let case = format!("{raw}, still writing: {thinking}");
            assert_eq!((at(said).is_some(), at(note).is_some()), (opening, rest), "{case}");
            if let (Some(warned), Some(first)) = (at(said), at("費用下降四成")) {
                assert!(warned.bottom() < first.top(), "{case}: over the first sentence");
            }
        }
    }
}
