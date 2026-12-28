//! The voice of a practice interview: which of this Mac's voices sounds most
//! like a person, how it speaks, and the sound files it makes. The speaking is
//! done by helper/voice.swift; one that fails or hangs gives way to the next.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Helper, Lang, Wake};

/// One of the Mac's voices.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub lang: String,
    /// As macOS counts: 1 plain, 2 enhanced, 3 premium.
    pub quality: u8,
    novelty: bool,
}

impl Voice {
    pub fn quality(&self) -> u8 {
        // One premium voice says it is only enhanced.
        if self.id.ends_with("_premium") { 3 } else { self.quality.clamp(1, 3) }
    }

    /// Its name without the quality, which macOS adds to some.
    pub fn name(&self) -> &str {
        self.name.split(['(', '（']).next().unwrap_or_default().trim()
    }

    /// Speaks `lang` like a person would, more or less: not the jokes, nor the
    /// robots that are there for old times' sake.
    fn fits(&self, lang: Lang) -> bool {
        let speaks = match lang {
            // Cantonese has its own way to read these characters.
            Lang::Chinese => ["zh-TW", "zh-CN"].contains(&self.lang.as_str()),
            Lang::English => self.lang.starts_with("en-"),
        };
        speaks && !self.novelty && !["eloquence", "speech.synthesis.voice"].iter().any(|w| self.id.contains(w))
    }
}

/// The voices for `lang`, the most natural one first.
pub fn choices(voices: &[Voice], lang: Lang) -> Vec<Voice> {
    let mut seen = HashSet::new();
    let mut out: Vec<Voice> = voices.iter().filter(|v| v.fits(lang) && seen.insert(v.id.clone())).cloned().collect();
    let plain = PLAIN[lang as usize];
    out.sort_by_key(|v| {
        let home = v.lang == lang.locale();
        std::cmp::Reverse((v.quality(), home, v.id.contains("neural"), v.name().starts_with(plain), !v.id.contains("super-compact")))
    });
    out
}

/// What every Mac for that language has.
const PLAIN: [&str; 2] = ["Meijia", "Samantha"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Pace {
    Slower,
    #[default]
    Normal,
    Faster,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Tone {
    #[default]
    Normal,
    /// Calm and slow.
    Calm,
    Low,
}

/// How the person wants the questions said.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Say {
    /// The IDs of the voices they picked; the best one if there is none.
    pub chinese: Option<String>,
    pub english: Option<String>,
    pub pace: Pace,
    pub tone: Tone,
}

impl Say {
    pub fn picked(&mut self, lang: Lang) -> &mut Option<String> {
        match lang {
            Lang::Chinese => &mut self.chinese,
            Lang::English => &mut self.english,
        }
    }

    /// The voice they picked, if it is still there.
    pub fn chosen<'a>(&self, choices: &'a [Voice], lang: Lang) -> Option<&'a Voice> {
        let id = self.clone().picked(lang).take()?;
        choices.iter().find(|v| v.id == id)
    }

    /// Voices to try, one after the other; None is what the Mac takes itself.
    fn order(&self, voices: &[Voice], lang: Lang) -> Vec<Option<String>> {
        let all = choices(voices, lang);
        let plain = all.iter().find(|v| v.quality() == 1);
        let mut out: Vec<Option<String>> = vec![];
        for v in self.chosen(&all, lang).into_iter().chain(all.iter().take(2)).chain(plain) {
            if !out.contains(&Some(v.id.clone())) {
                out.push(Some(v.id.clone()));
            }
        }
        out.push(None);
        out
    }

    /// As AVSpeechUtterance counts them; 0.5 and 1 is how it speaks by itself.
    fn rate_and_pitch(&self) -> (f32, f32) {
        let (rate, pitch) = match self.tone {
            Tone::Normal => (0.5, 1.0),
            Tone::Calm => (0.45, 1.0),
            Tone::Low => (0.47, 0.85),
        };
        let pace = match self.pace {
            Pace::Slower => 0.9,
            Pace::Normal => 1.0,
            Pace::Faster => 1.1,
        };
        (rate * pace, pitch)
    }
}

/// Seconds between two sentences, on top of the voice's own.
const BREATH: f64 = 0.25;

