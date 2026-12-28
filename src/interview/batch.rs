//! `openwhy interview-check --batch FILE --max-cost DOLLARS`: several questions
//! one after the other in one process, so that the key is read only once. Each
//! is an interview of its own, as `interview-check --claude` makes it.
//!
//! A line of FILE is a question: the sound, the cards, the settings, the
//! language (zh-TW or en-US) and the file for what comes out, with a tab
//! between them. Blank lines and those that start with # don't count. The job
//! (job.json) and the month's book (claude.json: model, limit) are the ones
//! beside the settings, as in the app. What comes out never takes the place of
//! a file that is there.
//!
//! - Every line has to be right, and the key there, before anything plays.
//! - One that fails doesn't keep the next ones from being asked.
//! - No call is made that could take all of them together over DOLLARS: there
//!   it stops.
//! - The key is in nothing that is written.
//! - It ends with an error if one failed or it stopped.
//!
//! `--times FILE` measures as well. For each question, with a tab between them
//! and as soon as it is done: its number, the seconds from the end of the
//! question to the card, to the last words and to the first sentence (- if
//! there was none), what it cost in dollars, and how it went. Nothing that was
//! said is in it. Then the result: at least nine of ten questions, those that
//! failed or weren't asked too, have to have their first sentence within 3 s,
//! and nine of ten cards that came have to be there within 1 s. The end of a
//! question is the last loud sound in its file.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail, ensure};
use clap::ValueEnum;
use interview_audio::Engine;

use super::budget::Purse;
use super::coach::{Ai, Setup};
use super::{Consent, Interview, Lang, Marks, Plan, Source, cards, tell};

#[derive(Debug, PartialEq)]
struct Line {
    /// Its place in the file, from 1.
    at: usize,
    sound: PathBuf,
    cards: PathBuf,
    settings: PathBuf,
    lang: Lang,
    out: PathBuf,
}

fn lines(text: &str) -> Result<Vec<Line>> {
    let mut all = Vec::<Line>::new();
    for (n, line) in text.lines().enumerate() {
        let at = n + 1;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').map(str::trim).collect();
        let [sound, cards, settings, lang, out] = parts[..] else { bail!("line {at}: not a sound, cards, settings, a language and a file for what comes out, with a tab between them") };
        ensure!(parts.iter().all(|p| !p.is_empty()), "line {at}: one of the five is empty");
        let lang = Lang::from_str(lang, false).map_err(|_| anyhow::anyhow!("line {at}: {lang} is not zh-TW or en-US"))?;
        let out = PathBuf::from(out);
        ensure!(!out.exists(), "line {at}: {} is there already", out.display());
        ensure!(all.iter().all(|l| l.out != out), "line {at}: {} is for another line too", out.display());
        all.push(Line { at, sound: sound.into(), cards: cards.into(), settings: settings.into(), lang, out });
    }
    ensure!(!all.is_empty(), "there is no question in it");
    Ok(all)
}

/// Writes everything but the key.
struct Hiding<W> {
    to: W,
    key: Arc<str>,
}

impl<W: Write> Write for Hiding<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.write_all(bytes)?;
        Ok(bytes.len())
    }

    fn write_all(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.to.write_all(hide(&String::from_utf8_lossy(bytes), &self.key).as_bytes())
    }

    /// All of it at once, so that the key isn't in two pieces.
    fn write_fmt(&mut self, all: std::fmt::Arguments) -> std::io::Result<()> {
        self.write_all(all.to_string().as_bytes())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.to.flush()
    }
}

fn hide(text: &str, key: &str) -> String {
    text.replace(key, "[key]")
}

/// Where what Claude said and didn't hold up goes; None: to the terminal.
static LEFT_OUT: Mutex<Option<Hiding<std::fs::File>>> = Mutex::new(None);

pub fn left_out(line: &str) {
    match &mut *LEFT_OUT.lock().unwrap() {
        Some(f) => drop(writeln!(f, "left out: {line}")),
        None => println!("left out: {line}"),
    }
}

/// The seconds to the card and to the first sentence, of each question.
#[derive(Default)]
struct Times {
    to: Option<std::fs::File>,
    seen: Vec<[Option<f64>; 2]>,
}

impl Times {
    fn new(path: Option<&Path>) -> Result<Times> {
        let open = |p: &Path| std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(p).with_context(|| p.display().to_string());
        let mut t = Times { to: path.map(open).transpose()?, seen: vec![] };
        t.say("question\tcard s\twords s\tfirst sentence s\tUS$\tresult")?;
        Ok(t)
    }

