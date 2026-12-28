//! Takes keys, tokens, passwords and private numbers out of a text before the
//! person looks it over: an AI's memory may have some. Rules for every way to
//! write a secret down have no end, and what slips through can't be called
//! back. So a line goes as a whole as soon as it hints at one and has
//! something like a value, or has something that looks like gibberish; the
//! person can put it back. What only talks about them stays ("負責 token 用量
//! 控管"). Real keys by their form and addresses with a password go first, by
//! themselves, and stay out.

mod heard;
mod person;

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Line, Who};
use heard::Next;

/// What stands where something was taken out, with or without its number.
pub const GONE: &str = "［已移除］";
/// For lines in a row, around how many they are.
pub const ROW: [&str; 2] = ["［已移除，連續 ", " 行］"];
/// Stands for it (and for private details taken out) while looking.
const HOLE: char = '\u{e000}';

/// From where to where something goes, in characters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub from: usize,
    pub to: usize,
}

thread_local! {
    /// Set once nobody waits for what this thread looks for any more.
    static STOP: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// Does the work, or gives it up soon after `stop` is set: then None.
pub fn until<R>(stop: Arc<AtomicBool>, work: impl FnOnce() -> R) -> Option<R> {
    STOP.set(Some(stop));
    let out = work();
    let over = stopped();
    STOP.set(None);
    (!over).then_some(out)
}

/// Whether to give up. What was found so far counts for nothing then.
pub fn stopped() -> bool {
    STOP.with_borrow(|s| s.as_ref().is_some_and(|s| s.load(Ordering::Relaxed)))
}

/// Letters that can't be seen and may split a word: Unicode's
/// Default_Ignorable_Code_Point and Cf, and the empty Braille pattern. Not the
/// few of Cf that are seen (Prepended_Concatenation_Mark, the Syriac
/// abbreviation): Arabic years and verses are written with them. Some emoji
/// look different without, and Persian and Indic letters join differently.
fn unseen(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffc}'
        | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// The text with plain spaces and line ends and nothing invisible: the rules
/// and the person see the same.
pub fn plain(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter(|c| !unseen(*c))
        .map(|c| match c {
            '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => '\n',
            HOLE => ' ',
            c if c.is_whitespace() || c.is_control() => ' ',
            c => c,
        })
        .collect()
}

/// Real keys by their form, and addresses with a password: there is no reason
/// to have them back. `text` is a plain one.
pub fn sure(text: &str) -> Vec<Found> {
    let v = View::new(text);
    let c = &v.c[..];
    let mut all: Vec<Range> = [blocks(c), links(c), tokens(c)].concat();
    // Not what was taken out before.
    all.retain(|(a, b)| c[*a..*b].iter().any(|c| c.is_alphanumeric()));
    all.sort();
    let mut out: Vec<Found> = vec![];
    for (a, b) in all {
        let f = Found { from: v.at[a], to: v.at[b - 1] + 1 };
        match out.last_mut() {
            Some(l) if f.from < l.to => l.to = l.to.max(f.to),
            _ => out.push(f),
        }
    }
    out
}

/// The whole lines these places are on.
pub fn on_lines(text: &str, places: &[Found]) -> Vec<Found> {
    let c: Vec<char> = text.chars().collect();
    let mut out: Vec<Found> = vec![];
    let mut at = 0;
    for f in places {
        if f.from < at {
            continue;
        }
        let from = (at..f.from).rev().find(|i| c[*i] == '\n').map_or(at, |i| i + 1);
        at = line_end(&c, f.to);
        out.push(Found { from, to: at });
    }
    out
}

/// What was said, without what is secret or private: that is looked for in all
/// of the talk together, as a line may end anywhere (`facts`, "What never
/// leaves"). It takes a while: only for what is sent, never in every frame.
pub fn told(said: &[Line]) -> Vec<Line> {
    let text = talk(&said.iter().map(|l| (l.who, l.text.as_str())).collect::<Vec<_>>());
    said.iter().zip(text).map(|(l, text)| Line { text, ..l.clone() }).collect()
}

/// The same for lines without their times; as many come back.
pub fn talk(said: &[(Who, &str)]) -> Vec<String> {
    if said.is_empty() {
        return vec![];
    }
    let mut lines: Vec<String> = said.iter().map(|l| plain(l.1.trim()).replace('\n', " ")).collect();
    for _ in 0..2 {
        let all = lines.join("\n");
        lines = replace(&all, &sure(&all), |_, s| [GONE, &"\n".repeat(s.matches('\n').count())].concat()).split('\n').map(String::from).collect();
    }
    // What a line says by itself is the same whoever's lines are around it.
    let mut own = Own::new();
    let spoken: Vec<String> = lines.iter().map(|l| heard::without_fillers(l)).collect();
    let heard: Vec<(Who, String)> = said.iter().zip(&spoken).map(|(l, line)| (l.0, heard::without_tools(line))).collect();
    let says = heard::says(&heard);
    let labels: Vec<bool> = heard.iter().zip(&says).map(|((_, l), s)| s.hint && !s.how && ends_in_label(l) && about(&l.chars().collect::<Vec<_>>()).is_none()).collect();
    let read: Vec<_> = spoken.iter().map(|l| heard::figures(bare_value(l))).collect();
    let bare: Vec<&str> = read.iter().map(|l| l.as_ref()).collect();
    // A question about how it is done announces nothing: it is looked at by
    // itself, and is no word for a secret to the lines around it.
    let asked = |i: usize| says[i].hint && says[i].how;
    let around: Vec<String> = lines.iter().enumerate().map(|(i, l)| if asked(i) { "問".into() } else { heard::without_tools(l) }).collect();
    // Whole lines that go, and private places on the others.
    let mut gone: Vec<bool> = says.iter().enumerate().map(|(i, s)| s.itself || digits_out(bare[i]) || asked(i) && has_one(&heard[i].1)).collect();
    // A line may be below several questions, and looks the same below each.
    let mut looks: Vec<Option<bool>> = vec![None; lines.len()];
    let orders = [None, Some(Who::Me), Some(Who::Them)].map(|who| (0..lines.len()).filter(|i| who.is_none_or(|w| said[*i].0 == w)).collect::<Vec<_>>());
    let mut places = super::import::private_places(&around, &orders);
    for i in (0..lines.len()).filter(|i| asked(*i)) {
        places[i] = super::import::private_places(&lines[i..=i], &[vec![0]]).remove(0);
    }
    for (turn, of) in orders.iter().enumerate() {
        let some: Vec<&str> = of.iter().map(|i| around[*i].as_str()).collect();
        for n in told_below(&some, &mut own) {
            gone[of[n]] = true;
        }
        for (n, i) in of.iter().enumerate().filter(|(_, i)| says[**i].hint) {
            let below = || of[n + 1..].iter().take(BELOW).copied();
            let next = says[*i].next;
            for m in below() {
                let mut looks = || *looks[m].get_or_insert_with(|| heard::looks_like_one(&heard[m].1.chars().collect::<Vec<_>>(), false));
                gone[m] = gone[m] || labels[*i] && is_told(bare[m]) || says[*i].part && heard::is_four(bare[m]) || next != Next::Anything && heard::dictated(bare[m]) || asked(*i) && looks() || says[*i].tale && (is_told(bare[m]) || heard::plain_words(bare[m]) && bare[m].matches(' ').count() > 1);
            }
            // The next question of who asked for it is no answer.
            if next == Next::Told || next == Next::Wanted && turn == 0 {
                let mut said = below().filter(|m| !bare[*m].is_empty() && !heard::waits(&spoken[*m]));
                let first = said.next();
                let more = said.take_while(|m| heard::plain_words(bare[*m]));
                first.into_iter().chain(more).for_each(|m| gone[m] = true);
            }
        }
        for n in spelled(&of.iter().map(|i| bare[*i]).collect::<Vec<_>>()) {
            gone[of[n]] = true;
        }
    }
    for ((line, gone), mut places) in lines.iter_mut().zip(gone).zip(places) {
        if gone {
            *line = GONE.into();
        } else if !places.is_empty() {
            places.sort();
            let mut some: Vec<Found> = vec![];
            for (from, to) in places {
                match some.last_mut() {
                    Some(l) if from < l.to => l.to = l.to.max(to),
                    _ => some.push(Found { from, to }),
                }
            }
            *line = replace(line, &some, |_, _| super::import::MASK.into());
        }
    }
    lines
}

/// Whether something of a single line wouldn't go. `line` is a plain one.
pub fn is_told_in(line: &str) -> bool {
    talk(&[(Who::Me, line)]).concat() != line.trim()
}

/// How many places were taken out of a text.
pub fn marks(text: &str) -> usize {
    text.matches(GONE).count() + text.matches(super::import::MASK).count()
}

/// How many of these lines went without something: `sent` is what `told` made of
/// them.
pub fn taken<'a>(said: impl IntoIterator<Item = (&'a Line, &'a Line)>) -> usize {
    said.into_iter().filter(|(heard, sent)| marks(&sent.text) > marks(&heard.text)).count()
}

/// The lines below a label that may have its value: a talk has no paragraphs.
const BELOW: usize = 5;
/// Digits as they are read out, and what is between them.
const DIGITS: &str = "0123456789０１２３４５６７８９零〇一二兩三四五六七八九么幺";
const PAUSES: &str = " -，、,";
/// Read out at once: a phone number has more, a year fewer.
const READ: usize = 8;
/// Said before or after a value, or instead of one.
const AROUND: [&str; 38] = [
    "我想一下", "不好意思", "應該就是", "應該是", "好像是", "大概是", "我記得是", "我記得", "然後是", "再來是", "後面是", "接著是", "前面是", "沒錯", "這樣", "謝謝", "可以", "那個", "就是", "然後", "接著", "再來", "it's", "it is", "okay", "yes", "ok", "um", "uh", "是", "嗯", "呃", "喔", "啊", "吧", "對", "好", "欸",
];

/// Without what is only said around it, and without signs there.
fn bare_value(line: &str) -> &str {
    let mut s = line;
    loop {
        let t = s.trim_matches(|c: char| !c.is_alphanumeric() && !"%％$＄".contains(c));
        // "yesterday" doesn't begin with "yes".
        let whole = |w: &str, next: Option<char>| !w.is_ascii() || !next.is_some_and(|c| c.is_ascii_alphanumeric());
        let t = AROUND.iter().find_map(|w| t.strip_prefix(w).filter(|r| whole(w, r.chars().next()))).unwrap_or(t);
        let t = AROUND.iter().find_map(|w| t.strip_suffix(w).filter(|r| whole(w, r.chars().next_back()))).unwrap_or(t);
        if t == s {
            return s;
        }
        s = t;
    }
}

/// Which lines have something secret, by themselves or below what announces it.
fn told_below(lines: &[&str], own: &mut Own) -> Vec<usize> {
    let all = lines.join("\n");
    let mut out = vec![];
    let (mut n, mut at) = (0, 0);
    // From where to where each line goes, in characters.
    let each: Vec<Range> = lines.iter().map(|l| { let from = at; at += l.chars().count() + 1; (from, at - 1) }).collect();
    for f in found(&all, BELOW, own) {
        while each[n].1 < f.from {
            n += 1;
        }
        out.extend((n..each.len()).take_while(|i| each[*i].0 < f.to).filter(|i| has(&lines[*i].chars().collect::<Vec<_>>(), |c| c.is_alphanumeric())));
    }
    out
}

/// Whether a secret is on this line itself, which asks how something is done.
fn has_one(line: &str) -> bool {
    // "是什麼" is no value.
    let v = View::new(line.trim_end_matches(|c: char| "是什麼多少嗎呢?？ 就，,".contains(c)));
    is_private(&v.c, false) || !random(&v.c).is_empty() || !labels(&v).is_empty()
}

/// "我們的 WiFi 密碼是", "my password is", "帳號是多少？"
fn ends_in_label(line: &str) -> bool {
    let c: Vec<char> = line.chars().collect();
    let hints = hints(&c);
    let Some(last) = hints.last().filter(|h| h.2 != Hint::Key) else { return false };
    let mut rest: String = c[last.1..].iter().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    for w in ["我想一下", "我記得", "那個", "這個", "是什麼", "是多少", "什麼", "多少", "號碼", "如下", "應該", "好像", "就是", "是", "呢", "嗎", "啊", "is", "was"] {
        rest = rest.replace(w, "");
    }
    rest.is_empty() && !["重設", "重置", "忘記", "更換", "reset"].iter().any(|w| (0..last.0).any(|i| at_any(&c, i, w)))
}

/// Hardly more than a value: digits, also in words, or one word that is
/// written in no other letters, or how a lock is turned ("左三右七"). `s` is a
/// `bare_value`, as in `spelled`.
fn is_told(s: &str) -> bool {
    let n = s.chars().filter(|c| c.is_alphanumeric()).count();
    let digits = n >= 2 && s.chars().all(|c| DIGITS.contains(c) || PAUSES.contains(c));
    let turns = s.starts_with(['左', '右']) && s.contains(|c| DIGITS.contains(c)) && s.chars().all(|c| DIGITS.contains(c) || PAUSES.contains(c) || "左右轉到".contains(c));
    let word = s.is_ascii() && !s.contains(' ') && (n >= 6 || n >= 4 && s.contains(|c: char| c.is_ascii_digit()));
    digits || turns || word || is_value(&View::new(s).c, false)
}

/// Eight or more digits in a row, read out one by one. In figures they may as
/// well be an amount ("12000000").
pub fn read_out(line: &str) -> bool {
    digits_out(&heard::figures(line))
}

/// The same for what went through `figures`.
fn digits_out(line: &str) -> bool {
    line.split(|c: char| c.is_ascii_digit() || !DIGITS.contains(c) && !PAUSES.contains(c)).any(|s| enough(&[s]))
}

/// So many that nobody would count with them; but not years ("二零二三、二零二四").
fn enough(read: &[&str]) -> bool {
    let year = |p: &str| p.chars().count() == 4 && ["19", "20", "一九", "二零", "二〇"].iter().any(|y| p.starts_with(y));
    let mut pieces = read.iter().flat_map(|s| s.split(|c| PAUSES.contains(c))).filter(|p| !p.is_empty());
    pieces.clone().map(|p| p.chars().count()).sum::<usize>() >= READ && !pieces.all(year)
}

/// Lines in a row with digits that are read out, too few on each to tell.
fn spelled(lines: &[&str]) -> Vec<usize> {
    let digit = |c: char| DIGITS.contains(c);
    let of = |c: char| digit(c) || PAUSES.contains(c);
    let mut out = vec![];
    for i in 0..lines.len() {
        // How the first one ends: "可以打 0912".
        let first = lines[i];
        let tail = &first[first.char_indices().rev().take_while(|(_, c)| of(*c)).last().map_or(first.len(), |l| l.0)..];
        // One with all of them is an amount, or gone already.
        if !(2..READ).contains(&tail.chars().filter(|c| digit(*c)).count()) {
            continue;
        }
        let (mut read, mut with) = (vec![tail], vec![i]);
        for (n, s) in lines.iter().enumerate().skip(i + 1) {
            let head = &s[..s.find(|c| !of(c)).unwrap_or(s.len())];
            // "六七八，打給我"
            let whole = head.len() == s.len();
            if !whole && !(head.ends_with(['，', ',']) && head.chars().filter(|c| digit(*c)).count() >= 3) {
                break;
            }
            if !head.is_empty() {
                read.push(head);
                with.push(n);
            }
            if !whole {
                break;
            }
        }
        if with.len() > 1 && enough(&read) {
            out.extend(with);
        }
    }
    out
}

/// The text without them, and how many places there were.
pub fn take_out(text: &str) -> (String, usize) {
    let (mut text, mut n) = (plain(text), 0);
    for of in [sure, sure, lines] {
        let found = of(&text);
        n += found.len();
        text = replace(&text, &found, |_, _| GONE.into());
    }
    (text, n)
}

/// What the person wrote on a card or pasted as a job, in parts that belong
/// together, without what is clearly a secret: keys and passwords by their form or
/// right after their name, the numbers of cards and of ID papers. Only the place
/// goes: nobody looks this over, and the rest is their career. As many parts come
/// back; without a secret each is as it was. The same always gives the same.
///
/// Known limits, which stay: phone numbers, e-mail and postal addresses (a card
/// may have the company's); a password in Chinese or plain words ("密碼：阿嬤的生日"),
/// of digits alone without a sign or 是 before it, or in a list with commas; what a
/// document's number is if no name is right before it and its check digit is wrong;
/// a half of a key at the end of a field that was full while it was typed. And a
/// name with digits that `known` hasn't goes right after "密碼改用", or by itself on
/// the line below one that ends in "密碼".
pub fn written(parts: &[&str]) -> Vec<String> {
    #[cfg(test)]
    WRITTEN.set(WRITTEN.get() + 1);
    let each: Vec<String> = parts.iter().map(|p| plain(p)).collect();
    let was = each.join("\n");
    let mut now = was.clone();
    for of in [sure, sure, clear, clear] {
        let found = of(&now);
        if !found.is_empty() {
            now = replace(&now, &found, |_, s| [GONE, &"\n".repeat(s.matches('\n').count())].concat());
        }
    }
    if now == was {
        return parts.iter().map(|p| p.to_string()).collect();
    }
    let mut lines = now.split('\n');
    each.iter().map(|p| lines.by_ref().take(p.matches('\n').count() + 1).collect::<Vec<_>>().join("\n")).collect()
}

/// `written`, kept for the next time: a window asks for the same with every frame,
/// and an interview with every question.
pub fn kept(parts: &[&str]) -> Arc<Vec<String>> {
    static KEPT: Kept = Kept(Mutex::new(None));
    KEPT.get(parts)
}

type Known = HashMap<String, Arc<Vec<String>>>;

/// What was asked for lately, and before that. What nobody asks for goes.
struct Kept(Mutex<Option<[Known; 2]>>);

impl Kept {
    const MOST: usize = 128;

    fn get(&self, parts: &[&str]) -> Arc<Vec<String>> {
        let lock = || self.0.lock().unwrap_or_else(|e| e.into_inner());
        let key = parts.join("\0");
        let known = lock().get_or_insert_default().iter().find_map(|k| k.get(&key).cloned()).filter(|k| k.len() == parts.len());
        // Others needn't wait for this.
        let out = known.unwrap_or_else(|| Arc::new(written(parts)));
        if !stopped() {
            let mut all = lock();
            let [now, before] = all.get_or_insert_default();
            if now.len() >= Kept::MOST && !now.contains_key(&key) {
                *before = std::mem::take(now);
            }
            now.insert(key, out.clone());
        }
        out
    }
}