/// The sentences to say. Only the voice gets them: the question itself stays
/// as it was written.
fn sentences(text: &str) -> Vec<String> {
    // Voices may follow commands in [[ ]].
    let c: Vec<char> = text.replace(['[', ']'], " ").chars().collect();
    let mut out = vec![String::new()];
    for (i, x) in c.iter().enumerate() {
        out.last_mut().unwrap().push(*x);
        let next = c.get(i + 1);
        let ends = match x {
            '。' | '！' | '？' | '；' | '\n' => true,
            // Not in "3.5" or "e.g. this".
            '.' | '!' | '?' => next.is_some_and(|n| n.is_whitespace()) && c[i + 1..].iter().find(|n| !n.is_whitespace()).is_some_and(|n| n.is_uppercase() || !n.is_ascii()),
            _ => false,
        };
        if ends && next.is_none_or(|n| !"。！？；」』”)）".contains(*n)) {
            out.push(String::new());
        }
    }
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| s.chars().any(char::is_alphanumeric)).collect()
}

/// A sound file of our own that is gone afterwards.
pub struct Sound(PathBuf);

/// Files that were left behind when the app was ended: ours by their name,
/// and too old to belong to one that still runs.
pub fn tidy(dir: &Path) {
    const OLD: Duration = Duration::from_secs(24 * 3600);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        let numbers = name.to_str().and_then(|n| n.strip_prefix("openwhy-question-")?.strip_suffix(".caf")?.split_once('-'));
        let ours = numbers.is_some_and(|(a, b)| [a, b].iter().all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())));
        let old = || e.metadata().ok().filter(|m| m.is_file())?.modified().ok().and_then(|t| SystemTime::now().duration_since(t).ok());
        if ours && old().is_some_and(|t| t > OLD) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

impl Sound {
    fn new() -> Sound {
        static N: AtomicU32 = AtomicU32::new(0);
        Sound(std::env::temp_dir().join(format!("openwhy-question-{}-{}.caf", std::process::id(), N.fetch_add(1, Ordering::SeqCst))))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Out of the loudspeakers, until it is dropped.
    pub fn play(&self) -> Result<Playing> {
        Ok(Playing(Command::new("/usr/bin/afplay").arg(&self.0).spawn().context("afplay")?))
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Silent as soon as it is no longer wanted.
pub struct Playing(Child);

impl Drop for Playing {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Nothing from the helper for this long: it hangs.
const PATIENCE: Duration = Duration::from_secs(4);
/// The first time it has to load the voice, which takes long on a busy Mac.
const FIRST: Duration = Duration::from_secs(15);

/// The helper at work. It stays for the next question: loading the voice is
/// what takes long.
struct Mouth {
    // Ended before its input closes.
    _helper: Helper,
    input: ChildStdin,
    lines: Receiver<Value>,
    voices: Vec<Voice>,
    asked: usize,
    /// Voices it has spoken with.
    loaded: HashSet<Option<String>>,
}

impl Mouth {
    fn start(program: &Path, patience: Duration, stop: &AtomicBool) -> Result<Mouth> {
        let mut child = Command::new(program).arg("--voice").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().context("starting the voice")?;
        let (input, output) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let _helper = Helper(child);
        super::no_sigpipe(&input).context("starting the voice")?;
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for v in BufReader::new(output).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()) {
                if tx.send(v).is_err() {
                    break;
                }
            }
        });
        let mut m = Mouth { _helper, input, lines, voices: vec![], asked: 0, loaded: HashSet::new() };
        let first = m.line(patience, stop)?;
        m.voices = serde_json::from_value(first["voices"].clone()).context("the voices")?;
        Ok(m)
    }

    fn line(&self, patience: Duration, stop: &AtomicBool) -> Result<Value> {
        let until = Instant::now() + patience;
        loop {
            ensure!(!stop.load(Ordering::SeqCst), "stopped");
            match self.lines.recv_timeout(Duration::from_millis(20)) {
                Ok(v) => return Ok(v),
                Err(RecvTimeoutError::Timeout) if Instant::now() < until => {}
                Err(RecvTimeoutError::Timeout) => bail!("the voice hangs"),
                Err(RecvTimeoutError::Disconnected) => bail!("the voice ended"),
            }
        }
    }

    /// Whether this voice did it. An error means the helper is of no more use.
    fn say(&mut self, parts: &[String], voice: Option<&str>, how: &Say, lang: Lang, to: &Path, patience: Duration, stop: &AtomicBool) -> Result<bool> {
        self.asked += 1;
        let (rate, pitch) = how.rate_and_pitch();
        let ask = json!({"n": self.asked, "to": to, "lang": lang.locale(), "voice": voice, "rate": rate, "pitch": pitch, "pause": BREATH, "parts": parts});
        writeln!(self.input, "{ask}")?;
        loop {
            let l = self.line(patience, stop)?;
            if l["n"] == self.asked && l["type"] != "going" {
                return Ok(l["type"] == "said");
            }
        }
    }
}

/// Another voice had to step in. None: one that isn't known by name.
#[derive(Clone, Debug, PartialEq)]
pub struct Changed {
    pub from: Option<Voice>,
    pub to: Option<Voice>,
}

/// Turns questions into sound, with the best voice that works.
pub struct Teller {
    program: Result<PathBuf>,
    say: Say,
    lang: Lang,
    /// The first time with a voice, and later.
    patience: (Duration, Duration),
    mouth: Option<Mouth>,
    /// Voices that failed: not again.
    broken: HashSet<Option<String>>,
    changed: Option<Changed>,
}

impl Teller {
    pub fn new(say: Say, lang: Lang) -> Teller {
        Teller::with(super::transcriber(), say, lang, (FIRST, PATIENCE))
    }