    fn say(&mut self, line: &str) -> Result<()> {
        if let Some(f) = &mut self.to {
            writeln!(f, "{line}")?;
        }
        Ok(())
    }

    fn add(&mut self, n: usize, marks: &Marks, cost: f64, result: &str) -> Result<()> {
        let [card, words, first] = marks.after();
        let s = |t: Option<f64>| t.map_or("-".into(), |t| format!("{t:.2}"));
        self.seen.push([card, first]);
        self.say(&format!("{n}\t{}\t{}\t{}\t{cost:.5}\t{result}", s(card), s(words), s(first)))
    }

    /// Of `all` questions.
    fn result(&self, all: usize) -> String {
        let (cards, soon) = (self.seen.iter().filter_map(|s| s[0]), |i: usize, most: f64| self.seen.iter().filter(|s| s[i].is_some_and(|t| t <= most)).count());
        let (cards, card, first) = (cards.count(), soon(0, 1.0), soon(1, 3.0));
        let good = first * 10 >= all * 9 && card * 10 >= cards * 9;
        format!("first sentence within 3 s: {first} of {all}; card within 1 s: {card} of {cards} that came: {}", if good { "passed" } else { "not passed" })
    }
}

pub fn run(list: &Path, most: f64, times: Option<&Path>) -> Result<()> {
    each(list, most, times, Setup::real(), &|| Ok(interview_audio::engine::apple()), &mut std::io::stdout())
}

/// With a program in the transcriber's place.
#[cfg(test)]
fn all(list: &Path, most: f64, times: Option<&Path>, setup: Setup, helper: impl Fn() -> Result<PathBuf>, to: &mut dyn Write) -> Result<()> {
    each(list, most, times, setup, &|| Ok(Arc::new(super::ear::Script(helper()?))), to)
}

type Engines<'a> = &'a dyn Fn() -> Result<Arc<dyn Engine>>;

fn each(list: &Path, most: f64, times: Option<&Path>, setup: Setup, engine: Engines, to: &mut dyn Write) -> Result<()> {
    ensure!(most.is_finite() && most > 0.0, "--max-cost must be more than 0 dollars");
    let lines = std::fs::read_to_string(list).map_err(Into::into).and_then(|t| lines(&t)).with_context(|| list.display().to_string())?;
    let measure = times.is_some();
    let mut times = Times::new(times)?;
    // The only time. Until the person let it, nothing plays.
    let key = (setup.key)().context("nothing was asked: reading the API key")?.unwrap_or_default();
    ensure!(!key.trim().is_empty(), "nothing was asked: there is no API key");
    let key: Arc<str> = key.trim().into();
    let mut to = Hiding { to, key: key.clone() };
    let purse = Arc::new(Purse::new(most));
    let mut failed = vec![];
    for (n, line) in lines.iter().enumerate() {
        let name = format!("question {} of {} (line {})", n + 1, lines.len(), line.at);
        writeln!(to, "{name}: {}", line.sound.display())?;
        let before = purse.spent();
        let mut marks = Marks::default();
        let r = one(line, &setup.url, &key, engine, &purse, &mut marks);
        let result = if purse.refused().is_some() { "stopped" } else if r.is_ok() { "done" } else { "failed" };
        times.add(n + 1, &marks, purse.spent() - before, result)?;
        // What there is, even if it stops here.
        if measure && (n + 1 == lines.len() || purse.refused().is_some()) {
            let result = times.result(lines.len());
            times.say(&result)?;
            writeln!(to, "{result}")?;
        }
        writeln!(to, "  US${:.5}, US${:.5} of US${most:.2} in all", purse.spent() - before, purse.spent())?;
        if let Some(worst) = purse.refused() {
            let left = lines.len() - n - 1;
            bail!("stopped at {name}: its next call could cost US${worst:.5}, and US${:.5} of US${most:.2} is spent. {left} after it weren't asked", purse.spent());
        }
        match r {
            Ok(()) => writeln!(to, "  done: {}", line.out.display())?,
            Err(e) => {
                writeln!(to, "  failed: {e:#}")?;
                failed.push((n + 1).to_string());
            }
        }
    }
    ensure!(failed.is_empty(), "failed: question {} of {}", failed.join(", "), lines.len());
    Ok(())
}

