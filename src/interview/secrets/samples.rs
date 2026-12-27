//! Samples from a review of `take_out`: all made up. A "~" stands where a
//! made-up key is cut in two, so that no scanner takes it for a real one.

fn f(b: &str, n: usize) -> String {
    b.to_string() + &"a1B2c3D4e5F6g7H8".repeat(8)[..n]
}

fn s(name: &'static str, text: impl ToString, gone: impl ToString) -> (&'static str, String, String) {
    (name, text.to_string().replace('~', ""), gone.to_string())
}

/// What it is, a text with a secret in it, and what must be gone.
#[rustfmt::skip]
pub fn secret() -> Vec<(&'static str, String, String)> {
    let h = |n: usize| "0123456789abcdef".repeat(8)[..n].to_string();
    let lo = |n: usize| "qwjzkvxmplrtbn".repeat(8)[..n].to_string();
    vec![
        s("sk-ant", f("sk-ant-api03-",60), "a1B2c3D4"),
        s("aws secret env", "AWS_SECRET_ACCESS_KEY=wJalr~XUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY", "K7MDENG"),
        s("aws secret yaml lower", "aws_secret_access_key: wJalr~XUtnFEMI/K7MDENG/bPxRfiCY", "K7MDENG"),
        s("aws secret bare", "AWS 的 secret 給你 wJalr~XUtnFEMI/K7MDENG/bPxRfiCYzz", "K7MDENG"),
        s("google client secret GOCSPX", "GOC~SPX-abcDEF123456ghiJKL789mnoPQ", "abcDEF123"),
        s("slack webhook", "https://hooks.slack.com/ser~vices/T01ABCD23/B04EFGH56/abcdEFGHijkl1234MNOPqrst", "abcdEFGHijkl1234"),
        s("discord webhook", "https://discord.com/api/web~hooks/123456789012345678/abcDEF-ghiJKL_mnoPQRstuVWXyz0123456789", "abcDEF-ghi"),
        s("telegram bot token", "bot 7123456789~:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw", "AAHdqTcv"),
        s("sendgrid", "S~G.abcdefghij1234567890AB.klmnopqrstuvwxyz1234567890ABCDEFGHIJKLM", "klmnopqrstuv"),
        s("azure conn", "DefaultEndpointsProtocol=https;AccountName=acct;Account~Key=Eby8vdM02xNOcqFlqUwKPJ1sdfSDF8a9sdf+abc/def==;EndpointSuffix=core.windows.net", "Eby8vdM02"),
        s("sql Pwd=", "Server=tcp:x;Uid=sa;Pwd=Summer2026;", "Summer2026"),
        s("jdbc query password", "jdbc:mysql://db.internal:3306/shop?user=root&password=rootpass", "rootpass"),
        s("json password", "{\"password\": \"correcthorse\"}", "correcthorse"),
        s("json passwd spaces", "{ \"db\": { \"passwd\" : \"abc 123 xyz\" } }", "123 xyz"),
        s("yaml password quoted unicode", "password: \"pässw0rd123\"", "w0rd123"),
        s("yaml block scalar", "password: |\n  SuperSecret99\n", "SuperSecret99"),
        s("yaml next line dash", "secrets:\n  - name: db\n    value: hunter2hunter2", "hunter2hunter2"),
        s("shell export single", "export DB_PASS=Sunshine2026", "Sunshine2026"),
        s("shell PASS", "MYSQL_PASS='abc123def'", "abc123def"),
        s("PGPASSWORD", "PGPASSWORD=sunshine psql -h x", "sunshine"),
        s("sshpass", "sshpass -p 'Qwerty123!' ssh root@10.0.0.1", "Qwerty123"),
        s("mysql -p", "mysql -uroot -pQwerty123 shop", "Qwerty123"),
        s("curl -u", "curl -u admin:Qwerty123 https://api.internal", "Qwerty123"),
        s("CHINESE after 密碼 word", "正式機的密碼請用 Winter2026!", "Winter2026"),
        s("中文 密碼設為", "後台密碼設為 Winter2026!", "Winter2026"),
        s("中文 密碼改成", "密碼改成 abc12345", "abc12345"),
        s("中文 密碼為：", "密碼為：Ab12cd34", "Ab12cd34"),
        s("中文 密碼（括號）", "密碼（測試機）：Ab12cd34", "Ab12cd34"),
        s("中文 密碼 for user", "管理者密碼 (admin): Ab12cd34", "Ab12cd34"),
        s("中文 全形冒號 全形值", "密碼：Ａｂｃ１２３４５", "１２３４５"),
        s("中文 密碼＝", "密碼＝Ab12cd34", "Ab12cd34"),
        s("中文 密碼 = 中文後", "密碼是「Ab12cd34」", "Ab12cd34"),
        s("中文 密码 simplified", "密码：abc12345", "abc12345"),
        s("中文 pw", "pw: Ab12cd34", "Ab12cd34"),
        s("中文 帳號/密碼", "帳號/密碼：admin / Ab12cd34", "Ab12cd34"),
        s("中文 帳號密碼 one line", "帳號 admin 密碼 Ab12cd34", "Ab12cd34"),
        s("pass phrase spaces", "password: correct horse battery staple", "horse battery"),
        s("password all symbols next line", "密碼:\nP@ssw0rd!:2026", "P@ssw0rd"),
        s("password nodigit next line", "Password:\nSunshineDay", "SunshineDay"),
        s("table with header", "| user | password |\n|---|---|\n| admin | Qwerty123 |", "Qwerty123"),
        s("password with space after eq quoted zh", "PASSWORD=\"我的密碼abc123\"", "abc123"),
        s("line-wrapped key", format!("{}\n{}", &f("sk-ant-api03-",40), "Zz9Yy8Xx7Ww6Vv5Uu4Tt3Ss2"), "Zz9Yy8Xx7"),
        s("label then wrapped", "api_key: abc123def456\\\nghi789jkl012", "ghi789jkl012"),
        s("hex api key bare", format!("用這組 {} 呼叫", h(32)), h(32)),
        s("lowercase token bare", format!("key 在此 {}{}", lo(20), "12345678901234567890"), lo(20)),
        s("client secret bare uuid", "Client Secret 3f2b8c1a-9d4e-4f6a-b7c2-1a2b3c4d5e6f", "9d4e-4f6a"),
        s("X-Auth header", "X-Auth: 9f8e7d6c5b4a3f2e", "9f8e7d6c5b"),
        s("Authorization token", "Authorization: token abcdef1234567890abcdef", "abcdef1234567890"),
        s("Cookie session", "Cookie: session=abc123def456ghi789jkl012mno345", "abc123def456"),
        s("auth=", "auth: dXNlcjpwYXNzd29yZDEyMw==", "dXNlcjpwYXNz"),
        s("npmrc _authToken", "//registry.npmjs.org/:_authToken=abcdef-1234-5678-abcdef123456", "abcdef-1234"),
        s("PIN", "提款卡 PIN: 482913", "482913"),
        s("2FA recovery", "recovery code: 8f3k-29dk-x02m", "29dk"),
        s("seed phrase", "seed phrase: apple banana cherry dog elephant frog grape horse ice jam kite lion", "banana cherry"),
        s("dapi databricks", "da~pi1234567890abcdef1234567890abcdef", "1234567890abcdef"),
        s("shopify shpat", "shp~at_0123456789abcdef0123456789abcdef", "0123456789abcdef"),
        s("pgp block", "-----BE~GIN PGP PRIVATE KEY BLOCK-----\n\nlQOYBF0abcdefgh\n=ab12\n-----END PGP PRIVATE KEY BLOCK-----", "lQOYBF0"),
        s("pk indented in yaml cut", "key: |\n  -----BE~GIN PRIVATE KEY-----\n  MIIEvQIBADANBgkqhkiG9w0BAQEFAASC\n  BKcwggSjAgEAAoIBAQ\n下一段", "BKcwggSj"),
        s("pk quoted in markdown cut", "> -----BE~GIN PRIVATE KEY-----\n> MIIEvQIBADANBgkqhkiG9w0BAQEFAASC\n> BKcwggSjAgEAAoIBAQ", "BKcwggSj"),
        s("ssh2 putty", "PuT~TY-User-Key-File-2: ssh-rsa\nPrivate-Lines: 1\nAAABAQCabc123DEF456ghi\n", "AAABAQCabc"),
        s("conn mongodb no user", "mongodb://:p4ss@h/db", "p4ss"),
        s("url pw with #", "postgres://u:pa#ss99@h/db", "pa#ss99"),
        s("url pw with space", "postgres://u:pa ss99@h/db", "ss99"),
        s("zero-width in key", format!("sk-ant-api03-\u{200b}{}", "a1B2c3D4".repeat(5)), "a1B2c3D4"),
        s("password： bold md", "**密碼：** Ab12cd34", "Ab12cd34"),
        s("password backtick zh", "密碼用 `Ab12cd34`", "Ab12cd34"),
        s("tab separated", "Password\tAb12cd34", "Ab12cd34"),
        s("env SECRET", "JWT_SECRET=myjwtsigningvalue", "myjwtsigning"),
        s("secret hex with label num", "secret_key_base: 9a8b7c6d5e4f", "9a8b7c6d"),
    ]
}