/// The places `written` takes out, besides those that are `sure`.
fn clear(text: &str) -> Vec<Found> {
    let v = View::new(text);
    let c = &v.c[..];
    let mut all = [random(c), commands(c), cards(c), papers(c)].concat();
    // "Token, RAG" above "GPT-4o, Claude3" is no table.
    all.extend(tables(c).into_iter().filter(|(a, _)| c[line_start(c, *a)..*a].contains(&'|')));
    for l in names(c) {
        let mut found = vec![];
        // "公司 WiFi 密碼" / "maple9lake"
        let end = near(c, l.to, blank);
        if l.kind == Kind::Password && c.get(end) == Some(&'\n') {
            below(c, &l, end, How::Space, &mut found);
            found.retain(|(a, b)| {
                let s: String = c[*a..*b].iter().collect();
                s.len() >= 8 && !is_model(&s) && !is_version(&s) && !is_technique(&s) && !is_date(&s)
            });
        }
        if let Some((i, how)) = follows(c, &l) {
            value(&v, &l, i, how, &mut found);
        }
        found.retain(|(a, b)| {
            let v = &c[*a..*b];
            let year = v.len() == 4 && v.iter().all(char::is_ascii_digit) && (v.starts_with(&['1', '9']) || v.starts_with(&['2', '0']));
            match l.kind {
                // "Recovery phrase: designed the flow for customers …"
                Kind::Words => phrase(v) && v.iter().filter(|c| **c == ' ').count() >= 11,
                // "password: 2024 redesign"
                Kind::Password | Kind::Codes if year => c.get(near(c, *b, blank)).is_none_or(|c| !c.is_alphanumeric()),
                _ => true,
            }
        });
        all.extend(found);
    }
    all.retain(|(a, b)| a < b && has(&c[*a..*b], |c| c.is_alphanumeric()));
    all.sort();
    let mut out: Vec<Found> = vec![];
    for (a, b) in all {
        let f = Found { from: v.at[a], to: v.at[b - 1] + 1 };
        match out.last_mut() {
            Some(l) if f.from < l.to => l.to = l.to.max(f.to),
            _ => out.push(f),
        }
    }
    out
}

/// Numbers of payment cards: as long as the kind is that begins like this, and
/// the last digit fits. Years in a row begin like none.
fn cards(c: &[char]) -> Vec<Range> {
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let mut end = i;
        for j in i.. {
            match c.get(j) {
                Some(x) if x.is_ascii_digit() => end = j + 1,
                Some(' ' | '-') if end == j => {}
                _ => break,
            }
        }
        let digits: String = c[i..end].iter().filter(|c| c.is_ascii_digit()).collect();
        let begins = |n: usize| digits.get(..n).and_then(|d| d.parse::<u32>().ok()).unwrap_or(0);
        let kind = match digits.len() {
            14 => matches!(begins(2), 30 | 36 | 38 | 39),
            15 => matches!(begins(2), 34 | 37),
            16..=19 => matches!(begins(1), 3..=6) || (2221..=2720).contains(&begins(4)),
            _ => false,
        };
        if kind && !(i > 0 && c[i - 1].is_ascii_alphanumeric()) && card(&c[i..end]) {
            out.push((i, end));
        }
        i = end;
    }
    out
}

/// Numbers of ID papers: a Taiwan ID with the right check digit, or what comes
/// right after the name of the paper.
fn papers(c: &[char]) -> Vec<Range> {
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        let to = run(c, i, |c| c.is_ascii_alphanumeric() || c == '-');
        if to == i {
            i += 1;
            continue;
        }
        let v = &c[i..to];
        let digits = v.iter().filter(|c| c.is_ascii_digit()).count();
        // 9 digits, or 8 after a letter: "2024-2025" has 8.
        if (9..=12).contains(&v.len()) && (digits >= 9 || digits == 8 && v[0].is_ascii_alphabetic()) {
            let from = line_start(c, i).max(i.saturating_sub(120));
            let before = text(&c[from..i]).to_lowercase();
            // "護照 150000000 筆" is an amount.
            let counted = c.get(run_most(c, to, 3, blank)).is_some_and(|c| "筆本張人件次份個位元名萬組台臺".contains(*c));
            if named(&before) && !counted || taiwan(v) && !of_goods(&before) {
                out.push((i, to));
            }
        }
        i = to;
    }
    out
}

/// Whether this ends in the name of an ID paper, with no more than "號碼：" or
/// "number is" after it.
fn named(before: &str) -> bool {
    const PAPERS: [&str; 10] = ["身分證", "身份證", "身份证", "居留證", "護照", "护照", "健保卡", "passport", "ssn", "social security"];
    const BETWEEN: [&str; 23] = ["統一編號", "编号", "編號", "字號", "字号", "號碼", "号码", "號", "号", "碼", "码", "是", "為", "为", "number", "num", "no.", "no", "is", "#", ":", "：", "="];
    let Some(at) = PAPERS.iter().filter_map(|w| before.rfind(w).map(|i| i + w.len())).max() else { return false };
    let mut rest = &before[at..];
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || "*|\"'「(（)）".contains(c));
        match BETWEEN.iter().find_map(|w| rest.strip_prefix(w)) {
            Some(r) => rest = r,
            None => return rest.is_empty(),
        }
    }
}

/// Whether what comes next is the number of a thing: one in ten that begin with
/// a letter would pass for an ID. "料號 A123456789、B…": the name is before all.
fn of_goods(before: &str) -> bool {
    const GOODS: [&str; 20] = ["料號", "料号", "型號", "型号", "品號", "貨號", "序號", "批號", "單號", "单号", "訂單", "订单", "編號", "编号", "part", "model", "order", "sku", "serial", "item"];
    let mut rest = before;
    loop {
        rest = rest.trim_end_matches(|c: char| c.is_whitespace() || "、,，/;；和與及".contains(c));
        let item = rest.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '-');
        if !rest[item.len()..].contains(|c: char| c.is_ascii_digit()) {
            break;
        }
        rest = item;
    }
    let near = rest.rsplit([',', '，', '。', ';', '；', '、']).next().unwrap_or("");
    // "證件編號"
    GOODS.iter().any(|w| near.contains(w)) && !near.contains(['證', '证'])
}

/// "A123456789": the letter counts as two digits, and all together make tens.
fn taiwan(v: &[char]) -> bool {
    const LETTERS: &str = "ABCDEFGHJKLMNPQRSTUVXYWZIO";
    let Some(n) = v.first().and_then(|c| LETTERS.find(c.to_ascii_uppercase())) else { return false };
    let digits: Vec<usize> = v[1..].iter().filter_map(|c| c.to_digit(10)).map(|d| d as usize).collect();
    let n = n + 10;
    v.len() == 10 && digits.len() == 9 && [1, 2, 8, 9].contains(&digits[0]) && (n / 10 + n % 10 * 9 + digits[..8].iter().zip((1..=8).rev()).map(|(d, w)| d * w).sum::<usize>() + digits[8]) % 10 == 0
}

/// The text with something else in each place.
pub fn replace(text: &str, places: &[Found], mut with: impl FnMut(&Found, String) -> String) -> String {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (String::with_capacity(text.len()), 0);
    for f in places {
        out.extend(&c[i..f.from]);
        out += &with(f, c[f.from..f.to].iter().collect());
        i = f.to;
    }
    out.extend(&c[i..]);
    out
}

/// Whole lines that may tell something secret or private: `text` is a plain
/// one, and what is sure is gone from it already. Each goes by itself; after
/// "the password is as follows:" all goes to the end of the paragraph.
pub fn lines(text: &str) -> Vec<Found> {
    on_lines(text, &found(text, usize::MAX, &mut Own::new()))
}

/// Whether a line is private by itself, and whether it says nothing of the lines
/// below it.
type Own = HashMap<Vec<char>, (bool, bool)>;

/// What `lines` goes by. No more than `most` lines below one that announces
/// something go with it; then each of those is looked at by itself, too. `own`
/// keeps what was found of single lines, for the next time.
fn found(text: &str, most: usize, own: &mut Own) -> Vec<Found> {
    let v = View::new(text);
    let c = &v.c[..];
    let mut each: Vec<Range> = vec![];
    let mut i = 0;
    while i <= c.len() {
        let to = line_end(c, i);
        each.push((i, to));
        i = to + 1;
    }
    // Private details that were taken out of the middle of a word: the rest of
    // it may be a part of a key.
    let cut = |c: &[char]| c.windows(4).any(|w| w[1] == HOLE && w[2] == HOLE && w[0].is_ascii_alphanumeric() && w[3].is_ascii_alphanumeric());
    let (mut hit, quiet): (Vec<bool>, Vec<bool>) = each.iter().map(|(a, b)| {
        let line = &c[*a..*b];
        if stopped() {
            return (false, true);
        }
        own.get(line).copied().unwrap_or_else(|| {
            let is = (is_private(line, false) || cut(line), hints(line).is_empty() && !person::heads(line) && !asks(line));
            own.insert(line.to_vec(), is);
            is
        })
    }).unzip();
    for (a, b) in [random(c), commands(c), tables(c), labels(&v)].concat() {
        // Not what was taken out before.
        if !c[a..b].iter().any(|c| c.is_alphanumeric()) {
            continue;
        }
        let mut n = each.partition_point(|l| l.1 < a);
        while n < each.len() && each[n].0 < b {
            hit[n] = true;
            n += 1;
        }
    }
    let empty = |n: usize| c[each[n].0..each[n].1].iter().all(|c| c.is_whitespace());
    let mut out = vec![];
    let mut n = 0;
    while n < each.len() {
        let mut last = n;
        let line = |n: usize| &c[each[n].0..each[n].1];
        let bottom = each.len().min((n + 1).saturating_add(most));
        let paragraph = |from: usize| (from..bottom).find(|n| empty(*n)).unwrap_or(bottom);
        let next = |n: usize| (n + 1..each.len().min(n + 4)).find(|n| !empty(*n));
        // In a talk "你做過會員登入" is no heading.
        let topic = if most == usize::MAX || quiet[n] { None } else { about(line(n)) };
        if quiet[n] {
            // Most lines are.
        } else if person::heads(line(n)) {
            // All of the list below it, or what is after one empty line.
            let first = if n + 1 < each.len() && empty(n + 1) { n + 2 } else { n + 1 };
            let end = paragraph(first);
            if end > first {
                (hit[n], last) = (true, end - 1);
            }
        } else if asks(line(n)) {
            // The answer may be anything: it goes with what is below.
            last = if n + 1 < each.len() && empty(n + 1) { next(n).map_or(n, |n| paragraph(n) - 1) } else { paragraph(n) - 1 };
            hit[n] = true;
        } else if let Some(alone) = topic {
            // Only what looks like a value goes, each line by itself.
            for m in n + 1..bottom {
                hit[m] |= heard::looks_like_one(line(m), alone);
            }
        } else if let Some(work) = announces(line(n)) {
            // One empty line in between doesn't count.
            let first = if n + 1 < each.len() && empty(n + 1) { n + 2 } else { n + 1 };
            let end = paragraph(first);
            if (first..end).any(|n| if work { is_private(line(n), true) } else { has(line(n), |c| c.is_alphanumeric()) }) {
                (hit[n], last) = (true, end - 1);
            }
        }
        // Whatever the line says of it, what looks like values below it goes.
        if last == n && !quiet[n] && topic.is_none() && let Some(plain) = names_one(line(n)) {
            // One with a hint of its own is a place of its own.
            while let Some(m) = next(last).filter(|m| *m < bottom && hints(line(*m)).is_empty() && is_value(line(*m), plain)) {
                (hit[n], last) = (true, m);
            }
        }
        let (a, b) = (each[n].0, each[last].1);
        if hit[n] && a < b {
            out.push(Found { from: v.at[a], to: v.at[b - 1] + 1 });
        }
        n = if most == usize::MAX { last + 1 } else { n + 1 };
    }
    out
}

/// A question that only the person can answer, for when a password is lost.
fn asks(c: &[char]) -> bool {
    // Each of the words below has one of these, and most lines have none.
    if !c.iter().any(|c| "問提qQhH".contains(*c)) {
        return false;
    }
    let l = text(c).to_lowercase();
    let sure = ["安全提問", "安全性問題", "安全性提問", "提示問題", "密碼提示", "驗證問題", "security question", "secret question", "challenge question", "password hint"].iter().any(|w| l.contains(w));
    // "修補 14 個安全問題" is work.
    let some = l.contains("安全問題") && ["答案", "寵物", "舊姓"].iter().any(|w| l.contains(w));
    let work = ["流程", "改善", "導入", "制度", "優化", "負責", "redesign", "policy", "flow"].iter().any(|w| l.contains(w));
    some || sure && (!work || l.contains("答案") || l.contains(':'))
}

/// The line hints at something that may be below it. Some(true): even a plain
/// word is one, as nothing else is said after "密碼".
fn names_one(c: &[char]) -> Option<bool> {
    let hints = hints(c);
    let last = hints.last()?;
    let rest = &c[last.1..];
    let after = rest.iter().filter(|c| c.is_alphanumeric()).count();
    let aside = rest.iter().find(|c| !c.is_whitespace()).is_some_and(|c| "(（".contains(*c));
    Some(last.2 != Hint::Key && (after == 0 || aside) && !["重設", "重置", "忘記", "更換", "reset"].iter().any(|w| (0..last.0).any(|i| at_any(c, i, w))))
}

/// Hints that people also just talk about. All others are only used for what is
/// secret or private.
const TOPICS: &[&str] = &[
    "登入", "登录", "帳號", "账号", "賬號", "帳戶", "账户", "戶頭", "使用者名稱",
    "信用卡", "提款卡", "金融卡", "刷卡", "健保卡", "護照", "护照", "駕照", "身分證", "身份證", "身份证", "居留證", "車牌", "保單", "病歷", "病历", "序號",
    "門禁", "解鎖", "開門", "後門", "大門", "鐵門", "側門", "門鎖", "電子鎖", "鑰匙盒", "鑰匙箱", "置物櫃", "儲物櫃", "行李箱", "保險箱", "保險櫃", "警報", "設防",
    "驗證器", "兩步驟", "二步驟", "兩階段", "雙重驗證", "雙因素", "2FA",
    "login", "logins", "signin", "account", "acct", "username", "userid", "card", "serial", "license", "licence", "passport", "wallet", "locker", "keypad",
    "session", "sessionid", "cookie", "cookies", "token", "tokens", "key", "keys", "secret", "secrets", "webhook", "signature", "auth", "authorization", "recovery", "mfa", "authenticator",
];
/// Before "key", "token" or "secret": then nothing else is meant.
const OF_A_SECRET: [&str; 12] = ["api", "access", "private", "secret", "ssh", "client", "auth", "refresh", "session", "encryption", "signing", "master"];

/// Whether the line ends in one of `TOPICS` and has no other hint. Some(true): it
/// is nothing else, but for a sign or a number ("1. 帳號").
fn about(c: &[char]) -> Option<bool> {
    // Most lines end in something else, and needn't be gone over.
    static ENDS: LazyLock<Begins> = LazyLock::new(|| Begins::new(TOPICS.iter().map(|w| &w[w.char_indices().next_back().map_or(0, |l| l.0)..])));
    let end = c.iter().rposition(|c| c.is_alphanumeric())? + 1;
    if !ENDS.may(c[end - 1]) || c.contains(&HOLE) {
        return None;
    }
    let hints = hints(c);
    let topic = |(from, to, hint): &(usize, usize, Hint)| {
        let name = text(&c[*from..*to]).to_lowercase();
        let key = ["key", "keys", "token", "tokens", "secret", "secrets"].contains(&name.as_str());
        // "setup key" is a hint of another kind than "key".
        let secret = key && (*hint != Hint::Key || text(&c[..*from]).to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).rfind(|w| !w.is_empty()).is_some_and(|w| OF_A_SECRET.iter().any(|o| w.ends_with(o))));
        !secret && TOPICS.iter().any(|w| w.eq_ignore_ascii_case(&name))
    };
    if hints.last()?.1 != end || !hints.iter().all(topic) {
        return None;
    }
    let other = |i: usize| c[i].is_alphabetic() && !DIGITS.contains(c[i]) && !hints.iter().any(|h| (h.0..h.1).contains(&i));
    Some(!(0..end).any(other))
}

/// A line that is hardly more than a value.
fn is_value(c: &[char], plain: bool) -> bool {
    if c.contains(&HOLE) || c.len() > 300 {
        return false;
    }
    let chinese = c.iter().filter(|c| c.is_alphanumeric() && !c.is_ascii()).count();
    let line = text(c);
    let words: Vec<&str> = line.split(|c: char| c.is_whitespace() || "|,;".contains(c)).map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric())).filter(|w| !w.is_empty()).collect();
    let said = words.iter().filter(|w| w.len() > 1 && w.chars().all(|c| c.is_ascii_alphabetic())).count();
    if chinese <= 8 && said <= 4 && is_private(c, true) {
        return true;
    }
    // "mapleleaf"
    let one: Vec<char> = words.first().map(|w| w.chars().collect()).unwrap_or_default();
    plain && chinese == 0 && words.len() == 1 && one.len() >= 6 && one.iter().all(char::is_ascii_graphic) && !harmless(&one, Kind::Password, &one, one.len())
}

/// What a word hints at decides what counts as its value.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hint {
    /// Tokens and keys are also counted and managed: only something mixed.
    Key,
    /// A plain number or word may be one, too.
    Number,
    /// Whatever is said of it.
    Private,
}

