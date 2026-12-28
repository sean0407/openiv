//! What a line of a talk says of the lines below it: that it asks how something
//! is done, or that a secret comes next. And how a secret sounds when it is read
//! out. The rules are in `facts`, "What never leaves"; all of this is only for a
//! talk, not for what is imported.

use std::borrow::Cow;

use super::{DIGITS, Hint, Kind, PAUSES, about, asks, bare_value, hints, is_told, is_value, known, person, text};

/// What a line says of those below it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Says {
    /// It has a word for a secret, or for something private.
    pub hint: bool,
    /// It asks how, why, with what or whether.
    pub how: bool,
    pub next: Next,
    /// What comes next is a part of a number: "卡號末四碼".
    pub part: bool,
    /// It has a secret that is read out.
    pub itself: bool,
    /// "大家最常外洩的是密碼，就是": it ends like one that tells a secret, and is
    /// about secrets. `how` as well.
    pub tale: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Next {
    #[default]
    Anything,
    /// "密碼是", "my password is": the secret.
    Told,
    /// "密碼是什麼": the secret, by the other one.
    Wanted,
}

/// "密碼" as the rest of a question that broke off is no longer than this.
const REST: usize = 12;

/// `said`: who, and the line, as `without_fillers` and `without_tools` leave it.
pub(super) fn says<W: PartialEq>(said: &[(W, String)]) -> Vec<Says> {
    let mut out: Vec<Says> = vec![];
    for (i, (who, line)) in said.iter().enumerate() {
        let c: Vec<char> = line.chars().collect();
        let hints = hints(&c);
        let parts = parts(line);
        let hint = !hints.is_empty() || !parts.is_empty() || person::heads(&c) || asks(&c);
        // Most lines are about nothing of the kind: they needn't be gone over.
        if !hint {
            out.push(Says { how: said.get(i + 1).is_some_and(|n| n.0 == *who && n.1.chars().count() <= REST) && has_way(line), itself: code(line), ..Says::default() });
            continue;
        }
        let tale = next(&c, &hints) == Next::Told && is_tale(&c, &hints);
        let next = if tale { Next::Anything } else { next(&c, &hints) };
        // "你們怎麼儲存" / "密碼"
        let broken = i > 0 && out[i - 1].how && !out[i - 1].hint && said[i - 1].0 == *who && c.len() <= REST;
        out.push(Says {
            hint,
            how: next == Next::Anything && (broken || tale || has_way(line)),
            next,
            part: parts.iter().any(|to| only(&line[*to..], &["是什麼", "是多少", "多少", "是", "呢", "are", "is"])),
            itself: code(line) || hints.iter().any(|h| reads(&c, h)) || parts.iter().any(|to| four(&line[*to..])),
            tale,
        });
    }
    out
}

/// "1Password" isn't about a password. As long as it was.
pub(super) fn without_tools(line: &str) -> String {
    const TOOL: &str = "1password";
    let small = line.to_ascii_lowercase();
    let mut out = line.to_string();
    for (i, _) in small.match_indices(TOOL) {
        out.replace_range(i..i + TOOL.len(), "Bitwarden");
    }
    out
}

/// Without what is only said while they think: "密碼就是呃", "S u n 呃 2 0 2 4",
/// "my password is um". Only for a look at it, as it is shorter then.
pub(super) fn without_fillers(line: &str) -> String {
    const SIGHS: [char; 9] = ['呃', '嗯', '喔', '哦', '噢', '唔', '欸', '誒', '痾'];
    const THAT: &str = "那個";
    let sigh = |w: &str| ["um", "umm", "uh", "uhh", "uhm", "er", "erm", "hm", "hmm"].iter().any(|s| s.eq_ignore_ascii_case(w));
    let mut out = line.to_string();
    if out.contains(SIGHS) || out.contains(THAT) {
        let c: Vec<char> = line.chars().collect();
        let told = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || DIGITS.contains(*c));
        // "那個專案" is a word of the sentence.
        let apart = |c: Option<&char>| c.is_none_or(|c| !c.is_alphanumeric() || SIGHS.contains(c)) || told(c);
        let mut i = 0;
        out.clear();
        while i < c.len() {
            let before = i.checked_sub(1).map(|i| &c[i]);
            let n = if SIGHS.contains(&c[i]) { 1 } else if c[i..].starts_with(&['那', '個']) && apart(c.get(i + 2)) { 2 } else { 0 };
            if n == 0 {
                out.push(c[i]);
            } else if told(before) || told(c.get(i + n)) {
                out.push(' ');
            }
            i += n.max(1);
        }
    }
    if out.split(|c: char| !c.is_ascii_alphanumeric()).any(sigh) {
        out = out.split_inclusive(|c: char| !c.is_ascii_alphanumeric()).map(|p| {
            let word = p.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
            if sigh(word) { &p[word.len()..] } else { p }
        }).collect();
    }
    out
}

