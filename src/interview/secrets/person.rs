//! What is told of the person's own health and of their family. People who
//! work in care write of illnesses every day ("衛教 300 位糖尿病患者"): that
//! stays, unless the line says that it is about the person or their family.

use std::sync::LazyLock;

use super::{Begins, HOLE, at_any, of_work, run_most, text};

/// Illnesses and medicines that hardly mean anything else.
const ILL: &[&str] = &[
    "糖尿病", "高血壓", "高血脂", "心臟病", "心律不整", "氣喘", "癌", "腫瘤", "白血病", "憂鬱症", "躁鬱", "焦慮症", "恐慌症", "強迫症", "思覺失調", "過動症", "自閉症", "亞斯伯格", "癲癇", "中風", "肝炎", "帶原", "愛滋", "痛風", "洗腎", "腎臟病", "甲狀腺", "紅斑性狼瘡", "僵直性", "椎間盤突出", "偏頭痛", "貧血", "失智", "帕金森", "異位性皮膚炎", "不孕", "流產", "化療",
    "胰島素", "血壓藥", "降血糖藥", "安眠藥", "抗憂鬱", "鎮定劑", "類固醇",
    "diabetes", "diabetic", "hypertension", "asthma", "cancer", "bipolar", "adhd", "autism", "epilepsy", "hiv", "hepatitis", "migraines", "lupus", "schizophrenia", "ptsd", "ocd", "miscarriage", "miscarriages", "chemo", "chemotherapy", "tumor", "tumour", "arthritis", "crohn", "insulin",
    "metformin", "lexapro", "prozac", "zoloft", "xanax", "ritalin", "concerta", "adderall", "wellbutrin", "lithium carbonate",
];

/// What is an illness only when somebody has it.
const MAYBE: &[&str] = &[
    "過敏", "手術", "開刀", "住院", "懷孕", "失眠", "憂鬱", "焦慮", "恐慌", "過動", "身心科", "精神科", "心理諮商", "回診", "復健", "慢性病", "身心障礙", "重大傷病", "確診", "生病",
    "depression", "anxiety", "insomnia", "stroke", "allergic", "allergy", "allergies", "migraine", "pregnant", "pregnancy", "surgery", "seizure", "seizures", "disability", "therapist", "psychiatrist", "medication", "rehab", "panic attacks",
];

/// Who has it: the person, or somebody of the family.
const SELF: &[&str] = &["我", "本人", "自己", "使用者", "用戶"];
const HAS: &[&str] = &["有", "得", "罹患", "患有", "確診", "被診斷", "吃", "服用", "長期", "是", "因為", "因", "看", "做", "開", "懷孕", "住院", "回診", "對"];

const RELATIVES: &[&str] = &[
    "媽媽", "爸爸", "母親", "父親", "我媽", "我爸", "太太", "老婆", "妻子", "先生", "老公", "丈夫", "兒子", "女兒", "哥哥", "姊姊", "姐姐", "弟弟", "妹妹", "小孩", "孩子", "阿嬤", "阿公", "奶奶", "爺爺", "外公", "外婆", "岳父", "岳母", "公公", "婆婆", "配偶", "未婚妻", "未婚夫", "男友", "女友", "男朋友", "女朋友",
];
const RELATIVES_ENGLISH: &[&str] = &["wife", "husband", "spouse", "mother", "father", "mom", "mum", "dad", "son", "daughter", "sister", "brother", "fiance", "fiancee", "fiancé", "fiancée", "boyfriend", "girlfriend", "kid", "kids", "grandmother", "grandfather", "grandma", "grandpa"];