const HINTS: &[(&str, Hint)] = &[
    ("密碼", Hint::Number), ("密码", Hint::Number), ("口令", Hint::Number), ("帳密", Hint::Number), ("账密", Hint::Number), ("通行碼", Hint::Number), ("通關密語", Hint::Private), ("解鎖", Hint::Number), ("暗號", Hint::Private), ("開機碼", Hint::Number),
    ("帳號", Hint::Number), ("账号", Hint::Number), ("賬號", Hint::Number), ("帳戶", Hint::Number), ("账户", Hint::Number), ("戶頭", Hint::Number), ("使用者名稱", Hint::Number), ("卡號", Hint::Number), ("卡号", Hint::Number), ("信用卡", Hint::Number), ("提款卡", Hint::Number), ("金融卡", Hint::Number), ("刷卡", Hint::Number),
    ("安全碼", Hint::Number), ("驗證碼", Hint::Number), ("验证码", Hint::Number), ("備用碼", Hint::Number), ("復原碼", Hint::Number), ("救援碼", Hint::Number), ("恢復碼", Hint::Number), ("門禁", Hint::Number), ("保險箱", Hint::Number), ("保險櫃", Hint::Number), ("PIN碼", Hint::Number),
    ("護照", Hint::Private), ("护照", Hint::Private), ("身分證", Hint::Private), ("身份證", Hint::Private), ("身份证", Hint::Private), ("居留證", Hint::Private), ("健保卡", Hint::Private), ("駕照", Hint::Private), ("病歷", Hint::Private), ("病历", Hint::Private), ("車牌", Hint::Private), ("保單", Hint::Private),
    ("微信號", Hint::Private), ("微信号", Hint::Private), ("住址", Hint::Private), ("住處", Hint::Private), ("收件地址", Hint::Private), ("通訊地址", Hint::Private), ("戶籍", Hint::Private), ("地址", Hint::Number),
    ("登入", Hint::Key), ("登录", Hint::Key), ("金鑰", Hint::Key), ("金钥", Hint::Key), ("密鑰", Hint::Key), ("密钥", Hint::Key), ("私鑰", Hint::Key), ("權杖", Hint::Key), ("憑證", Hint::Key), ("令牌", Hint::Key), ("存取碼", Hint::Key), ("授權碼", Hint::Number), ("授權序號", Hint::Number), ("序號", Hint::Number), ("啟用碼", Hint::Number),
    ("兩步驟", Hint::Number), ("二步驟", Hint::Number), ("兩階段", Hint::Number), ("雙重驗證", Hint::Number), ("雙因素", Hint::Number), ("驗證器", Hint::Number), ("設定碼", Hint::Number), ("設定金鑰", Hint::Number), ("2FA", Hint::Number),
    ("備援碼", Hint::Number), ("備份碼", Hint::Number), ("備用代碼", Hint::Number), ("復原代碼", Hint::Number), ("救援代碼", Hint::Number), ("一次性代碼", Hint::Number),
    ("開門", Hint::Number), ("後門", Hint::Number), ("大門", Hint::Number), ("鐵門", Hint::Number), ("側門", Hint::Number), ("門鎖", Hint::Number), ("電子鎖", Hint::Number), ("密碼鎖", Hint::Number), ("鑰匙盒", Hint::Number), ("鑰匙箱", Hint::Number), ("緊急聯絡人", Hint::Private), ("緊急連絡人", Hint::Private), ("紧急联系人", Hint::Private), ("置物櫃", Hint::Number), ("儲物櫃", Hint::Number), ("行李箱", Hint::Number), ("警報", Hint::Number), ("設防", Hint::Number),
    ("助記詞", Hint::Private), ("助记词", Hint::Private), ("註記詞", Hint::Private), ("恢復詞", Hint::Private), ("復原詞", Hint::Private), ("種子短語", Hint::Private), ("恢復短語", Hint::Private),
];

/// Pieces of names: "keystorePassword", "X-Api-Key", "RECOVERY_CODES".
const NAMES: &[(&str, Hint)] = &[
    ("password", Hint::Number), ("passwords", Hint::Number), ("passwd", Hint::Number), ("pwd", Hint::Number), ("pw", Hint::Number), ("passphrase", Hint::Number), ("passcode", Hint::Number), ("passcodes", Hint::Number), ("pin", Hint::Number), ("puk", Hint::Number), ("otp", Hint::Number), ("totp", Hint::Number),
    ("account", Hint::Number), ("acct", Hint::Number), ("username", Hint::Number), ("userid", Hint::Number), ("card", Hint::Number), ("cvv", Hint::Number), ("cvc", Hint::Number), ("iban", Hint::Number), ("ssn", Hint::Number), ("serial", Hint::Number), ("license", Hint::Number), ("licence", Hint::Number), ("recovery", Hint::Number),
    ("passport", Hint::Private), ("mnemonic", Hint::Private), ("seed", Hint::Key), ("wallet", Hint::Key),
    ("login", Hint::Key), ("logins", Hint::Key), ("signin", Hint::Key), ("token", Hint::Key), ("tokens", Hint::Key), ("key", Hint::Key), ("keys", Hint::Key), ("apikey", Hint::Key), ("secret", Hint::Key), ("secrets", Hint::Key), ("credential", Hint::Key), ("credentials", Hint::Key), ("creds", Hint::Key),
    ("bearer", Hint::Key), ("auth", Hint::Key), ("authorization", Hint::Key), ("session", Hint::Key), ("sessionid", Hint::Key), ("cookie", Hint::Key), ("cookies", Hint::Key), ("webhook", Hint::Key), ("signature", Hint::Key), ("identified", Hint::Key), ("ssid", Hint::Number), ("mfa", Hint::Number), ("authenticator", Hint::Number), ("keypad", Hint::Number), ("locker", Hint::Number),
];

/// The letters that some words begin with, either way they are written: most
/// letters of a text begin none, and needn't be held against each word.
struct Begins(Vec<u64>);

impl Begins {
    fn new<'a>(words: impl IntoIterator<Item = &'a str>) -> Begins {
        let mut bits = vec![0; 1024];
        for c in words.into_iter().filter_map(|w| w.chars().next()).flat_map(|c| [c.to_ascii_lowercase(), c.to_ascii_uppercase()]) {
            bits[c as usize / 64 % 1024] |= 1 << (c as usize % 64);
        }
        Begins(bits)
    }

    fn may(&self, c: char) -> bool {
        self.0[c as usize / 64 % 1024] >> (c as usize % 64) & 1 == 1
    }
}

/// Where the line hints at something, in order.
fn hints(c: &[char]) -> Vec<(usize, usize, Hint)> {
    static BEGINS: LazyLock<Begins> = LazyLock::new(|| Begins::new(HINTS.iter().map(|h| h.0)));
    let mut out = vec![];
    for i in (0..c.len()).filter(|i| (!c[*i].is_ascii() || c[*i] == '2') && BEGINS.may(c[*i])) {
        // "三大門市" is no door.
        out.extend(HINTS.iter().find(|(w, _)| at(c, i, w) && !(w.ends_with('門') && c.get(i + w.chars().count()).is_some_and(|c| "市檻派診".contains(*c)))).map(|(w, h)| (i, i + w.chars().count(), *h)));
    }
    let mut i = 0;
    let mut before = false;
    // The word before it: "setup key", "door code".
    let mut last = String::new();
    while i < c.len() {
        if !c[i].is_ascii_alphabetic() {
            before &= c[i] == ' ' || c[i] == '_';
            if !" _-".contains(c[i]) {
                last.clear();
            }
            i += 1;
            continue;
        }
        // One piece of a name: "keystore" and "Password", "API" and "KEY".
        let mut to = i + 1;
        while to < c.len() && c[to].is_ascii_alphabetic() && !(c[to].is_ascii_uppercase() && (c[to - 1].is_ascii_lowercase() || c.get(to + 1).is_some_and(char::is_ascii_lowercase))) {
            to += 1;
        }
        // "line id", "LINE 的 ID", "wechat": the names of chats.
        let chat = ["line", "wechat", "telegram", "skype", "whatsapp", "discord"];
        if to - i <= 14 {
            let w = text(&c[i..to]).to_lowercase();
            let hint = NAMES.iter().find(|(n, _)| *n == w).map(|n| n.1).or_else(|| ["password", "passwd"].iter().any(|e| w.ends_with(e)).then_some(Hint::Number)).or_else(|| ["token", "secret", "apikey"].iter().any(|e| w.ends_with(e)).then_some(Hint::Key));
            // "ID 是 …", "LINE ID"
            let id = w == "id" && (before || said(c, to).is_some());
            let code = ["code", "codes", "key", "combination", "combo", "seed"].contains(&w.as_str()) && ["backup", "recovery", "setup", "verification", "security", "access", "door", "gate", "garage", "alarm", "unlock", "entry", "safe", "locker", "activation", "invite", "scratch", "rescue", "authenticator"].contains(&last.as_str());
            let person = (w == "contact" || w == "contacts") && last == "emergency";
            let hint = if code { Some(Hint::Number) } else if person { Some(Hint::Private) } else { hint };
            out.extend(hint.or(id.then_some(Hint::Private)).map(|h| (i, to, h)));
            before = chat.contains(&w.as_str());
            last = w;
        }
        i = to;
    }
    out.sort_by_key(|h| h.0);
    out
}

/// Where the value begins that a sign or "is" after `to` announces.
fn said(c: &[char], to: usize) -> Option<usize> {
    let i = run_most(c, to, 12, |c| " \t*\"'`」』)]號号碼码".contains(c));
    let end = run_most(c, i, 9, |c| FILL.contains(c));
    let verb = has(&c[i..end], |c| VERBS.contains(*c));
    let i = if verb { end } else { i };
    let sign = run_most(c, i, 6, |c| ":=|→> \t".contains(c));
    let signed = has(&c[i..sign], |c| ":=|→".contains(*c));
    // setProperty("password", "…")
    let signed = signed || c[to..i].iter().any(|c| "\"'".contains(*c)) && c.get(i) == Some(&',');
    let sign = if c.get(i) == Some(&',') { i + 1 } else { sign };
    let is = !signed && at_any(c, i, "is ");
    let i = if is { i + 3 } else if signed { sign } else { i };
    let i = run_most(c, i, 9, |c| " \t*".contains(c) || OPEN.contains(c));
    ((verb || signed || is) && i < c.len()).then_some(i)
}

/// Words that say what somebody did about it.
const WORK: &[&str] = &[
    "流程", "改善", "管理", "導入", "制度", "政策", "專案", "重設", "系統", "優化", "整合", "遷移", "輪替", "設計", "改造", "架構", "更新", "自動化", "規範", "規則", "規定", "加密", "取代", "機制", "盤點", "稽核", "訓練", "權限", "負責", "協助", "上線", "開發", "功能", "模組", "頁面", "團隊", "強度", "長度", "升級", "保護", "申請", "服務", "分析", "行銷", "大家", "請洽", "沒有", "不要", "忘記",
];

fn of_work(v: &[char]) -> bool {
    WORK.iter().any(|w| (0..v.len()).any(|i| at(v, i, w)))
}

/// English words that begin what is said about it.
fn of_english_work(w: &str) -> bool {
    ["reset", "flow", "policy", "policies", "manager", "management", "rotation", "migration", "redesign", "expiry", "audit", "team", "system", "service", "support", "process", "storage", "strength", "the", "a", "an", "to", "for", "not", "no", "every", "must", "should", "design", "review", "users"].contains(&w)
}

/// The line hints at something that comes below it. Some(true): it may as well
/// be work that is told of below ("改善登入流程：").
fn announces(c: &[char]) -> Option<bool> {
    let end = c.iter().rposition(|c| !c.is_whitespace() && !"*`_".contains(*c)).map_or(0, |i| i + 1);
    if c.contains(&HOLE) {
        return None;
    }
    let hints = hints(&c[..end]);
    let last = hints.last()?;
    // A heading: hardly more than the hint, and nothing after it.
    let count = |v: &[char]| v.iter().filter(|c| c.is_alphanumeric()).count();
    if c[end - 1] == ':' {
        return Some(count(&c[last.1..end]) > 0 && ["流程", "改善", "導入", "制度", "優化", "負責"].iter().any(|w| (0..end).any(|i| at(c, i, w))));
    }
    let heading = count(&c[last.1..end]) == 0 && !".!?。！？，,;-".contains(c[end - 1]) && count(&c[..last.0]) <= 12 && !of_work(&c[..end]) && c[..end].iter().filter(|c| **c == ' ').count() <= 4;
    heading.then_some(false)
}

/// Whether a line may tell something secret or private. `below`: one above it
/// hints at that.
fn is_private(c: &[char], below: bool) -> bool {
    if !has(c, |c| c.is_alphanumeric()) {
        return false;
    }
    let hints = hints(c);
    let numbers = below || hints.iter().any(|h| h.2 != Hint::Key);
    // A version or a checksum isn't one.
    let sum = {
        let l = text(c).to_lowercase();
        ["commit", "sha256", "sha1", "sha512", "md5", "checksum", "revision", "雜湊"].iter().any(|w| l.contains(w))
    };
    let word = |c: char| c.is_ascii_graphic() && !"\"'`,;|()[]{}<>=:".contains(c);
    let mut i = 0;
    let mut groups = 0;
    while i < c.len() {
        let to = run(c, i, word);
        if to == i {
            i += 1;
            continue;
        }
        let v = &c[i..to];
        let (from, next) = (i, to);
        i = to;
        // The rest of an address on the web: `signed` looks at it.
        if at(c, next, "://") {
            i = run(c, next, |c| c.is_ascii_graphic() && !"\"'`<>|".contains(c));
            continue;
        }
        // "QX7P2 - M9KD4 - 8RTW6"
        // With a hint, letters alone will do: "KRUG EIDU MFRA GGZT".
        groups = if v.len() >= 4 && has(v, char::is_ascii_uppercase) && (below || !hints.is_empty() && v.len() <= 8 || has(v, char::is_ascii_digit)) && v.iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) { groups + 1 } else if v == ['-'] { groups } else { 0 };
        if groups >= 3 || v.len() <= 300 && !(sum && v.iter().all(char::is_ascii_hexdigit)) && odd(v, below || !hints.is_empty(), numbers, c, from, next) || v.len() > 300 && !wordy(&v[..300]) {
            return true;
        }
    }
    // ConvertTo-SecureString "x"
    let quote = c.iter().rposition(|c| "\"'".contains(*c)).unwrap_or(0);
    let secure = (0..quote).any(|i| at_any(c, i, "securestring"));
    if secure || card(c) || address(c) || credentials(c) || signed(c) || turns(c) || person::health(c) || person::family(c) {
        return true;
    }
    hints.iter().any(|(from, to, hint)| {
        // CREATE USER … IDENTIFIED BY 'x'
        let name = &c[*from..*to];
        if at_any(name, 0, "identified") {
            return has(&c[*to..], |c| "\"'".contains(*c));
        }
        // "助記詞先記在這：…", too.
        let later = || {
            let end = run_most(c, *to, 12, |c| c != ':' && c != '\n');
            let work = of_work(&c[*to..end]) || text(&c[*to..end]).to_lowercase().split(' ').any(|w| !w.is_empty() && of_english_work(w));
            (c.get(end) == Some(&':') && !work).then(|| run_most(c, end + 1, 9, |c| c == ' ' || OPEN.contains(c))).filter(|i| *i < c.len())
        };
        let Some(i) = said(c, *to).or_else(later) else { return false };
        let end = run_most(c, i, 80, |c| c.is_ascii_graphic() && !"\"'`,;|".contains(c));
        if end == i {
            // Said in Chinese: "密碼：阿嬤的生日".
            let end = run_most(c, i, 40, |c| c.is_alphanumeric());
            return *hint != Hint::Key && end > i && (*hint == Hint::Private || end - i <= 8) && !of_work(&c[*to..end]) && self::hints(&c[i..end]).is_empty();
        }
        if *hint == Hint::Key && !at_any(name, 0, "login") {
            return false;
        }
        let v = &c[i..end];
        let next = run_most(c, end, 9, blank);
        let last = c.get(next).is_none_or(|c| !c.is_ascii_alphanumeric());
        let letters = v.iter().filter(|c| c.is_ascii_alphabetic()).count();
        // A password may have spaces: "password: maple leaf 9".
        let line: Vec<String> = text(&c[i..run_most(c, i, 60, |c| c.is_ascii())]).to_lowercase().split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string()).collect();
        let last = last || ["pass", "pw", "密碼", "密码", "口令", "帳密"].iter().any(|w| at_any(name, 0, w)) && has(&c[*to..i], |c| ":=".contains(*c)) && line.len() <= 6 && !of_work(&c[i..run_most(c, i, 60, |_| true)]) && !line.iter().any(|w| of_english_work(w) || harmless(&w.chars().collect::<Vec<_>>(), Kind::Password, c, end));
        letters >= 3 && (last || *hint == Hint::Private) && !harmless(v, Kind::Password, c, end) && !of_english_work(&text(v).to_lowercase())
    })
}

/// "admin:secret@localhost", without a scheme. E-mail addresses are gone.
fn credentials(c: &[char]) -> bool {
    (1..c.len()).filter(|i| c[*i] == '@').any(|i| {
        let from = (i.saturating_sub(80)..i).rev().take_while(|j| c[*j].is_ascii_graphic() && !"\"'`".contains(c[*j])).last().unwrap_or(i);
        c.get(i + 1).is_some_and(char::is_ascii_alphanumeric) && c[from..i].iter().position(|c| *c == ':').is_some_and(|n| n > 0 && from + n + 1 < i && !at(c, from + n, "://") && c[from..from + n].iter().all(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)))
    })
}

/// An address on the web that lets in whoever has it: "…?sig=…".
fn signed(c: &[char]) -> bool {
    let mut i = 0;
    while i < c.len() {
        let to = run(c, i, |c| (c.is_ascii_graphic() || c == HOLE) && !"\"'`<>|".contains(c));
        if to == i {
            i += 1;
            continue;
        }
        let v = &c[i..to];
        i = to;
        let Some(q) = v.iter().position(|c| "?#".contains(*c)).filter(|q| has(&v[..*q], |c| "./".contains(*c))) else { continue };
        let query = text(&v[q + 1..]).replace("\\u0026", "&");
        if query.split(['&', ';', '?', '#']).filter_map(|p| p.split_once('=')).any(|(name, value)| opens(name, value)) {
            return true;
        }
    }
    false
}

/// Whether a part of an address is a key by its name or its looks.
fn opens(name: &str, value: &str) -> bool {
    let value = value.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    if value.is_empty() {
        return false;
    }
    let small = name.to_lowercase().replace("%5b", "_").replace("%5d", "");
    let joined: String = small.chars().filter(char::is_ascii_alphanumeric).collect();
    let part = |w: &[&str]| small.split(|c: char| !c.is_ascii_alphanumeric()).any(|p| w.contains(&p));
    let named = part(&["sig", "key", "auth", "pwd", "passwd", "pass", "jwt", "otp", "session", "sid"]) || ["token", "secret", "password", "signature", "apikey", "accesskey", "authkey", "authcode", "credential", "xamz", "xgoog", "sessionid"].iter().any(|w| joined.contains(w));
    // "Zx81kQ1pWm42Lr7TvB"
    let random = value.split(|c: char| !c.is_ascii_alphanumeric()).any(|p| p.len() >= 12 && p.bytes().any(|c| c.is_ascii_digit()) && p.bytes().any(|c| c.is_ascii_alphabetic()));
    named || joined == "code" || random
}

