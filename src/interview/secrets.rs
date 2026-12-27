//! Takes keys, tokens, passwords and connection strings out of a text before
//! the person looks it over: an AI's memory may have some. What only talks
//! about them stays ("負責 token 用量控管").

const GONE: &str = "［已移除］";

/// The text without them, and how many there were. Once more, it finds
/// nothing.
pub fn take_out(text: &str) -> (String, usize) {
    let real: Vec<char> = text.chars().collect();
    // Full-width letters in their plain form, one for one.
    let c: Vec<char> = real.iter().map(|c| if ('\u{ff01}'..='\u{ff5e}').contains(c) { char::from_u32(*c as u32 - 0xfee0).unwrap_or(*c) } else { *c }).collect();
    let mut found = [blocks(&c), links(&c), tokens(&c), labels(&c, &real)].concat();
    found.sort();
    let (mut out, mut i, mut n) = (String::with_capacity(text.len()), 0, 0);
    for (from, to) in found {
        if from >= i {
            out.extend(&real[i..from]);
            out += GONE;
            n += 1;
        }
        i = i.max(to);
    }
    out.extend(&real[i..]);
    (out, n)
}

type Range = (usize, usize);

fn at(c: &[char], i: usize, word: &str) -> bool {
    let mut n = i;
    word.chars().all(|w| {
        n += 1;
        c.get(n - 1) == Some(&w)
    })
}

/// Where the run of characters that are `ok` ends.
fn run(c: &[char], from: usize, ok: impl Fn(char) -> bool) -> usize {
    (from..c.len()).find(|i| !ok(c[*i])).unwrap_or(c.len())
}

fn line_end(c: &[char], from: usize) -> usize {
    run(c, from, |c| c != '\n')
}

/// Private keys, from BEGIN to END. One that is cut off goes as far as it
/// looks like one.
fn blocks(c: &[char]) -> Vec<Range> {
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        if !at(c, i, "-----BEGIN ") {
            i += 1;
            continue;
        }
        let head = run(c, i + 11, |c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == ' ');
        if !c[i + 11..head].iter().collect::<String>().contains("PRIVATE KEY") {
            i = head;
            continue;
        }
        let end = (head..c.len()).find(|j| at(c, *j, "-----END ")).map(|j| run(c, run(c, j + 9, |c| c != '-' && c != '\n'), |c| c == '-'));
        let end = end.unwrap_or_else(|| {
            let mut j = line_end(c, head);
            while j < c.len() {
                let to = line_end(c, j + 1);
                let line = &c[j + 1..to];
                let of_it = line.iter().all(|c| c.is_ascii_alphanumeric() || "+/=\\ :,-".contains(*c)) && (!line.contains(&' ') || line.contains(&':'));
                if !of_it {
                    break;
                }
                j = to;
            }
            j
        });
        out.push((i, end));
        i = end;
    }
    out
}

fn of_a_link(c: char) -> bool {
    c.is_ascii_graphic() && !"\"'`<>|".contains(c)
}

/// Addresses with a name and a password in them, whole.
fn links(c: &[char]) -> Vec<Range> {
    let mut out = vec![];
    for i in (0..c.len()).filter(|i| at(c, *i, "://")) {
        let from = (0..i).rev().take_while(|j| c[*j].is_ascii_alphanumeric() || "+.-".contains(c[*j])).last().unwrap_or(i);
        let to = run(c, i + 3, of_a_link);
        let host = run(c, i + 3, |c| of_a_link(c) && !"/?#".contains(c));
        let web = c[from..i].iter().collect::<String>().to_lowercase().starts_with("http");
        // A password may have a slash in it, where a page's path may have @.
        let Some(user) = (i + 3..if web { host } else { to }).rev().find(|j| c[*j] == '@') else { continue };
        if c[i + 3..user].contains(&':') || user - i > 18 {
            out.push((from, to));
        }
    }
    out
}

/// What is a key by its looks, wherever it is.
fn tokens(c: &[char]) -> Vec<Range> {
    // How it begins, and how many characters come after that at least.
    const KINDS: [(&str, usize); 21] = [
        ("sk-", 16), ("sk_", 16), ("rk_", 16), ("pk_live_", 16), ("whsec_", 16), ("ghp_", 16), ("gho_", 16), ("ghu_", 16), ("ghs_", 16), ("ghr_", 16),
        ("github_pat_", 16), ("glpat-", 16), ("AKIA", 16), ("ASIA", 16), ("AIza", 24), ("xox", 10), ("xapp-", 10), ("ya29.", 16), ("hf_", 20), ("npm_", 24), ("eyJ", 17),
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
        let digit = |from: usize, to: usize| c[from..to].iter().any(char::is_ascii_digit);
        let known = KINDS.iter().any(|(begin, more)| {
            let from = i + begin.len();
            at(c, i, begin) && to >= from + more && match *begin {
                // "sk-learn-pipeline-example" isn't one.
                "sk-" | "sk_" | "rk_" | "hf_" | "npm_" => digit(from, to),
                "AKIA" | "ASIA" => c[from..from + more].iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()),
                "xox" => c[from].is_ascii_lowercase() && c[from + 1] == '-',
                _ => true,
            }
        });
        let word = run(c, i, |c| c.is_ascii_alphanumeric());
        let mixed = word - i >= 32 && digit(i, word) && [char::is_ascii_uppercase, char::is_ascii_lowercase].iter().all(|is| c[i..word].iter().any(is));
        if known {
            out.push((i, to));
        } else if mixed {
            out.push((i, word));
        }
        i = if known { to } else { word };
    }
    out
}