/// Words of people who work with the ill, or on something for them.
const CARE: &[&str] = &[
    "病人", "患者", "病患", "個案", "病童", "住民", "長輩", "長者", "家屬", "照護", "護理", "衛教", "諮詢", "門診", "病房", "臨床", "試驗", "收案", "篩檢", "專案", "開發", "研究", "業績", "推廣", "上市", "學名藥", "系統", "負責", "設計", "團隊", "機構", "學員", "課程", "講座", "發表", "論文", "專長", "專科", "熟悉", "流程", "協助", "照顧過", "服務", "醫師", "藥師", "治療師", "志工", "檢測", "產品", "客戶", "計畫", "品牌", "行銷", "募款", "團體治療", "治療所", "兒童", "基金會", "人次", "app",
    "patient", "patients", "client", "clients", "resident", "residents", "clinic", "clinics", "clinical", "screening", "program", "programme", "ward", "nurse", "nurses", "nursing", "trial", "trials", "research", "study", "caregivers", "shift", "led", "trained", "supported", "managed", "built", "developed", "designed", "taught", "launched", "students", "unit", "hospital", "awareness", "campaign", "project", "care", "oncology", "children with", "people with", "adults with", "worked with", "specialist", "educator", "product", "foundation", "center", "centre", "drug", "sales",
];

/// Lines that hold nothing but what follows about it.
const LABELS: &[&str] = &["過敏", "過敏史", "病史", "家族病史", "個人病史", "慢性病", "健康狀況", "身體狀況", "健檢", "健檢紀錄", "健檢報告", "健檢結果", "就醫紀錄", "用藥", "用藥紀錄", "目前用藥", "長期用藥", "血型", "allergy", "allergies", "medication", "medications", "current medications", "medical history", "health", "health conditions", "medical conditions", "blood type", "diagnosis"];
const HOME: &[&str] = &["家人", "家庭成員", "家人姓名", "家人資料", "家庭狀況", "family", "family members", "緊急聯絡人", "緊急連絡人", "emergency contact", "emergency contacts", "next of kin"];

const SURNAMES: &str = "王李張陳劉林黃吳周徐孫馬朱胡郭何羅鄭梁謝宋唐許韓馮鄧曹彭曾蕭田董袁潘蔡蔣余杜葉程魏蘇呂丁沈任姚盧傅鍾姜崔譚廖范汪陸金石戴賈韋夏邱方侯鄒熊孟秦白江閻薛尹段雷龍史陶賀顧毛郝龔邵萬錢嚴賴覃洪武莫孔湯向常溫康施游詹歐簡巫卓童連阮柯凌涂";