/// How a lock is turned: two numbers or more after it that count nothing.
fn turns(c: &[char]) -> bool {
    const LOCKS: [&str; 16] = ["保險箱", "保險櫃", "密碼鎖", "號碼鎖", "電子鎖", "門鎖", "鎖頭", "鐵門", "行李箱", "密碼箱", "置物櫃", "儲物櫃", "鑰匙盒", "padlock", "combination", "safe"];
    let l = text(c).to_lowercase();
    let word = |i: usize, w: &str| !w.is_ascii() || !(i > 0 && c[i - 1].is_ascii_alphabetic()) && !c.get(i + w.len()).is_some_and(char::is_ascii_alphabetic);
    if ["尺寸", "吋"].iter().any(|w| l.contains(w)) || !LOCKS.iter().any(|w| l.contains(w)) {
        return false;
    }
    let Some(from) = (0..c.len()).find_map(|i| LOCKS.iter().find(|w| at_any(c, i, w) && word(i, w)).map(|w| i + w.chars().count())) else { return false };
    let (mut i, mut n) = (from, 0);
    while i < c.len() {
        let to = run(c, i, |c| c.is_ascii_digit());
        if to == i {
            i += 1;
            continue;
        }
        let v = text(&c[i..to]);
        let year = v.len() == 4 && (v.starts_with("19") || v.starts_with("20"));
        // "35 處", "20%", "3 years", "v2", "12,500"
        let next = run_most(c, to, 3, blank);
        let after = text(&c[next..run_most(c, next, 12, |c| c.is_ascii_alphabetic())]).to_lowercase();
        let turn = after.is_empty() || ["left", "right", "then", "and", "to", "clockwise", "counterclockwise", "cw", "ccw", "l", "r", "turn", "turns", "again"].contains(&after.as_str());
        let counts = c.get(next).is_some_and(|c| "%個处處台臺件組套國億萬元人間支款座家天週店次年月日倍道坪戶".contains(*c));
        let part = i > 0 && (c[i - 1].is_ascii_alphabetic() || c[i - 1] == '.') || thousands(c, i, to);
        n += usize::from(v.len() <= 4 && !year && turn && !counts && !part);
        i = to;
    }
    n >= 2
}

/// The number of a payment card: its last digit fits the others.
fn card(c: &[char]) -> bool {
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let mut digits = vec![];
        let mut j = i;
        while j < c.len() && (c[j].is_ascii_digit() || " -".contains(c[j]) && c[j - 1].is_ascii_digit()) {
            digits.extend(c[j].to_digit(10));
            j += 1;
        }
        let sum: u32 = digits.iter().rev().enumerate().map(|(n, d)| if n % 2 == 0 { *d } else { d * 2 / 10 + d * 2 % 10 }).sum();
        if (13..=19).contains(&digits.len()) && sum % 10 == 0 && digits.iter().any(|d| *d != digits[0]) {
            return true;
        }
        i = j;
    }
    false
}

/// A street and a number, without any label.
fn address(c: &[char]) -> bool {
    let number = |c: &char| c.is_ascii_digit() || "一二三四五六七八九十百".contains(*c);
    let chinese = (0..c.len()).filter(|i| "路街道巷弄".contains(c[*i])).any(|i| {
        let near = &c[i + 1..c.len().min(i + 24)];
        near.iter().position(|c| "號号".contains(*c)).is_some_and(|n| near[..n].iter().rfind(|c| **c != ' ').is_some_and(number) && near[..n].iter().all(|c| number(c) || "段巷弄之-~ 路街".contains(*c)))
    });
    const STREETS: [&str; 16] = ["street", "st", "road", "rd", "avenue", "ave", "boulevard", "blvd", "lane", "ln", "drive", "dr", "court", "ct", "highway", "hwy"];
    chinese || {
        // "221 Baker Street"
        let l = text(c);
        let words: Vec<&str> = l.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
        words.iter().enumerate().any(|(n, w)| STREETS.contains(&w.to_lowercase().as_str()) && w.starts_with(|c: char| c.is_ascii_uppercase()) && (1..=4).any(|k| n > k && words[n - k..n].iter().all(|w| w.starts_with(|c: char| c.is_ascii_uppercase())) && words[n - k - 1].starts_with(|c: char| c.is_ascii_digit()) && words[n - k - 1].len() <= 6))
    }
}

/// Things people write with letters and digits, or their beginning.
const PRODUCTS: &[&str] = &[
    "iphone", "ipad", "ios", "macos", "macbook", "imac", "galaxy", "pixel", "windows", "win", "office", "python", "php", "java", "ubuntu", "android", "chatgpt", "gpt", "claude", "gemini", "llama", "qwen", "rtx", "gtx", "ryzen", "thinkpad", "computex", "ces", "http", "ipv", "utf", "web", "vue", "react", "angular", "bootstrap", "log", "neo", "auth", "mobile", "kinesis", "route", "playstation", "xbox", "type", "phase", "level", "tier", "gate", "sprint", "stage", "version", "ver", "top", "covid", "mp", "excel", "sap", "oracle", "sql", "db", "ga", "h", "x", "p",
];
const UNITS: &[&str] = &[
    "k", "m", "b", "gb", "mb", "tb", "kb", "pb", "gib", "mib", "ms", "us", "ns", "s", "sec", "secs", "min", "mins", "h", "hr", "hrs", "d", "day", "days", "wk", "wks", "mo", "yr", "yrs", "fps", "hz", "khz", "mhz", "ghz", "px", "pt", "rem", "em", "dpi", "ppi", "mm", "cm", "km", "nm", "um", "kg", "g", "mg", "lb", "lbs", "oz", "ml", "l", "w", "kw", "kwh", "wh", "mah", "v", "db",
    "kbps", "mbps", "gbps", "rpm", "rps", "qps", "tps", "x", "th", "st", "nd", "rd", "am", "pm", "p", "i", "c", "f", "ntd", "usd", "twd", "pcs", "ppl", "pp", "bps", "bit", "bits", "byte", "bytes", "inch", "in", "ft", "million", "billion", "times", "people", "users", "months", "weeks", "years", "hours", "minutes", "seconds", "way", "in1", "on1",
];

/// Whether a word looks like gibberish. `hinted`: the line hints at a secret,
/// so less is enough; `numbers`: a plain number may be one.
fn odd(v: &[char], hinted: bool, numbers: bool, line: &[char], from: usize, to: usize) -> bool {
    let trim = |c: &char| ".!?*#~_-/\\+&%$@^".contains(*c);
    let Some(a) = v.iter().position(|c| !trim(c)) else { return false };
    let b = v.iter().rposition(|c| !trim(c)).map_or(a, |b| b + 1);
    let t = &v[a..b];
    if t.len() < if hinted { 3 } else { 5 } {
        return false;
    }
    let (from, to) = (from + a, to - (v.len() - b));
    let s = text(t);
    // A colour, a sum of money, a length, a technique, a handle.
    let before = from.checked_sub(1).map(|i| line[i]);
    if before == Some('#') && [3, 6, 8].contains(&t.len()) && t.iter().all(char::is_ascii_hexdigit) || before == Some('$') || length(&s, line, to) || known(&s, Kind::Counted) && !(numbers && t.len() > 6) || known(&s, Kind::Password) {
        return false;
    }
    if let Some(n) = s.find('$') && n <= 3 && s[n + 1..].chars().all(|c| c.is_ascii_digit() || ".kKmMbB".contains(c)) {
        return false;
    }
    let (digit, letter) = (has(t, char::is_ascii_digit), has(t, char::is_ascii_alphabetic));
    // These are words.
    let s = ["R&D", "Q&A", "P&L", "M&A", "S&OP"].iter().fold(s, |s, w| s.replace(w, ""));
    let plain = PLAIN.iter().any(|(_, is)| is(&s));
    // "Tq9!vm": signs inside of a word.
    let signs = t.windows(3).any(|w| "!@#$%^*".contains(w[1]) && w[0].is_ascii_alphanumeric() && w[2].is_ascii_alphanumeric());
    if signs && !plain && letter && t.len() >= 6 && (digit || hinted && !s.contains('/')) && !s.contains('\\') {
        return true;
    }
    if !digit {
        return false;
    }
    // Letters, digits and signs together: one, unless it plainly is something
    // else. A sign at the end counts, too: "Summer2026!".
    let ends = v[b..].iter().any(|c| "!@#$%^&*?".contains(*c));
    if letter && (ends || s.contains(|c: char| !c.is_ascii_alphanumeric())) {
        if !plain {
            return true;
        }
        if !hinted {
            return false;
        }
    }
    let pieces: Vec<&str> = s.split(|c: char| !c.is_ascii_alphanumeric()).filter(|p| !p.is_empty()).collect();
    let all = |p: &str, f: fn(&char) -> bool| p.chars().all(|c| f(&c));
    let year = |p: &str| p.len() == 4 && (p.starts_with("19") || p.starts_with("20"));
    let numeric: Vec<&&str> = pieces.iter().filter(|p| all(p, char::is_ascii_digit)).collect();
    let words = pieces.iter().filter(|p| p.len() >= 3 && all(p, char::is_ascii_alphabetic) && !all(p, char::is_ascii_uppercase)).count();
    if pieces.iter().any(|p| mixed(p, hinted)) {
        return true;
    }
    if !letter {
        // Also "0123-456-789012", but no date, version or size.
        let date = pieces.len() >= 2 && (year(pieces[0]) || pieces.len() == 3 && year(pieces[2])) && pieces.iter().skip(1).all(|p| p.len() <= 2 || year(p)) || pieces.iter().all(|p| p.len() <= 2);
        let digits: usize = numeric.iter().map(|p| p.len()).sum();
        let grouped = thousands(line, from, to);
        // "312456789.2031" are two numbers, "3.14159265" is one.
        let dotted = s.contains('.') && !pieces[..pieces.len() - 1].iter().any(|p| p.len() >= 7);
        return numbers && digits >= if t.len() == digits { 4 } else { 6 } && !date && !year(&s) && !dotted && !grouped && !s.contains('/') || numbers && t.len() == 3 && code(line, from) || numbers && digits >= 3 && !(year(&s) && line.get(run_most(line, to, 3, blank)).is_some_and(|c| "年到至".contains(*c))) && lock(line, from);
    }
    // "amber-Tiger-6620", "winter_5521", "MR-7782913"
    let long = |n: usize| numeric.iter().any(|p| p.len() >= n && !year(p));
    let last = pieces.last().is_some_and(|p| all(p, char::is_ascii_digit));
    words >= 2 && last && long(2) || words >= 1 && last && long(3) || numbers && long(4)
}

/// "1,200,000": one to three digits and then only groups of three. A plain
/// "," after a number says nothing: "312456789，2031 年到期".
fn thousands(line: &[char], from: usize, to: usize) -> bool {
    let of = |c: &char| c.is_ascii_digit() || *c == ',';
    let a = (from.saturating_sub(24)..from).rev().take_while(|i| of(&line[*i])).last().unwrap_or(from);
    let b = run_most(line, to, 24, |c| of(&c));
    let whole = text(&line[a..b]);
    let mut groups = whole.trim_matches(',').split(',');
    groups.next().is_some_and(|g| (1..=3).contains(&g.len())) && {
        let rest: Vec<&str> = groups.collect();
        !rest.is_empty() && rest.iter().all(|g| g.len() == 3)
    }
}

/// "保險箱左三圈 8-24-61" is no date.
fn lock(line: &[char], from: usize) -> bool {
    let before = text(&line[from.saturating_sub(16)..from]).to_lowercase();
    ["保險", "鎖", "櫃", "箱", "鐵門", "safe", "lock", "combination"].iter().any(|w| before.contains(w))
}

type Is = fn(&str) -> bool;

/// What has letters, digits and signs together and is no secret. Everything
/// else that has goes, so each needs a test.
const PLAIN: [(&str, Is); 8] = [
    ("a date or time", is_date),
    ("a version", is_version),
    ("a product, model, course or standard", is_model),
    ("a technique", is_technique),
    ("an amount or a measure", is_amount),
    ("a file", is_file),
    ("a folder or an address on the web", is_path),
    ("a short number after one word", is_numbered),
];

fn pieces(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_ascii_alphanumeric()).filter(|p| !p.is_empty()).collect()
}

fn digits(p: &str) -> bool {
    p.bytes().all(|c| c.is_ascii_digit())
}

fn alphabetic(p: &str) -> bool {
    p.bytes().all(|c| c.is_ascii_alphabetic())
}

/// Only these signs, besides letters and digits.
fn only(s: &str, signs: &str) -> bool {
    s.chars().all(|c| c.is_ascii_alphanumeric() || signs.contains(c))
}

/// "2026-Q3", "FY26-Q4", "12-Mar-2026", "TW-2026-Q3"
fn is_date(s: &str) -> bool {
    let p = pieces(s);
    let year = |p: &str| p.len() == 4 && digits(p) && (p.starts_with("19") || p.starts_with("20"));
    let part = |p: &str| {
        let small = p.to_lowercase();
        let after = |of: &[&str], most: usize| of.iter().any(|w| small.strip_prefix(w).is_some_and(|n| !n.is_empty() && n.len() <= most && digits(n)));
        after(&["q", "h", "w"], 2) || after(&["fy", "cy"], 4) || after(&["d"], 2) || MONTHS.iter().any(|m| small.starts_with(m)) && alphabetic(p) && p.len() <= 9 || year(p) || small.split('t').all(|n| n.len() <= 2 && digits(n)) || small.ends_with('z') && digits(&small[..small.len() - 1])
    };
    let place = p.iter().filter(|p| !part(p)).collect::<Vec<_>>();
    // "2025-Q4-Roadmap-Planning-Workshop"
    let quarter = |p: &str| p.len() == 2 && p.starts_with(['Q', 'H']) && digits(&p[1..]);
    if p.len() <= 6 && only(s, "-_") && p.iter().any(|p| year(p)) && p.iter().any(|p| quarter(p)) && p.iter().all(|p| year(p) || quarter(p) || alphabetic(p) && p.len() >= 2) {
        return true;
    }
    only(s, "-/._~'") && p.len() <= 6 && place.len() <= 1 && place.iter().all(|p| p.len() <= 4 && p.chars().all(|c| c.is_ascii_uppercase())) && p.iter().any(|p| part(p) && (year(p) || !digits(p)))
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// "v2.3.1-rc1", "Python-3.12", "user-account-v2"
fn is_version(s: &str) -> bool {
    let p = pieces(s);
    let begins = p.iter().take_while(|p| alphabetic(p) && !p.eq_ignore_ascii_case("v")).count();
    let number = |p: &str| p.len() <= 3 && digits(p);
    let v = |p: &str| p.strip_prefix(['v', 'V']).is_some_and(|n| !n.is_empty() && number(n));
    let Some(first) = p.get(begins) else { return false };
    // "2026.12.27-beta"
    let year = |p: &str| p.len() == 4 && digits(p) && p.starts_with("20");
    let numbers = p[begins + 1..].iter().take_while(|p| number(p)).count();
    let after = &p[begins + 1 + numbers..];
    const STAGES: [&str; 12] = ["alpha", "beta", "rc", "lts", "preview", "final", "dev", "m", "hotfix", "release", "stable", "b"];
    let stage = |p: &&str| number(p) || STAGES.contains(&p.to_lowercase().trim_end_matches(|c: char| c.is_ascii_digit()));
    let dotted = s.contains('.') && numbers >= 1;
    only(s, ".-_+") && begins <= 3 && (v(first) || (number(first) || year(first)) && dotted) && after.len() <= 3 && after.iter().all(stage) && (begins == 0 || p[..begins].iter().all(|p| p.len() >= 2))
}

/// "WH-1000XM5", "SAA-C03", "ISO/IEC27001", "gpt-4o-mini", "B2B/B2C"
fn is_model(s: &str) -> bool {
    let p = pieces(s);
    let number = |p: &str| p.chars().filter(char::is_ascii_digit).count();
    let small = p.first().map(|p| p.to_lowercase()).unwrap_or_default();
    let name = small.trim_end_matches(|c: char| c.is_ascii_digit());
    // By the name it begins with.
    if name.len() >= 3 && PRODUCTS.contains(&name) && only(s, "-_./ ") && p.len() <= 5 && p.iter().all(|p| alphabetic(p) || number(p) <= 4 && p.len() - number(p) <= 2 || p.to_lowercase().starts_with(name)) {
        return true;
    }
    let short = |p: &&str| p.len() <= 3 && number(p) == 1 && p.starts_with(|c: char| c.is_ascii_uppercase());
    let code = p.iter().all(|p| p.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()));
    // "LOGI-MXKeys-S-2024-TW": with a brand's and a country's letters.
    let capitals = p.iter().filter(|p| p.len() >= 2 && p.bytes().all(|c| c.is_ascii_uppercase())).count();
    if capitals >= 2 && only(s, "-_") && p.iter().all(|p| alphabetic(p) || short(p) || p.len() == 4 && digits(p) && p.starts_with("20")) {
        return true;
    }
    // "PROJ-482": letters first, and few of both.
    only(s, "-/") && (p.len() <= 4 && p.iter().all(short) && p.iter().all(|p| p.ends_with(|c: char| c.is_ascii_uppercase())) || code && p.len() <= 3 && p[0].len() <= 5 && p[0].starts_with(|c: char| c.is_ascii_uppercase()) && s.len() <= 14 && p.iter().filter(|p| number(p) > 0).count() == 1 && p.iter().map(|p| number(p)).sum::<usize>() <= 5)
}

/// "AES-256-GCM", "HTTP/2", "C++17", "S&P500"
fn is_technique(s: &str) -> bool {
    const NAMES: [&str; 22] = ["c++", "c#", "f#", "s&p", "http/", "tls", "ssl", "oauth", "usb", "wi-fi", "wifi", "web", "ipv", "es", "utf-", "sha-", "802.", "ie", "bluetooth", "cat.", "hdmi", "pcie"];
    let small = s.to_lowercase();
    known(s, Kind::Password) || NAMES.iter().any(|n| small.strip_prefix(n).is_some_and(|r| r.len() <= 6 && r.trim_start_matches('-').chars().all(|c| c.is_ascii_digit() || ".abcegnx".contains(c)) && r.chars().filter(char::is_ascii_digit).count() <= 4))
}

/// "US$1200", "1.5x-2x", "p95/p99", "10K+", "4K/60fps"
fn is_amount(s: &str) -> bool {
    const MONEY: [&str; 14] = ["us", "nt", "hk", "a", "s", "ca", "usd", "ntd", "twd", "eur", "jpy", "rmb", "cny", "gbp"];
    let unit = |p: &str| UNITS.contains(&p) || ["day", "week", "month", "year", "hour", "user", "person", "night", "unit", "bn", "mn", "bed", "seat", "star", "table", "course", "member", "step", "point", "page", "credit"].contains(&p);
    only(s, "$.,-~/+%") && pieces(s).iter().all(|p| {
        let small = p.to_lowercase();
        let after = small.trim_start_matches(|c: char| c.is_ascii_digit());
        digits(p) || (MONEY.contains(&small.as_str()) && s.contains('$')) || unit(after) || small.strip_prefix('p').is_some_and(|n| ["50", "75", "90", "95", "99", "999"].contains(&n))
    })
}

/// "2026Q4_TW_sellthrough_v2_final.xlsx"
fn is_file(s: &str) -> bool {
    const KINDS: [&str; 48] = [
        "md", "txt", "pdf", "doc", "docx", "xls", "xlsx", "csv", "tsv", "ppt", "pptx", "key", "numbers", "pages", "png", "jpg", "jpeg", "gif", "svg", "psd", "ai", "mp3", "mp4", "mov", "wav", "zip", "gz", "json", "yaml", "yml", "toml", "xml", "html", "css", "js", "ts", "tsx", "jsx", "py", "rs", "go", "swift", "java", "kt", "rb", "php", "sh", "sql",
    ];
    only(s, "-_.") && s.rsplit_once('.').is_some_and(|(name, kind)| name.len() >= 2 && KINDS.contains(&kind.to_lowercase().as_str())) && !pieces(s).iter().any(|p| p.len() >= 10 && mixed(p, false))
}