/// Nothing but what is said until it comes: "等一下喔", "我想一下".
pub(super) fn waits(line: &str) -> bool {
    only(line, &[
        "讓我想一下", "我想一下", "我想一想", "我想想", "想一下", "我看一下", "我查一下", "我找一下", "我慢慢唸", "我唸給你聽", "你先記一下", "你記一下", "等我一下", "你等一下", "稍等一下", "等一下", "等等", "稍等", "不好意思", "抱歉", "沒關係", "慢慢來", "那個", "這個", "就是", "然後", "我記得", "好了", "好的", "好", "對", "欸", "啊", "吧", "呢", "嗯", "喔",
        "letmethink", "letmesee", "letmecheck", "holdon", "hangon", "givemeasecond", "givemeasec", "justasecond", "justamoment", "justasec", "onesecond", "onemoment", "onesec", "asecond", "amoment", "asec", "youknow", "sorry", "please", "okay", "wait", "well", "yeah", "yes", "ok", "so",
    ])
}

/// Whether a line that ends like "密碼是" is a story about secrets: "大家最常外洩的
/// 是密碼，就是". In doubt it isn't: what comes next goes then.
fn is_tale(c: &[char], hints: &[(usize, usize, Hint)]) -> bool {
    let Some((from, to, _)) = hints.last().copied() else { return false };
    let before = text(&c[..from]).to_lowercase();
    let before = before.trim_end_matches(|c: char| !c.is_alphanumeric());
    let any = |words: &[&str]| words.iter().any(|w| before.contains(w));
    let ends = |words: &[&str]| words.iter().any(|w| before.ends_with(w));
    // "我最常用的是密碼，就是"
    if any(&["我的", "你的", "用的", "給你", "跟你", "告訴", "唸", "念給", "記一下", "共用", "my ", "your ", "our "]) {
        return false;
    }
    // "最後一組密碼，就是", "最新的那個密碼" and "the most recent password" are one of
    // them: 最 alone says nothing.
    let of_many = any(&["最常", "最多", "最大", "最容易", "最弱", "最怕", "最難", "最重要", "最主要", "最嚴重", "最普遍", "大部分", "多數", "通常", "常常", "經常", "往往", "很多", "大家", "一般", "外洩", "問題", "原因", "風險", "重點", "most common", "most often", "most people", "most of", "most users", "often", "usually", "people", "problem", "risk", "weak"]);
    let apart = c[to..].iter().find(|c| **c != ' ').is_some_and(|c| "，,".contains(*c));
    of_many && (ends(&["是", "像", "例如", "比如", "包括", " is", " is the", " is a", " are"]) || apart && !ends(&["的", "組", "個", "串", "次", "新", "這", "那"]))
}

/// Words of a question about how, with what or whether they have done it.
const WAYS: [&str; 34] = [
    "怎麼", "怎么", "如何", "怎樣", "多久", "幾組", "幾個", "什麼是", "什么是", "為什麼", "為何", "什麼工具", "什麼方法", "什麼方式", "用什麼", "哪", "看法", "覺得", "認為", "熟不熟", "熟悉", "了解", "瞭解", "有沒有", "會不會", "是不是", "用過", "做過", "碰過", "管理過", "過幾", "經驗", "看待", "作法",
];
const WAYS_ENGLISH: [&str; 19] = [
    "how", "why", "which", "familiar", "experience", "what do", "what would", "what did", "what kind", "what tool", "what tools", "have you", "do you", "did you", "are you", "would you", "tell me about", "think about", "think of",
];