/// One question, with nothing of the others but the key and what is left to
/// spend.
fn one(line: &Line, url: &str, key: &Arc<str>, engine: Engines, purse: &Arc<Purse>, marks: &mut Marks) -> Result<()> {
    // Without them it would be another question, and perhaps the person's own.
    for file in [&line.sound, &line.cards, &line.settings] {
        ensure!(file.is_file(), "{} is missing", file.display());
    }
    let plan = Plan { cards: cards::load(&line.cards)?, job: cards::load_job(&line.settings.with_file_name("job.json"))?, lang: line.lang, ..Plan::default() };
    let file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&line.out).with_context(|| line.out.display().to_string())?;
    let mut out = Hiding { to: file.try_clone()?, key: key.clone() };
    *LEFT_OUT.lock().unwrap() = Some(Hiding { to: file, key: key.clone() });
    let setup = Setup { url: url.into(), book: line.settings.with_file_name("claude.json"), key: Box::new({
        let key = key.to_string();
        move || Ok(Some(key))
    }), service: None };
    let agreed = Consent { told: true, transcript: true, suggestions: true, cloud: true, screen: false, keep: false }.agreed().unwrap();
    let iv = Interview::paid(engine()?, setup, agreed, Source::File(line.sound.clone()), plan, Arc::new(|| {}), PathBuf::new(), Some(purse.clone()));
    let r = tell(iv, line.lang, None, true, &mut out, &|| purse.refused().is_some(), marks);
    *LEFT_OUT.lock().unwrap() = None;
    let r = r.and_then(|ai| match ai {
        Ai::Ready => Ok(()),
        _ if purse.refused().is_some() => bail!("stopped: all of them together may not cost more"),
        Ai::Limit => bail!("the month's limit is in the way"),
        Ai::NoCards => bail!("there is nothing on the cards"),
        Ai::Failed(why) | Ai::Stopped(why) => bail!("{why}"),
        Ai::Off | Ai::NoKey => bail!("Claude wasn't asked"),
    });
    if let Err(e) = &r {
        writeln!(out, "failed: {e:#}")?;
    }
    r
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::super::budget::Book;
    use super::super::cards::Card;
    use super::super::yours::stand::Stand;
    use super::*;

    const KEY: &str = "sk-made-up-4711";

    /// A folder with questions, and a transcriber that hears another one of
    /// `heard` each time it is started.
    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Folder {
        fn new(heard: &[&str]) -> Folder {
            use std::os::unix::fs::PermissionsExt;
            static N: AtomicU32 = AtomicU32::new(0);
            let d = std::env::temp_dir().join(format!("openwhy batch {} {}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
            std::fs::create_dir_all(&d).unwrap();
            for (n, h) in heard.iter().enumerate() {
                std::fs::write(d.join(format!("heard{}", n + 1)), format!("{{\"type\":\"ready\"}}\n{{\"type\":\"final\",\"text\":\"{h}\",\"start\":0,\"end\":1}}\n")).unwrap();
            }
            // How often it was started, and in which language. It writes words
            // once it has had the first 20 ms of sound, as a real one would.
            std::fs::write(d.join("helper"), format!("#!/bin/sh\ncd '{}'\necho $1 >> started\nheard=heard$(($(wc -l < started)))\nhead -n 1 $heard\nhead -c 3840 > /dev/null\ntail -n +2 $heard\nexec cat > /dev/null\n", d.display())).unwrap();
            std::fs::set_permissions(d.join("helper"), std::fs::Permissions::from_mode(0o700)).unwrap();
            // Four seconds of nothing.
            let (rate, bytes) = (8000u32, 64000u32);
            let mut wav = [b"RIFF".as_slice(), &(36 + bytes).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &[1, 0, 1, 0], &rate.to_le_bytes(), &(rate * 2).to_le_bytes(), &[2, 0, 16, 0], b"data", &bytes.to_le_bytes()].concat();
            wav.resize(44 + bytes as usize, 0);
            std::fs::write(d.join("sound.wav"), wav).unwrap();
            Folder(d)
        }

        /// The line of a question with its own card, job and book.
        fn question(&self, name: &str, title: &str, lang: &str, limit: f64) -> String {
            let d = self.0.join(name);
            std::fs::create_dir_all(&d).unwrap();
            cards::save(&d.join("cards.json"), &[Card { title: title.into(), points: format!("{title}準確率 92%"), ..Card::default() }]).unwrap();
            std::fs::write(d.join("settings.json"), "{}").unwrap();
            cards::save_job(&d.join("job.json"), &format!("{title}的職缺")).unwrap();
            Book::update(&d.join("claude.json"), |b| b.limit = limit).unwrap();
            let p = |f: &str| d.join(f).display().to_string();
            [self.0.join("sound.wav").display().to_string(), p("cards.json"), p("settings.json"), lang.into(), p("out.txt")].join("\t")
        }

        fn out(&self, name: &str) -> String {
            std::fs::read_to_string(self.0.join(name).join("out.txt")).unwrap_or_default()
        }

        fn spent(&self, name: &str) -> f64 {
            Book::load(&self.0.join(name).join("claude.json")).unwrap().spent()
        }

        fn started(&self) -> Vec<String> {
            std::fs::read_to_string(self.0.join("started")).unwrap_or_default().lines().map(String::from).collect()
        }

        /// Runs these lines. What it said, how it ended, and how often the key
        /// was read.
        fn run(&self, lines: &[String], most: f64, s: &Stand, key: Result<Option<String>>) -> (String, Result<()>, u32) {
            self.time(lines, most, None, s, key)
        }

        fn time(&self, lines: &[String], most: f64, times: Option<&Path>, s: &Stand, key: Result<Option<String>>) -> (String, Result<()>, u32) {
            let list = self.0.join("list.txt");
            std::fs::write(&list, lines.join("\n")).unwrap();
            let read = Arc::new(AtomicU32::new(0));
            let (r, d) = (read.clone(), self.0.clone());
            let setup = Setup { url: format!("http://{}/", s.address()), book: self.0.join("nobodys.json"), key: Box::new(move || {
                assert!(!d.join("started").exists(), "nothing plays before the key is there");
                r.fetch_add(1, Ordering::SeqCst);
                key
            }), service: None };
            let mut said = vec![];
            let end = all(&list, most, times, setup, || Ok(self.0.join("helper")), &mut said);
            assert!(!self.0.join("nobodys.json").exists());
            (String::from_utf8(said).unwrap(), end, read.load(Ordering::SeqCst))
        }
    }

    fn key() -> Result<Option<String>> {
        Ok(Some(format!(" {KEY}\n")))
    }

    /// See `notice`.
    #[test]
    fn nothing_is_asked_before_they_agree() {
        let a = crate::notice::for_tests::alone();
        let f = Folder::new(&["你怎麼處理幻覺？"]);
        let s = Stand::new(&["Q: 幻覺\n- [1] 準確率 92%"]);
        let (said, end, _) = f.run(&[f.question("a", "甲卡", "zh-TW", 200.0)], 1.0, &s, key());
        assert!(end.is_err() && said.contains(crate::notice::Stop::Unagreed.text()), "{said}");
        assert!(s.asked().is_empty() && said.contains("US$0.00000 of"), "{said}");
        a.agree();
        let f = Folder::new(&["你怎麼處理幻覺？"]);
        let (said, end, _) = f.run(&[f.question("b", "甲卡", "zh-TW", 200.0)], 1.0, &s, key());
        assert!(end.is_ok() && s.asked().len() == 1, "{said}");
    }

    #[test]
    fn the_key_is_read_once_and_no_question_knows_of_another() {
        let f = Folder::new(&["你怎麼處理幻覺？", "Why did you change the database?"]);
        // Claude wouldn't say it, but nothing depends on that.
        let s = Stand::new(&[&format!("Q: 幻覺 {KEY}\n- [1] 甲卡準確率 92%"), "Q: Database\n- [1] 丙卡準確率 92%"]);
        let missing = f.question("b", "乙卡", "zh-TW", 200.0).replace("sound.wav", "nothing.wav");
        let lines = ["# sound, cards, settings, language, out".to_string(), f.question("a", "甲卡", "zh-TW", 200.0), String::new(), missing, f.question("c", "丙卡", "en-US", 200.0)];
        let (said, end, read) = f.run(&lines, 1.0, &s, key());
        assert_eq!(read, 1);
        assert_eq!(f.started(), ["zh-TW", "en-US"], "{said}");
        let asked: Vec<String> = s.asked().iter().map(|a| a.to_string()).collect();
        assert_eq!(asked.len(), 2, "{said}");
        for (mine, others, text) in [(["甲卡", "甲卡的職缺", "幻覺"], ["乙卡", "丙卡", "database"], &asked[0]), (["丙卡", "丙卡的職缺", "database"], ["甲卡", "乙卡", "處理幻覺"], &asked[1])] {
            assert!(mine.iter().all(|m| text.contains(m)) && !others.iter().any(|o| text.contains(o)), "{text}");
        }
        let (a, c) = (f.out("a"), f.out("c"));
        assert!(a.contains("甲卡準確率 92%") && a.contains("你怎麼處理幻覺？") && !a.contains("丙卡") && !a.contains("database"), "{a}");
        assert!(c.contains("丙卡準確率 92%") && c.contains("Why did you change") && !c.contains("甲卡") && !c.contains("幻覺"), "{c}");
        // Each its own costs, and its own book.
        for (name, out) in [("a", &a), ("c", &c)] {
            assert!((f.spent(name) - 0.003).abs() < 1e-9 && out.contains("$0.00300, $0.00 this month"), "{out}");
        }
        assert_eq!((f.spent("b"), f.out("b").as_str()), (0.0, ""));
        let end = end.unwrap_err().to_string();
        assert!(end.contains("question 2 of 3") && said.contains("nothing.wav is missing") && said.contains("US$0.00600 of US$1.00"), "{end}\n{said}");
        assert!(a.contains("[key]"));
        for text in [&a, &c, &said, &end] {
            assert!(!text.contains(KEY), "{text}");
        }
    }

    #[test]
    fn without_a_key_nothing_is_asked() {
        let f = Folder::new(&["你怎麼處理幻覺？"]);
        let s = Stand::new(&["NOQ"]);
        let line = [f.question("a", "甲卡", "zh-TW", 200.0)];
        for key in [Ok(None), Ok(Some("  ".into())), Err(anyhow::anyhow!("the keychain refused (-128)"))] {
            let (said, end, read) = f.run(&line, 1.0, &s, key);
            assert!(said.is_empty() && format!("{:#}", end.unwrap_err()).contains("nothing was asked") && read == 1);
        }
        assert!(f.started().is_empty() && s.met() == 0 && !f.0.join("a/out.txt").exists());
    }

    #[test]
    fn it_stops_before_a_call_that_could_be_too_much() {
        let heard = "你怎麼處理幻覺？";
        let s = Stand::new(&["Q: 幻覺\n- [1] 甲卡準確率 92%"]);
        let three = |f: &Folder| ["a", "b", "c"].map(|n| f.question(n, "甲卡", "zh-TW", 200.0));
        // Not even one: how much one could cost.
        let f = Folder::new(&[heard; 3]);
        let (_, end, _) = f.run(&three(&f), 0.001, &s, key());
        let end = end.unwrap_err().to_string();
        assert!(end.contains("stopped at question 1 of 3") && end.contains("2 after it") && s.met() == 0, "{end}");
        let worst: f64 = end.split("could cost US$").nth(1).unwrap().split(',').next().unwrap().parse().unwrap();
        assert!(worst > 0.003);
        // One, and what it did cost leaves no room for the second.
        let f = Folder::new(&[heard; 3]);
        let (said, end, _) = f.run(&three(&f), worst + 0.001, &s, key());
        let end = end.unwrap_err().to_string();
        assert!(end.contains("stopped at question 2 of 3 (line 2)") && end.contains("US$0.00300 of"), "{end}\n{said}");
        assert_eq!((s.asked().len(), f.started().len()), (1, 2));
        assert!((f.spent("a") - 0.003).abs() < 1e-9 && f.spent("b") == 0.0, "what wasn't asked costs nothing");
        assert!(f.out("b").contains("stopped") && !f.0.join("c/out.txt").exists());
        // The month's limit of one is only its own.
        let f = Folder::new(&[heard; 2]);
        let (said, end, _) = f.run(&[f.question("a", "甲卡", "zh-TW", 0.001), f.question("b", "甲卡", "zh-TW", 200.0)], 1.0, &s, key());
        assert!(end.unwrap_err().to_string().contains("failed: question 1 of 2") && said.contains("the month's limit") && s.asked().len() == 2, "{said}");
    }

    #[test]
    fn times_are_kept_without_what_was_said() {
        use std::os::unix::fs::PermissionsExt;
        let f = Folder::new(&["你怎麼處理幻覺？", "我們公司做電商", "你怎麼處理幻覺？"]);
        // They talk for a moment, and then listen.
        let mut wav = std::fs::read(f.0.join("sound.wav")).unwrap();
        for s in wav[44..44 + 3200].chunks_exact_mut(4) {
            s.copy_from_slice(&[0, 40, 0, 216]);
        }
        std::fs::write(f.0.join("sound.wav"), wav).unwrap();
        let s = Stand::new(&["Q: 幻覺\n- [1] 甲卡準確率 92%"]);
        let lines = [f.question("a", "甲卡", "zh-TW", 200.0), f.question("b", "甲卡", "zh-TW", 200.0), f.question("c", "甲卡", "zh-TW", 200.0).replace("sound.wav", "nothing.wav")];
        let at = f.0.join("times.tsv");
        let (said, end, _) = f.time(&lines, 1.0, Some(&at), &s, key());
        assert!(end.is_err());
        let all = std::fs::read_to_string(&at).unwrap();
        let rows: Vec<Vec<&str>> = all.lines().map(|l| l.split('\t').collect()).collect();
        assert_eq!(rows.len(), 5, "{all}");
        assert!(rows[..4].iter().all(|r| r.len() == 6), "{all}");
        let first: f64 = rows[1][3].parse().unwrap();
        assert!(first > 0.0 && first < 10.0, "{all}");
        assert_eq!((rows[1][0], rows[1][4], rows[1][5]), ("1", "0.00300", "done"));
        assert_eq!((rows[2][3], rows[2][4], rows[2][5]), ("-", "0.00000", "done"), "it was no question");
        assert_eq!((rows[3][1], rows[3][3], rows[3][5]), ("-", "-", "failed"));
        assert!(rows[4][0].contains(" of 3;") && rows[4][0].ends_with(": not passed") && said.contains(rows[4][0]), "{all}\n{said}");
        for word in ["幻覺", "電商", "甲卡", KEY] {
            assert!(!all.contains(word), "{all}");
        }
        assert_eq!(std::fs::metadata(&at).unwrap().permissions().mode() & 0o777, 0o600);
        // Never over one that is there.
        let f = Folder::new(&[]);
        let (_, end, read) = f.time(&[f.question("a", "甲卡", "zh-TW", 200.0)], 1.0, Some(&at), &s, key());
        assert!(end.is_err() && read == 0 && std::fs::read_to_string(&at).unwrap() == all);
    }

    #[test]
    fn nine_of_ten_have_to_be_in_time() {
        let mut t = Times { to: None, seen: vec![[Some(1.0), Some(3.0)]; 18] };
        t.seen.push([None, Some(3.01)]);
        t.seen.push([None, None]);
        assert!(t.result(20).contains("within 3 s: 18 of 20") && t.result(20).contains("18 of 18 that came") && t.result(20).ends_with(": passed"));
        // One that wasn't asked counts.
        t.seen.truncate(17);
        assert!(t.result(20).ends_with("not passed"));
        t.seen = vec![[Some(1.01), Some(1.0)]; 20];
        assert!(t.result(20).contains("0 of 20 that came: not passed"));
    }

    #[test]
    fn times_go_from_the_last_sound() {
        let t = std::time::Instant::now();
        let s = |n: f64| t + std::time::Duration::from_secs_f64(n);
        let near = |m: &Marks, want: [f64; 3]| assert!(m.after().iter().zip(want).all(|(a, w)| (a.unwrap() - w).abs() < 1e-6), "{:?}, not {want:?}", m.after());
        // An answer to the first half came before the end.
        near(&Marks { card: Some(s(4.0)), words: Some(s(5.5)), first: vec![s(3.0), s(7.0), s(9.0)], loud: Some(s(5.0)) }, [-1.0, 0.5, 2.0]);
        near(&Marks { card: Some(s(6.0)), words: Some(s(5.0)), first: vec![s(3.0)], loud: Some(s(5.0)) }, [1.0, 0.0, -2.0]);
        assert_eq!(Marks::default().after(), [None; 3]);
    }

    #[test]
    fn a_list_with_a_mistake_starts_nothing() {
        let f = Folder::new(&[]);
        let s = Stand::new(&["NOQ"]);
        let good = f.question("a", "甲卡", "zh-TW", 200.0);
        for (lines, why) in [
            (vec![], "no question"),
            (vec![good.clone(), "a\tb\tc\tzh-TW".into()], "line 2"),
            (vec![good.replace("zh-TW", "zh")], "zh is not"),
            (vec![good.replace("zh-TW", "")], "is empty"),
            (vec![good.clone(), good.clone()], "for another line too"),
            (vec![good.replace("out.txt", "cards.json")], "is there already"),
        ] {
            let (said, end, read) = f.run(&lines, 1.0, &s, key());
            let end = format!("{:#}", end.unwrap_err());
            assert!(end.contains(why) && said.is_empty() && read == 0, "{why}: {end}");
        }
        for most in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(f.run(std::slice::from_ref(&good), most, &s, key()).1.is_err());
        }
    }
}