    pub(super) fn with(program: Result<PathBuf>, say: Say, lang: Lang, patience: (Duration, Duration)) -> Teller {
        Teller { program, say, lang, patience, mouth: None, broken: HashSet::new(), changed: None }
    }

    /// Whether the last sound is in another voice than it should be.
    pub fn changed(&self) -> Option<&Changed> {
        self.changed.as_ref()
    }

    fn mouth(&mut self, stop: &AtomicBool) -> Result<&mut Mouth> {
        if self.mouth.is_none() {
            let program = self.program.as_ref().map_err(|e| anyhow::anyhow!("{e:#}"))?;
            self.mouth = Some(Mouth::start(program, self.patience.0, stop)?);
        }
        Ok(self.mouth.as_mut().unwrap())
    }

    pub fn tell(&mut self, text: &str, stop: &AtomicBool) -> Result<Sound> {
        let (sound, parts) = (Sound::new(), sentences(text));
        ensure!(!parts.is_empty(), "macOS can't say the question");
        let (how, lang, patience) = (self.say.clone(), self.lang, self.patience);
        // Its list is there once it runs, also after it had to be ended.
        let (order, voices) = self.mouth(stop).map(|m| (how.order(&m.voices, lang), m.voices.clone())).unwrap_or_default();
        let named = |id: &Option<String>| voices.iter().find(|v| Some(&v.id) == id.as_ref()).cloned();
        let first = order.first().cloned();
        for voice in order {
            if self.broken.contains(&voice) {
                continue;
            }
            let Ok(m) = self.mouth(stop) else { break };
            let wait = if m.loaded.contains(&voice) { patience.1 } else { patience.0 };
            match m.say(&parts, voice.as_deref(), &how, lang, &sound.0, wait, stop) {
                Ok(true) => {
                    m.loaded.insert(voice.clone());
                    self.changed = (first != Some(voice.clone())).then(|| Changed { from: first.as_ref().and_then(named), to: named(&voice) });
                    return Ok(sound);
                }
                Ok(false) => {}
                Err(_) => self.mouth = None,
            }
            ensure!(!stop.load(Ordering::SeqCst), "stopped");
            self.broken.insert(voice);
        }
        ensure!(!stop.load(Ordering::SeqCst), "stopped");
        plainly(&parts.join("\n"), lang, &sound.0)?;
        self.changed = Some(Changed { from: first.as_ref().and_then(named), to: None });
        Ok(sound)
    }
}

/// Without the helper: macOS's own command, in its plain voice.
fn plainly(text: &str, lang: Lang, to: &Path) -> Result<()> {
    // Without that voice, the Mac's own.
    for voice in [Some(PLAIN[lang as usize]), None] {
        let mut say = Command::new("/usr/bin/say");
        if let Some(v) = voice {
            say.args(["-v", v]);
        }
        // From a pipe: a question can't be taken for an option.
        let mut child = say.arg("-o").arg(to).stdin(Stdio::piped()).stderr(Stdio::null()).spawn().context("say")?;
        child.stdin.take().unwrap().write_all(text.as_bytes())?;
        if child.wait()?.success() {
            return Ok(());
        }
    }
    bail!("macOS can't say the question")
}

/// This Mac's voices; it takes a moment.
pub fn voices() -> Result<Vec<Voice>> {
    // A list for the window's self-test, which has no say in what is there.
    if let Some(p) = std::env::var_os("REC_INTERVIEW_VOICES") {
        return Ok(serde_json::from_slice(&std::fs::read(p)?)?);
    }
    Ok(Mouth::start(&super::transcriber()?, FIRST, &AtomicBool::new(false))?.voices)
}

/// One sentence, to hear how it sounds. Dropping it ends it.
pub struct Trial {
    stop: Arc<AtomicBool>,
    /// Some once it is over, with what went wrong.
    end: Arc<Mutex<Option<Option<String>>>>,
    playing: Arc<Mutex<Option<Playing>>>,
    changed: Arc<Mutex<Option<Changed>>>,
}

impl Trial {
    pub fn start(say: Say, lang: Lang, wake: Wake) -> Trial {
        Trial::with(Teller::new(say, lang), wake, Sound::play)
    }