/// What people write about their work: nothing in it is a secret.
#[rustfmt::skip]
pub const NORMAL: &[&str] = &[
    "負責 token 用量控管", "密碼重設流程改善", "導入 1Password 給 300 人", "密碼長度改為至少 12 碼", "密碼政策是 NIST 800-63B", "密碼錯誤率由 8% 降到 2%",
    "設計 token: JWT+OAuth2.0 架構", "Token: OAuth2/OIDC 整合", "password: bcrypt→argon2id 遷移", "密碼雜湊：SHA-256 改為 argon2id", "金鑰管理：AWS-KMS", "金鑰：HSM/FIPS140-2 導入",
    "憑證：ISO27001、PMP", "憑證：AWS SAA-C03", "取得憑證：CCNA/CCNP", "權杖：RS256 簽章", "the password is changed every 90 days", "The secret is teamwork.",
    "Token economics: 1.2M/day", "secret: our-team-culture", "密碼學是我的研究所主修", "密碼 2FA 化專案，涵蓋 1200 人", "密碼為 8-16 碼的規定是我改的", "帶領 credential-stuffing 防禦專案",
    "Credentials: MBA, PMP", "bearer of bad news, I handled 40+ escalations", "max_token: 4096", "tokens/sec 由 30 提升到 85", "API key: rotation every 90-days", "access token: 15-minute expiry",
    "refresh token 有效期設為 7 天", "使用 sk_learn 與 AKIA 前綴掃描工具", "專案代號 npm_config_registry 調整", "eyJ 開頭的就是 JWT", "文件在 https://example.com/@team/path", "Email 寄到 ops@example.com 後 3 小時內回覆",
    "git@gitlab.company.com:group/repo.git", "commit 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b", "docker image sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b0b822cd15d6c15b0f00a08",
    "重構 getUserAccountBalanceByCustomerIdV2 函式", "重構 AbstractSingletonProxyFactoryBeanV2ImplTest", "處理 /Volumes/Data/Project2026Final/ReportVersion3Draft.xlsx", "型號 LOGI-MXKeys-S-Combo-2024-TW-Edition-B2B",
    "密碼鎖產品行銷，銷量成長 30%", "通行碼改用 FIDO2/WebAuthn", "Password manager: Bitwarden-Enterprise 導入", "My token of appreciation: trained 5 juniors", "密碼：Windows Hello 取代", "金鑰：每年輪替2次",
];