fn has_way(line: &str) -> bool {
    WAYS.iter().any(|w| line.contains(w)) || line.contains(|c: char| c.is_ascii_alphabetic()) && {
        let words = [" ", &line.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " "), " "].concat();
        WAYS_ENGLISH.iter().any(|w| words.match_indices(w).any(|(i, _)| words[..i].ends_with(' ') && words[i + w.len()..].starts_with(' ')))
    }
}

/// Whether nothing but these words is in `rest`.
fn only(rest: &str, words: &[&str]) -> bool {
    let rest: String = rest.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    words.iter().fold(rest, |rest, w| rest.replace(w, "")).is_empty()
}

/// What comes after a line that ends in a word for a secret, or in one and "is".
fn next(c: &[char], hints: &[(usize, usize, Hint)]) -> Next {
    let Some((from, to, hint)) = hints.last().copied() else { return Next::Anything };
    let line = text(c).to_lowercase();
    let rest = text(&c[to..]).to_lowercase();
    let name = text(&c[from..to]);
    // "登入是" is about anything.
    let topic = hint == Hint::Key && about(&c[..to]).is_some();
    if topic || !only(&rest, &["我想一下", "我記得", "那個", "這個", "是什麼", "是多少", "是哪個", "什麼", "多少", "號碼", "如下", "應該", "好像", "就是", "是", "呢", "嗎", "啊", "is", "are", "was"]) || ["重設", "重置", "忘記", "更換", "reset"].iter().any(|w| line.contains(w)) {
        return Next::Anything;
    }
    let what = ["what is ", "what's ", "what was "].iter().any(|w| line.contains(w)) && name.is_ascii();
    // "你覺得好的密碼是什麼"
    let opinion = ["覺得", "認為", "看法", "怎麼看"].iter().any(|w| line.contains(w));
    if what || ["什麼", "多少", "哪個"].iter().any(|w| rest.contains(w)) {
        return if opinion { Next::Anything } else { Next::Wanted };
    }
    let words = rest.split(|c: char| !c.is_alphanumeric()).any(|w| ["is", "are", "was"].contains(&w));
    let sign = (rest.contains("如下") || rest.contains([':', '：'])) && !has_way(&line);
    if words || sign || rest.contains('是') { Next::Told } else { Next::Anything }
}

/// Words of a sentence, and hardly of a password.
const OF_A_SENTENCE: &[&str] = &[
    "a", "an", "the", "is", "are", "was", "were", "be", "been", "it", "its", "we", "i", "you", "they", "he", "she", "to", "of", "on", "in", "at", "by", "for", "from", "with", "and", "or", "but", "so", "not", "no", "never", "every", "all", "my", "our", "your", "their", "that", "this", "than", "then", "too", "very", "always", "only", "just", "do", "does", "did", "have", "has", "had", "will", "would", "can", "could", "as", "yes", "okay", "ok", "still", "quite", "pretty", "really",
];

fn of_a_sentence(s: &str) -> bool {
    s.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.len() > 1 && OF_A_SENTENCE.iter().any(|o| o.eq_ignore_ascii_case(w)))
}

/// English words that make no sentence: "correct horse battery staple".
pub(super) fn plain_words(s: &str) -> bool {
    s.contains(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphabetic() || c == ' ') && !of_a_sentence(s) && !s.split(' ').any(|w| ["i", "a"].iter().any(|o| o.eq_ignore_ascii_case(w)))
}