    fn with(mut teller: Teller, wake: Wake, play: impl FnOnce(&Sound) -> Result<Playing> + Send + 'static) -> Trial {
        let t = Trial { stop: Arc::default(), end: Arc::default(), playing: Arc::default(), changed: Arc::default() };
        let (stop, end, playing, changed) = (t.stop.clone(), t.end.clone(), t.playing.clone(), t.changed.clone());
        std::thread::spawn(move || {
            let r = (|| -> Result<()> {
                let text = match teller.lang {
                    Lang::Chinese => "你好，謝謝你今天過來。先用一分鐘介紹一下你自己，好嗎？",
                    Lang::English => "Hello, thanks for coming in today. Could you tell me a little about yourself?",
                };
                let sound = teller.tell(text, &stop)?;
                *changed.lock().unwrap() = teller.changed().cloned();
                {
                    // Either it isn't dropped yet and will end this, or it
                    // doesn't begin.
                    let mut playing = playing.lock().unwrap();
                    ensure!(!stop.load(Ordering::SeqCst), "stopped");
                    *playing = Some(play(&sound)?);
                }
                loop {
                    // Not locked while it waits.
                    let on = match playing.lock().unwrap().as_mut() {
                        Some(p) => p.0.try_wait()?.is_none(),
                        None => false,
                    };
                    if !on {
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            })();
            *end.lock().unwrap() = Some(r.err().map(|e| format!("{e:#}")));
            wake();
        });
        t
    }

    pub fn end(&self) -> Option<Option<String>> {
        self.end.lock().unwrap().clone()
    }

    pub fn changed(&self) -> Option<Changed> {
        self.changed.lock().unwrap().clone()
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // At once: when the app quits, nobody else would end it.
        self.playing.lock().unwrap().take();
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn voice(id: &str, lang: &str, quality: u8) -> Voice {
        Voice { id: id.into(), name: id.rsplit('.').next().unwrap().into(), lang: lang.into(), quality, novelty: false }
    }

    const SHUFEN: &str = "com.apple.ttsbundle.gryphon-neural_Shufen_zh-TW_premium";
    const MEIJIA: &str = "com.apple.voice.compact.zh-TW.Meijia";

    /// What a Mac has that never downloaded a voice.
    fn plain() -> Vec<Voice> {
        let mut v = vec![
            voice("com.apple.eloquence.zh-TW.Eddy", "zh-TW", 1),
            voice("com.apple.eloquence.en-US.Reed", "en-US", 1),
            voice("com.apple.voice.super-compact.zh-CN.Tingting", "zh-CN", 1),
            voice("com.apple.voice.compact.zh-HK.Sinji", "zh-HK", 3),
            voice(MEIJIA, "zh-TW", 1),
            voice("com.apple.voice.super-compact.en-GB.Daniel", "en-GB", 1),
            voice("com.apple.voice.compact.en-US.Samantha", "en-US", 1),
            voice("com.apple.speech.synthesis.voice.Fred", "en-US", 1),
            voice("com.apple.voice.compact.en-US.Joker", "en-US", 3),
        ];
        v.last_mut().unwrap().novelty = true;
        v
    }

    fn ids(v: &[Voice]) -> Vec<&str> {
        v.iter().map(|v| v.id.as_str()).collect()
    }

    #[test]
    fn the_most_natural_voice_comes_first_and_robots_never() {
        let mut v = plain();
        assert_eq!(ids(&choices(&v, Lang::Chinese)), [MEIJIA, "com.apple.voice.super-compact.zh-CN.Tingting"]);
        assert_eq!(ids(&choices(&v, Lang::English)), ["com.apple.voice.compact.en-US.Samantha", "com.apple.voice.super-compact.en-GB.Daniel"]);
        let best = |v: &[Voice], l| choices(v, l)[0].id.clone();
        // Downloaded later, one better than the other.
        for (id, lang, quality) in [
            ("com.apple.voice.enhanced.zh-CN.Tingting", "zh-CN", 2),
            ("com.apple.voice.enhanced.zh-TW.Meijia", "zh-TW", 2),
            ("com.apple.voice.premium.zh-CN.Yue", "zh-CN", 3),
            ("com.apple.voice.premium.zh-TW.Meijia", "zh-TW", 3),
            // macOS calls it only enhanced.
            (SHUFEN, "zh-TW", 2),
        ] {
            v.insert(0, voice(id, lang, quality));
            assert_eq!(best(&v, Lang::Chinese), id);
        }
        v.reverse();
        assert_eq!(best(&v, Lang::Chinese), SHUFEN, "however they are listed");
        for (id, lang, quality) in [("com.apple.voice.enhanced.en-US.Evan", "en-US", 2), ("com.apple.voice.premium.en-US.Ava", "en-US", 3)] {
            v.push(voice(id, lang, quality));
            assert_eq!(best(&v, Lang::English), id);
        }
        assert!(choices(&[], Lang::Chinese).is_empty());
    }

    #[test]
    fn a_picked_voice_counts_while_it_is_there() {
        let mut v = plain();
        v.push(voice("com.apple.voice.premium.zh-TW.Meijia", "zh-TW", 3));
        let mut say = Say::default();
        *say.picked(Lang::Chinese) = Some(MEIJIA.into());
        let premium = "com.apple.voice.premium.zh-TW.Meijia";
        assert_eq!(say.order(&v, Lang::Chinese)[..2], [Some(MEIJIA.into()), Some(premium.into())]);
        *say.picked(Lang::Chinese) = Some("com.apple.voice.premium.zh-TW.Gone".into());
        assert_eq!(say.chosen(&choices(&v, Lang::Chinese), Lang::Chinese), None);
        assert_eq!(say.order(&v, Lang::Chinese), [Some(premium.into()), Some(MEIJIA.into()), None], "the best, then plainer ones, then the Mac's own");
        assert_eq!(say.order(&v, Lang::English)[0].as_deref(), Some("com.apple.voice.compact.en-US.Samantha"), "each language has its own");
        // One of the robots can't be picked, not even by hand in the file.
        *say.picked(Lang::Chinese) = Some("com.apple.eloquence.zh-TW.Eddy".into());
        assert_eq!(say.order(&v, Lang::Chinese)[0].as_deref(), Some(premium));
        assert_eq!(say.order(&[], Lang::Chinese), [None]);
    }

    #[test]
    fn pace_and_tone_change_how_it_speaks() {
        let of = |pace, tone| Say { pace, tone, ..Say::default() }.rate_and_pitch();
        assert_eq!(of(Pace::Normal, Tone::Normal), (0.5, 1.0));
        assert!(of(Pace::Slower, Tone::Normal).0 < 0.5 && of(Pace::Faster, Tone::Normal).0 > 0.5);
        assert!(of(Pace::Normal, Tone::Calm).0 < 0.5 && of(Pace::Normal, Tone::Low).1 < 1.0);
    }

    #[test]
    fn a_question_is_said_sentence_by_sentence() {
        assert_eq!(sentences("謝謝你的介紹。那時候最難的是什麼？你怎麼做的？"), ["謝謝你的介紹。", "那時候最難的是什麼？", "你怎麼做的？"]);
        assert_eq!(sentences("他說「先這樣。」然後呢？！"), ["他說「先這樣。」然後呢？！"]);
        assert_eq!(sentences("From 3.5 to 4.0, e.g. sales. What did you do? Why?"), ["From 3.5 to 4.0, e.g. sales.", "What did you do?", "Why?"]);
        assert_eq!(sentences("你好[[slnc 9000]]\n\n。"), ["你好  slnc 9000"]);
        assert!(sentences("。？").is_empty());
    }

    /// A shell script for a helper: its list, then `on` for each line it gets,
    /// with the line in $l, the number in $n and the file in $to.
    pub fn script(name: &str, voices: &[Voice], on: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let list: Vec<Value> = voices.iter().map(|v| json!({"id": v.id, "name": v.name, "lang": v.lang, "quality": v.quality})).collect();
        let p = std::env::temp_dir().join(format!("openwhy-voice-{}-{name}", std::process::id()));
        let get = r#"n=${l#*\"n\":}; n=${n%%[,\}]*}; to=${l#*\"to\":\"}; to=${to%%\"*}"#;
        std::fs::write(&p, format!("#!/bin/sh\necho '{}'\nwhile IFS= read -r l; do {get}\n{on}\ndone\n", json!({"type": "voices", "voices": list}))).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        p
    }

    const SAID: &str = r#"echo "$l" > "$to"; echo "{\"type\":\"said\",\"n\":$n}""#;

    #[test]
    fn a_voice_that_fails_or_hangs_gives_way_to_the_next() {
        let v = [voice("best", "zh-TW", 3), voice("good", "zh-TW", 2), voice("plain", "zh-TW", 1)];
        let on = format!(r#"case "$l" in *'"best"'*) sleep 30;; *'"good"'*) echo "{{\"type\":\"error\",\"n\":$n}}";; *) {SAID};; esac"#);
        let p = script("gives-way", &v, &on);
        let mut t = Teller::with(Ok(p.clone()), Say::default(), Lang::Chinese, (Duration::from_millis(800), Duration::from_millis(800)));
        let go = AtomicBool::new(false);
        let at = Instant::now();
        let s = t.tell("第一題。說說看？", &go).unwrap();
        assert!(at.elapsed() < Duration::from_secs(6), "{:?}", at.elapsed());
        let asked: Value = serde_json::from_slice(&std::fs::read(s.path()).unwrap()).unwrap();
        assert_eq!((asked["voice"].as_str(), &asked["parts"]), (Some("plain"), &json!(["第一題。", "說說看？"])));
        let names = t.changed().map(|c| (c.from.as_ref().unwrap().id.clone(), c.to.as_ref().unwrap().id.clone()));
        assert_eq!(names, Some(("best".into(), "plain".into())), "and it is said");
        let at = Instant::now();
        t.tell("第二題", &go).unwrap();
        assert!(at.elapsed() < Duration::from_millis(300), "it doesn't wait for the broken one again: {:?}", at.elapsed());
        let gone = s.path().to_path_buf();
        drop(s);
        assert!(!gone.exists());
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn a_slow_start_is_no_reason_for_a_worse_voice() {
        let v = [voice("best", "zh-TW", 3), voice("plain", "zh-TW", 1)];
        // The first time it takes a second.
        let p = script("slow", &v, &format!(r#"[ "$n" = 1 ] && sleep 1; {SAID}"#));
        let mut t = Teller::with(Ok(p.clone()), Say::default(), Lang::Chinese, (Duration::from_secs(20), Duration::from_millis(300)));
        let s = t.tell("第一題", &AtomicBool::new(false)).unwrap();
        let asked: Value = serde_json::from_slice(&std::fs::read(s.path()).unwrap()).unwrap();
        assert_eq!((asked["voice"].as_str(), t.changed()), (Some("best"), None));
        assert!(FIRST > PATIENCE * 2);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn only_our_own_old_files_are_tidied_up() {
        let dir = std::env::temp_dir().join(format!("openwhy-tidy-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("openwhy-question-9-9.caf")).unwrap();
        let old = SystemTime::now() - Duration::from_secs(48 * 3600);
        let kept = ["openwhy-question-1-new.caf", "openwhy-question-1.caf", "openwhy-question--1.caf", "openwhy-question-1-2.wav", "my-openwhy-question-1-2.caf", "openwhy-page-1-2"];
        for n in ["openwhy-question-1-2.caf", "openwhy-question-77-0.caf"].iter().chain(&kept) {
            std::fs::File::create(dir.join(n)).unwrap().set_modified(old).unwrap();
        }
        std::fs::write(dir.join("openwhy-question-5-5.caf"), "still in use").unwrap();
        tidy(&dir);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        let mut want: Vec<&str> = kept.iter().copied().chain(["openwhy-question-5-5.caf", "openwhy-question-9-9.caf"]).collect();
        want.sort();
        assert_eq!(left, want);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stopping_doesnt_wait_for_a_voice() {
        let p = script("hangs", &[voice("best", "zh-TW", 3)], "sleep 30");
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            s.store(true, Ordering::SeqCst);
        });
        let at = Instant::now();
        let r = Teller::with(Ok(p.clone()), Say::default(), Lang::Chinese, (Duration::from_secs(20), PATIENCE)).tell("你好", &stop);
        assert!(r.is_err() && at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn without_the_helper_the_macs_command_says_it() {
        let mut t = Teller::with(Err(anyhow::anyhow!("missing")), Say::default(), Lang::Chinese, (PATIENCE, PATIENCE));
        let s = t.tell("你好", &AtomicBool::new(false)).unwrap();
        assert!(super::super::read_file(s.path()).unwrap().len() > 4800);
    }

    #[test]
    fn a_question_cant_command_the_voice() {
        let s = Teller::new(Say::default(), Lang::Chinese).tell("你好[[slnc 9000]]", &AtomicBool::new(false)).unwrap();
        let secs = super::super::read_file(s.path()).unwrap().len() as f64 / super::super::listen::RATE;
        assert!((0.5..6.0).contains(&secs), "{secs}");
    }

    #[test]
    fn the_real_helper_says_it_with_a_breath_between_sentences() {
        let go = AtomicBool::new(false);
        let mut t = Teller::new(Say::default(), Lang::Chinese);
        let mut secs = |text: &str| super::super::read_file(t.tell(text, &go).unwrap().path()).unwrap().len() as f64 / super::super::listen::RATE;
        let (one, two) = (secs("你好。"), secs("你好。你好。"));
        assert!((two - 2.0 * one - BREATH).abs() < 0.15, "{one} {two}");
        assert!(t.broken.is_empty() && t.mouth.is_some(), "by the helper");
        assert!(voices().unwrap().iter().any(|v| v.quality > 0 && !v.lang.is_empty()));
    }

    #[test]
    fn a_trial_ends_by_itself_or_at_once() {
        let v = [voice("best", "zh-TW", 3)];
        let p = script("trial", &v, SAID);
        let quiet = |secs: &'static str| move |_: &Sound| Ok(Playing(Command::new("/bin/sleep").arg(secs).spawn()?));
        let start = |secs| Trial::with(Teller::with(Ok(p.clone()), Say::default(), Lang::Chinese, (PATIENCE, PATIENCE)), Arc::new(|| {}), quiet(secs));
        let over = |end: &Mutex<Option<Option<String>>>| {
            let at = Instant::now();
            while end.lock().unwrap().is_none() {
                assert!(at.elapsed() < Duration::from_secs(4));
                std::thread::sleep(Duration::from_millis(10));
            }
            at.elapsed()
        };
        let t = start("0.3");
        over(&t.end);
        assert_eq!(t.end(), Some(None));
        let t = start("60");
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(t.end(), None);
        let end = t.end.clone();
        let pid = t.playing.lock().unwrap().as_ref().unwrap().0.id();
        drop(t);
        // At once, not when the thread comes round to it: the app may be gone.
        // SAFETY: signal 0 only asks whether it is there.
        assert_eq!(unsafe { libc::kill(pid as i32, 0) }, -1, "silent");
        assert!(over(&end) < Duration::from_millis(500));
        std::fs::remove_file(p).unwrap();
    }
}
