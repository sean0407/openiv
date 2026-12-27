//! Takes keys, tokens, passwords and connection strings out of a text before
//! the person looks it over: an AI's memory may have some. What only talks
//! about them stays ("負責 token 用量控管"). Where it can't tell, it takes
//! them out: the person sees each place and can put it back.

/// What stands where something was taken out, with or without its number.
pub const GONE: &str = "［已移除］";
/// Stands for it (and for private details taken out) while looking.
const HOLE: char = '\u{e000}';

/// From where to where something secret goes, in characters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub from: usize,
    pub to: usize,
    /// A real key by its form: there is no reason to have it back.
    pub sure: bool,
}

/// Everything secret in the text, in order and apart from each other.
pub fn find(text: &str) -> Vec<Found> {
    let v = View::new(text);
    let c = &v.c[..];
    let sure = [blocks(c), links(c), tokens(c)].concat();
    let maybe = [loose_links(c), random(c), commands(c), tables(c), labels(&v)].concat();
    let mut all: Vec<Found> = sure.into_iter().map(|r| (r, true)).chain(maybe.into_iter().map(|r| (r, false)))
        // Not what was taken out before.
        .filter(|((a, b), _)| c[*a..*b].iter().any(|c| c.is_alphanumeric()))
        .map(|((a, b), sure)| Found { from: v.at[a], to: v.at[b - 1] + 1, sure })
        .collect();
    all.sort_by_key(|f| (f.from, f.to));
    let mut out: Vec<Found> = vec![];
    for f in all {
        match out.last_mut() {
            Some(l) if f.from < l.to => (l.to, l.sure) = (l.to.max(f.to), l.sure || f.sure),
            _ => out.push(f),
        }
    }
    out
}

/// The text without them, and how many there were.
#[cfg(test)]
pub fn take_out(text: &str) -> (String, usize) {
    let (mut text, mut n) = (text.to_string(), 0);
    // What is beside a hole may look different then.
    for _ in 0..ROUNDS {
        let found = find(&text);
        if found.is_empty() {
            break;
        }
        n += found.len();
        text = replace(&text, &found, |_, _| GONE.into());
    }
    (text, n)
}

pub const ROUNDS: usize = 8;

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
            let end = [&['［', '已', '移', '除'][..], &['［', '已', '遮']].iter().find(|w| all[i..].starts_with(w)).map(|w| i + w.len())?;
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
            if !matches!(real, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{feff}' | '\u{ad}' | '\r') {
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
    (from..c.len()).find(|i| !ok(c[*i])).unwrap_or(c.len())
}

/// The same, but not further than `most`.
fn run_most(c: &[char], from: usize, most: usize, ok: impl Fn(char) -> bool) -> usize {
    run(&c[..c.len().min(from + most)], from, ok)
}

fn line_end(c: &[char], from: usize) -> usize {
    run(c, from, |c| c != '\n')
}

fn line_start(c: &[char], i: usize) -> usize {
    (0..i).rev().find(|j| c[*j] == '\n').map_or(0, |j| j + 1)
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
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        let begin = ["-----BEGIN ", "---- BEGIN "].iter().find(|b| at(c, i, b));
        let putty = at(c, i, "PuTTY-User-Key-File-");
        let Some(head) = begin.map(|b| run(c, i + b.len(), |c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == ' ')).or(putty.then_some(i)) else {
            i += 1;
            continue;
        };
        if !putty && !text(&c[i..head]).contains("PRIVATE KEY") {
            i = head;
            continue;
        }
        let ends = if putty { "Private-MAC:" } else { "-- END " };
        let end = (head..c.len()).find(|j| at(c, *j, ends) || (!putty && at(c, *j, "-----END ")));
        // Another one begins before it: this one is cut off.
        let end = end.filter(|e| !(head..*e).any(|j| at(c, j, "-----BEGIN ")));
        let end = end.map(|j| if putty { line_end(c, j) } else { run(c, run(c, j + 9, |c| c != '-' && c != '\n'), |c| c == '-') });
        let end = end.unwrap_or_else(|| {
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
        });
        out.push((i, end));
        i = end.max(i + 1);
    }
    out
}

fn of_a_link(c: char) -> bool {
    c.is_ascii_graphic() && !"\"'`<>|".contains(c)
}

fn scheme(c: &[char], i: usize) -> usize {
    (0..i).rev().take_while(|j| c[*j].is_ascii_alphanumeric() || "+.-".contains(c[*j])).last().unwrap_or(i)
}