/// Numbers that are said as English words, as they are read out in Chinese:
/// "twenty twenty four" is "二零 二四".
pub(super) fn figures(s: &str) -> Cow<'_, str> {
    const ONES: [&str; 10] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    const TEENS: [&str; 10] = ["ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    const READ: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    let digit = |w: &str| ONES.iter().position(|o| o.eq_ignore_ascii_case(w)).or(w.eq_ignore_ascii_case("oh").then_some(0));
    let two = |w: &str| TEENS.iter().position(|o| o.eq_ignore_ascii_case(w)).map(|n| 10 + n).or_else(|| TENS.iter().position(|o| o.eq_ignore_ascii_case(w)).map(|n| 20 + n * 10));
    if !s.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| digit(w).is_some() || two(w).is_some()) {
        return s.into();
    }
    let mut out = String::with_capacity(s.len());
    // After "twenty".
    let mut tens = false;
    for piece in s.split_inclusive(|c: char| !c.is_ascii_alphanumeric()) {
        let word = piece.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        let after = &piece[word.len()..];
        if let Some(n) = digit(word) {
            if tens && n > 0 {
                // "二零 " and "四"
                out.pop();
                out.pop();
            }
            out.push(READ[n]);
            tens = false;
        } else if let Some(n) = two(word) {
            out.extend([READ[n / 10], READ[n % 10]]);
            tens = n >= 20 && [" ", "-"].contains(&after);
        } else {
            out += word;
            tens = false;
        }
        out += after;
    }
    out.into()
}

/// Read out: single letters and digits, or a few English words and three digits
/// or more. `s` went through `figures`.
pub(super) fn dictated(s: &str) -> bool {
    let (mut single, mut digits, mut words) = (0, 0, 0);
    for t in s.split(|c: char| c.is_whitespace() || PAUSES.contains(c) || ".。".contains(c)).filter(|t| !t.is_empty()) {
        let n = t.chars().count();
        if t.chars().all(|c| DIGITS.contains(c)) {
            digits += n;
            single += usize::from(n == 1);
        } else if !t.chars().all(|c| c.is_ascii_alphanumeric()) {
            return false;
        } else if n == 1 {
            single += 1;
        } else {
            words += 1;
        }
    }
    words == 0 && single >= 3 || digits >= 3 && words <= 4 && !of_a_sentence(s)
}

/// Whether what comes after a word for a secret is read out: "密碼是 S u n 2 0 2 4".
fn reads(c: &[char], (from, to, hint): &(usize, usize, Hint)) -> bool {
    let after = text(&c[*to..]);
    let after = after.trim_start_matches(['號', '碼', ' ']);
    let is = ["是", "就是", "應該是", "好像是", "大概是", "為", ":", "：", "is ", "are ", "was "].iter().find_map(|w| after.strip_prefix(w));
    let value = bare_value(is.unwrap_or(after));
    let read = figures(value);
    if dictated(&read) {
        // "account 300 people"
        return is.is_some() || !read.contains(|c: char| c.is_ascii_alphabetic()) || dictated(&read.replace(|c| DIGITS.contains(c), ""));
    }
    // "The password is hunter two two"
    let words: Vec<&str> = read.split(' ').collect();
    let digit = |w: &str| w.chars().count() == 1 && DIGITS.contains(w);
    let ends = matches!(words.len(), 3..=5) && words[words.len() - 2..].iter().all(|w| digit(w));
    if ends && is.is_some() && *hint != Hint::Key && words.iter().all(|w| digit(w) || w.chars().all(|c| c.is_ascii_alphabetic())) && !of_a_sentence(&read) {
        return true;
    }
    let mine = text(&c[..*from]).to_lowercase().split(' ').any(|w| w == "my");
    mine && is.is_some() && *hint != Hint::Key && about(&c[..*to]).is_none() && value.contains(' ') && plain_words(value)
}

/// "The code is nine three seven", with nothing else: a code may be anything, but
/// nobody counts like that. "Four oh four" is an answer of a server.
fn code(line: &str) -> bool {
    let small = line.to_ascii_lowercase();
    let Some(said) = ["the code is ", "my code is ", "the code's "].iter().find_map(|w| small.split_once(w)).map(|s| s.1) else { return false };
    let said = bare_value(said);
    let read = figures(said);
    let digits: Vec<char> = read.chars().filter(|c| DIGITS.contains(*c)).collect();
    let server = digits.len() == 3 && "一二三四五".contains(digits[0]) && digits[1] == '零';
    !said.contains(|c: char| c.is_ascii_digit()) && digits.len() >= 3 && !server && read.chars().all(|c| DIGITS.contains(c) || PAUSES.contains(c))
}

