//! Experience cards: the person's own stories, and which one fits what is
//! being asked. Everything happens on this Mac, at once.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub title: String,
    /// Words that call for this card, separated by commas or new lines.
    pub keywords: String,
    /// What to say, a point a line.
    pub points: String,
    /// What an import found missing: a reminder for the person, never sent.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    /// The AI memory it was made from, which may be wrong: a reminder too.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub from: String,
}

/// Points shown of a card: more can't be read while talking.
pub const POINTS: usize = 3;

impl Card {
    pub fn is_empty(&self) -> bool {
        [&self.title, &self.keywords, &self.points].iter().all(|s| s.trim().is_empty())
    }

    /// The first points, without empty lines.
    pub fn shown_points(&self) -> Vec<&str> {
        self.points.lines().map(str::trim).filter(|l| !l.is_empty()).take(POINTS).collect()
    }

    fn cues(&self) -> impl Iterator<Item = String> {
        self.keywords.split([',', '，', '、', ';', '；', '\n']).chain([self.title.as_str()]).map(normal).filter(|k| k.chars().filter(|c| *c != ' ').count() > 1)
    }
}

/// Lower case, one way to write each character, and single spaces for
/// everything that isn't a letter or digit.
pub(super) fn normal(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let c = match c {
            // Full-width forms.
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            // Pairs the speech model mixes up ("發生沖突", "係統").
            '臺' => '台',
            '沖' => '衝',
            '係' => '系',
            '裏' => '裡',
            '麵' => '面',
            '后' => '後',
            c => c,
        };
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

fn latin(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

/// The text as Latin words and single other characters.
pub(super) fn pieces(normal: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut open = false;
    for c in normal.chars() {
        if latin(c) && open {
            out.last_mut().unwrap().push(c);
        } else if c != ' ' {
            out.push(c.into());
        }
        open = latin(c);
    }
    out
}

/// The letters to insert, remove or change to get from `a` to `b`.
pub(super) fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diagonal = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let next = (diagonal + (x != *y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            diagonal = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
}

/// How much of `what` is in `text`, from 0 to 1: words, numbers and pairs of
/// Chinese characters.
fn share(text: &str, what: &str) -> f32 {
    let bits = |s: &str| -> Vec<String> {
        let p = pieces(&normal(s));
        let mut out: Vec<String> = p.iter().filter(|p| p.chars().all(latin)).cloned().collect();
        out.extend(p.windows(2).filter(|w| w.iter().all(|p| !p.chars().all(latin))).map(|w| w.concat()));
        out
    };
    let have: std::collections::HashSet<String> = bits(text).into_iter().collect();
    let want = bits(what);
    if want.len() < 2 { 0.0 } else { want.iter().filter(|w| have.contains(*w)).count() as f32 / want.len() as f32 }
}

/// Whether someone who said `text` has made this point. Nobody says a whole
/// sentence word for word.
pub fn made(text: &str, point: &str) -> bool {
    share(text, point) >= if point.chars().filter(|c| !c.is_ascii() && c.is_alphabetic()).count() > 25 { 0.35 } else { 0.5 }
}

/// Whether `text` is `other` heard once more.
pub fn same(text: &str, other: &str) -> bool {
    share(other, text) >= 0.6
}

/// The place after the last mention of `cue` in `text`, both in pieces. Long
/// Latin words may be misheard a little ("conversion rade").
fn last_mention(text: &[String], cue: &[String]) -> Option<usize> {
    if cue.is_empty() || cue.len() > text.len() {
        return None;
    }
    let same = |a: &String, b: &String| {
        let n = b.chars().count();
        a == b || (n >= 7 && b.chars().all(latin) && a.chars().all(latin) && distance(a, b) <= n / 6)
    };
    // One of several Latin words may be off by more, if the rest is right.
    let close = |w: &[String]| {
        w.iter().zip(cue).all(|(a, b)| same(a, b))
            || (cue.len() > 1 && cue.iter().all(|c| c.chars().all(latin)) && {
                let (a, b) = (w.concat(), cue.concat());
                w.iter().all(|w| w.chars().all(latin)) && b.len() >= 8 && distance(&a, &b) <= b.len() / 6
            })
    };
    (0..=text.len() - cue.len()).rev().find(|i| close(&text[*i..*i + cue.len()])).map(|i| i + cue.len())
}

/// How many pieces at the end of the talk count.
const WINDOW: usize = 160;
/// A cue counts for a third after this many more pieces, so that a new
/// question takes over from one with many cues.
const FADE: f32 = 40.0;

/// The card that fits the end of `heard` best, if any does: longer cues count
/// for more, and so do later ones.
pub fn best(cards: &[Card], heard: &str) -> Option<usize> {
    let all = pieces(&normal(heard));
    let text = &all[all.len().saturating_sub(WINDOW)..];
    let mut top: Option<(f32, usize)> = None;
    for (i, card) in cards.iter().enumerate() {
        if card.shown_points().is_empty() {
            continue;
        }
        let mut seen = std::collections::HashSet::new();
        let score: f32 = card
            .cues()
            .filter(|c| seen.insert(c.clone()))
            .filter_map(|cue| {
                let cue = pieces(&cue);
                let end = last_mention(text, &cue)?;
                let weight: usize = cue.iter().map(|p| if p.chars().all(latin) { p.len() } else { 2 }).sum();
                Some(weight.min(12) as f32 * (-((text.len() - end) as f32) / FADE).exp())
            })
            .sum();
        if score > top.map_or(0.0, |t| t.0) {
            top = Some((score, i));
        }
    }
    top.map(|t| t.1)
}

/// Next to the settings.
pub fn path() -> PathBuf {
    crate::settings::Settings::path().with_file_name("cards.json")
}

/// What the job asks for.
pub fn job_path() -> PathBuf {
    crate::settings::Settings::path().with_file_name("job.json")
}

/// Letters of it that count.
pub const JOB_ROOM: usize = 6000;

pub fn load_job(path: &Path) -> Result<String> {
    match std::fs::read_to_string(path) {
        Ok(t) => serde_json::from_str(&t).with_context(|| path.display().to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e).with_context(|| path.display().to_string()),
    }
}

pub fn save_job(path: &Path, job: &str) -> Result<()> {
    super::budget::write_private(path, serde_json::to_string(job)?.as_bytes())
}

/// The saved cards; none if there is no file. A file that can't be read is an
/// error, so it isn't replaced by an empty one.
pub fn load(path: &Path) -> Result<Vec<Card>> {
    match std::fs::read_to_string(path) {
        Ok(t) => serde_json::from_str(&t).with_context(|| path.display().to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e).with_context(|| path.display().to_string()),
    }
}

/// Only this user can read the file. It is there whole or not at all.
pub fn save(path: &Path, cards: &[Card]) -> Result<()> {
    let kept: Vec<&Card> = cards.iter().filter(|c| !c.is_empty()).collect();
    super::budget::write_private(path, serde_json::to_string_pretty(&kept)?.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(title: &str, keywords: &str) -> Card {
        Card { title: title.into(), keywords: keywords.into(), points: "做了什麼\n\n結果".into(), ..Default::default() }
    }

    fn cards() -> Vec<Card> {
        vec![
            card("RAG 客服系統", "retrieval, 知識庫, 幻覺"),
            card("轉換率專案", "conversion rate, 轉換率, A/B test"),
            card("帶團隊", "衝突, 領導, leadership"),
        ]
    }

    #[test]
    fn the_card_that_is_asked_for_comes_up() {
        let c = cards();
        for (heard, want) in [
            ("可以談談你怎麼處理模型的幻覺嗎", Some(0)),
            ("你把 conversion rade從 2%提升", Some(1)),
            ("Tell me about your Leadership style.", Some(2)),
            ("你們發生沖突的時候", Some(2)),
            ("你在臺北住哪裡", None),
            ("", None),
        ] {
            assert_eq!(best(&c, heard), want, "{heard}");
        }
    }

    #[test]
    fn the_latest_question_wins() {
        let c = cards();
        let first = "先聊聊你的知識庫跟 retrieval 是怎麼設計的，還有幻覺怎麼評估，".to_string();
        assert_eq!(best(&c, &first), Some(0));
        let more = "好的這部分我了解了謝謝你的說明我們換下一題我想了解你跟人合作的情況".repeat(2);
        assert_eq!(best(&c, &(first + &more + "你遇過團隊衝突嗎")), Some(2));
    }

    #[test]
    fn short_words_only_match_whole() {
        let c = [card("甲", "AI"), card("乙", "ROI")];
        assert_eq!(best(&c, "please check your email"), None);
        assert_eq!(best(&c, "你怎麼看ＡＩ的發展"), Some(0));
        assert_eq!(best(&c, "怎麼算ROI呢"), Some(1));
        let c = [card("甲", "sales"), card("乙", "hallucination")];
        assert_eq!(best(&c, "how it scales"), None);
        assert_eq!(best(&c, "about halucination"), Some(1));
    }

    #[test]
    fn a_card_without_points_is_not_shown() {
        let c = [Card { title: "幻覺".into(), ..Default::default() }];
        assert_eq!(best(&c, "幻覺"), None);
        assert_eq!(Card { points: "1\n2\n \n3\n4".into(), ..Default::default() }.shown_points(), ["1", "2", "3"]);
    }

    #[test]
    fn a_point_counts_as_made_once_most_of_it_was_said() {
        assert!(made("我們先對齊目標然後再談怎麼做", "先對齊目標，再談作法"));
        assert!(made("the error rate went from 12% down to 3%", "Error rate from 12% to 3%"));
        assert!(!made("我們有一個知識庫", "錯誤率由 12% 降到 3%"));
        let long = "我先盤點每家門市的銷售數字，再把陳列資源集中到業績最好的重點門市";
        assert!(made("就是先盤點門市的銷售數字嘛，然後陳列資源就集中到重點門市去", long));
        assert!(!made("我們門市的同事都很努力，每天都要回報", long));
        assert!(!made("I think the way to start is from the top", "I reduced the error rate from 12 percent to 3"), "only small words");
        assert!(!made("", "做") && !made("做", "做"), "too little to tell");
    }

    #[test]
    fn cards_from_before_are_still_read() {
        let old = r#"[{"title":"甲","keywords":"乙","points":"丙"},{"title":"丁","missing":["戊"]}]"#;
        let c: Vec<Card> = serde_json::from_str(old).unwrap();
        assert!(c.len() == 2 && c.iter().all(|c| c.from.is_empty()));
        assert!(!serde_json::to_string(&c).unwrap().contains("from"), "nor do others get it");
        let one = Card { from: "Codex · a.md".into(), ..c[0].clone() };
        assert_eq!(serde_json::from_str::<Card>(&serde_json::to_string(&one).unwrap()).unwrap(), one);
    }

    #[test]
    fn cards_are_kept_private_and_a_broken_file_is_not_replaced() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("openiv-cards-{}", std::process::id()));
        let path = dir.join("cards.json");
        assert_eq!(load(&path).unwrap(), vec![]);
        let c = cards();
        save(&path, &[c.clone(), vec![Card::default()]].concat()).unwrap();
        assert_eq!(load(&path).unwrap(), c, "without the empty one");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::write(&path, "{").unwrap();
        assert!(load(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