/// A label for something secret, and how short that may be.
#[derive(Clone, Copy)]
struct Label {
    from: usize,
    to: usize,
    /// "token" is also what models count.
    counted: bool,
}

const CHINESE: [(&str, bool); 9] = [("密碼", false), ("密码", false), ("口令", false), ("帳密", false), ("通行碼", false), ("金鑰", true), ("密鑰", true), ("權杖", true), ("憑證", true)];

/// Names such as DB_PASSWORD, accessToken, "api key" and 密碼.
fn names(c: &[char]) -> Vec<Label> {
    let mut out = vec![];
    for i in 0..c.len() {
        for (word, counted) in CHINESE {
            if at(c, i, word) {
                out.push(Label { from: i, to: i + word.chars().count(), counted });
            }
        }
    }
    let of_a_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let mut before = String::new();
    let mut i = 0;
    while i < c.len() {
        if !of_a_name(c[i]) {
            if !" ".contains(c[i]) {
                before.clear();
            }
            i += 1;
            continue;
        }
        let to = run(c, i, of_a_name);
        let name = c[i..to].iter().collect::<String>().to_lowercase();
        let whole: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
        let part = |w: &[&str]| name.split(['_', '-']).any(|p| w.contains(&p)) || w.iter().any(|w| whole.ends_with(w));
        let key = ["apikey", "accesskey", "secretkey", "privatekey", "licensekey", "encryptionkey", "accesskeyid"].iter().any(|k| whole.ends_with(k)) || (whole == "key" && ["api", "access", "secret", "private", "license", "encryption"].contains(&before.as_str()));
        let plain = part(&["password", "passwords", "passwd", "passwort", "pwd", "passphrase", "passcode"]);
        if plain || key || part(&["token", "secret", "bearer", "credential", "credentials"]) {
            out.push(Label { from: i, to, counted: !plain });
        }
        (before, i) = (whole, to);
    }
    out
}

/// What comes after a label. `real`: with full-width signs, which end it.
fn labels(c: &[char], real: &[char]) -> Vec<Range> {
    let quote = |c: char| "\"'`".contains(c);
    names(c).into_iter().filter_map(|Label { from, to, counted }| {
        let decor = |c: char| " \t*\"'`])".contains(c);
        let mut i = run(c, to, decor);
        // How sure it is that a value comes: after a sign, after "is", or
        // only after a space.
        let sign = c.get(i).is_some_and(|c| ":=|→".contains(*c)) || at(c, i, "->");
        let is = !sign && (["是", "為"].iter().any(|w| at(c, i, w)) || (at(c, i, "is ") && i > to));
        if sign {
            i = run(c, i, |c| ":=|→>-~".contains(c));
        } else if is {
            i = run(c, i, |c| "是為is".contains(c));
        } else if i == to || i >= c.len() {
            return None;
        }
        i = run(c, i, |c| " \t*[(".contains(c));
        if sign && c.get(i) == Some(&'\n') {
            // On the next line, by itself.
            let line = run(c, i, char::is_whitespace);
            let end = line_end(c, line);
            let alone = c[line..end].iter().collect::<String>().trim_end().to_string();
            let n = alone.chars().count();
            return (n >= 6 && alone.chars().all(|c| c.is_ascii_graphic()) && alone.contains(|c: char| c.is_ascii_digit()) && !alone.contains(':')).then_some((line, line + n));
        }
        if c.get(i).is_some_and(|c| quote(*c)) {
            let (open, first) = (c[i], i + 1);
            let end = run(c, first, |c| c != open && c != '\n');
            let value = &c[first..end];
            let words = value.contains(&' ') && !sign;
            return (c.get(end) == Some(&open) && value.len() >= 4 && value.iter().all(char::is_ascii) && !words && !(counted && plain_number(value))).then_some((first, end));
        }
        if (at(c, i, "Bearer ") || at(c, i, "Basic ")) && sign {
            i = run(c, run(c, i, |c| c != ' '), |c| c == ' ');
        }
        let end = (i..c.len()).find(|j| !real[*j].is_ascii_graphic() && !real[*j].is_alphanumeric() || !c[*j].is_ascii_graphic() || quote(c[*j]) || c[*j] == '|').unwrap_or(c.len());
        let value = &c[i..end];
        let (digit, letter) = (value.iter().any(char::is_ascii_digit), value.iter().any(char::is_ascii_alphabetic));
        let odd = value.iter().enumerate().any(|(n, c)| c.is_ascii_punctuation() && !(n + 1 == value.len() && ".,;:!?)".contains(*c)) && *c != '-' && *c != '/');
        // Nothing but a sign or the end after it: not the start of a sentence.
        let rest = run(c, end, |c| c == ' ' || c == '\t');
        let last = c.get(rest).is_none_or(|c| !c.is_alphanumeric());
        let least = if counted { 6 } else { 4 };
        let is_one = value.len() >= least && !(counted && plain_number(value)) && if sign {
            digit && (letter || odd || last || !counted) || odd || last
        } else if is {
            digit && (letter || odd || !counted) || (odd && last)
        } else {
            digit && letter && (value.len() >= 12 || (last && !counted && value.len() >= 6))
        };
        (is_one && from < i).then_some((i, end))
    }).collect()
}

/// As in "tokens: 120,000" or "1.5M".
fn plain_number(v: &[char]) -> bool {
    v.iter().all(|c| c.is_ascii_digit() || ",.%~-/KMBkmb$+".contains(*c))
}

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