/// "github.com/team/repo2", "src/app2/main.rs"
fn is_path(s: &str) -> bool {
    const ENDS: [&str; 22] = ["com", "org", "net", "io", "dev", "tw", "ai", "app", "co", "gov", "edu", "me", "cn", "jp", "hk", "sg", "uk", "de", "info", "local", "cloud", "tv"];
    let host = s.split('/').next().unwrap_or_default();
    let site = host.contains('.') && host.rsplit('.').next().is_some_and(|e| ENDS.contains(&e.to_lowercase().as_str()));
    let folders = s.contains('/') && s.split('/').filter(|p| p.len() >= 3 && p.chars().filter(char::is_ascii_alphabetic).count() >= 3).count() >= 2;
    (site && only(s, "-_./#?&%+~") || folders && only(s, "-_./~")) && !pieces(s).iter().any(|p| mixed(p, false))
}

/// "sprint-42", "COVID-19", "PR#4821"
fn is_numbered(s: &str) -> bool {
    let p = pieces(s);
    let ticket = p.len() == 2 && ["pr", "issue", "ticket", "no", "case", "bug", "mr", "task", "epic"].contains(&p[0].to_lowercase().as_str());
    p.len() == 2 && p[0].len() >= 2 && alphabetic(p[0]) && digits(p[1]) && s.len() == p[0].len() + p[1].len() + 1 && (p[1].len() <= 2 && only(s, "-_/#.") || ticket && p[1].len() <= 6)
}

/// "CVV 372": three digits are enough after these.
fn code(line: &[char], from: usize) -> bool {
    let before = text(&line[from.saturating_sub(12)..from]).to_lowercase();
    ["cvv", "cvc", "安全碼", "末三碼", "pin"].iter().any(|w| before.contains(w))
}

/// Letters and digits in one word that aren't a common way to write.
fn mixed(p: &str, hinted: bool) -> bool {
    let digits = p.chars().filter(char::is_ascii_digit).count();
    if p.len() < if hinted { 4 } else { 6 } || digits == 0 || digits == p.len() {
        return false;
    }
    let small = p.to_lowercase();
    let head = small.trim_end_matches(|c: char| c.is_ascii_digit());
    let first = &small[..small.find(|c: char| c.is_ascii_digit()).unwrap_or(0)];
    let tail = small.trim_start_matches(|c: char| c.is_ascii_digit());
    let letters_only = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphabetic());
    let c: Vec<char> = p.chars().collect();
    // "16GB", "2nd", "1080p"; "3rdparty"
    if letters_only(tail) && (UNITS.contains(&tail) || small.len() - tail.len() == 1 && tail.len() >= 5 && wordy(&c)) {
        return false;
    }
    // "1920x1080", "24x7x365"
    if small.split('x').all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) {
        return false;
    }
    // "2026Q4", "FY27Q3", "20261227T1030"
    let letters: String = small.chars().filter(char::is_ascii_alphabetic).collect();
    if ["q", "h", "fy", "cy", "w", "fyq", "fyh", "t", "tz", "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].contains(&letters.as_str()) && digits <= 14 {
        return false;
    }
    if PRODUCTS.contains(&first) && p.len() <= 14 && digits <= if first.len() >= 3 { 4 } else { 3 } || first == "v" && letters_only(tail) {
        return false;
    }
    // "getUserAccountV2", "Project2026Final": the names of things.
    let parts = c.windows(2).filter(|w| w[0].is_ascii_lowercase() && w[1].is_ascii_uppercase() || w[0].is_ascii_digit() && w[1].is_ascii_alphabetic()).count();
    let named = !hinted || c.windows(2).any(|w| "vV".contains(w[0]) && w[1].is_ascii_digit());
    if named && wordy(&c) && parts >= 1 && digits <= if hinted { 2 } else { 4 } && !first.is_empty() && !p.ends_with(|c: char| c.is_ascii_digit()) || named && wordy(&c) && parts >= 2 && digits <= 2 {
        return false;
    }
    if letters_only(head) && head.len() >= 3 && p.len() - head.len() == 1 && wordy(&c) {
        return false;
    }
    // "Interview2026", but nobody hints at a password.
    if !hinted && letters_only(head) && head.len() >= 3 && wordy(&c[..head.len()]) && small[head.len()..].len() == 4 && ["19", "20"].iter().any(|y| small[head.len()..].starts_with(y)) {
        return false;
    }
    // "2026Budget"
    if !hinted && digits == 4 && small.starts_with("20") && letters_only(tail) && tail.len() >= 3 && wordy(&c) {
        return false;
    }
    // A model: "RTX4090", "WH1000XM5".
    let upper = p.chars().take_while(char::is_ascii_uppercase).count();
    let number = p[upper..].chars().take_while(char::is_ascii_digit).count();
    let rest = &p[upper + number..];
    let model = (1..=6).contains(&upper) && (1..=7).contains(&number) && rest.len() <= 4 && rest.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) && p.len() <= 12;
    !(model && (!hinted || rest.is_empty() && p.len() <= 5))
}

type Range = (usize, usize);

/// The text as the rules see it: full-width letters in their plain form, no
/// invisible ones, and a key that was broken over lines in one piece.
struct View {
    c: Vec<char>,
    /// With full-width signs, which end a value.
    real: Vec<char>,
    /// Where each is in the text.
    at: Vec<usize>,
}

impl View {
    fn new(text: &str) -> View {
        let mut v = View { c: vec![], real: vec![], at: vec![] };
        let all: Vec<char> = text.chars().collect();
        let hole = |i: usize| {
            if all[i] != '［' {
                return None;
            }
            let row: Vec<char> = ROW[0].chars().collect();
            if all[i..].starts_with(&row) {
                let end = run_most(&all, i + row.len(), 9, |c| c.is_ascii_digit());
                return (end > i + row.len() && at(&all, end, ROW[1])).then(|| end + ROW[1].chars().count());
            }
            let end =[&['［', '已', '移', '除'][..], &['［', '已', '遮']].iter().find(|w| all[i..].starts_with(w)).map(|w| i + w.len())?;
            let end = run(&all, end, |c| c == ' ' || c.is_ascii_digit());
            (all.get(end) == Some(&'］')).then_some(end + 1)
        };
        let mut i = 0;
        while i < all.len() {
            let real = all[i];
            if let Some(end) = hole(i) {
                v.push(HOLE, HOLE, i);
                // It ends where the hole ends.
                v.push(HOLE, HOLE, end - 1);
                i = end;
                continue;
            }
            if let Some(next) = joint(&all, i, v.c.last().copied()) {
                i = next;
                continue;
            }
            if !matches!(real, '\u{200d}' | '\u{fe00}'..='\u{fe0f}') {
                let plain = if ('\u{ff01}'..='\u{ff5e}').contains(&real) { char::from_u32(real as u32 - 0xfee0).unwrap_or(real) } else { real };
                v.push(plain, real, i);
            }
            i += 1;
        }
        v
    }

    fn push(&mut self, c: char, real: char, at: usize) {
        self.c.push(c);
        self.real.push(real);
        self.at.push(at);
    }
}

fn of_a_key(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_-+/=.".contains(c)
}

/// Where a key goes on that was broken over two lines at `i`.
fn joint(all: &[char], i: usize, before: Option<char>) -> Option<usize> {
    before.filter(|c| of_a_key(*c))?;
    // In a shell, with a space before it.
    let spaced = run_most(all, i, 4, blank);
    let i = if all.get(spaced) == Some(&'\\') { spaced } else { i };
    let cut = all[i] == '\\' && (i == 0 || !blank(all[i - 1]));
    let mut j = i + (all[i] == '\\') as usize;
    if all.get(j) == Some(&'\r') {
        j += 1;
    }
    if all.get(j) != Some(&'\n') {
        return None;
    }
    let next = run(all, j + 1, |c| " \t>".contains(c));
    let end = run(all, next, of_a_key);
    let whole = matches!(all.get(end), None | Some('\n' | '\r' | '\\' | '"' | '\''));
    let line = &all[next..end];
    // A line of its own that is no word, header or list.
    let of_it = line.len() >= 8 && line[0] != '-' && line.iter().any(char::is_ascii_digit) && !wordy(line) && !plain_number(line);
    (whole && line.len() >= 4 && (cut || of_it)).then_some(next)
}

fn at(c: &[char], i: usize, word: &str) -> bool {
    let mut n = i;
    word.chars().all(|w| {
        n += 1;
        c.get(n - 1) == Some(&w)
    })
}

/// The same, however it is written.
fn at_any(c: &[char], i: usize, word: &str) -> bool {
    word.chars().enumerate().all(|(n, w)| c.get(i + n).is_some_and(|c| c.eq_ignore_ascii_case(&w)))
}

/// Where the run of characters that are `ok` ends.
fn run(c: &[char], from: usize, ok: impl Fn(char) -> bool) -> usize {
    (from..c.len()).find(|i| tick() && !ok(c[*i])).unwrap_or(c.len())
}

/// Counts the letters that rules look at, for tests: seconds depend on what
/// else the Mac does. Always true.
fn tick() -> bool {
    #[cfg(test)]
    LOOKED_AT.set(LOOKED_AT.get() + 1);
    true
}

#[cfg(test)]
thread_local! {
    /// How often this thread really did `written`.
    pub static WRITTEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub static LOOKED_AT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The same, but not further than `most`.
fn run_most(c: &[char], from: usize, most: usize, ok: impl Fn(char) -> bool) -> usize {
    run(&c[..c.len().min(from + most)], from.min(c.len()), ok)
}

fn line_end(c: &[char], from: usize) -> usize {
    run(c, from, |c| c != '\n')
}

fn near(c: &[char], from: usize, ok: impl Fn(char) -> bool) -> usize {
    run_most(c, from, FAR, ok)
}

fn line_near(c: &[char], from: usize) -> usize {
    near(c, from, |c| c != '\n')
}

/// As far as rules look along a line: one that never ends takes no time.
const FAR: usize = 400;

/// The line's start, or as far as it matters.
fn line_start(c: &[char], i: usize) -> usize {
    (i.saturating_sub(FAR)..i).rev().find(|j| c[*j] == '\n').map_or(i.saturating_sub(FAR), |j| j + 1)
}

fn has(v: &[char], is: impl Fn(&char) -> bool) -> bool {
    v.iter().any(is)
}

fn text(v: &[char]) -> String {
    v.iter().collect()
}

fn blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// Mostly made of words, as names of functions, files and products are:
/// "getUserAccountV2", "LOGI-MXKeys-Combo". A random key has next to none.
fn wordy(v: &[char]) -> bool {
    let vowel = |c: &char| "aeiouyAEIOUY".contains(*c);
    let (mut good, mut all, mut i) = (0, 0, 0);
    while i < v.len() {
        if !v[i].is_ascii_alphabetic() {
            all += v[i].is_ascii_digit() as usize;
            i += 1;
            continue;
        }
        let mut to = i + 1;
        while to < v.len() && v[to].is_ascii_alphabetic() {
            let up = v[to].is_ascii_uppercase();
            if up && v[to - 1].is_ascii_lowercase() || up && v.get(to + 1).is_some_and(char::is_ascii_lowercase) {
                break;
            }
            to += 1;
        }
        let word = &v[i..to];
        let vowels = word.iter().filter(|c| vowel(c)).count();
        let hard = word.split(vowel).map(<[char]>::len).max().unwrap_or(0);
        if word.len() >= 4 && vowels * 5 >= word.len() && hard <= 5 {
            good += word.len();
        }
        all += word.len();
        i = to;
    }
    all > 0 && good * 2 >= all
}

/// Private keys, from BEGIN to END. One that is cut off goes as far as it
/// looks like one.
fn blocks(c: &[char]) -> Vec<Range> {
    let begins = |i: usize| ["-----BEGIN ", "---- BEGIN "].iter().find(|b| at(c, i, b)).map(|b| i + b.len());
    let ends = |i: usize| ["-----END ", "---- END ", "Private-MAC:"].iter().any(|b| at(c, i, b));
    // Where they are, once: for each BEGIN only the next one counts.
    let marks: Vec<(usize, bool)> = (0..c.len()).filter_map(|i| if !"-P".contains(c[i]) { None } else if begins(i).is_some() || at(c, i, "PuTTY-User-Key-File-") { Some((i, true)) } else { ends(i).then_some((i, false)) }).collect();
    let mut out: Vec<Range> = vec![];
    for (n, (i, begin)) in marks.iter().enumerate() {
        if !begin || out.last().is_some_and(|l| *i < l.1) {
            continue;
        }
        let head = begins(*i).map(|h| run_most(c, h, 80, |c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == ' '));
        if head.is_some_and(|h| !text(&c[*i..h]).contains("PRIVATE KEY")) {
            continue;
        }
        let end = match marks.get(n + 1) {
            Some((j, false)) if c[*j] == 'P' => line_end(c, *j),
            Some((j, false)) => run(c, run_most(c, j + 9, 80, |c| c != '-' && c != '\n'), |c| c == '-'),
            next => cut_off(&c[..next.map_or(c.len(), |m| m.0)], head.unwrap_or(*i)),
        };
        out.push((*i, end));
    }
    out
}

/// How far a private key goes that has no end.
fn cut_off(c: &[char], head: usize) -> usize {
    let mut j = line_end(c, head);
    let mut last = j;
    while j < c.len() {
        let to = line_end(c, j + 1);
        let line: String = text(&c[j + 1..to]).trim_matches(|c: char| " \t>*|\"'`".contains(c)).into();
        let header = line.split_once(": ").is_some_and(|(k, v)| v.is_ascii() && k.contains('-') && !k.contains(' '));
        let of_it = line.chars().all(|c| c.is_ascii_alphanumeric() || "+/=\\,".contains(c)) && (line.len() >= 16 || line.contains(|c: char| c.is_ascii_digit() || c == '='));
        if !(line.is_empty() || header || of_it) {
            break;
        }
        j = to;
        if !line.is_empty() {
            last = to;
        }
    }
    last
}

fn of_a_link(c: char) -> bool {
    c.is_ascii_graphic() && !"\"'`<>|".contains(c)
}

/// Addresses with a name and a password in them, whole. The password may have
/// any sign in it, and a space.
fn links(c: &[char]) -> Vec<Range> {
    let mut out: Vec<Range> = vec![];
    for i in (0..c.len()).filter(|i| at(c, *i, "://")) {
        if stopped() {
            break;
        }
        if out.last().is_some_and(|l| i < l.1) {
            continue;
        }
        let from = (i.saturating_sub(20)..i).rev().take_while(|j| c[*j].is_ascii_alphanumeric() || "+.-".contains(c[*j])).last().unwrap_or(i);
        // One address, whatever signs are in it.
        let end = run_most(c, i + 3, 2048, |c| !c.is_whitespace() && c != HOLE);
        let to = |from: usize| run_most(c, from, 2048, of_a_link);
        // A webhook's address is its key.
        let hook = ["hooks.slack.com/services/", "/api/webhooks/", "webhook.office.com/", "/webhook/", "/hooks/"].iter().any(|h| {
            let n = h.chars().count();
            (i..to(i + 3)).find(|j| at(c, *j, h)).is_some_and(|j| to(i + 3) - j >= n + 16 && has(&c[j + n..to(i + 3)], char::is_ascii_digit))
        });
        if hook {
            out.push((from, to(i + 3)));
            continue;
        }
        let user = run_most(c, i + 3, 256, |c| c.is_ascii_graphic() && !":/@?#\"'`<>|".contains(c));
        // "https://ghp_…@github.com", but not "ssh://git@…".
        if c.get(user) == Some(&'@') && user - i > 18 {
            out.push((from, to(user)));
            continue;
        }
        if c.get(user) != Some(&':') {
            continue;
        }
        // "localhost:8080/@name" is a port.
        let digits = run_most(c, user + 1, 6, |c| c.is_ascii_digit());
        let host = &c[i + 3..user];
        let port = digits > user + 1 && c.get(digits).is_none_or(|c| !c.is_ascii_graphic() || "/?#,;)".contains(*c)) && (host.contains(&'.') || text(host) == "localhost" || !c[digits..end.max(digits)].contains(&'@'));
        if port {
            continue;
        }
        let host = |j: usize| c.get(j + 1).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '[');
        let at = (user + 1..end.max(user + 1)).rev().find(|j| c[*j] == '@' && host(*j)).or_else(|| {
            let end = run_most(c, user + 1, 80, |c| c.is_ascii_graphic() && c != '@' || c == ' ');
            (c.get(user + 1) != Some(&' ') && c.get(end) == Some(&'@') && host(end)).then_some(end)
        });
        if let Some(at) = at {
            out.push((from, to(at)));
        }
    }
    out
}

/// What is a key by how it begins, wherever it is.
fn tokens(c: &[char]) -> Vec<Range> {
    // How many characters come after that at least, and whether a digit must
    // be there: "sk-learn-pipeline-example" isn't one.
    const KINDS: [(&str, usize, bool); 54] = [
        ("sk-", 16, true), ("sk_", 16, true), ("rk_", 16, true), ("pk_live_", 16, false), ("whsec_", 16, false), ("ghp_", 16, false), ("gho_", 16, false), ("ghu_", 16, false),
        ("ghs_", 16, false), ("ghr_", 16, false), ("github_pat_", 16, false), ("glpat-", 16, false), ("gldt-", 16, false), ("glrt-", 16, false), ("AKIA", 16, false), ("ASIA", 16, false),
        ("AIza", 24, false), ("GOCSPX-", 16, false), ("ya29.", 16, false), ("xox", 10, false), ("xapp-", 10, false), ("xoxe.", 10, false), ("hf_", 20, true), ("npm_", 24, true),
        ("eyJ", 17, false), ("dapi", 32, true), ("shpat_", 24, true), ("shpss_", 24, true), ("shpca_", 24, true), ("shppa_", 24, true), ("SG.", 30, true), ("pplx-", 24, true),
        ("gsk_", 24, true), ("xai-", 24, true), ("lin_api_", 20, true), ("ntn_", 24, true), ("secret_", 32, true), ("dop_v1_", 32, true), ("doo_v1_", 32, true), ("figd_", 20, true),
        ("sbp_", 24, true), ("sb_secret_", 16, true), ("hvs.", 20, true), ("ATATT", 24, true), ("ATCTT", 24, true), ("PMAK-", 24, true), ("pypi-", 24, true), ("r8_", 24, true),
        ("EAA", 60, true), ("sq0", 20, true), ("AGE-SECRET-KEY-", 24, false), ("tskey-", 16, true), ("key-", 32, true), ("SK", 32, true),
    ];
    let mut out = vec![];
    let (mut i, mut ends) = (0, 0);
    while i < c.len() {
        if !c[i].is_ascii_alphanumeric() || (i > 0 && c[i - 1].is_ascii_alphanumeric()) {
            i += 1;
            continue;
        }
        // One run has many beginnings, and one end.
        if ends <= i {
            ends = run(c, i, |c| c.is_ascii_alphanumeric() || "_-.".contains(c));
        }
        let to = ends;
        // Not the full stop after it.
        let to = to - c[i..to].iter().rev().take(FAR).take_while(|c| **c == '.' || **c == '-').count();
        let known = KINDS.iter().any(|(begin, more, digit)| {
            let from = i + begin.len();
            at(c, i, begin) && to >= from + more && (!digit || has(&c[from..to.min(from + FAR)], char::is_ascii_digit)) && match *begin {
                "AKIA" | "ASIA" => c[from..from + more].iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()),
                "SK" | "key-" | "dapi" => c[from..from + 32].iter().all(char::is_ascii_hexdigit),
                "xox" => c[from].is_ascii_lowercase() && c[from + 1] == '-',
                "secret_" => !wordy(&c[from..to.min(from + FAR)]),
                _ => true,
            }
        });
        // A Telegram bot's.
        let digits = run(c, i, |c| c.is_ascii_digit());
        let bot = (8..=10).contains(&(digits - i)) && c.get(digits) == Some(&':');
        let bot = bot.then(|| run(c, digits + 1, |c| c.is_ascii_alphanumeric() || "_-".contains(c))).filter(|e| e - digits > 30);
        let end = if known { to } else if let Some(e) = bot { e } else { run(c, i, |c| c.is_ascii_alphanumeric()) };
        if known || bot.is_some() {
            out.push((i, end));
        }
        i = end;
    }
    out
}

