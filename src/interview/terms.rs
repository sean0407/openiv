//! Apple's model mishears technical English inside Chinese ("evalumation pie
//! ply"). What comes close to a word on the person's own cards, or a name in
//! the job, is taken for it.

use std::collections::HashSet;
use std::sync::OnceLock;

use super::cards::{Card, distance};

#[derive(Debug)]
struct Term {
    /// As the person writes it.
    shown: String,
    /// Its letters, small, without spaces.
    letters: String,
    words: usize,
}

#[derive(Debug, Default)]
pub struct Terms(Vec<Term>);

/// macOS's list of English words.
fn dictionary() -> &'static HashSet<String> {
    static D: OnceLock<HashSet<String>> = OnceLock::new();
    D.get_or_init(|| std::fs::read_to_string("/usr/share/dict/words").unwrap_or_default().lines().map(str::to_lowercase).collect())
}

/// An English word that means what it says. Without a dictionary all are.
fn real(word: &str) -> bool {
    let d = dictionary();
    let has = |w: &str| d.contains(w);
    d.is_empty()
        || word.len() < 4
        || has(word)
        || ["s", "es", "ed", "d", "ing", "ly", "'s"].iter().any(|e| word.strip_suffix(e).is_some_and(|w| has(w) || has(&format!("{w}e"))))
        || word.strip_suffix("ies").is_some_and(|w| has(&format!("{w}y")))
}

const SMALL: [&str; 24] = ["a", "an", "the", "of", "to", "in", "on", "at", "for", "and", "or", "is", "are", "my", "our", "your", "we", "i", "it", "with", "by", "as", "do", "no"];

const MIXED_UP: [(&str, &str); 5] = [("沖突", "衝突"), ("迴答", "回答"), ("係統", "系統"), ("平臺", "平台"), ("瞭解", "了解")];

fn letters(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

fn latin(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

/// Where the Latin words of `s` are, in bytes.
fn words(s: &str) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = vec![];
    for (i, c) in s.char_indices() {
        match out.last_mut() {
            _ if !latin(c) => {}
            Some(l) if l.1 == i => l.1 = i + 1,
            _ => out.push((i, i + 1)),
        }
    }
    out
}

impl Terms {
    pub fn new(cards: &[Card], job: &str) -> Terms {
        let mut t = Terms::default();
        for c in cards {
            for k in c.keywords.split([',', '，', '、', ';', '；', '\n']) {
                if k.is_ascii() {
                    t.add(k.trim());
                }
            }
        }
        // Names and jargon elsewhere: English words would be too many.
        for s in cards.iter().flat_map(|c| [c.title.as_str(), c.points.as_str(), c.keywords.as_str()]).chain([job]) {
            for (a, b) in words(s) {
                if !real(&s[a..b].to_lowercase()) {
                    t.add(&s[a..b]);
                }
            }
        }
        t
    }

    fn add(&mut self, shown: &str) {
        let letters = letters(shown);
        if letters.len() >= 6 && letters.chars().any(|c| c.is_ascii_alphabetic()) && !self.0.iter().any(|t| t.letters == letters) {
            self.0.push(Term { shown: shown.into(), letters, words: words(shown).len() });
        }
    }

    pub fn fix(&self, text: &str) -> String {
        // Characters the model for Taiwan mixes up.
        let mut text = text.to_string();
        for (a, b) in MIXED_UP {
            // "關係統計" isn't one of them.
            let at: Vec<usize> = text.match_indices(a).map(|m| m.0).filter(|i| a != "係統" || !text[..*i].ends_with('關')).collect();
            for i in at.into_iter().rev() {
                text.replace_range(i..i + a.len(), b);
            }
        }
        self.terms(&text)
    }

    fn terms(&self, text: &str) -> String {
        if self.0.is_empty() {
            return text.into();
        }
        let w = words(text);
        let (mut out, mut done, mut i) = (String::new(), 0, 0);
        while i < w.len() {
            // The closest term for the next one to five words.
            let mut best: Option<(f64, usize, &Term)> = None;
            for n in 1..=5.min(w.len() - i) {
                let run = &w[i..i + n];
                if n > 1 && text[run[n - 2].1..run[n - 1].0].chars().any(|c| !matches!(c, ' ' | '-')) {
                    break;
                }
                let heard: Vec<String> = run.iter().map(|r| text[r.0..r.1].to_lowercase()).collect();
                let joined = heard.concat();
                let known = heard.iter().all(|h| real(h));
                // "a platform" isn't "AI platform".
                let small = n > 1 && [&heard[0], &heard[n - 1]].iter().any(|h| SMALL.contains(&h.as_str()));
                for t in &self.0 {
                    let len = t.letters.len();
                    if small && joined != t.letters {
                        continue;
                    }
                    if n > t.words + 3 || joined.len().abs_diff(len) > len / 3 {
                        continue;
                    }
                    let room = match (known, n) {
                        // A real word is what was said.
                        (true, 1) => 0,
                        (true, _) => len / 5,
                        // "GitLab" isn't "GitHub".
                        (false, 1) if len < 8 => len / 6,
                        (false, _) => len / 3,
                    };
                    let d = distance(&joined, &t.letters);
                    let off = d as f64 / len as f64;
                    // As close with more words: those belong to it too.
                    if d <= room && best.is_none_or(|b| off <= b.0) {
                        best = Some((off, n, t));
                    }
                }
            }
            if let Some((_, n, t)) = best {
                out += &text[done..w[i].0];
                out += &t.shown;
                done = w[i + n - 1].1;
                i += n;
            } else {
                i += 1;
            }
        }
        out + &text[done..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms() -> Terms {
        let c = Card { title: "內部 AI 平台".into(), keywords: "RAG, hallucination, evaluation pipeline, AI platform, cost control, stakeholder, conflict, 幻覺, regulation".into(), points: "用 Kubernetes 部署".into(), ..Card::default() };
        Terms::new(&[c], "熟悉 LangChain and other frameworks, GitHub")
    }

    /// What Apple's model really made of these.
    #[test]
    fn misheard_terms_are_put_right() {
        let t = terms();
        for (heard, want) in [
            ("你在做 RAG的時候怎麼處理 Holusonation？", "你在做 RAG的時候怎麼處理 hallucination？"),
            ("你們的 AI flactform怎麼做 Coscontrol？", "你們的 AI platform怎麼做 cost control？"),
            ("你怎麼設計 LLM的 evalumation pie ply？", "你怎麼設計 LLM的 evaluation pipeline？"),
            ("遇到 stack a holder之間有 confalice，你會怎麼處理", "遇到 stakeholder之間有 conflict，你會怎麼處理"),
            ("用過 Lang Chain 或 cubernetes 嗎", "用過 LangChain 或 Kubernetes 嗎"),
        ] {
            assert_eq!(t.fix(heard), want);
        }
    }

    #[test]
    fn other_words_stay() {
        let t = terms();
        for s in ["What is your reputation?", "Tell me about the evolution of the platform.", "你好，沒有英文", "", "other frameworks", "How do you control the costs?", "a contact person", "RAG、hallucination", "we built a platform", "It is a regulation", "關係統計", "相關系統", "GitLab"] {
            assert_eq!(t.fix(s), s);
        }
        assert_eq!(Terms::default().fix("係統的迴答"), "系統的回答");
    }
}