fn han(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

/// The word stands at `i`, as a word of its own if it is English.
fn stands(c: &[char], i: usize, w: &str) -> bool {
    at_any(c, i, w) && (!w.as_bytes()[0].is_ascii() || !(i > 0 && c[i - 1].is_ascii_alphanumeric()) && !c.get(i + w.chars().count()).is_some_and(char::is_ascii_alphanumeric))
}

fn any(c: &[char], words: &[&str]) -> bool {
    (0..c.len()).any(|i| words.iter().any(|w| stands(c, i, w)))
}

/// A list of such things begins below: hardly more than the label.
pub(super) fn heads(c: &[char]) -> bool {
    let edge = |c: &char| !c.is_whitespace() && !"#*-:【】[]「」_".contains(*c);
    let (Some(from), Some(to)) = (c.iter().position(edge), c.iter().rposition(edge)) else { return false };
    // No label is longer.
    if c[from..=to].iter().map(|c| c.len_utf8()).sum::<usize>() > 90 {
        return false;
    }
    let line = text(&c[from..=to]).to_lowercase();
    let line = line.as_str();
    line.len() <= 60 && (LABELS.contains(&line) || HOME.contains(&line))
}

/// Of the person's own health, or their family's.
pub(super) fn health(c: &[char]) -> bool {
    if label(c, LABELS) {
        return true;
    }
    // What comes right after it says whose it is: "糖尿病患者".
    let care = |to: usize| any(&c[to..c.len().min(to + 12)], CARE);
    let about = |i: usize| {
        let near = &c[i.saturating_sub(16)..i];
        let part = |v: &[char], w: &str| (0..v.len()).find(|n| at_any(v, *n, w)).map(|n| n + w.chars().count());
        let own = SELF.iter().filter_map(|w| part(near, w)).any(|n| HAS.iter().any(|w| (n..near.len().min(n + 5)).any(|k| at_any(near, k, w))) || n == near.len());
        let family = RELATIVES.iter().any(|w| part(near, w).is_some());
        let before = text(&c[i.saturating_sub(40)..i]).to_lowercase();
        let words: Vec<&str> = before.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
        let last = &words[words.len().saturating_sub(7)..];
        let pair = |a: &[&str], b: &[&str]| last.windows(2).any(|w| a.contains(&w[0]) && b.contains(&w[1]));
        let english = last.contains(&"diagnosed") || last.last() == Some(&"my") || last.contains(&"i'm") && !last.contains(&"nurse") || pair(&["i"], &["have", "had", "take", "am", "see", "got", "need", "use"]) || pair(&["i've"], &["had", "been", "got"]) || pair(&["user", "he", "she"], &["has", "had", "takes", "is", "was"]) || pair(&["my", "our"], RELATIVES_ENGLISH);
        own || family || english
    };
    let mut ill = false;
    let mut maybe = false;
    static BEGINS: LazyLock<Begins> = LazyLock::new(|| Begins::new([ILL, MAYBE].concat()));
    for i in (0..c.len()).filter(|i| BEGINS.may(c[*i])) {
        for (list, sure) in [(ILL, true), (MAYBE, false)] {
            let Some(w) = list.iter().find(|w| stands(c, i, w)) else { continue };
            if about(i) && !care(i + w.chars().count()) {
                return true;
            }
            ill |= sure;
            maybe |= !sure;
        }
    }
    let now = ["目前", "每天", "每日", "睡前", "去年", "今年", "每週", "每個月", "每三個月", "定期", "先不", "every morning", "every night", "daily"];
    (ill || maybe && any(c, &now)) && !any(c, CARE)
}

/// "過敏：花生", "| 血型 | O |", and nothing about work.
fn label(c: &[char], labels: &[&str]) -> bool {
    let from = c.iter().position(|c| c.is_alphanumeric()).unwrap_or(0);
    let begins = |i: usize| i == from || ",;、|/({\"".contains(c[i - 1]) || c[i - 1] == ' ' && i >= 2 && ",;|".contains(c[i - 2]);
    (from..c.len()).filter(|i| begins(*i)).any(|i| {
        labels.iter().filter(|w| stands(c, i, w)).any(|w| {
            let to = i + w.chars().count();
            let sign = run_most(c, to, 6, |c| " \t:|\"'*".contains(c));
            let said = c[to..sign].iter().any(|c| ":|".contains(*c));
            let rest = &c[sign..c.len().min(sign + 60)];
            said && rest.iter().any(|c| c.is_alphanumeric() || *c == HOLE) && !of_work(rest) && !any(rest, CARE)
        })
    })
}

/// Names of the family, and whom to call.
pub(super) fn family(c: &[char]) -> bool {
    const CALLED: [&str; 7] = ["緊急聯絡人", "緊急連絡人", "紧急联系人", "emergency contact", "emergency contacts", "emergency_contact", "next of kin"];
    static BEGINS: LazyLock<Begins> = LazyLock::new(|| Begins::new([&CALLED, RELATIVES, RELATIVES_ENGLISH].concat()));
    (0..c.len()).filter(|i| BEGINS.may(c[*i])).any(|i| {
        for w in CALLED {
            if stands(c, i, w) {
                let from = i + w.chars().count();
                let rest = &c[from..c.len().min(from + 60)];
                let line = text(rest).to_lowercase();
                let first = line.split(|c: char| !c.is_alphanumeric()).find(|w| !w.is_empty()).unwrap_or("");
                let work = ["for", "of", "list", "lists", "process", "procedure", "form", "forms", "system", "database", "in", "and"].contains(&first) || ["通報", "建立", "名單", "表單", "資料庫", "欄位", "清單", "聯繫"].iter().any(|w| line.contains(w));
                return !first.is_empty() && !work && !of_work(rest);
            }
        }
        if let Some(w) = RELATIVES.iter().find(|w| at_any(c, i, w)) {
            return named(c, i, i + w.chars().count());
        }
        RELATIVES_ENGLISH.iter().find(|w| stands(c, i, w)).is_some_and(|w| named_english(c, i, i + w.chars().count()))
    })
}

/// "太太林淑芬在…", "女兒叫小安", "爸爸：王大明"
fn named(c: &[char], from: usize, to: usize) -> bool {
    // "陳先生", "新手媽媽"
    let mister = at_any(c, from, "先生") && !(from > 0 && c[from - 1] == '我');
    if from >= 2 && c[from - 2] == '新' && c[from - 1] == '手' {
        return false;
    }
    let skip = run_most(c, to, 4, |c| " \t\"'*|(".contains(c));
    let sign = run_most(c, skip, 6, |c| ":| \t\"'*(".contains(c));
    let signed = c[to..sign].iter().any(|c| ":|".contains(*c));
    let called = ["名字叫做", "名字叫", "名字是", "的名字是", "的名字叫", "叫做", "名叫", "叫", "是"].iter().find(|w| at_any(c, skip, w));
    let at = called.map_or(sign, |w| skip + w.chars().count());
    let at = run_most(c, at, 4, |c| " \t:\"'「".contains(c));
    let name = run_most(c, at, 5, han) - at;
    let english = run_most(c, at, 20, |c| c.is_ascii_alphabetic()) - at;
    // "叫我", "叫車"
    let calls = called.is_some_and(|w| *w != "是") && !c.get(at).is_some_and(|c| "我你他她車外人".contains(*c));
    if !mister && (signed || calls) && ((1..=4).contains(&name) || english >= 2) && !of_work(&c[at..c.len().min(at + 12)]) {
        return true;
    }
    // Right after it: a family name, a name of one or two, and then no more
    // of the same word.
    let end = |n: usize| c.get(at + n).is_none_or(|c| !han(*c) || "在是也有的和與跟住做當今去從已還會要說".contains(*c));
    let school = c.get(at + 1).is_some_and(|c| "中職".contains(*c));
    c.get(at).is_some_and(|c| SURNAMES.contains(*c)) && !school && (name >= 3 && end(3) || name >= 2 && end(2)) && (!mister || at > to)
        // "my wife Anna", in a Chinese sentence.
        || !mister && at > to && english >= 3 && c[at].is_ascii_uppercase() && c.get(at + 1).is_some_and(char::is_ascii_lowercase)
}

/// "my wife Anna", "my son's name is Toby", "Mother: Linda Chen"
fn named_english(c: &[char], from: usize, to: usize) -> bool {
    let before = text(&c[from.saturating_sub(12)..from]).to_lowercase();
    let own = before.trim_end().rsplit(|c: char| !c.is_alphanumeric()).next().is_some_and(|w| ["my", "our", "his", "her", "younger", "older", "elder", "little", "oldest", "youngest"].contains(&w));
    let mut i = run_most(c, to, 3, |c| "'’s".contains(c));
    let mut said = false;
    for w in [" name", " is", " named", " called"] {
        if at_any(c, i, w) {
            i += w.len();
            said |= w != " is";
        }
    }
    let sign = run_most(c, i, 6, |c| " \t:|\"',(*".contains(c));
    let signed = c[i..sign].iter().any(|c| ":|(".contains(*c));
    let capital = c.get(sign).is_some_and(|c| c.is_ascii_uppercase()) && c.get(sign + 1).is_some_and(|c| c.is_ascii_lowercase());
    (sign > i && capital || signed && c.get(sign).is_some_and(|c| han(*c))) && (own || signed || said)
}