/// Long and without words: a key by its looks.
fn random(c: &[char]) -> Vec<Range> {
    let mut out = vec![];
    let mut each = |of: &dyn Fn(char) -> bool, least: usize, is: &dyn Fn(usize, &[char]) -> bool| {
        let mut i = 0;
        while i < c.len() {
            let to = run(c, i, of);
            if to - i >= least && !wordy(&c[i..to]) && is(i, &c[i..to]) {
                out.push((i, to));
            }
            i = to.max(i + 1);
        }
    };
    let mixed = |v: &[char]| has(v, char::is_ascii_digit) && has(v, char::is_ascii_uppercase) && has(v, char::is_ascii_lowercase);
    each(&|c| c.is_ascii_alphanumeric(), 24, &|i, v| {
        let digits = v.iter().filter(|c| c.is_ascii_digit()).count();
        if v.iter().all(char::is_ascii_hexdigit) {
            // A version or a checksum isn't one.
            let before = text(&c[line_start(c, i).max(i.saturating_sub(24))..i]).to_lowercase();
            return v.len() >= 32 && digits < v.len() && !["commit", "sha", "md5", "hash", "digest", "checksum", "revision", "git", "雜湊", "檢查碼", "版本"].iter().any(|w| before.contains(w));
        }
        v.len() >= 32 && (digits > 0 || mixed(v) || !has(v, char::is_ascii_uppercase)) || digits >= 3
    });
    each(&|c| c.is_ascii_alphanumeric() || "+/=".contains(c), 30, &|_, v| mixed(v));
    each(&|c| c.is_ascii_alphanumeric() || "_-".contains(c), 32, &|_, v| mixed(v));
    // As people make up passwords: "Tq9!vm…". Not an address.
    each(&|c| c.is_ascii_graphic() && !"\"'`,;|()[]{}<>".contains(c), 8, &|_, v| {
        v.len() <= 32 && mixed(v) && v[..v.len() - 1].iter().any(|c| "!@#$%^&*".contains(*c)) && !v.iter().any(|c| ":/=.\\".contains(*c))
    });
    out
}

/// Passwords in a command: sshpass -p, mysql -p…, curl -u.
fn commands(c: &[char]) -> Vec<Range> {
    let mut out = vec![];
    let word = |i: usize| run(c, i, |c| c.is_ascii_alphanumeric() || "-_".contains(c));
    let mut i = 0;
    while i < c.len() {
        let to = word(i);
        if to == i {
            i += 1;
            continue;
        }
        let name = text(&c[i..to]);
        i = to;
        // The option, whether its value may be a word of its own or stuck to
        // it, and whether it must have a colon.
        let options: &[(&str, bool, bool, bool)] = match name.as_str() {
            "sshpass" => &[("-p", true, true, false)],
            "mysql" | "mysqldump" | "mysqladmin" | "mariadb" | "mysqlimport" => &[("-p", false, true, false)],
            "curl" | "wget" | "http" | "https" | "ab" => &[("-u", true, true, true), ("--user", true, false, true), ("-a", true, false, true), ("--proxy-user", true, false, true)],
            "redis-cli" => &[("-a", true, true, false)],
            "login" | "mongo" | "mongosh" | "mongodump" | "sqlcmd" | "7z" | "7za" | "ldapsearch" => &[("-p", true, true, false), ("-P", true, false, false), ("-w", true, false, false)],
            _ => continue,
        };
        let far = c.len().min(to + FAR);
        let end = (to..far).find(|j| "\n;|".contains(c[*j]) && c[j - 1] != '\\').unwrap_or(far);
        for j in to + 1..end {
            let Some((o, _, _, colon)) = options.iter().find(|(o, apart, stuck, _)| {
                let n = j + o.len();
                c[j - 1].is_whitespace() && at(c, j, o) && match c.get(n) {
                    Some(c) if *c == ' ' || *c == '=' => *apart,
                    Some(c) => *stuck && c.is_ascii_graphic(),
                    None => false,
                }
            }) else { continue };
            let from = run(c, j + o.len(), |c| c == ' ' || c == '=');
            let quote = c.get(from).copied().filter(|c| "\"'".contains(*c));
            let from = from + quote.is_some() as usize;
            let to = run_most(c, from, FAR, |c| if quote.is_some() { Some(c) != quote && c != '\n' } else { c.is_ascii_graphic() });
            let value = &c[from..to];
            if value.len() >= 3 && !value.starts_with(&['-']) && !value.starts_with(&['$']) && (!colon || value.contains(&':')) {
                out.push((from, to));
            }
        }
    }
    out
}

/// Columns under a heading such as "password".
fn tables(c: &[char]) -> Vec<Range> {
    let mut out = vec![];
    let mut lines = vec![];
    // How far the last table went, by what it is divided with ('|', ',' and
    // a tab leave different rests): its rows are no heads.
    let mut done = [0; 3];
    let mut i = 0;
    while i <= c.len() {
        let to = line_end(c, i);
        lines.push((i, to));
        i = to + 1;
    }
    let cells = |(from, to): Range, by: char| {
        let mut l = vec![from];
        l.extend((from..to).filter(|i| c[*i] == by).map(|i| i + 1));
        l.push(to + 1);
        l.windows(2).map(|w| (w[0], (w[1] - 1).max(w[0]))).collect::<Vec<Range>>()
    };
    let rule = |(from, to): Range| c[from..to].contains(&'-') && c[from..to].iter().all(|c| "|-: +".contains(*c));
    for (n, line) in lines.iter().enumerate() {
        for by in ['|', ',', '\t'] {
            let head = cells(*line, by);
            if head.len() < 2 {
                continue;
            }
            let columns: Vec<(usize, Kind)> = head.iter().enumerate().filter_map(|(column, (a, b))| {
                if b - a > 60 {
                    return None;
                }
                // In a list with commas it says nothing else.
                let whole = |l: &Label| c[*a..a + l.from].iter().chain(&c[a + l.to..*b]).all(|c| !c.is_alphanumeric());
                let label = names(&c[*a..*b]).into_iter().find(|l| matches!(l.kind, Kind::Password | Kind::Counted) && (whole(l) || by == '|' && b - a < 24))?;
                Some((column, label.kind))
            }).collect();
            if columns.is_empty() || line.0 < done[by as usize % 3] {
                continue;
            }
            for row in &lines[n + 1..] {
                if rule(*row) {
                    continue;
                }
                let cut = cells(*row, by);
                if cut.len() != head.len() {
                    break;
                }
                done[by as usize % 3] = row.1;
                for (column, kind) in &columns {
                    let (a, b) = cut[*column];
                    let from = run(c, a, |c| " \t`*\"'".contains(c)).min(b);
                    let to = run_most(c, from, FAR, |c| c.is_ascii_graphic() && c != '`' && c != '"').min(b);
                    let v = &c[from..to];
                    let odd = has(v, |c| c.is_ascii_punctuation() && !"-/.".contains(*c));
                    if v.len() >= 4 && (has(v, char::is_ascii_digit) && has(v, char::is_ascii_alphabetic) || odd || *kind == Kind::Password && v.len() >= 6) && !harmless(v, *kind, c, to) {
                        out.push((from, to));
                    }
                }
            }
        }
    }
    out
}

/// What a label is for decides what may be its value.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Password,
    /// "token" is also what models count, "key" what is most important.
    Counted,
    /// Headers and sessions.
    Auth,
    /// Something that ends in "key": only if it looks like one.
    Key,
    Cookie,
    Pin,
    /// Recovery codes, one or a list.
    Codes,
    /// Words that open a wallet.
    Words,
}

#[derive(Clone, Copy, Debug)]
struct Label {
    from: usize,
    to: usize,
    kind: Kind,
}

const CHINESE: [(&str, Kind); 34] = [
    ("密碼", Kind::Password), ("密码", Kind::Password), ("口令", Kind::Password), ("帳密", Kind::Password), ("账密", Kind::Password), ("通行碼", Kind::Password), ("通關密語", Kind::Password), ("解鎖碼", Kind::Password),
    ("金鑰", Kind::Counted), ("金钥", Kind::Counted), ("密鑰", Kind::Counted), ("密钥", Kind::Counted), ("私鑰", Kind::Counted), ("權杖", Kind::Counted), ("憑證", Kind::Counted), ("令牌", Kind::Counted), ("存取碼", Kind::Counted), ("授權碼", Kind::Counted),
    ("驗證碼", Kind::Codes), ("验证码", Kind::Codes), ("復原碼", Kind::Codes), ("恢復碼", Kind::Codes), ("恢复码", Kind::Codes), ("救援碼", Kind::Codes), ("備用碼", Kind::Codes), ("備援碼", Kind::Codes), ("安全碼", Kind::Codes),
    ("助記詞", Kind::Words), ("助记词", Kind::Words), ("註記詞", Kind::Words), ("恢復詞", Kind::Words), ("復原詞", Kind::Words), ("種子短語", Kind::Words), ("恢復短語", Kind::Words),
];

/// Names such as DB_PASSWORD, accessToken, "api key" and 密碼.
fn names(c: &[char]) -> Vec<Label> {
    static BEGINS: LazyLock<Begins> = LazyLock::new(|| Begins::new(CHINESE.map(|w| w.0)));
    let mut out = vec![];
    for i in (0..c.len()).filter(|i| BEGINS.may(c[*i])) {
        for (word, kind) in CHINESE {
            if at(c, i, word) {
                out.push(Label { from: i, to: i + word.chars().count(), kind });
            }
        }
    }
    let of_a_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let mut before = String::new();
    let mut i = 0;
    while i < c.len() {
        if !of_a_name(c[i]) {
            if c[i] != ' ' {
                before.clear();
            }
            i += 1;
            continue;
        }
        let to = run(c, i, of_a_name);
        let real = text(&c[i..to]);
        let name = real.to_lowercase();
        let whole: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
        let pieces: Vec<&str> = name.split(['_', '-']).filter(|p| !p.is_empty()).collect();
        let part = |w: &[&str]| pieces.iter().any(|p| w.contains(p));
        let ends = |w: &[&str]| w.iter().any(|w| whole.ends_with(w));
        let after = |w: &[&str]| w.contains(&before.as_str());
        let plain = ["password", "passwords", "passwd", "passwort", "pwd", "passphrase", "passcode"];
        let secret = ["token", "secret", "secrets", "bearer", "credential", "credentials", "creds"];
        let keys = ["apikey", "accesskey", "secretkey", "privatekey", "licensekey", "encryptionkey", "accesskeyid", "accountkey", "signingkey", "masterkey", "sharedkey"];
        let codes = ["recovery", "backup", "verification", "security", "activation", "unlock", "mfa", "2fa", "otp"];
        let kind = if part(&plain) || ends(&plain) || real.ends_with("Pass") || part(&["pass", "pw"]) && (pieces.len() > 1 || whole == "pw") {
            Some(Kind::Password)
        } else if part(&["cookie", "cookies"]) {
            Some(Kind::Cookie)
        } else if ends(&["mnemonic", "seedphrase", "recoveryphrase"]) || after(&["seed", "recovery", "secret", "wallet", "backup"]) && ["phrase", "phrases", "words"].contains(&whole.as_str()) {
            Some(Kind::Words)
        } else if ends(&["recoverycode", "recoverycodes", "backupcode", "backupcodes"]) || ["otp", "totp"].contains(&whole.as_str()) || after(&codes) && ["code", "codes", "key"].contains(&whole.as_str()) {
            Some(Kind::Codes)
        } else if ends(&keys) || whole == "key" && after(&["api", "access", "secret", "private", "license", "encryption", "account", "signing", "master"]) || part(&secret) || ends(&secret) {
            Some(Kind::Counted)
        } else if ["pin", "pincode"].contains(&whole.as_str()) {
            Some(Kind::Pin)
        } else if part(&["auth", "authorization", "session", "sessionid", "sid", "csrf"]) || ["phpsessid", "jsessionid", "connectsid", "pass", "sessionid"].contains(&whole.as_str()) {
            Some(Kind::Auth)
        } else if pieces.last() == Some(&"key") || real.ends_with("Key") {
            Some(Kind::Key)
        } else {
            None
        };
        if let Some(kind) = kind {
            out.push(Label { from: i, to, kind });
        }
        (before, i) = (whole, to);
    }
    out
}

/// How a value follows its label.
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    /// NAME=value, as in a file or command.
    Assigned,
    /// After a colon or the like.
    Sign,
    /// After "is", "設為" and the like, or with other words in between.
    Said,
    /// After nothing but a space.
    Space,
}

const OPEN: &str = "\"'`「『“‘《【";
const CLOSE: &str = "\"'`」』”’》】";
/// Between a label and its value in a sentence.
const VERBS: &str = "是為为用設设成改叫换換";
const FILL: &str = "是為为用設设成改叫换換請请定變变更新預预重就仍還还都統统一律固輸输入了先暫暂時时皆均目前現现在也則则即使 ";

/// Where the value of the label begins, and how it follows.
fn follows(c: &[char], l: &Label) -> Option<(usize, How)> {
    let to = l.to;
    let mut i = near(c, to, |c| " \t*\"'`])」』\\".contains(c));
    if l.kind == Kind::Pin && c.get(i) == Some(&'碼') {
        i = near(c, i + 1, blank);
    }
    // "密碼（測試機）：", "password (admin):"
    if c.get(i).is_some_and(|c| "([".contains(*c)) {
        let end = run_most(c, i, 26, |c| !")]\n".contains(c));
        let next = near(c, end + 1, |c| " *".contains(c));
        if c.get(end).is_some_and(|c| *c != '\n') && end - i <= 24 && (c.get(next).is_some_and(|x| ":=".contains(*x) || VERBS.contains(*x)) || at_any(c, next, "is ")) {
            i = next;
        }
    }
    let sign = |i: usize| c.get(i).is_some_and(|c| ":=|→".contains(*c)) || at(c, i, "->");
    let mut how = None;
    if sign(i) {
        let assigned = c[i] == '=' && c.get(i + 1).is_some_and(|c| !c.is_whitespace() && *c != '>');
        how = Some(if assigned { How::Assigned } else { How::Sign });
    } else {
        // "密碼請用", "密碼為："
        let end = run_most(c, i, 9, |c| FILL.contains(c));
        if has(&c[i..end], |c| VERBS.contains(*c)) {
            i = end;
            how = Some(if sign(i) { How::Sign } else { How::Said });
        } else if i > to {
            // "is", "was changed to", "for the staging server:"
            let far = run_most(c, i, 60, |c| c != '\n');
            let mut j = i;
            let mut said = false;
            while j < far {
                let end = near(c, j, |c| c.is_ascii_alphabetic());
                let word = text(&c[j..end]).to_lowercase();
                if ["is", "was", "to"].contains(&word.as_str()) {
                    said = true;
                } else if !["now", "set", "changed", "reset", "still", "currently", "are", "be"].contains(&word.as_str()) {
                    break;
                }
                j = near(c, end, |c| c == ' ');
            }
            if said {
                (i, how) = (j, Some(How::Said));
            } else if at_any(c, i, "for ") || at_any(c, i, "of ") || at_any(c, i, "on ") {
                let end = run_most(c, i, 60, |c| c.is_ascii_alphabetic() || " -_.".contains(c));
                let is = (i..end).find(|j| at_any(c, *j, " is "));
                if let Some(j) = is {
                    (i, how) = (j + 4, Some(How::Said));
                } else if c.get(end).is_some_and(|c| ":=".contains(*c)) {
                    (i, how) = (end, Some(How::Said));
                }
            }
        }
        // "密碼 測試機："
        if how.is_none() && matches!(l.kind, Kind::Password | Kind::Codes) && !c[to - 1].is_ascii() {
            let end = run_most(c, i, 9, |c| !c.is_ascii() && c.is_alphabetic() || c == ' ');
            if c.get(end).is_some_and(|c| ":=".contains(*c)) {
                (i, how) = (end, Some(How::Said));
            }
        }
    }
    // <password>…</password>
    if how.is_none() && c.get(to) == Some(&'>') && l.from > 0 && c[l.from - 1] == '<' {
        return Some((to + 1, How::Sign));
    }
    let how = how.or(((i > to || c.get(i) == Some(&'\n')) && i < c.len()).then_some(How::Space))?;
    // The head of a table says nothing about the cell beside it.
    if c.get(i) == Some(&'|') {
        let next = (line_near(c, i) + 1).min(c.len());
        let line = &c[next..line_near(c, next)];
        if line.contains(&'-') && line.iter().all(|c| "|-: ".contains(*c)) {
            return None;
        }
    }
    let i = if how == How::Space { i } else { near(c, i, |c| ":=|→>-~ \t*[(\\".contains(c)) };
    Some((i, how))
}

/// What comes after a label.
fn labels(v: &View) -> Vec<Range> {
    let c = &v.c[..];
    let mut out = vec![];
    for l in names(c) {
        if stopped() {
            break;
        }
        if let Some((i, how)) = follows(c, &l) {
            value(v, &l, i, how, &mut out);
        }
    }
    out
}