/// Where a word for the end of a number, or for the three on the back, ends.
fn parts(line: &str) -> Vec<usize> {
    const PARTS: [&str; 19] = [
        "末四碼", "後四碼", "末四位", "後四位", "末4碼", "後4碼", "末 4 碼", "後 4 碼", "背面三碼", "末三碼", "後三碼", "last four digits", "last 4 digits", "last four numbers", "last four", "last 4", "code on the back", "digits on the back", "numbers on the back",
    ];
    if !line.contains(['碼', '位']) && !line.contains(|c: char| c.is_ascii_alphabetic()) {
        return vec![];
    }
    let small = line.to_ascii_lowercase();
    PARTS.iter().flat_map(|w| small.match_indices(w).map(|(i, _)| i + w.len())).collect()
}

/// Whether three or four digits come next, that count nothing.
fn four(rest: &str) -> bool {
    let rest = figures(rest);
    let rest = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
    let rest = ["就是", "應該是", "是", "為", "are ", "is "].iter().find_map(|w| rest.strip_prefix(w)).unwrap_or(rest).trim_start_matches(|c: char| !c.is_alphanumeric());
    let to = rest.find(|c| !DIGITS.contains(c) && !PAUSES.contains(c)).unwrap_or(rest.len());
    let (read, after) = rest.split_at(to);
    let counts = !read.ends_with(['，', ',', '、']) && after.starts_with(|c: char| c.is_ascii_alphabetic() || "個张張筆家間人天年月次位組萬元%".contains(c));
    is_four(read) && !counts
}

/// Three or four digits and nothing else.
pub(super) fn is_four(s: &str) -> bool {
    s.chars().all(|c| DIGITS.contains(c) || PAUSES.contains(c)) && (3..=4).contains(&s.chars().filter(|c| DIGITS.contains(*c)).count())
}

/// Whether a line of talk looks like a secret and hardly like anything else.
/// `alone`: below a heading, where even a plain word is one.
pub(super) fn looks_like_one(line: &[char], alone: bool) -> bool {
    if !hints(line).is_empty() {
        // Looked at by itself.
        return false;
    }
    let said: String = line.iter().collect();
    let bare = figures(bare_value(&said));
    if known(&bare, Kind::Password) {
        return false;
    }
    // "Facebook" may answer a question.
    if is_value(line, alone) || is_told(&bare) && (alone || bare.contains(|c| DIGITS.contains(c))) {
        return true;
    }
    // "我都用 S U N 2 0 2 4"
    let end = bare.char_indices().rev().find(|(_, c)| !c.is_ascii_alphanumeric() && !DIGITS.contains(*c) && !PAUSES.contains(*c)).map_or(0, |(i, c)| i + c.len_utf8());
    let last = &bare[end..];
    dictated(last) && !last.split(' ').any(|w| known(w, Kind::Password))
}

#[cfg(test)]
mod tests {
    use crate::interview::secrets::{self, GONE};
    use crate::interview::Who::{Me, Them};

    #[test]
    fn a_code_in_number_words_goes_and_talk_of_code_stays() {
        let gone = |line: &str| secrets::talk(&[(Them, "Okay, go on"), (Me, line), (Them, "How many people were on it")]);
        for line in ["the code is nine three seven", "The code is nine, three, seven, one.", "Sure, the code is twenty forty six", "I think the code's oh four one nine"] {
            let out = gone(line);
            assert_eq!(out[1], GONE, "{line}");
            assert_eq!((out[0].as_str(), out[2].as_str()), ("Okay, go on", "How many people were on it"), "{line}");
        }
        for line in ["the code is four oh four", "the code is two, three lines at most", "the code is one file", "the code is five hundred", "the code is nine years old", "the code is in three parts", "the code is ninety percent tested", "the code is reviewed by two or three people"] {
            assert_eq!(gone(line)[1], line);
        }
    }
}