/// Addresses with a name and a password in them, whole.
fn links(c: &[char]) -> Vec<Range> {
    let mut out = vec![];
    for i in (0..c.len()).filter(|i| at(c, *i, "://")) {
        let from = scheme(c, i);
        let to = run_most(c, i + 3, 4096, of_a_link);
        let host = run_most(c, i + 3, 4096, |c| of_a_link(c) && !"/?#".contains(c));
        let web = at_any(c, from, "http");
        // A webhook's address is its key.
        let hook = ["hooks.slack.com/services/", "/api/webhooks/", "webhook.office.com/", "/webhook/", "/hooks/"].iter().any(|h| {
            let n = h.chars().count();
            (i..to).find(|j| at(c, *j, h)).is_some_and(|j| to - j >= n + 16 && has(&c[j + n..to], char::is_ascii_digit))
        });
        // A password may have a slash in it, where a page's path may have @.
        let user = (i + 3..if web { host } else { to }).rev().find(|j| c[*j] == '@');
        if hook || user.is_some_and(|u| c[i + 3..u].contains(&':') || u - i > 18) {
            out.push((from, to));
        }
    }
    out
}

/// The same with a space in the password.
fn loose_links(c: &[char]) -> Vec<Range> {
    let mut out = vec![];
    for i in (0..c.len()).filter(|i| at(c, *i, "://")) {
        let from = scheme(c, i);
        let user = run(c, i + 3, |c| of_a_link(c) && !":/@".contains(c));
        if at_any(c, from, "http") || c.get(user) != Some(&':') {
            continue;
        }
        let end = run_most(c, user, 62, |c| c.is_ascii_graphic() && c != '@' || c == ' ');
        // "localhost:5432/shop" is a port.
        let port = run(c, user + 1, |c| c.is_ascii_digit());
        let port = port > user + 1 && c.get(port).is_none_or(|c| " /?,;".contains(*c));
        if !port && c.get(end) == Some(&'@') && end - user <= 60 && c.get(end + 1).is_some_and(char::is_ascii_alphanumeric) {
            out.push((from, run(c, end, of_a_link)));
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
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_alphanumeric() || (i > 0 && c[i - 1].is_ascii_alphanumeric()) {
            i += 1;
            continue;
        }
        let to = run(c, i, |c| c.is_ascii_alphanumeric() || "_-.".contains(c));
        // Not the full stop after it.
        let to = to - c[i..to].iter().rev().take_while(|c| **c == '.' || **c == '-').count();
        let known = KINDS.iter().any(|(begin, more, digit)| {
            let from = i + begin.len();
            at(c, i, begin) && to >= from + more && (!digit || has(&c[from..to], char::is_ascii_digit)) && match *begin {
                "AKIA" | "ASIA" => c[from..from + more].iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()),
                "SK" | "key-" | "dapi" => c[from..from + 32].iter().all(char::is_ascii_hexdigit),
                "xox" => c[from].is_ascii_lowercase() && c[from + 1] == '-',
                "secret_" => !wordy(&c[from..to]),
                _ => true,
            }
        });
        // A Telegram bot's.
        let digits = run(c, i, |c| c.is_ascii_digit());
        let bot = (8..=10).contains(&(digits - i)) && c.get(digits) == Some(&':');
        let bot = Some(run(c, digits + bot as usize, |c| c.is_ascii_alphanumeric() || "_-".contains(c))).filter(|e| bot && e - digits > 30);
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
        let end = (to..c.len()).find(|j| "\n;|".contains(c[*j]) && c[j - 1] != '\\').unwrap_or(c.len());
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
            let to = run(c, from, |c| if quote.is_some() { Some(c) != quote && c != '\n' } else { c.is_ascii_graphic() });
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
            for (column, (a, b)) in head.iter().enumerate() {
                let names: Vec<Label> = names(&c[*a..*b]);
                // In a list with commas it says nothing else.
                let whole = |l: &Label| c[*a..a + l.from].iter().chain(&c[a + l.to..*b]).all(|c| !c.is_alphanumeric());
                let Some(label) = names.iter().find(|l| matches!(l.kind, Kind::Password | Kind::Counted) && (whole(l) || by == '|' && b - a < 24)) else { continue };
                for row in &lines[n + 1..] {
                    if rule(*row) {
                        continue;
                    }
                    let row = cells(*row, by);
                    if row.len() != head.len() {
                        break;
                    }
                    let (a, b) = row[column];
                    let from = run(c, a, |c| " \t`*\"'".contains(c)).min(b);
                    let to = run(c, from, |c| c.is_ascii_graphic() && c != '`' && c != '"').min(b);
                    let v = &c[from..to];
                    let odd = has(v, |c| c.is_ascii_punctuation() && !"-/.".contains(*c));
                    if v.len() >= 4 && (has(v, char::is_ascii_digit) && has(v, char::is_ascii_alphabetic) || odd || label.kind == Kind::Password && v.len() >= 6) && !harmless(v, label.kind, c, to) {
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
    let mut out = vec![];
    for i in 0..c.len() {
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
    let mut i = run(c, to, |c| " \t*\"'`])」』\\".contains(c));
    if l.kind == Kind::Pin && c.get(i) == Some(&'碼') {
        i = run(c, i + 1, blank);
    }
    // "密碼（測試機）：", "password (admin):"
    if c.get(i).is_some_and(|c| "([".contains(*c)) {
        let end = run_most(c, i, 26, |c| !")]\n".contains(c));
        let next = run(c, end + 1, |c| " *".contains(c));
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
            let near = run_most(c, i, 60, |c| c != '\n');
            let mut j = i;
            let mut said = false;
            while j < near {
                let end = run(c, j, |c| c.is_ascii_alphabetic());
                let word = text(&c[j..end]).to_lowercase();
                if ["is", "was", "to"].contains(&word.as_str()) {
                    said = true;
                } else if !["now", "set", "changed", "reset", "still", "currently", "are", "be"].contains(&word.as_str()) {
                    break;
                }
                j = run(c, end, |c| c == ' ');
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
        let next = (line_end(c, i) + 1).min(c.len());
        let line = &c[next..line_end(c, next)];
        if line.contains(&'-') && line.iter().all(|c| "|-: ".contains(*c)) {
            return None;
        }
    }
    let i = if how == How::Space { i } else { run(c, i, |c| ":=|→>-~ \t*[(\\".contains(c)) };
    Some((i, how))
}

/// What comes after a label.
fn labels(v: &View) -> Vec<Range> {
    let c = &v.c[..];
    let mut out = vec![];
    for l in names(c) {
        if let Some((i, how)) = follows(c, &l) {
            value(v, &l, i, how, &mut out);
        }
    }
    out
}

/// To the end of the line, or where it goes on in Chinese.
fn rest(c: &[char], from: usize) -> usize {
    let end = run(c, from, |c| c.is_ascii_graphic() || blank(c));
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
            while let Some(more) = Some(run(c, end, |c| "、，, ".contains(c))).filter(|m| *m > end && c.get(*m).is_some_and(char::is_ascii_digit)) {
                end = rest(c, more).max(more + 1);
            }
            let first = &c[i..run(c, i, |c| c.is_ascii_graphic())];
            let digits = first.iter().filter(|c| c.is_ascii_digit()).count();
            if how != How::Space && first.len() >= 4 && (digits >= 4 || digits > 0 && has(first, char::is_ascii_alphabetic)) && !harmless(first, kind, c, i + first.len()) {
                out.push((i, end));
            }
            return;
        }
        Kind::Words => {
            let end = line_end(c, i);
            if how != How::Space && c[i..end].split(|c| !c.is_alphanumeric()).filter(|w| !w.is_empty()).count() >= 6 {
                out.push((i, end));
            }
            return;
        }
        _ => {}
    }
    if kind == Kind::Auth || kind == Kind::Counted {
        // "Authorization: Bearer …"
        let word = run(c, i, |c| c.is_ascii_alphabetic());
        if signed && ["bearer", "basic", "token", "apikey", "digest", "key"].contains(&text(&c[i..word]).to_lowercase().as_str()) && c.get(word) == Some(&' ') {
            i = run(c, word, |c| c == ' ');
        }
    }
    let open = c.get(i).and_then(|x| OPEN.chars().position(|o| o == *x));
    if let Some(n) = open {
        let first = i + 1;
        let close = CLOSE.chars().nth(n).unwrap_or('"');
        let end = run(c, first, |c| c != close && c != '\n');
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
    let end = (i..c.len()).find(|j| !v.real[*j].is_ascii_graphic() && !v.real[*j].is_alphanumeric() || !c[*j].is_ascii_graphic() || "\"'`|".contains(c[*j]) || at(c, *j, "</")).unwrap_or(c.len());
    // "Password=My Pass 1;Database=x"
    if how == How::Assigned && kind == Kind::Password {
        let semi = run(c, i, |c| c.is_ascii_graphic() && c != ';' && c != '=' || c == ' ');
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
        let gap = run(c, end, blank);
        let next = run(c, gap, |c| "/,、 \t跟和與及;".contains(c));
        let to = run(c, next, |c| c.is_ascii_graphic() && !"\"'`|".contains(c));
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
    let line = run(c, i, char::is_whitespace);
    let from = run(c, line, |c| "> -*`\"'".contains(c));
    // Kubernetes: the name on one line, "value: …" on the next.
    let named = ["value:", "Value:", "VALUE:"].iter().any(|w| at(c, from, w));
    let from = if named { run(c, from + 6, |c| " \"'".contains(c)) } else { from };
    let end = line_end(c, from);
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
    let indent = |i: usize| run(c, i, blank) - i;
    let own = indent(line_start(c, l.from));
    let mut at = line_start(c, line);
    for _ in 0..30 {
        let end = line_end(c, at);
        if at >= c.len() || indent(at) <= own && c.get(at) != Some(&'-') {
            break;
        }
        let first = run(c, at, |c| " \t-*".contains(c));
        let colon = (first..end).find(|j| c[*j] == ':' && c.get(j + 1).is_some_and(|c| blank(*c)));
        let key = colon.map(|j| text(&c[first..j]).to_lowercase()).unwrap_or_default();
        let from = run(c, colon.map_or(first, |j| j + 1), |c| " \t\"'".contains(c)).min(end);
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
    let last = c.get(run(c, end, blank)).is_none_or(|c| !c.is_alphanumeric());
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
    const UNITS: [&str; 26] = [
        "minute", "minutes", "min", "mins", "second", "seconds", "sec", "s", "hour", "hours", "hr", "hrs", "h", "day", "days", "d", "week", "weeks", "month", "months", "year", "years", "char", "chars", "characters", "digits",
    ];
    let digits = s.trim_start_matches(['<', '>', '~', '=']);
    let n = digits.find(|c: char| !(c.is_ascii_digit() || ".-~/+".contains(c))).unwrap_or(digits.len());
    let (number, unit) = digits.split_at(n);
    if !number.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    if !unit.is_empty() {
        return UNITS.contains(&unit.trim_start_matches('-').to_lowercase().as_str()) || ["bit", "digit", "character"].contains(&unit.to_lowercase().as_str());
    }
    let next = run(c, end, blank);
    let word = text(&c[next.min(c.len())..run(c, next, |c| c.is_ascii_alphabetic())]).to_lowercase();
    number.len() <= 7 && (c.get(next).is_some_and(|c| "碼码位字個个天次分秒小週周月年項项人台種种版%萬万千組组條条".contains(*c)) || UNITS.contains(&word.as_str()) || ["bit", "bits", "times", "people", "users", "employees"].contains(&word.as_str()))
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
        for kept in ["報表檔名：2026Q4_TW_channel_sellthrough_weekly_v2_final.xlsx，放在共用硬碟。", "寫信到 Amy2Lin@Example.com", "R&D2026Budget 專案"] {
            assert_eq!(take_out(kept), (kept.into(), 0));
        }
    }

    #[test]
    fn only_a_real_key_by_its_form_is_sure() {
        let sure = |t: &str| find(t).iter().map(|f| f.sure).collect::<Vec<_>>();
        assert_eq!(sure(&format!("密碼 abcd1234，{} 和\n-----BEGIN PRIVATE KEY-----\n{}", fake("ghp_", 36), fake("MII", 60))), [false, true, true]);
        assert_eq!(sure(&format!("token: {}", fake("sk-", 40))), [true], "a label changes nothing");
        assert_eq!(sure("用 0123456789abcdef0123456789abcdef 呼叫"), [false]);
        // The hole of one that was taken out ends the next.
        assert_eq!(take_out("密碼：［已移除 3］ 與 token 用量").1, 0);
    }

    #[test]
    fn a_long_text_takes_no_time() {
        let at = std::time::Instant::now();
        for t in ["負責 password 與 token 用量 Ab12cd34 | x, y https://example.com/a?b=c\n    key: value1234\n", "://a:", "密碼 ", "password,", "sshpass ", "-----BEGIN PRIVATE KEY"] {
            take_out(&t.repeat(30_000 / t.chars().count()));
        }
        assert!(at.elapsed() < std::time::Duration::from_secs(20), "{:?}", at.elapsed());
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
}