/// To the end of the line, or where it goes on in Chinese.
fn rest(c: &[char], from: usize) -> usize {
    let end = near(c, from, |c| c.is_ascii_graphic() || blank(c));
    end - c[from..end].iter().rev().take_while(|c| blank(**c)).count()
}

fn value(v: &View, l: &Label, mut i: usize, how: How, out: &mut Vec<Range>) {
    let (c, kind) = (&v.c[..], l.kind);
    if i >= c.len() {
        return;
    }
    let signed = matches!(how, How::Assigned | How::Sign);
    if c[i] == '\n' {
        if signed || !has(&c[line_start(c, l.from)..l.from], |c| c.is_alphanumeric()) || c[line_start(c, l.from)..l.from].contains(&':') {
            below(c, l, i, how, out);
        }
        return;
    }
    match kind {
        Kind::Cookie => {
            let end = rest(c, i);
            if signed && c[i..end].contains(&'=') && end - i >= 8 {
                out.push((i, end));
            }
            return;
        }
        Kind::Codes => {
            let mut end = rest(c, i);
            // "1234 5678、9012 3456"
            while let Some(more) = Some(near(c, end, |c| "、，, ".contains(c))).filter(|m| *m > end && c.get(*m).is_some_and(char::is_ascii_digit)) {
                end = rest(c, more).max(more + 1);
            }
            let first = &c[i..near(c, i, |c| c.is_ascii_graphic())];
            let digits = first.iter().filter(|c| c.is_ascii_digit()).count();
            if how != How::Space && first.len() >= 4 && (digits >= 4 || digits > 0 && has(first, char::is_ascii_alphabetic)) && !harmless(first, kind, c, i + first.len()) {
                out.push((i, end));
            }
            return;
        }
        Kind::Words => {
            let end = line_near(c, i);
            if how != How::Space && c[i..end].split(|c| !c.is_alphanumeric()).filter(|w| !w.is_empty()).count() >= 6 {
                out.push((i, end));
            }
            return;
        }
        _ => {}
    }
    if kind == Kind::Auth || kind == Kind::Counted {
        // "Authorization: Bearer …"
        let word = near(c, i, |c| c.is_ascii_alphabetic());
        if signed && ["bearer", "basic", "token", "apikey", "digest", "key"].contains(&text(&c[i..word]).to_lowercase().as_str()) && c.get(word) == Some(&' ') {
            i = near(c, word, |c| c == ' ');
        }
    }
    let open = c.get(i).and_then(|x| OPEN.chars().position(|o| o == *x));
    if let Some(n) = open {
        let first = i + 1;
        let close = CLOSE.chars().nth(n).unwrap_or('"');
        let end = near(c, first, |c| c != close && c != '\n');
        if c.get(end) == Some(&close) {
            let v = &c[first..end];
            let digit = has(v, char::is_ascii_digit);
            let ascii = v.iter().all(char::is_ascii);
            let fits = match kind {
                Kind::Auth | Kind::Key => ascii && looks_like_one(v),
                Kind::Pin => v.len() >= 4 && v.iter().all(char::is_ascii_digit),
                _ if signed => v.len() >= 4 && (ascii || digit && has(v, char::is_ascii_alphabetic)),
                _ => v.len() >= 4 && ascii && !v.contains(&' ') && (kind == Kind::Password || digit),
            };
            if fits && !(kind == Kind::Counted && plain_number(v)) && !(how != How::Assigned && harmless(v, kind, c, end)) {
                out.push((first, end));
            }
            return;
        }
        i = first;
    }
    let far = c.len().min(i + FAR);
    let end = (i..far).find(|j| tick() && (!v.real[*j].is_ascii_graphic() && !v.real[*j].is_alphanumeric() || !c[*j].is_ascii_graphic() || "\"'`|".contains(c[*j]) || at(c, *j, "</"))).unwrap_or(far);
    // "Password=My Pass 1;Database=x"
    if how == How::Assigned && kind == Kind::Password {
        let semi = near(c, i, |c| c.is_ascii_graphic() && c != ';' && c != '=' || c == ' ');
        if semi > end && c.get(semi) == Some(&';') {
            out.push((i, semi));
            return;
        }
    }
    if kind == Kind::Password && signed && phrase(&c[i..rest(c, i)]) {
        out.push((i, rest(c, i)));
        return;
    }
    if is_one(c, l, how, i, end) {
        out.push((i, end));
    }
    // "帳號/密碼：admin / Ab12cd34"
    if kind == Kind::Password && how != How::Space {
        let gap = near(c, end, blank);
        let next = near(c, gap, |c| "/,、 \t跟和與及;".contains(c));
        let to = near(c, next, |c| c.is_ascii_graphic() && !"\"'`|".contains(c));
        let v = &c[next..to];
        if next > gap && v.len() >= 6 && has(v, char::is_ascii_digit) && has(v, char::is_ascii_alphabetic) && !v.contains(&'=') && !harmless(v, kind, c, to) {
            out.push((next, to));
        }
    }
}

/// The value is on the next line, or below in a list.
fn below(c: &[char], l: &Label, i: usize, how: How, out: &mut Vec<Range>) {
    if !matches!(l.kind, Kind::Password | Kind::Counted | Kind::Key) {
        return;
    }
    let line = near(c, i, char::is_whitespace);
    let from = near(c, line, |c| "> -*`\"'".contains(c));
    // Kubernetes: the name on one line, "value: …" on the next.
    let named = ["value:", "Value:", "VALUE:"].iter().any(|w| at(c, from, w));
    let from = if named { near(c, from + 6, |c| " \"'".contains(c)) } else { from };
    let end = line_near(c, from);
    let end = end - c[from..end].iter().rev().take_while(|c| " \t\"'`,\\".contains(**c)).count();
    let v = &c[from..end];
    let (digit, letter) = (has(v, char::is_ascii_digit), has(v, char::is_ascii_alphabetic));
    let odd = has(v, |c| c.is_ascii_punctuation() && !"-/.:".contains(*c));
    let inner = v.windows(2).any(|w| w[0].is_ascii_lowercase() && w[1].is_ascii_uppercase());
    let alone = v.len() >= 6 && v.iter().all(char::is_ascii_graphic) && v.last() != Some(&':');
    let fits = match (how, l.kind) {
        _ if named => true,
        (How::Space, Kind::Password) => digit && letter,
        (How::Space, _) => false,
        (_, Kind::Password) => digit || odd || inner,
        (_, Kind::Key) => looks_like_one(v),
        _ => digit && (letter || odd),
    };
    if alone && fits && !harmless(v, l.kind, c, end) {
        out.push((from, end));
        return;
    }
    if how == How::Space || l.kind == Kind::Key {
        return;
    }
    // secrets:
    //   db: …
    let indent = |i: usize| near(c, i, blank) - i;
    let own = indent(line_start(c, l.from));
    let mut at = line_start(c, line);
    for _ in 0..30 {
        let end = line_near(c, at);
        if at >= c.len() || indent(at) <= own && c.get(at) != Some(&'-') {
            break;
        }
        let first = near(c, at, |c| " \t-*".contains(c));
        let colon = (first..end).find(|j| c[*j] == ':' && c.get(j + 1).is_some_and(|c| blank(*c)));
        let key = colon.map(|j| text(&c[first..j]).to_lowercase()).unwrap_or_default();
        let from = near(c, colon.map_or(first, |j| j + 1), |c| " \t\"'".contains(c)).min(end);
        let to = end - c[from..end].iter().rev().take_while(|c| " \t\"',".contains(**c)).count();
        let v = &c[from..to.max(from)];
        let both = has(v, char::is_ascii_digit) && has(v, char::is_ascii_alphabetic);
        if v.len() >= 6 && both && v.iter().all(char::is_ascii_graphic) && !["name", "host", "port", "user", "username", "region", "url", "path", "image", "version", "type", "kind", "date"].contains(&key.as_str()) && !harmless(v, l.kind, c, to) {
            out.push((from, to));
        }
        at = end + 1;
    }
}

/// Whether the run after a label is a secret.
fn is_one(c: &[char], l: &Label, how: How, from: usize, end: usize) -> bool {
    let (v, kind) = (&c[from..end], l.kind);
    let counted = kind == Kind::Counted;
    let (digit, letter) = (has(v, char::is_ascii_digit), has(v, char::is_ascii_alphabetic));
    let odd = v.iter().enumerate().any(|(n, c)| c.is_ascii_punctuation() && !(n + 1 == v.len() && ".,;:!?)".contains(*c)) && *c != '-' && *c != '/');
    // Nothing but a sign or the end after it: not the start of a sentence.
    let last = c.get(near(c, end, blank)).is_none_or(|c| !c.is_alphanumeric());
    if from == l.to || v.len() < if counted { 6 } else { 4 } || counted && plain_number(v) || harmless(v, kind, c, end) && how != How::Assigned || nothing(v) {
        return false;
    }
    let compound = l.to - l.from > 7;
    match (kind, how) {
        (Kind::Pin, How::Space) => c[l.from] == 'P' && v.iter().all(char::is_ascii_digit) && last,
        (Kind::Pin, _) => v.iter().take_while(|c| c.is_ascii_digit()).count() >= 4,
        (Kind::Auth | Kind::Key, How::Assigned | How::Sign) => looks_like_one(v),
        (Kind::Auth | Kind::Key, _) => false,
        (_, How::Assigned) => true,
        // "secret: our-team-culture"
        (_, How::Sign) if counted && !digit && !compound && v.iter().filter(|c| **c == '-').count() >= 2 && wordy(v) => false,
        (_, How::Sign) => digit && (letter || odd || last || !counted) || odd || last,
        (_, How::Said) => digit && (letter || odd || !counted) || odd && last,
        (_, How::Space) => digit && letter && (v.len() >= 12 || last && !counted && v.len() >= 6),
    }
}

/// Long enough and with a digit, but no word.
fn looks_like_one(v: &[char]) -> bool {
    v.len() >= 8 && has(v, char::is_ascii_digit) && has(v, char::is_ascii_alphabetic) && !wordy(v) && v.iter().all(char::is_ascii_graphic) || v.len() >= 20 && !wordy(v) && !v.contains(&' ')
}

/// Four or more small words that aren't about work: a passphrase.
fn phrase(v: &[char]) -> bool {
    const WORK: [&str; 47] = [
        "the", "a", "an", "and", "or", "of", "to", "for", "with", "by", "in", "on", "is", "was", "are", "be", "reset", "flow", "policy", "change", "changes", "redesign", "process", "every", "must",
        "should", "not", "from", "rotation", "manager", "management", "migration", "team", "project", "users", "user", "support", "improve", "improved", "reduced", "led", "built", "at", "least", "characters", "per", "strength",
    ];
    let v = text(v);
    let words: Vec<&str> = v.split(' ').filter(|w| !w.is_empty()).collect();
    (4..=24).contains(&words.len()) && words.iter().all(|w| w.len() >= 3 && w.chars().all(|c| c.is_ascii_lowercase()) && !WORK.contains(w))
}

/// "none", "true": a file says so where there is no secret.
fn nothing(v: &[char]) -> bool {
    ["none", "null", "true", "false", "undefined", "required", "optional", "hidden", "redacted"].contains(&text(v).trim_matches(|c: char| !c.is_ascii_alphanumeric()).to_lowercase().as_str()) || v.starts_with(&['$', '{']) || v.starts_with(&['$', '(']) || v.iter().all(|c| "*xX.•-_#".contains(*c))
}

/// Not a secret although it comes after a label: a technique, a length, an
/// address. `end` is where the text goes on.
fn harmless(v: &[char], kind: Kind, c: &[char], end: usize) -> bool {
    let s = text(v);
    let s = s.trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
    nothing(v) || length(s, c, end) || known(s, kind) || at_any(v, 0, "https://") || at_any(v, 0, "http://") || (at(v, 0, "/") || at(v, 0, "./")) && wordy(v)
}

/// "8-16" before 碼, "15-minute", "90 days".
fn length(s: &str, c: &[char], end: usize) -> bool {
    const LONG: [&str; 32] = [
        "minute", "minutes", "min", "mins", "second", "seconds", "sec", "s", "hour", "hours", "hr", "hrs", "h", "day", "days", "d", "week", "weeks", "month", "months", "year", "years", "char", "chars", "characters", "digits", "requests", "tests", "accounts", "calls", "logins", "customers",
    ];
    let digits = s.trim_start_matches(['<', '>', '~', '=']);
    let n = digits.find(|c: char| !(c.is_ascii_digit() || ".-~/+".contains(c))).unwrap_or(digits.len());
    let (number, unit) = digits.split_at(n);
    if !number.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    if !unit.is_empty() {
        return LONG.contains(&unit.trim_start_matches('-').to_lowercase().as_str()) || ["bit", "digit", "character"].contains(&unit.to_lowercase().as_str());
    }
    let next = near(c, end, blank);
    let word = text(&c[next.min(c.len())..near(c, next, |c| c.is_ascii_alphabetic())]).to_lowercase();
    number.len() <= 7 && (c.get(next).is_some_and(|c| "碼码位字個个天次分秒小週周月年項项人台種种版%萬万千組组條条元塊美筆笔封張张家店名間间場场倍題题處处坪件張笔臺點点線线區区".contains(*c)) || LONG.contains(&word.as_str()) || ["bit", "bits", "times", "people", "users", "employees"].contains(&word.as_str()))
}

/// Techniques, standards and certificates that people write after such labels.
fn known(s: &str, kind: Kind) -> bool {
    const WORDS: &[&str] = &[
        "jwt", "jws", "jwe", "jwk", "jwks", "oauth", "oidc", "openid", "saml", "sso", "scim", "ldap", "kerberos", "ntlm", "radius", "bcrypt", "argon", "argon2i", "argon2d", "argon2id", "scrypt", "pbkdf", "sha", "md", "hmac", "rsa", "ecdsa", "ecdh", "eddsa",
        "ed25519", "x25519", "aes", "gcm", "cbc", "des", "3des", "chacha", "rs", "es", "hs", "ps", "tls", "mtls", "ssl", "ssh", "pki", "x509", "pgp", "gpg", "hsm", "kms", "tpm", "fips", "nist", "sp", "iso", "iec", "soc", "pci", "dss", "gdpr", "hipaa", "owasp", "fido",
        "webauthn", "passkey", "passkeys", "ctap", "u2f", "2fa", "mfa", "totp", "hotp", "otp", "sms", "pin", "yubikey", "1password", "bitwarden", "keepass", "keepassxc", "lastpass", "dashlane", "okta", "auth0", "entra", "keycloak", "vault", "keychain", "cognito", "aws", "gcp",
        "azure", "k8s", "base64", "utf", "hex", "api", "rest", "bpe",
    ];
    // "aws2026" is a password, "sha256" isn't.
    const VERSIONS: &[&str] = &["sha", "md", "oauth", "saml", "rs", "es", "hs", "ps", "iso", "fips", "tls", "ssl", "aes", "rsa", "pbkdf", "argon", "utf", "soc", "chacha", "hmacsha", "ctap", "fido"];
    let pieces: Vec<&str> = s.split(|c: char| !c.is_ascii_alphanumeric()).filter(|p| !p.is_empty()).collect();
    let (mut words, mut letters) = (0, 0);
    for p in &pieces {
        let small = p.to_lowercase();
        // With its version: "SHA256", "OAuth2", "ISO27001".
        let name = small.trim_end_matches(|c: char| c.is_ascii_digit());
        let digits = small.len() - name.len();
        let part = p.len() <= 5 && p.starts_with(|c: char| c.is_ascii_digit()) && p.chars().filter(|c| c.is_ascii_alphabetic()).count() <= 1;
        if WORDS.contains(&small.as_str()) || digits <= 5 && VERSIONS.contains(&name) {
            words += 1;
        } else if kind == Kind::Counted && p.len() - digits <= 6 && digits <= 2 && !name.is_empty() && p.chars().take(name.len()).all(|c| c.is_ascii_uppercase()) {
            // "CCNA", "SAA-C03"
            letters += 1;
        } else if !part {
            return false;
        }
    }
    words > 0 && letters <= 2 || letters > 0 && letters <= 2 && pieces.len() == letters
}

/// As in "tokens: 120,000" or "1.5M".
fn plain_number(v: &[char]) -> bool {
    v.iter().all(|c| c.is_ascii_digit() || ",.%~-/KMBkmb$+".contains(*c))
}

#[cfg(test)]
pub(super) mod samples;

#[cfg(test)]
mod tests {
    use super::*;

    /// Made up, and put together here so that no scanner takes them for real.
    fn fake(begin: &str, n: usize) -> String {
        begin.to_string() + &"a1B2c3D4e5F6g7H8".repeat(8)[..n]
    }

    #[test]
    fn keys_are_taken_out_wherever_they_are() {
        let jwt = [fake("eyJ", 20), fake("eyJ", 30), fake("", 40)].join(".");
        for key in [
            fake("sk-", 40), fake("sk-ant-api03-", 60), fake("sk-proj-", 40), fake("ghp_", 36), fake("gho_", 36), fake("github_pat_", 60), "AKIA".to_string() + "ABCDEFGH12345678", fake("AIza", 35),
            fake("xoxb-", 40), fake("xoxp-12345-", 30), jwt, fake("", 48),
        ] {
            for text in ["{}", "用 {} 連線", "key={}", "（{}）", "export X=\"{}\"", "- `{}`。", "https://example.com/?a={}&b=1", "用{}連線"] {
                let (out, n) = take_out(&text.replace("{}", &key));
                assert!(!out.contains(&key[..]) && !out.contains(&key[key.len() - 10..]) && !out.contains(&key[..12]), "{text}: {out}");
                assert_eq!(n, 1, "{text}: {out}");
                assert_eq!(take_out(&out), (out.clone(), 0), "once is enough");
            }
        }
        let wide: String = fake("ghp_", 36).chars().map(|c| char::from_u32(c as u32 + 0xfee0).unwrap()).collect();
        assert_eq!(take_out(&wide), (GONE.into(), 1));
    }

    #[test]
    fn private_keys_go_from_begin_to_end() {
        let body = [fake("MII", 61), fake("", 64), fake("", 20) + "=="].join("\n");
        for kind in ["PRIVATE KEY", "RSA PRIVATE KEY", "OPENSSH PRIVATE KEY", "ENCRYPTED PRIVATE KEY"] {
            let block = format!("-----BEGIN {kind}-----\n{body}\n-----END {kind}-----");
            assert_eq!(take_out(&format!("之前\n{block}\n之後")), (format!("之前\n{GONE}\n之後"), 1));
            // In JSON, on one line; and cut off.
            assert_eq!(take_out(&format!("{{\"k\": \"{}\"}}", block.replace('\n', "\\n"))).0, format!("{{\"k\": \"{GONE}\"}}"));
            assert_eq!(take_out(&format!("-----BEGIN {kind}-----\nProc-Type: 4,ENCRYPTED\n\n{body}\n我的經歷")).0, format!("{GONE}\n我的經歷"));
        }
        let public = "-----BEGIN PUBLIC KEY-----\nabc\n-----END PUBLIC KEY-----";
        assert_eq!(take_out(public), (public.into(), 0));
    }

    #[test]
    fn addresses_are_no_longer_looked_at_once_it_is_stopped() {
        let text = "看 x://a.example/b 和 y://c 的說明\n".repeat(2_000);
        let c: Vec<char> = text.chars().collect();
        let looked = |stop: bool| {
            let before = LOOKED_AT.get();
            until(Arc::new(AtomicBool::new(stop)), || links(&c));
            LOOKED_AT.get() - before
        };
        let (whole, stopped) = (looked(false), looked(true));
        assert!(whole > 10_000 && stopped < 100, "{stopped} of {whole}");
    }

    #[test]
    fn links_with_a_password_go_whole() {
        for (text, want) in [
            ("連 postgres://admin:p@ss/w0rd@db.example.com:5432/shop 查", "連 ［已移除］ 查"),
            ("mongodb+srv://u:pw@c.example.net/?a=b", "［已移除］"),
            ("redis://:hunter22@localhost:6379/0", "［已移除］"),
            ("git clone https://user:pw12@example.com/a.git", "git clone ［已移除］"),
        ] {
            assert_eq!(take_out(text), (want.into(), 1), "{text}");
        }
        for kept in ["https://example.com/a?b=c", "https://medium.com/@someone/post:1", "git@github.com:a/b.git", "ssh://git@example.com/a", "postgres://localhost:5432/shop"] {
            assert_eq!(take_out(kept), (kept.into(), 0));
        }
    }

    #[test]
    fn what_a_label_says_is_secret_goes() {
        for (text, gone) in [
            ("password: hunter2", "hunter2"),
            ("Password = sunshine", "sunshine"),
            ("**Password**: `sun shine`", "shine"),
            ("DB_PASSWORD=abcd", "abcd"),
            ("\"client_secret\": \"abc-def-ghi\"", "abc-def"),
            ("accessToken: 'abcdef12'", "abcdef12"),
            ("SECRET_KEY=django-insecure", "django"),
            ("api key: 9f8e7d6c", "9f8e"),
            ("X-Api-Key: 9f8e7d6c5b", "9f8e"),
            ("Authorization: Bearer abcdefgh12345678", "abcdefgh"),
            ("token=abcdefgh", "abcdefgh"),
            ("| 密碼 | abc123 |", "abc123"),
            ("密碼：abc123", "abc123"),
            ("密碼是 abc123，不要外流", "abc123"),
            ("密碼：１２３４５６", "１２３"),
            ("密碼: 12345678", "1234"),
            ("登入密碼 hunter22", "hunter22"),
            ("帳密：admin/Passw0rd", "Passw0rd"),
            ("金鑰：zxcv-1234-asdf", "zxcv"),
            ("the password is hunter2", "hunter2"),
            ("mysql --password hunter22", "hunter22"),
            ("密碼：\nabc12345", "abc12345"),
            ("Server=db;User=sa;Password=x!y2;", "x!y2"),
            ("https://example.com/cb?access_token=abcdef99&x=1", "abcdef99"),
        ] {
            let (out, n) = take_out(text);
            assert!(!out.contains(gone) && n == 1, "{text}: {out} {n}");
            assert_eq!(take_out(&out), (out.clone(), 0), "once is enough: {text}");
        }
    }

    #[test]
    fn what_the_review_found_goes_or_stays() {
        let secret = samples::secret();
        assert_eq!((secret.len(), samples::NORMAL.len()), (69, 49));
        let missed: Vec<String> = secret.iter().filter_map(|(name, text, gone)| {
            assert!(text.contains(&gone[..]), "{name}");
            let out = take_out(text).0;
            out.contains(&gone[..]).then(|| format!("{name}: {out:?}"))
        }).collect();
        let wrong: Vec<String> = samples::NORMAL.iter().map(|t| (t, take_out(t))).filter(|(_, r)| r.1 > 0).map(|(t, r)| format!("{t} -> {}", r.0)).collect();
        assert!(missed.is_empty() && wrong.is_empty(), "missed {}:\n{}\nwrong {}:\n{}", missed.len(), missed.join("\n"), wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn more_ways_to_say_it() {
        #[rustfmt::skip]
        let gone = [
            ("後台密碼改為：Zx8#kQ1p","Zx8#"),("密碼就是 qwer1234","qwer1234"),("Wi-Fi 密碼 coffee2024","coffee2024"),("wifi 密碼為 88889999","88889999"),("root 的密碼設定為「S3cure!pw」","S3cure"),("password is now Zx81kQ1p","Zx81"),
            ("password for the staging server: Abc!2345","Abc!"),("Password was changed to Zx81kQ1p yesterday","Zx81"),("db:\n  password: hunter\n  user: x","hunter"),("SMTP_PASS=abcd efgh ijkl","abcd"),("DATABASE_PW: x9x9x9","x9x9"),
            ("user,password\namy,Qwe12345","Qwe12345"),("- name: DB_PASSWORD\n  value: letmein99","letmein99"),("## 密碼\nAb12cd34","Ab12cd34"),("Server=a;Password=My Pass 99;Database=b","Pass 99"),("<password>Ab12cd34</password>","Ab12cd34"),
            ("docker login -u amy -p Qwe12345 reg.io","Qwe12345"),("redis-cli -a foobared99","foobared99"),("Set-Cookie: sid=abc; Path=/","sid=abc"),("PIN 碼：4829","4829"),("備用碼：1234 5678、9012 3456","1234 5678"),("帳號密碼是 admin 跟 Ab12cd34","Ab12cd34"),
            ("助記詞：apple banana cherry dog elephant frog grape horse","banana"),("passwd admin123","admin123"),("密碼（正式）是 Zx81kQ1p","Zx81"),("我的 GitHub token 是 abcd1234efgh5678","abcd1234"),("ENCRYPTION_KEY=0f1e2d3c4b5a69788796a5b4c3d2e1f0","0f1e"),("\"password\":\"abc\\\"123x\"","abc"),("密碼 = `foo bar 9`","bar 9"),("密碼統一用 Summer#24","Summer#24"),("password：\n\n  Ab12cd34","Ab12cd34"),("PASSWORD: 'aws2026'","aws2026"),("密碼：aws2026","aws2026"),("Bearer abcdef1234567890abcdef","abcdef1234"),
        ];
        for (text, gone) in gone {
            let out = take_out(text).0;
            assert!(!out.contains(gone), "{text}: {out}");
            assert_eq!(take_out(&out).1, 0, "once is enough: {text}");
        }
        #[rustfmt::skip]
        let kept = [
            "把密碼改為一次性驗證碼，客訴少 30%","驗證碼簡訊成本每月省 12000 元","key results: 2026Q3 完成","Session: 45 分鐘的分享","auth 模組重寫，涵蓋 95% 測試","Cookie 同意視窗改版，轉換率 +12%","PIN: 4 digits","密碼規則：8-16 碼","密碼重設信開信率 45%","token 成本由 US$1200 降到 300","My key achievement: grew sales by 30%","用 mysql -h localhost 匯入 20 萬筆","curl -u 參數教學","密碼用 bcrypt 雜湊","密碼改用 passkey","密碼管理導入 1Password Business 給 120 人","security code review 每週 2 次","backup code: 沒有","authored 12 patents","The password is reset every 90 days","session 逾時由 30 分鐘改為 15 分鐘","使用 Next.js 15.2 與 React 19","版本 2026.12.27-beta","主持 2025-Q4-Roadmap-Planning-Workshop","檔案 Interview_Final_Version_2026_ZhTW_Reviewed_ByManager.pdf","https://docs.example.com/a/b/c-d-e-f-guide-2026","Token Ring 網路維護","憑證更新由 2 天縮短為 10 分鐘","CSRF 防護與 XSS 修補 14 處","密碼：請洽資訊部","| 功能 | token | 成本 |\n|---|---|---|\n| 摘要 | 12000 | 0.3 |","帳號密碼登入改成 Google 登入","密碼 90 天更換一次","PASS 率 98%","pass: 98/100","secret sauce is teamwork","API token 每 90 天輪替","導入 Vault 管理 300 個 secrets",
        ];
        for kept in kept {
            assert_eq!(take_out(kept), (kept.into(), 0));
        }
    }

    /// From thirty samples that were made up without knowing the rules, and
    /// what they missed. What still gets through: "進去要打 ak52013mei".
    #[test]
    fn what_a_blind_test_found() {
        for (text, gone) in [
            ("報帳系統我改過了，新的那組是「Tq9!vmLe44」，下次用這個。", "Tq9!"),
            ("Google 帳號的備用碼還剩這幾個：4821 9037、7715 2648、0394 8862", "2648"),
            ("AWS_SECRET_ACCESS_KEY=Qm7pL2vX9dR4tK8wN1bY \\\nH6jF3sG5aZ0cE2uI7oPx", "H6jF"),
            ("門禁主機的管理者 PIN 碼 = 【830174】，停電重開後要輸一次。", "830174"),
        ] {
            let out = take_out(text).0;
            assert!(!out.contains(gone), "{text}: {out}");
        }
        for kept in ["報表檔名：2026Q4_TW_channel_sellthrough_weekly_v2_final.xlsx，放在共用硬碟。", "R&D2026Budget 專案"] {
            assert_eq!(take_out(kept), (kept.into(), 0));
        }
    }

    #[test]
    fn only_a_real_key_by_its_form_is_sure() {
        assert_eq!(sure(&format!("密碼 abcd1234，{} 和\n-----BEGIN PRIVATE KEY-----\n{}", fake("ghp_", 36), fake("MII", 60))).len(), 2);
        assert_eq!(sure(&format!("token: {}", fake("sk-", 40))).len(), 1, "a label changes nothing");
        let text = "用 0123456789abcdef0123456789abcdef 呼叫";
        assert_eq!((sure(text).len(), lines(text).len()), (0, 1));
        // The hole of one that was taken out ends the next.
        assert_eq!(take_out("密碼：［已移除 3］ 與 token 用量").1, 0);
    }

    #[test]
    fn a_long_text_takes_no_time() {
        for unit in ["負責 password 與 token 用量 Ab12cd34 | x, y https://example.com/a?b=c\n    key: value1234\n", "://a:", "密碼 ", "password,", "sshpass ", "-----BEGIN PRIVATE KEY"] {
            crate::interview::work::evenly(unit, |text| drop(take_out(text)));
        }
    }

    #[test]
    fn work_with_secrets_is_no_secret() {
        for kept in [
            "負責 token 用量控管", "密碼重設流程改善", "密碼：重設流程改善", "把每月 token 用量由 1,200,000 降到 400,000", "每日 token：1200000", "max_tokens: 12000", "token 上限 128K",
            "導入 SSO，取代密碼登入", "密碼：OAuth 改造", "密碼是大家最常忘記的東西", "金鑰管理制度，每 90 天輪替", "設計 password reset flow", "Password: reset flow redesign",
            "Password policy for 1200 employees", "Secret Santa 活動", "用 JWT 做登入", "token-based authentication", "Tokenizer: BPE 改寫", "秘書 secretary: Amy", "密碼是 SSO 的一部分",
            "The token is important", "sk-learn pipeline 與 sk-learn-feature-pipeline-example", "commit 0123456789abcdef0123456789abcdef01234567", "API key 管理", "API key: 每季輪替", "憑證到期通知自動化",
            "/Users/Shared/Projects/Interview2026/Reports", "導入 1Password 給 300 人", "負責權杖 Token 2.0 升級", "帶 25 人，客訴由 12% 降到 3%",
        ] {
            assert_eq!(take_out(kept), (kept.into(), 0));
        }
    }

    /// On a card or in a job: the place, and the rest of the line stays.
    #[test]
    fn what_was_written_on_a_card_loses_only_the_secret() {
        let key = fake("sk-ant-api03-", 60);
        for (text, gone, stays) in [
            ("後台帳號 admin，密碼：Sunny2024!，帶 8 人維運", "Sunny2024", "帶 8 人維運"),
            ("WiFi 密碼是 maple9lake", "maple9lake", "WiFi 密碼是"),
            ("WiFi 密碼\nmaple9lake\n帶領 8 位正職", "maple9lake", "帶領 8 位正職"),
            ("password: maple-Lake-42\nled 5 people", "maple-Lake-42", "led 5 people"),
            ("串接 {key} 做客服", &key, "做客服"),
            ("DATABASE_PASSWORD=pg_Zx81kLmQ0w", "pg_Zx81", ""),
            ("postgresql://app:fE3nTq8sLp@10.0.3.12:5432/orders", "fE3nTq8sLp", ""),
            ("提款卡 PIN 是 5903", "5903", "提款卡"),
            ("我的身分證 A123456789，2024 年到職", "A123456789", "2024 年到職"),
            ("證件 Ａ１２３４５６７８９ 已繳", "１２３４５６", "已繳"),
            ("身分證字號：Z987654321", "987654", "身分證字號"),
            ("護照號碼 312456789，去過 12 國", "312456789", "去過 12 國"),
            ("SSN: 123-45-6789", "123-45", ""),
            ("刷卡測試用 4111 1111 1111 1111，成功率 99%", "4111", "成功率 99%"),
            ("card 5500-0000-0000-0004", "5500", "card"),
            ("助記詞：apple river candle orbit maple tunnel frost ginger violin harbor meadow copper", "river candle", "助記詞"),
        ] {
            let text = text.replace("{key}", &key);
            let out = written(&[&text]).remove(0);
            assert!(!out.contains(gone) && out.contains(stays) && out.contains(GONE), "{text}: {out}");
            assert_eq!(out.lines().count(), text.lines().count(), "{out}");
            assert_eq!(written(&[&out]), [out.clone()], "once is enough");
        }
        // The title says what is below it, and each part is still where it was.
        let out = written(&["公司 WiFi 密碼", "maple9lake\n帶領 8 位正職", "", "門市"]);
        assert_eq!(out, ["公司 WiFi 密碼", &format!("{GONE}\n帶領 8 位正職"), "", "門市"]);
    }

    #[test]
    fn a_number_goes_for_the_name_of_a_paper_only_right_after_it() {
        for text in [
            "護照辨識系統累計處理 150000000 筆", "護照 150000000 筆", "護照辨識系統上線，累計 150000000 筆", "passport scanner handled 150000000 pages", "身分證 OCR 每年 1200000000 張",
            "料號 A123456789", "型號：A123456789", "訂單編號 A123456789 出貨延遲", "料號 B987654321、A123456789", "產品編號：A123456789，良率 98%", "part no. A123456789", "處理訂單 A123456789 的退貨",
        ] {
            assert_eq!(written(&[text]), [text]);
        }
        for (text, gone) in [
            ("護照號碼 312456789", "3124"), ("護照：312456789", "3124"), ("護照號碼為 312456789", "3124"), ("Passport No. 312456789", "3124"), ("my passport number is 312456789", "3124"), ("SSN 123-45-6789", "123-45"),
            ("身分證統一編號：A123456780", "A1234"), ("身分證 A123456789", "A1234"), ("證件編號 A123456789", "A1234"), ("訂單 5566，本人 A123456789", "A1234"), ("A123456789", "A1234"),
        ] {
            let out = written(&[text]).concat();
            assert!(!out.contains(gone) && out.contains(GONE), "{text}: {out}");
        }
    }

    #[test]
    fn what_was_written_is_looked_at_once_and_kept_for_a_while() {
        let all = Kept(Mutex::new(None));
        let done = |parts: &[&str]| {
            let before = WRITTEN.get();
            let out = all.get(parts);
            assert_eq!(*out, written(parts));
            WRITTEN.get() - before - 1
        };
        let a = ["只在這個檢查裡的卡", "後台密碼：Sunny2024!，帶 8 人維運"];
        assert_eq!([done(&a), done(&a), done(&a)], [1, 0, 0]);
        assert_eq!(done(&["只在這個檢查裡的卡", "後台密碼：Sunny2025!，帶 8 人維運"]), 1, "it was changed");
        assert_eq!(done(&["只在這個檢查裡的卡後台密碼：Sunny2024!，帶 8 人維運"]), 1, "in other parts");
        // Still in use while many others come, and gone after them.
        for i in 0..300 {
            all.get(&[&format!("只在這個檢查裡的第 {i} 張")]);
            assert_eq!(done(&a), 0);
        }
        (0..300).for_each(|i| drop(all.get(&[&format!("只在這個檢查裡的另外第 {i} 張")])));
        assert_eq!(done(&a), 1);
    }

    /// Every made-up career there is, as titles, keywords and points.
    #[test]
    fn a_career_on_a_card_stays_as_it_is() {
        const MORE: &[&str] = &[
            "RAG 客服", "知識庫 3 萬篇文件\n錯誤率由 12% 降到 3%", "費用下降四成\n共 1,200 人使用", "客服專線 02-2765-4321，手機 0912-345-678", "+886 2 2765 4321\n0800-123-456", "service@example.com", "https://portfolio.example.com/projects?page=2",
            "2019-2020 2021-2022 2023-2024", "2019 2020 2021 2022", "營收 12000000 元\n庫存 4500000000 件", "型號 MX-3000、G502X、A15-0800", "料號 A1234567、B2-88120034", "條碼 4710088412345", "導入 GPT-4o、Claude3、Qwen2.5-72B", "Token, RAG, API\nGPT-4o, Claude3, K8s",
            "密碼, 登入, SSO\nOAuth2, SAML2, Auth0", "密碼重設\nOAuth2", "忘記密碼\nCRM2.0", "弱密碼\niPhone15", "登入, 密碼\nMX-3000", "金鑰管理\nAWS-KMS\n3 個月內完成", "password: 2024 redesign of the reset flow", "密碼：2024 年改版", "密碼改版：2024 上線", "驗證碼改成 6 碼，成功率 98%", "Security code 2025 rollout", "Recovery phrase: designed the whole flow for customers to restore wallets",
            "護照辨識系統，每天 12000 本", "身分證辨識率 99.2%，每月 1200000 張", "信用卡業務，核卡 4500 張，刷卡金額 NT$32,000,000", "PIN 碼輸入頁改版", "駕照換發：2023/04 到 2025/09", "保險箱銷售 35 臺", "ISO27001、CCNA、SAA-C03", "SHA-256\nbcrypt", "iPhone 15 Pro Max\nRTX4090\nPS5",
        ];
        let mut bad = vec![];
        let all: Vec<&str> = samples::NORMAL.iter().chain(samples::CAREER).chain(MORE).copied().collect();
        for (n, text) in all.iter().enumerate() {
            for card in [vec![*text], vec!["", text, "帶領 8 位正職", ""], vec![*text, "登入, API", all[(n + 1) % all.len()], text]] {
                if written(&card) != card {
                    bad.push(format!("{card:?}: {:?}", written(&card)));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
