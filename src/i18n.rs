//! The app's language. The English text in the code is the key; `ZH` has the
//! Traditional Chinese for it. The command line stays in English: only the app
//! calls `set`.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// The language picked in the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(from = "String")]
pub enum Language {
    /// Chinese when macOS is in Chinese, else English.
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "zh-Hant")]
    Chinese,
    #[serde(rename = "en")]
    English,
}

/// A language this version doesn't know follows the system: it must not cost
/// the person the rest of their settings.
impl From<String> for Language {
    fn from(s: String) -> Language {
        match s.as_str() {
            "zh-Hant" => Language::Chinese,
            "en" => Language::English,
            _ => Language::System,
        }
    }
}

impl Language {
    pub const ALL: [Language; 3] = [Language::System, Language::Chinese, Language::English];

    /// Languages go by their own names, so anyone can find theirs.
    pub fn label(self) -> &'static str {
        match self {
            Language::System => "跟隨系統 (System)",
            Language::Chinese => "繁體中文",
            Language::English => "English",
        }
    }

    pub fn is_chinese(self) -> bool {
        match self {
            Language::System => system_is_chinese(),
            l => l == Language::Chinese,
        }
    }
}

fn system_is_chinese() -> bool {
    static ZH_SYSTEM: OnceLock<bool> = OnceLock::new();
    *ZH_SYSTEM.get_or_init(|| {
        objc2_foundation::NSLocale::preferredLanguages().firstObject().is_some_and(|l| l.to_string().starts_with("zh"))
    })
}

static CHINESE: AtomicBool = AtomicBool::new(false);

/// Use `l` from now on.
pub fn set(l: Language) {
    CHINESE.store(l.is_chinese(), Ordering::Relaxed);
}

/// Whether the app is in Chinese now.
pub fn chinese() -> bool {
    #[cfg(test)]
    if CHINESE_HERE.get() {
        return true;
    }
    CHINESE.load(Ordering::Relaxed)
}

/// `key` in the current language; text without a translation (a device's
/// name) comes back as it is.
pub fn t(key: &str) -> &str {
    #[cfg(test)]
    if CHINESE_HERE.get() {
        return translate(true, key);
    }
    translate(CHINESE.load(Ordering::Relaxed), key)
}

#[cfg(test)]
thread_local! {
    /// Chinese for one test, without the others that run meanwhile.
    pub static CHINESE_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `t` for a text with a `{}` for each of `args`.
pub fn tf(key: &str, args: &[&dyn Display]) -> String {
    fill(t(key), args)
}

pub fn translate(chinese: bool, key: &str) -> &str {
    static TABLE: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    if !chinese {
        return key;
    }
    TABLE.get_or_init(|| ZH.iter().copied().collect()).get(key).copied().unwrap_or(key)
}

fn fill(text: &str, args: &[&dyn Display]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    let mut parts = text.split("{}");
    out.push_str(parts.next().unwrap_or_default());
    for p in parts {
        if let Some(a) = args.next() {
            out.push_str(&a.to_string());
        }
        out.push_str(p);
    }
    out
}

const ZH: &[(&str, &str)] = &[
    // Interview window
    ("Interview…", "面試…"),
    ("Interview", "面試"),
    ("OpenWhy Interview", "OpenWhy 面試"),
    ("Text and your own notes during an online interview (⌘I)", "線上面試時顯示逐字稿和你自己的經歷卡 (⌘I)"),
    ("New Interview", "新的面試"),
    ("Clears this one's text. The next one needs its own consent.", "會清除這場的逐字稿；下一場需要重新確認同意範圍。"),
    ("End", "結束"),
    ("Starting…", "準備中…"),
    ("Downloading Apple's speech model…", "正在下載 Apple 語音模型…"),
    ("● Listening  {}", "● 聆聽中  {}"),
    ("Stopping…", "停止中…"),
    ("Ended", "已結束"),
    ("Stopped by a problem", "發生問題，已停止"),
    ("Start Listening", "開始聆聽"),
    ("Turn on the first two to start.", "開啟前兩項才能開始。"),
    ("Only the text: cards stay hidden without consent to suggestions.", "只顯示逐字稿：對方未同意即時建議，不會顯示經歷卡。"),
    ("Listens to everything this Mac plays, so mute other sounds.", "會聽到這台 Mac 播放的所有聲音，請先關掉其他音訊。"),
    ("What did they agree to this time?", "對方這次同意哪些？"),
    ("AI-assisted notes and transcript (they were told)", "AI 輔助紀錄與逐字稿（已告知）"),
    ("Only for key points, the transcript and a summary of the interview. It takes no part in the hiring decision.", "僅用於整理重點、逐字稿與面試摘要，不參與面試決策。"),
    ("Turning their words into text", "把對方說的話轉成文字"),
    ("Done on this Mac. The text is gone when you close it, unless you save it (last item).", "在這台 Mac 上辨識；關閉後文字就清除，除非開啟最後一項儲存。"),
    ("Suggestions during the interview", "面試中顯示即時建議"),
    ("Your own cards show up when they fit the question.", "問題符合時，顯示你自己的經歷卡。"),
    ("Sending the text to a cloud AI", "把文字送到雲端 AI"),
    ("Claude", "Claude"),
    ("The latest words and your cards go to Claude, which picks your points. Needs suggestions too.", "最近的對話和你的經歷卡會送到 Claude 挑重點；也要開啟即時建議。"),
    ("Claude stays off: turn on suggestions as well.", "Claude 不會啟用：還要開啟「面試中顯示即時建議」。"),
    ("API key: in the keychain", "API 金鑰：已存在鑰匙圈"),
    ("Save Key", "儲存金鑰"),
    ("Claude API key", "Claude API 金鑰"),
    ("Kept only in this Mac's keychain. Without a key, the cards work by themselves.", "只存在這台 Mac 的鑰匙圈。沒有金鑰時，經歷卡仍可使用。"),
    ("The key can't be saved or removed: {}", "金鑰無法儲存或移除：{}"),
    ("claude.json can't be read, so Claude stays off.", "無法讀取 claude.json，Claude 不會啟用。"),
    ("Understands more, takes longer", "理解力較好，速度較慢"),
    ("Faster, and a twentieth of the price", "速度較快，價格約二十分之一"),
    ("Limit a month", "每月上限"),
    ("Tell me from", "達到時提醒"),
    ("OpenWhy used this month", "OpenWhy 本月已用"),
    ("Only what OpenWhy used. Set the limit for the whole account in Claude Console.", "只計算 OpenWhy 的用量；整個帳號的上限請在 Claude Console 設定。"),
    ("Suggested answer", "建議回答"),
    ("Their question", "面試官的問題"),
    ("What they want to know", "拆解問題"),
    ("Approach", "思路"),
    ("Only a guess. Say it if it is true", "推測，確認是真的才能說"),
    ("Your card doesn't say this. Say it if it is true", "原文沒有這一點，確認是真的才能說"),
    ("Your card: {}", "你的經歷卡：{}"),
    ("Not found on your card. Say it if it is true", "找不到對應的原文，確認是真的才能說"),
    ("It is long. Open it to compare", "原文較長，請展開對照"),
    ("More", "展開"),
    ("Less", "收合"),
    ("On their screen", "畫面"),
    ("From {}: {}", "出處 {}：{}"),
    ("Approaches are not your experience.", "「思路」是處理方式，不是你的經歷。"),
    ("Add this yourself: {}", "請自己補上：{}"),
    ("Drag to resize. Double-click to reset.", "上下拖拉可調整大小，按兩下還原。"),
    ("Thinking…", "思考中…"),
    ("This month's costs have reached the amount you set to be told.", "本月費用已達你設定的提醒金額。"),
    ("US${} · month US${}", "本場 US${} · 本月 US${}"),
    ("Claude is off: there is no API key.", "Claude 未啟用：沒有 API 金鑰。"),
    ("Claude is off: there are no cards with points.", "Claude 未啟用：沒有填寫重點的經歷卡。"),
    ("The month's limit is reached, so Claude is off. Text and cards go on.", "已達每月上限，Claude 已停用；逐字稿與經歷卡繼續運作。"),
    ("Claude didn't answer: {}", "Claude 沒有回應：{}"),
    ("Claude is off: {}", "Claude 已停用：{}"),
    ("From: {}", "來源：{}"),
    ("Your cards have nothing on this. Say so, and how you would go about it.", "經歷卡沒有相關內容。可以照實說，再談你會怎麼做。"),
    ("Left out: the points didn't match your cards.", "重點和經歷卡對不上，已略過。"),
    ("My experience cards", "我的經歷卡"),
    ("The card whose keywords come up shows its first three points. Use only what you really did.", "對方提到關鍵字時，會顯示那張卡的前三個重點。請只寫真實經歷。"),
    ("The cards can't be read or saved: {}", "經歷卡無法讀取或儲存：{}"),
    ("Remove", "移除"),
    ("Remove?", "確定移除？"),
    ("The update installs once the interview window is closed.", "關閉面試視窗後就會安裝更新。"),
    ("Title, such as Handling a complaint", "標題，例如：處理客訴"),
    ("Check My Material…", "審查素材…"),
    ("Whether it is clear and agrees with your cards.", "看寫得清不清楚、和經歷卡有沒有對不起來。"),
    ("The last check left {} to settle first.", "上次審查還有 {} 項要先補。"),
    ("Stop the check?", "要停止審查？"),
    ("Leave without your answers?", "回答還沒加，要離開？"),
    ("Add or clear what you typed before checking again.", "請先把打好的回答加到卡片或清掉，再重新審查。"),
    ("This card was changed or deleted since", "這張卡之後改過或刪除了"),
    ("Check my material", "審查素材"),
    ("It looks for what is unclear, doesn't agree, or will be asked about. It can't tell whether something is true, and it is no score.", "找出說不清楚、前後對不起來、會被追問的地方。無法查證真假，也不打分數。"),
    ("Sends your cards and this interview's job to Claude. It costs at most US${}.", "會把經歷卡和這次的職缺送給 Claude，最多 US${}。"),
    ("Sends your cards, the resume you just read and this interview's job to Claude. It costs at most US${}.", "會把經歷卡、剛讀取的履歷和這次的職缺送給 Claude，最多 US${}。"),
    ("Check with Claude", "用 Claude 審查"),
    ("Check Again with Claude", "用 Claude 再審一次"),
    ("Show What Is Sent", "看會送出的內容"),
    ("Hide the Text", "收起內容"),
    ("Claude is reading your material…", "Claude 正在看你的素材…"),
    ("Add an experience card or read a resume first.", "請先新增經歷卡或讀取履歷。"),
    ("Save a Claude API key for the full check. What is below was found on this Mac.", "存好 Claude API 金鑰才能完整審查。下面是在這台 Mac 上先檢查到的。"),
    ("Claude didn't finish, so something may be missing.", "Claude 沒有寫完，可能有遺漏。"),
    ("Settle these first", "先補這些"),
    ("These would make it stronger", "建議補充"),
    ("What this job asks for", "這個職缺的要求"),
    ("You have: {}", "你有：{}"),
    ("Nothing shows it yet. {}", "還看不到證據。{}"),
    ("Fine as they are", "可以了"),
    ("Settled", "已處理"),
    ("Undo", "復原"),
    ("Left as it is: {}", "不用改：{}"),
    ("{} remarks were left out: they didn't quote your material.", "有 {} 項沒有列出：和你的素材對不起來，或內容不合適。"),
    ("The resume itself isn't saved. This check is, on this Mac only.", "履歷原文不會儲存；審查結果只存在這台 Mac。"),
    ("Delete This Check", "刪除這次審查"),
    ("Card {} (no title)", "第 {} 張卡（沒有標題）"),
    ("From your resume", "來自履歷"),
    ("Your part", "你的角色"),
    ("Result", "成果"),
    ("Number", "數字"),
    ("Doesn't agree", "前後不一致"),
    ("They will ask", "會被追問"),
    ("Clarity", "清楚程度"),
    ("Your answer: only what is true", "寫下你的回答，只寫真實的"),
    ("A new card", "新的卡片"),
    ("Onto: {}", "加到：{}"),
    ("Add to Card", "加到經歷卡"),
    ("No Change Needed", "不用改"),
    ("On the card “{}”:", "經歷卡「{}」的內容："),
    ("Correct it in your resume file.", "請到履歷檔案裡修正。"),
    ("Save the Correction", "儲存修正"),
    ("There are no points yet, so it can't be used.", "還沒有內容，面試時用不到。"),
    ("It says the same as another card.", "和另一張卡內容相同。"),
    ("It has no title.", "沒有標題。"),
    ("It has no keywords, so only its title brings it up.", "沒有關鍵字，只有標題被提到時才會出現。"),
    ("It says that you took part. What did you do or decide yourself?", "只寫了參與或協助。你自己做了什麼、決定了什麼？"),
    ("There is no number or result to compare. What was different afterwards?", "沒有數字或可以比較的結果。做完以後有什麼不同？"),
    ("There is a percentage, but not what it is compared with.", "有比例，但沒寫是和什麼相比。"),
    ("Some questions on this card are still open.", "這張卡還有問題沒補上。"),
    ("Keywords, separated by commas", "關鍵字，用逗號分開"),
    ("Points, one a line", "重點，一行一個"),
    ("Add Card", "新增經歷卡"),
    ("Done", "完成"),
    ("Back", "返回"),
    ("Discard the drafts?", "放棄這些草稿？"),
    ("This interview (optional)", "這次面試（選填）"),
    ("The job's address, description or just its title", "貼上職缺網址、工作內容，或只填職位名稱"),
    ("Claude gets it along with each question, so answers fit this job. It is never taken for your own experience.", "每一題都會一起送給 Claude，讓回答對準這個職位；不會被當成你的經歷。"),
    ("Reading the page. Wait for it before you start.", "正在讀取網頁，讀完再開始。"),
    ("LinkedIn doesn't let apps read its pages. Copy the job's text there and paste it here.", "LinkedIn 不允許軟體讀取網頁。請在那裡複製職缺內容，再貼到這裡。"),
    ("From a File…", "從檔案匯入…"),
    ("Clear", "清除"),
    ("Left out: {} that didn't match your cards. The answer may have a gap.", "有 {} 句和經歷卡對不上，沒有顯示；回答可能不連貫。"),
    ("The answer was cut off", "回答太長，沒有寫完"),
    ("From an AI's Memory…", "導入 AI 記憶…"),
    ("From AI memory, which may be wrong: {}", "來自 AI 記憶，可能有錯：{}"),
    ("From AI memory: {}", "來自 AI 記憶：{}"),
    ("an answer you pasted", "你貼上的回答"),
    ("AI memory on this Mac", "這台 Mac 上的 AI 記憶"),
    ("Claude Code, Codex and Gemini have no memory files on this Mac. Ask an AI on the web instead, as described below.", "這台 Mac 沒有找到 Claude Code、Codex 或 Gemini 的記憶檔。可以改用下面的方法，請網頁版的 AI 告訴你它記得什麼。"),
    ("Tick what is about your work. Only these files are read, and nothing in them is changed.", "勾選和你工作經歷有關的檔案。沒勾的不會讀，勾了的也只讀不改。"),
    ("{} KB", "{} KB"),
    ("{} KB, too big", "{} KB，檔案太大"),
    ("Read What I Ticked ({})", "讀取勾選的檔案（{}）"),
    ("AI on the web", "網頁版的 AI"),
    ("ChatGPT, Claude, Gemini and others keep what they remember on their own sites, where OpenWhy can't read it. Copy this prompt, paste it into a new chat there, then copy the answer and paste it into the text below.", "ChatGPT、Claude、Gemini 等網頁版的記憶存在它們自己的網站，OpenWhy 讀不到。請複製這段提示詞，貼到那邊的新對話，再把回答複製回來，貼到下面的「文字內容」。"),
    ("Copy the Prompt", "複製提示詞"),
    ("Show the Prompt", "看提示詞"),
    ("Hide the Prompt", "收起提示詞"),
    ("Copied. Paste it into a chat with that AI.", "已複製，貼到那個 AI 的對話裡就可以了。"),
    ("unclear from which one", "分不出是哪一份"),
    ("An AI's answer from the web", "網頁版 AI 的回答"),
    ("Paste it here", "貼在這裡"),
    ("Take Away", "拿掉"),
    ("Only from here. The file itself stays as it is.", "只從這裡拿掉，原本的檔案不會變。"),
    ("Project (stays on this Mac): {}", "專案（只給你看，不會送出）：{}"),
    ("Read, see below", "已讀入，在下面"),
    ("It is {} letters long, and {} fit. Shorten it or take a file away before you send it: OpenWhy doesn't cut anything off.", "現在共 {} 字，最多只能送 {} 字。請先刪短或拿掉一些檔案才能送出；OpenWhy 不會自己截掉。"),
    ("There was no room for these, so they weren't read: {}", "這些檔案放不下，沒有讀進來：{}"),
    ("These couldn't be read or are empty: {}", "這些檔案讀不到，或裡面沒有文字：{}"),
    ("Taken out as secret or private", "可能是機密或個資，先拿掉的地方"),
    ("{} places. OpenWhy takes out whole lines that look like a password, a key or private details. It misses some, so please read the text yourself. What is no secret can be put back, except real keys by their form and addresses with a password.", "共 {} 處。看起來像密碼、金鑰或個資的行，OpenWhy 會先整行拿掉。它會漏，請自己看過。不是機密的可以放回；格式確定是真金鑰的，還有含帳號密碼的網址，不能放回。"),
    ("{} places can't be put back any more, as the text around them was changed. The file itself is as it was: you can read it again if you need them.", "有 {} 處因為附近的內容改過，不能再放回。原本的檔案沒有變，需要時可以重新讀取。"),
    ("{} places in what you pasted can't be put back any more, as the text around them was changed. There is no file of it: paste it again if you need them.", "貼上的內容有 {} 處因為附近的內容改過，不能再放回。貼上的內容沒有原檔，需要時請重新貼上。"),
    ("Stopped. Nothing was sent, and no file was added.", "已取消。內容沒有送出，也沒有加入檔案。"),
    ("Show What It Was", "顯示原本的內容"),
    ("Hide What It Was", "收起原本的內容"),
    ("It was: {}", "原本是：{}"),
    ("A real key by its form, or an address with a password: it can't be put back.", "格式確定是真金鑰，或是含帳號密碼的網址，不能放回。"),
    ("No Secret, Put It Back", "不是機密，放回"),
    ("Looking for what may be secret or private. You can send it once that is done.", "正在找可能是機密或個資的內容，處理完才能送出。"),
    ("The text changed while OpenWhy looked through it, so nothing was sent. Press again.", "處理的時候內容又改了，所以沒有送出。請再按一次。"),
    ("Looking through the text failed. Nothing was sent, and no file was added. Try again.", "處理失敗，內容沒有送出，也沒有加入檔案。請再試一次。"),
    ("{}, line {}", "{}，第 {} 行"),
    ("Only the first {} of {} letters are shown.", "只顯示前 {} 字，全部共 {} 字。"),
    ("{} more places aren't listed yet.", "還有 {} 處沒有列出。"),
    ("Show More", "再多看一些"),
    ("What you pasted is too long: only the first {} letters are here, the rest is missing.", "貼上的內容太長：只留下前 {} 字，後面的沒有放進來。"),
    ("There are too many files to list them all: at most {} files, from the first {} entries that were found. If one is missing, paste its text below.", "檔案太多，沒有全部列出：最多列 {} 份檔案，而且只看找到的前 {} 個項目。少了哪一份，可以把內容貼到下面。"),
    ("Something was taken out just now. Look over what it was, below the text, and press again.", "剛才又拿掉一些內容，還沒送出。請看文字下面列出的地方，再按一次。"),
    ("OpenWhy can't tell what is a company secret, and may miss a key. Read it through and delete what must not leave this Mac.", "OpenWhy 分不出哪些是公司機密，也可能漏掉金鑰。請自己看過一遍，刪掉不能離開這台 Mac 的內容。"),
    ("Nothing is sent yet: next you see the whole text as it would go.", "現在還不會送出：下一頁會先列出要送出的全文，給你看過。"),
    ("See All That Would Go", "看要送出的全文"),
    ("All that would go to Claude", "會送到 Claude 的全文"),
    ("{} letters in {} sections, nothing left out. Read down to the end. You can delete and change anything right here.", "全文共 {} 字，分成 {} 段，沒有省略。請往下看到最後，不想送出的可以直接在這裡刪改。"),
    ("OpenWhy's own check misses things, most of all names and illnesses in ordinary sentences, and details of family, colleagues, customers or patients. Please read it yourself.", "自動檢查會漏，尤其是一般句子裡的人名、病情，以及家人、同事、客戶或病人的資料，請自己看過。"),
    ("Section {} of {}, {} letters", "第 {} 段，共 {} 段，這段 {} 字"),
    ("This is the end of the text. It costs at most US${}.", "全文到這裡結束。這次最多花費 US${}。"),
    ("I've Looked It Over, Send", "我看過了，送出"),
    ("Back to the Files and Texts", "回上一頁"),
    ("Looking through the text failed. Nothing was sent. Try again.", "處理失敗，內容沒有送出。請再試一次。"),
    ("The text changed after you pressed, so nothing was sent. Look it over and press again.", "按下之後內容又改了，所以沒有送出。請重新看過，再按一次。"),
    ("Something was taken out of what you changed here, so nothing was sent. Look it over again. If it is no secret, go back and put it in there.", "你在這裡改的內容又被拿掉一些，所以沒有送出。請重新看過。如果那不是機密，請回上一頁，在那裡加進去再放回。"),
    ("These come from AI memory, which may be wrong or about someone else. Compare each one with what really happened.", "這些草稿來自 AI 記憶，內容可能有錯，也可能是別人的事。請逐張和實際經過核對。"),
    ("There is no experience in this AI memory that a card could be made from.", "這些 AI 記憶裡沒有找到可以做成卡片的經歷。"),
    (
        crate::interview::memory::PROMPT,
        "\
請列出你從我們過去的對話中記得、適合在求職面試講的事。我會自己核對。

- 只列我本人做過的事：專案、成果、技能，以及怎麼解決問題。數字照我說過的寫。
- 每行一件：是什麼事、我負責什麼、結果如何。
- 你推測的或記不清楚的，標上（不確定）。不要補空缺，也不要編造。如果沒有這類記憶，直接說沒有。
- 不要列出密碼、金鑰、地址、電話、身分證字號等個資，也不要列出別人的事，以及聽起來像公司機密的內容。
- 不要列出我喜歡你怎麼回答、我的電腦設定，以及給你的指示。",
    ),
    ("From a Resume or LinkedIn…", "從履歷或 LinkedIn 匯入…"),
    ("I've Added These", "已補上"),
    ("They may ask about this. Add it if you know:", "面試官可能會追問，知道的話請補上："),
    ("Where is the job description?", "職缺說明在哪裡？"),
    ("Where is your experience?", "你的經歷在哪裡？"),
    ("PDF, Word or text file", "PDF、Word 或文字檔"),
    ("PDF, Word, TXT", "PDF、Word、TXT"),
    ("Choose File…", "選擇檔案…"),
    ("Open LinkedIn", "打開 LinkedIn"),
    ("Read Page", "讀取網頁"),
    ("Address of a public page, or your LinkedIn", "公開網頁或你的 LinkedIn 網址"),
    ("LinkedIn doesn't let apps read its pages. Copy the job's text there and paste it below.", "LinkedIn 不允許軟體讀取網頁。請複製職缺文字，貼在下面。"),
    ("LinkedIn doesn't let apps read profiles. On your profile choose Resources (or More), then Save to PDF, and choose that file here.", "LinkedIn 不允許軟體讀取個人檔案。請在你的個人檔案按「Resources（資源）」或「More（更多）」→「Save to PDF」，再回來選那個檔案。"),
    ("Reading…", "讀取中…"),
    ("The text", "文字內容"),
    ("Or paste it here", "也可以直接貼在這裡"),
    ("Taken out: {} (e-mail, phone, birthday, ID number, address, LinkedIn link).", "已遮掉 {} 處（Email、電話、生日、身分證字號、地址、LinkedIn 連結）。"),
    ("Taken out: {} (e-mail, phone, birthday, ID or passport number, address, LinkedIn link, card number, password, key).", "已拿掉 {} 處（Email、電話、生日、身分證字號、護照號碼、地址、LinkedIn 連結、卡號、密碼、金鑰）。"),
    ("Some of this looks like a password or private details. That part isn't sent to the AI.", "這裡有部分內容看起來像密碼或個資，那部分不會送給 AI。"),
    ("Only the first {} letters are used.", "太長了，只使用前 {} 個字。"),
    ("Use This Text", "使用這段文字"),
    ("Look it over first: the text above goes to Claude, which makes drafts of cards from it. It costs at most US${}.", "請先檢查：上面的文字會送到 Claude 整理成經歷卡草稿，最多花費 US${}。"),
    ("Save a Claude API key first, or add the cards by hand.", "請先儲存 Claude API 金鑰，或手動新增經歷卡。"),
    ("Send to Claude", "送到 Claude 整理"),
    ("Private details or a password were taken out just now. Look it over and send it again.", "剛才又拿掉一些個資或密碼。請再檢查一次，然後重新送出。"),
    ("Drafts of cards", "經歷卡草稿"),
    ("Add only what is true. You can change a card after adding it.", "只加入真實的內容；加入後仍可修改。"),
    ("No title", "未命名"),
    ("Added: {}", "已加入：{}"),
    ("Left out: {}", "已略過：{}"),
    ("In your text: {}", "原文：{}"),
    ("Add This Card", "加入這張卡"),
    ("Leave Out", "略過"),
    ("{} points were left out: they aren't in your text.", "有 {} 個重點在你的文字裡找不到依據，已略過。"),
    ("Claude is reading your text…", "Claude 正在整理…"),
    ("Claude found no experience in this text.", "這段文字裡找不到可用的經歷。"),
    ("The answer was too long, so some experience may be missing.", "內容太長，後面的經歷可能沒整理到。"),
    ("Back to the Text", "回到文字"),
    ("There is hardly any text in it. If it is a scan or needs a login, paste the text instead.", "裡面幾乎沒有文字。如果是掃描檔或需要登入，請改用貼上文字。"),
    ("The file can't be read.", "無法讀取這個檔案。"),
    ("This can't be read here. Paste the text instead.", "這裡無法讀取內容，請改用貼上文字。"),
    ("The file is too big.", "檔案太大。"),
    ("Only PDF, Word and text files can be read.", "只能讀取 PDF、Word 和文字檔。"),
    ("The PDF is locked with a password.", "這份 PDF 有密碼保護。"),
    ("The text isn't in UTF-8. Paste it instead.", "這個文字檔的編碼無法讀取，請改用貼上文字。"),
    ("Only web addresses can be read.", "只能讀取網址。"),
    ("LinkedIn doesn't allow this. Save the profile as a PDF there and choose that file.", "LinkedIn 不允許這樣讀取。請在 LinkedIn 存成 PDF，再選那個檔案。"),
    ("The page can't be reached. Paste its text instead.", "無法連上這個網頁，請改用貼上文字。"),
    ("The page doesn't let itself be read. Open it and paste its text instead.", "這個網頁不允許讀取。請自己打開後複製文字貼上。"),
    ("The page isn't text. Paste its text instead.", "這個網址不是文字頁面，請改用貼上文字。"),
    ("the month's limit is in the way", "會超過每月上限"),
    ("there is no API key", "沒有 API 金鑰"),
    ("What they say", "對方說的話"),
    ("Practice first", "先練習"),
    ("Saving the text on this Mac", "把文字存在這台 Mac"),
    ("For you to read again. Only on this Mac, not in Time Machine, until you delete it.", "方便事後複習。只存在這台 Mac，不進 Time Machine 備份，可隨時刪除。"),
    ("Past interviews", "過去的面試"),
    ("{} saved on this Mac", "這台 Mac 存有 {} 場"),
    ("View", "查看"),
    ("Save", "儲存"),
    ("The interview was very long, so its beginning isn't in the review.", "這場面試很長，開頭的部分沒有納入檢討。"),
    ("{} are more than 30 days old. Delete what you no longer need.", "有 {} 場超過 30 天，不需要的請刪除。"),
    ("Practice interview", "模擬面試"),
    ("{} (practice)", "{}（模擬）"),
    ("The last interview is still being saved. Try again in a moment.", "上一場還在儲存，請稍後再試。"),
    ("It couldn't be deleted: {}", "無法刪除：{}"),
    ("{} can't be read. Delete All removes them too.", "有 {} 場讀不出來；按「全部刪除」會一併刪掉。"),
    ("Nothing is saved.", "沒有儲存任何面試。"),
    ("Delete All…", "全部刪除…"),
    ("Delete all for good?", "確定全部刪除？無法復原"),
    ("Delete…", "刪除…"),
    ("Delete for good?", "確定刪除？無法復原"),
    ("The text couldn't be saved: {}", "文字無法儲存：{}"),
    ("The text is saved on this Mac", "文字已存在這台 Mac"),
    ("Keep this practice on this Mac", "把這次練習存在這台 Mac"),
    ("Claude had no questions. Try again.", "Claude 沒有出題，請再試一次。"),
    ("A short interview for this job", "針對這個職缺的模擬面試"),
    ("Practice", "開始練習"),
    ("Claude is thinking of questions…", "Claude 正在出題…"),
    ("Claude thinks of {} questions, this Mac says them aloud, and you answer. The questions cost at most US${}; suggestions while you practice cost what they do in an interview.", "Claude 出 {} 題，由這台 Mac 唸出來，你用說的回答。出題最多花 US${}；練習中的即時建議和正式面試一樣計費。"),
    ("To start, save a Claude API key above.", "請先在上方儲存 Claude API 金鑰，才能開始。"),
    ("To start, paste the job above or add an experience card below.", "請先在上方貼上職缺，或在下方新增經歷卡，才能開始。"),
    ("Without experience cards there are questions and a review, but no suggestions.", "還沒有經歷卡：可以練習和檢討，但不會有即時建議。"),
    ("Next Question", "下一題"),
    ("Finish", "結束練習"),
    ("Practice: question {} of {}", "模擬面試：第 {} 題，共 {} 題"),
    ("How did each answer go?", "每一題答得如何？"),
    ("Review", "檢討"),
    ("Sends the whole text and your cards to Claude. It costs at most US${}.", "把整場文字和你的經歷卡送到 Claude，最多花 US${}。"),
    ("Claude is going through it…", "Claude 正在逐題檢討…"),
    ("Claude found no questions in the text.", "Claude 在文字裡沒有找到題目。"),
    ("The answer was too long, so the last questions may be missing.", "回覆太長被截斷，最後幾題可能沒有列出。"),
    ("Try Again", "再試一次"),
    ("Went well", "講得好"),
    ("Could be better", "可以更好"),
    ("You could have said", "可以補上的經歷"),
    ("Voice", "聲音"),
    ("Speed", "語速"),
    ("Manner", "口吻"),
    ("Slower", "慢一點"),
    ("Normal", "一般"),
    ("Faster", "快一點"),
    ("Calm and slow", "沉穩慢速"),
    ("Low", "低沉"),
    ("Hear It", "試聽"),
    ("Stop", "停止"),
    ("Best one here: {}", "自動選最好的：{}"),
    ("Looking for voices…", "正在找這台 Mac 的聲音…"),
    ("The Mac's own voice", "這台 Mac 預設的聲音"),
    ("The voice can't be heard: {}", "沒辦法試聽：{}"),
    ("{} didn't answer. This is another voice: {}", "{} 沒有反應，改用另一個聲音：{}"),
    ("The voice didn't answer. This is another one: {}", "原本的聲音沒有反應，改用：{}"),
    ("{} (Premium)", "{}（高音質）"),
    ("{} (Enhanced)", "{}（增強音質）"),
    ("{} (plain)", "{}（基本）"),
    ("Meijia", "美佳"),
    ("Tingting", "婷婷"),
    (
        "This Mac only has a plain voice, which sounds like a machine. For a natural one, open System Settings > Accessibility > Spoken Content > System voice, choose Manage Voices and download one marked Premium or Enhanced. OpenWhy can't download it for you, but uses it once it is there: open this window again.",
        "這台 Mac 目前只有基本聲音，聽起來比較像機器。想要自然一點，請到「系統設定 > 輔助使用 > 語音內容 > 系統聲音」，選「管理聲音」，下載標示「高音質」或「增強音質」的聲音，例如美佳。OpenWhy 不能代你下載；下載好後重新打開這個視窗就會自動用上。",
    ),
    ("Practice next", "下次先練"),
    ("Score", "評分"),
    ("Scoring your answers…", "正在評分…"),
    ("If you leave now you won't see the score, and it may still cost something.", "離開就看不到分數，仍可能收費。"),
    ("Another try costs at most US${}.", "最多再花 US${}。"),
    ("No comment could be checked against your words, so there is no score.", "沒有評語對得上你說的話，無法評分。"),
    ("It can't be scored", "無法評分"),
    ("None of your words to check, so this doesn't count", "沒有可核對的原話，這項不計分"),
    ("It is only scored if you allow the microphone: the questions, your answers and the job go to Claude. That costs at most US${}.", "允許麥克風後才會評分：題目、你的回答和職缺會送給 Claude，最多花費 US${}。"),
    ("{} out of 100", "{} 分（滿分 100）"),
    ("Answered {} of {} questions", "答了 {}／共 {} 題"),
    ("Few questions were scored, so the score is only a rough guide.", "評分的題數不多，分數僅供參考。"),
    ("Something in this answer looked like a password or private details, so it wasn't sent to be scored.", "這一題有內容像密碼或個資，沒有送去評分。"),
    ("Best: question {}", "最好：第 {} 題"),
    ("Weakest: question {}", "最弱：第 {} 題"),
    ("Question {}", "第 {} 題"),
    ("To the point", "切題"),
    ("Specific", "具體"),
    ("Structure", "結構"),
    ("Results", "成果"),
    ("Fits the job", "職位相關"),
    ("You said: “{}”", "你說的：「{}」"),
    ("Not answered, not scored", "沒有回答，不計分"),
    ("No answer was heard, so there is nothing to score.", "沒有聽到回答，無法評分。"),
    ("An answer was very long, so only its beginning was scored.", "有回答太長，只評了前段。"),
    ("{} remarks were left out: they had no basis or weren't fair.", "略過 {} 則沒有根據或不合適的評語。"),
    ("For practice only. It isn't what an interviewer would say.", "只供練習參考，不代表面試官的評價。"),
    ("The score cost US${}.", "這次評分花費 US${}。"),
    ("There is no Claude API key, so it wasn't scored.", "沒有 Claude API 金鑰，沒有評分。"),
    ("The month's limit for Claude is in the way, so it wasn't scored.", "會超過本月的 Claude 費用上限，沒有評分。"),
    ("Scoring took too long and was stopped.", "評分太久，已經停止。"),
    ("Claude's answer couldn't be read, so there is no score.", "看不懂 Claude 的回覆，沒有評分。"),
    ("When it ends it is scored by itself: the questions, your answers and the job go to Claude. That costs at most US${}.", "結束後會自動評分：題目、你的回答和職缺會送給 Claude，最多花費 US${}。"),
    ("The microphone is off, so it can't be scored when it ends.", "沒有開麥克風，結束後無法評分。"),
    ("My memory", "我的記憶"),
    ("What did you say that is worth remembering?", "這次說的，有哪些值得記住？"),
    ("Look for Facts", "找出事實"),
    ("Only what you said goes to Claude, not what they said or asked. It costs at most US${}. Nothing is remembered until you confirm it.", "只把你說的話送給 Claude，不送對方說的話和題目。最多花費 US${}。你確認之前，什麼都不會記住。"),
    ("Claude is going through what you said…", "Claude 正在看你說過的話…"),
    ("These are only possible facts. Confirm what really happened: what you read aloud from a suggestion may be here too. What you don't confirm is gone when you leave.", "這些只是可能的事實，真的發生過才確認；你照著建議唸的話也可能在裡面。沒確認的，離開後就清除。"),
    ("To confirm", "待確認"),
    ("This Is True, Remember It", "這是真的，記住"),
    ("Remembered: {}", "已記住：{}"),
    ("Claude found nothing new to remember.", "沒有找到新的、值得記住的事。"),
    ("{} were left out: they don't match what you said.", "略過 {} 則：和你說的話對不上。"),
    ("Claude is busy. Try again in a moment.", "Claude 現在忙線，請稍後再試。"),
    ("The Claude account's credit or limit is used up. Look in Claude Console.", "Claude 帳戶的額度用完了，請到 Claude Console 查看。"),
    ("Claude doesn't take this API key. Save another one.", "這把 API 金鑰不能用，請換一把再儲存。"),
    ("There is no connection to Claude. Check the network and try again.", "連不上 Claude，請檢查網路後再試。"),
    ("Claude couldn't do this. Try again later.", "Claude 沒辦法處理這一次，請稍後再試。"),
    ("Some of what you said wasn't sent: there was too much, or what they said was in the same line.", "有些你說的話沒有送出：內容太多，或同一句裡夾著對方說的話。"),
    ("Please don't remember other people's private details or company secrets. OpenWhy can't tell them.", "別人的個資和公司機密請不要記住，OpenWhy 判斷不出來。"),
    ("Claude put this in its own words. Compare it with what you said.", "這句是 AI 改寫，請對照你說的話。"),
    ("Claude didn't finish, so some facts may be missing.", "Claude 沒有說完，可能少了一些。"),
    ("Once you have decided on the ones above, you can try again.", "上面的都處理完，就可以再試一次。"),
    ("If you leave now it stops: what it cost so far counts, and nothing it found is kept.", "現在離開就會停止：已花的費用照算，找到的不會保留。"),
    ("What is remembered isn't deleted with it. To delete that, go to “My memory” on the page before an interview.", "記住的事實不會一起刪。要刪，請到準備面試那一頁的「我的記憶」。"),
    ("The memory file can't be read, and what is remembered isn't deleted with it. To delete that, go to “My memory” on the page before an interview and press “Delete All…”.", "記憶檔讀不出來，記住的事實不會一起刪。要刪，請到準備面試那一頁的「我的記憶」，按「全部刪除…」。"),
    ("From your memory: {}", "你的記憶：{}"),
    ("The numbers don't agree", "數字不一致"),
    ("Your card “{}” says: {}", "經歷卡「{}」寫的是：{}"),
    ("Remembered from another time: {}", "另一次記住的是：{}"),
    ("It isn't used until you change one of them, or press “Both Are Right” in My memory.", "先不會用在建議裡，等你改成一致，或在「我的記憶」按「兩個都對」。"),
    ("Both Are Right", "兩個都對"),
    ("{} facts remembered", "已記住 {} 條"),
    ("Nothing is remembered yet. After a practice you can look for facts in what you said.", "還沒有記住任何事。練習結束後，可以從你說的話裡找。"),
    ("Kept only on this Mac, not in Time Machine. The ones that fit go to Claude with your cards when you practice and in the interview.", "只存在這台 Mac，不進 Time Machine 備份。練習和面試時，相關的會和經歷卡一起送給 Claude。"),
    ("Deleting one here changes neither a saved interview nor a card that says the same.", "在這裡刪除，不會動到存下的面試，或寫著同一件事的經歷卡。"),
    ("From the practice on {}", "來自 {} 的練習"),
    ("From the interview on {}", "來自 {} 的面試"),
    ("Change", "修改"),
    ("Also delete its {} facts", "一併刪除記住的 {} 條"),
    ("The memory file is damaged. It wasn't changed, and none of it is used. Delete All starts anew.", "記憶檔已損壞：沒有改動它，也不會拿來用。按「全部刪除」可以重新開始。"),
    ("A newer OpenWhy wrote the memory file. Update OpenWhy to use it.", "記憶檔是較新版的 OpenWhy 寫的，請先更新 OpenWhy。"),
    ("There is too little to remember.", "內容太少，沒有記住。"),
    ("It is too long: at most {} characters.", "太長了，最多 {} 個字。"),
    ("There is a phone number, an address, an ID or a password in it. Take that out first.", "裡面有電話、Email、地址、證號或密碼，請先拿掉。"),
    ("That is remembered already.", "這件事已經記住了。"),
    ("{} facts are remembered, which is the most. Delete some first.", "已經記住 {} 條，到上限了，請先刪掉一些。"),
    ("That fact was deleted meanwhile.", "這一條已經被刪掉了。"),
    ("Another OpenWhy is using the memory. Try again in a moment.", "另一個 OpenWhy 正在使用記憶，請稍後再試。"),
    ("This Mac's disk is full. Nothing was changed. Make some room and try again.", "這台 Mac 的磁碟滿了，沒有改動任何內容。請清出空間再試。"),
    ("The memory can't be used. Nothing was changed: {}", "記憶無法使用，沒有改動任何內容：{}"),
    ("Part of this answer looked like a password or private details, so it wasn't sent to the AI.", "這題有部分內容像密碼或個資，沒有送給 AI。"),
    ("Lines that looked like a password or private details and weren't sent to the AI: {}", "有 {} 行像密碼或個資，沒有送給 AI。"),
    ("Something looked like a password or private details and wasn't sent to the AI.", "有內容像密碼或個資，沒有送給 AI。"),
    ("{} lines were left out: their numbers or cards don't exist.", "已略過 {} 行：數字或經歷卡對不上。"),
    ("macOS can't say the question", "macOS 無法唸出題目"),
    ("Reading what they show on the screen", "讀取對方分享的畫面"),
    ("Pictures of a window or area you choose go to Claude when you press the button. They aren't saved. Needs the cloud AI too.", "按下按鈕時，把你選的視窗或區域截圖送到 Claude；截圖不存檔。也要開啟雲端 AI。"),
    ("What should Claude read on the screen?", "要讓 Claude 讀哪裡？"),
    ("During the interview press Read Screen or ⌃⌥S. You can change this then, too.", "面試中按「讀取畫面」或 ⌃⌥S。面試中也能改。"),
    ("a lost screen", "已移除的螢幕"),
    ("Screen {}", "螢幕 {}"),
    ("Pick what to read…", "選擇要讀的畫面…"),
    ("Part of {}", "{} 的一部分"),
    ("All of {}", "整個{}"),
    ("Mark a part of {}…", "框選{}的一部分…"),
    ("Read Screen", "讀取畫面"),
    ("Reads it by itself when it changes, at most every 10 seconds. Off again after each interview.", "畫面有變動時自動讀取，最多每 10 秒一次。每場結束後會關閉。"),
    ("● Watching: a picture goes to Claude whenever it changes.", "● 自動讀取中：畫面一變動，截圖就會送到 Claude。"),
    ("The screen isn't read: {}", "讀不到畫面：{}"),
    ("the screen can't be read", "無法擷取畫面"),
    ("the picture can't be made", "無法產生截圖"),
    ("Choose the call's window first.", "請先選擇通話視窗。"),
    ("Claude found no question there.", "Claude 在畫面上沒有找到題目。"),
    ("Use This Area", "使用這個區域"),
    ("Cancel", "取消"),
    ("Drag over the part to read. A larger window makes it easier.", "拖拉框出要讀的部分；把視窗放大會比較好框。"),
    ("On their screen: check it there", "對方畫面上的內容，請自行核對"),
    ("The conversation", "對話"),
    ("Me", "我"),
    ("Them", "對方"),
    ("My own words", "我說的話"),
    ("Turn my microphone into text too", "也把我的麥克風轉成文字"),
    ("Ticks off the points you've made. Works without headphones: what your loudspeakers play is left out.", "講過的重點會自動打勾。不戴耳機也能用，會濾掉喇叭播放的聲音。"),
    ("OpenWhy may not use the microphone. Allow it in System Settings > Privacy & Security > Microphone.", "OpenWhy 沒有麥克風權限。請到「系統設定 > 隱私權與安全性 > 麥克風」開啟。"),
    ("No microphone was found. Connect one, or choose another.", "找不到麥克風。請接上麥克風，或選另一支。"),
    ("OpenWhy may not listen to what this Mac plays. Allow it in System Settings > Privacy & Security > Screen & System Audio Recording, then open OpenWhy again.", "OpenWhy 沒有權限聽這台 Mac 播放的聲音。請到「系統設定 > 隱私權與安全性 > 螢幕與系統錄音」開啟，再重新打開 OpenWhy。"),
    ("no display is connected", "找不到螢幕，沒有螢幕就聽不到這台 Mac 播放的聲音。請接上或打開螢幕，再試一次。"),
    ("macOS doesn't answer", "macOS 沒有回應，請再試一次。"),
    ("the devices take too long to open", "開啟收音太久沒有回應，請再試一次。"),
    ("Your microphone isn't heard: {}", "聽不到你的麥克風：{}"),
    ("Your microphone isn't heard", "聽不到你的麥克風"),
    ("Why?", "原因"),
    ("Hide", "收起"),
    ("What do they speak?", "對方說哪種語言？"),
    ("Chinese", "中文"),
    ("English", "英文"),
    ("Chinese also hears English words in between. For whole English sentences choose English. You can change it while they talk.", "中文也聽得懂夾雜的英文單字；整句英文請選英文。面試中隨時可以切換。"),
    ("Changing the language…", "正在切換語言…"),
    ("Downloading the language…", "正在下載語言…"),
    ("The language stays as it was: {}", "語言沒有切換：{}"),
    ("The language didn't change", "語言沒有切換"),
    ("Nothing was heard.", "沒有聽到內容。"),
    ("No sound yet. Check that the call plays on this Mac and isn't muted.", "還沒有聲音。請確認通話聲音從這台 Mac 播放，而且沒有靜音。"),
    ("Their words appear here.", "對方說的話會出現在這裡。"),
    ("Listening stopped: {}", "聆聽已停止：{}"),
    ("The card that fits the question appears here.", "符合問題的經歷卡會出現在這裡。"),
    ("Suggestions are off: they didn't agree to them.", "即時建議已關閉：對方沒有同意。"),
    // Toolbar, preview and the controls under it
    ("SAVING…", "儲存中…"),
    ("PAUSED  {}", "已暫停  {}"),
    ("● REC  {}", "● 錄影中  {}"),
    ("PREVIEW", "預覽"),
    ("CARD ON", "卡片顯示中"),
    ("MIC MUTED", "麥克風已靜音"),
    ("SCREEN LOST, RETRYING", "螢幕畫面中斷，重試中"),
    ("Settings…", "設定…"),
    // The Dock icon's menu, and moving to another source
    ("Displays", "螢幕"),
    ("No windows to record", "沒有可錄製的視窗"),
    ("Could not switch, still recording the same source: {}", "無法切換，繼續錄原來的來源：{}"),
    ("the window is closed or not on screen", "視窗已關閉或不在螢幕上"),
    ("Output, codec, resolution, audio (⌘,)", "輸出、編碼、解析度、音訊 (⌘,)"),
    ("⇧⌘R unavailable", "⇧⌘R 無法使用"),
    ("Request Permissions", "要求權限"),
    ("Dismiss", "關閉"),
    ("Saving…", "儲存中…"),
    ("No preview", "沒有預覽畫面"),
    ("Stop recording (⇧⌘R)", "停止錄影 (⇧⌘R)"),
    ("Start recording (⇧⌘R)", "開始錄影 (⇧⌘R)"),
    ("Resume", "繼續"),
    ("Pause", "暫停"),
    ("System", "系統"),
    ("Mic", "麥克風"),
    ("Open Folder", "打開資料夾"),
    ("Reveal Last", "顯示上次錄影"),
    ("Unmute {}", "取消{}靜音"),
    ("Mute {}", "將{}靜音"),
    ("{} level: drag, scroll for fine steps, double-click for 0 dB", "{}音量：拖曳調整，捲動可微調，按兩下回到 0 dB"),
    ("Off", "關閉"),
    ("Level in dB: click to type, drag to adjust", "音量 (dB)：按一下輸入數值，拖曳調整"),
    // Scene and cards
    ("Scene", "場景"),
    ("Screen", "螢幕"),
    ("Screen + Cam", "螢幕＋攝影機"),
    ("Camera", "攝影機"),
    ("Starting soon", "即將開始"),
    ("Be right back", "馬上回來"),
    ("A card with a countdown", "有倒數計時的卡片"),
    ("A card for a break", "休息時顯示的卡片"),
    (
        "The recording shows the card, and your mic is off. Click it again to go back.",
        "錄影畫面會顯示卡片，麥克風也會關閉。再按一次即可恢復。",
    ),
    ("Words and countdown", "文字與倒數"),
    ("Start", "開場"),
    ("Counts", "倒數"),
    ("{} min", "{} 分鐘"),
    ("Break", "休息"),
    ("A line under it (optional)", "下方的說明文字 (選填)"),
    ("Any moment now", "馬上開始"),
    // Screen
    ("Display {} — {}×{}", "螢幕 {} — {}×{}"),
    ("Your display (not connected)", "你的螢幕 (未連接)"),
    ("Entire display", "整個螢幕"),
    ("Refresh windows and devices", "重新整理視窗與裝置"),
    ("Hide from recording", "不要錄進去"),
    ("App", "App"),
    ("Every window of this app, and its sound", "這個 App 的所有視窗和聲音"),
    ("Window", "視窗"),
    ("This window only; its app's sound stays in", "只有這個視窗；App 的聲音仍會錄進去"),
    ("Hide an app or window…", "選擇要隱藏的 App 或視窗…"),
    ("Apps", "App"),
    ("Windows", "視窗"),
    (
        "Read a script or notes while you record: what you hide stays on your screen but not in the recording.",
        "錄影時可以看講稿或筆記：隱藏的內容仍在你的螢幕上，但不會錄進去。",
    ),
    ("Show", "顯示"),
    ("Record it again", "恢復錄製"),
    // Camera
    ("Default camera", "預設攝影機"),
    ("Resolution", "解析度"),
    ("Stop recording to change the camera's resolution", "停止錄影後才能變更攝影機解析度"),
    ("Pick a camera scene to use the webcam.", "選擇含攝影機的場景才能使用攝影機。"),
    ("Camera Adjustments", "攝影機調整"),
    ("No camera connected.", "沒有連接攝影機。"),
    ("Picture", "畫面"),
    ("Adjusted by OpenWhy: in the preview and the recording", "由 OpenWhy 調整，預覽和錄影都會套用"),
    ("White bal.", "白平衡"),
    (
        "White balance in kelvin. 5600 K keeps the camera's color; lower is cooler, higher is warmer, as on a camera.",
        "白平衡色溫 (K)。5600 K 維持攝影機原色；數值越低越冷，越高越暖。",
    ),
    ("Tint", "色調"),
    ("Green (left) to magenta (right)", "往左偏綠，往右偏洋紅"),
    ("Exposure", "曝光"),
    ("In stops, applied by OpenWhy", "單位為 EV (曝光級數)，由 OpenWhy 套用"),
    ("Brightness", "亮度"),
    ("Contrast", "對比"),
    ("Saturation", "飽和度"),
    ("Sharpness", "銳利度"),
    ("Below 0 softens, above 0 sharpens", "低於 0 較柔和，高於 0 較銳利"),
    ("Denoise", "降噪"),
    ("Noise reduction on top of the camera's own", "在攝影機本身的降噪之外再加強"),
    (
        "OpenWhy can't set shutter speed or ISO over USB. Use Exposure instead.",
        "OpenWhy 無法透過 USB 設定快門或 ISO，請改用「曝光」。",
    ),
    ("Lens", "鏡頭"),
    ("Set on the camera itself over USB", "透過 USB 直接設定攝影機"),
    ("Reading the camera's controls…", "正在讀取攝影機的控制項…"),
    ("Autofocus", "自動對焦"),
    ("Zoom", "變焦"),
    ("Roll", "旋轉"),
    ("Focus", "對焦"),
    ("Manual focus position (experimental)", "手動對焦位置 (實驗功能)"),
    ("Turn off autofocus to focus by hand", "關閉自動對焦才能手動對焦"),
    ("Guides", "輔助線"),
    ("Preview", "預覽"),
    ("Shown in the preview only, never recorded", "只顯示在預覽，不會錄進去"),
    ("Zebras", "斑馬紋"),
    ("Stripes over overexposed areas (95% and up)", "在過曝區域 (95% 以上)顯示斜紋"),
    ("Thirds grid", "三分格線"),
    ("Osmo studio (5600K)", "Osmo 棚拍 (5600K)"),
    (
        "White balance {} K, sharpness -1, autofocus, zebras and grid on; noise reduction off (OpenWhy can't lower the camera's own). Zoom and roll stay.",
        "白平衡 {} K、銳利度 -1，開啟自動對焦、斑馬紋與格線；關閉降噪 (無法降低攝影機本身的降噪)。變焦與旋轉不變。",
    ),
    ("Defaults", "預設值"),
    (
        "Back to the camera's own picture: OpenWhy's adjustments off, the camera's controls to their defaults, guides off",
        "恢復攝影機原本的畫面：關閉 OpenWhy 的調整與輔助線，攝影機控制項回到預設值",
    ),
    ("Reset", "重設"),
    // Camera overlay
    ("Camera Overlay", "攝影機子畫面"),
    ("Rounded", "圓角矩形"),
    ("Circle", "圓形"),
    ("Square", "正方形"),
    ("Pill", "膠囊形"),
    ("Squircle", "圓角方形"),
    ("Rectangle", "矩形"),
    ("Size", "大小"),
    ("Roundness", "圓角"),
    ("Border", "邊框"),
    ("Position", "位置"),
    ("Top left", "左上"),
    ("Top right", "右上"),
    ("Bottom left", "左下"),
    ("Bottom right", "右下"),
    ("custom", "自訂"),
    ("Shadow", "陰影"),
    ("Mirror", "鏡像"),
    ("Drag the camera in the preview to move it; it snaps to corners.", "在預覽中拖曳攝影機畫面可移動位置，靠近角落會自動貼齊。"),
    // Audio and output
    ("Audio", "音訊"),
    ("System audio", "系統聲音"),
    ("Microphone", "麥克風"),
    ("Default microphone", "預設麥克風"),
    (" (not connected)", " (未連接)"),
    ("Output", "輸出"),
    ("Auto", "自動"),
    ("Format", "格式"),
    ("Codec", "編碼"),
    ("Folder", "資料夾"),
    ("Space for", "剩餘空間"),
    ("Disk full", "磁碟已滿"),
    ("{} of recording", "可錄 {}"),
    (
        "At least this long at these settings. A quiet screen takes less room. OpenWhy saves the file and stops before the disk is full.",
        "以目前設定至少可錄這麼久；畫面變化少時更省空間。磁碟快滿時，OpenWhy 會先存檔再停止。",
    ),
    ("{} h", "{} 小時"),
    ("{} h 30 min", "{} 小時 30 分鐘"),
    ("over 100 h", "超過 100 小時"),
    ("Separate files", "分開存檔"),
    ("Record the screen and the camera to two files, in sync, to edit apart", "把螢幕和攝影機錄成兩個同步的檔案，方便分開剪輯"),
    ("Pick a camera scene to record the camera separately.", "選擇含攝影機的場景才能分開錄製。"),
    ("NAME-screen.mov and NAME-camera.mov start and stop together.", "「名稱-screen.mov」和「名稱-camera.mov」會同時開始和結束。"),
    ("Composed video too", "同時存合成影片"),
    // Replay buffer
    ("Replay Buffer", "即時重播"),
    ("Keep recent footage", "保留最近的畫面"),
    ("Length", "長度"),
    ("{} s", "{} 秒"),
    ("Save the buffer to an MP4 without stopping (⇧⌘S)", "不中斷錄影，把重播存成 MP4 (⇧⌘S)"),
    ("Save the buffer to an MP4 without stopping (⇧⌘S unavailable)", "不中斷錄影，把重播存成 MP4 (⇧⌘S 無法使用)"),
    ("Save Replay", "儲存重播"),
    ("{} s · {} in memory", "{} 秒 · 記憶體 {}"),
    // Settings window
    ("OpenWhy Settings", "OpenWhy 設定"),
    ("Settings", "設定"),
    ("Settings are locked while recording.", "錄影時無法變更設定。"),
    ("GENERAL", "一般"),
    ("Language", "語言"),
    ("CAMERA OVERLAY", "攝影機子畫面"),
    ("OUTPUT", "輸出"),
    ("Choose…", "選擇…"),
    ("Files", "檔案"),
    ("One video (the scene)", "一個影片 (合成畫面)"),
    ("Screen and camera, separately", "螢幕和攝影機分開"),
    ("Both: the video and the two files", "兩者都存：合成影片和兩個分開的檔案"),
    ("New file", "自動分段"),
    ("Never (one file)", "不分段 (一個檔案)"),
    ("Every 30 minutes", "每 30 分鐘"),
    ("Every hour", "每 1 小時"),
    ("Every 2 hours", "每 2 小時"),
    ("Every 4 hours", "每 4 小時"),
    ("Separate files need a camera scene.", "分開存檔需要選擇含攝影機的場景。"),
    ("VIDEO", "影片"),
    ("Native", "原始解析度"),
    ("Frame rate", "影格率"),
    ("Auto (H.264 ≤1080p, HEVC above)", "自動 (1080p 以下 H.264，以上 HEVC)"),
    ("Bitrate", "位元率"),
    ("Cursor", "游標"),
    ("Highlight clicks", "標示滑鼠點擊"),
    ("Low power (half resolution, 15 fps)", "省電 (一半解析度、15 fps)"),
    ("AUDIO", "音訊"),
    ("Record", "錄製"),
    ("Tracks", "音軌"),
    ("Mix + separate system & mic", "混音＋系統、麥克風各自分軌"),
    ("Mix only", "只有混音"),
    ("Separate only", "只有分軌"),
    ("Levels", "音量"),
    ("Set with the faders under the preview, also while recording.", "用預覽下方的滑桿調整，錄影中也可以。"),
    ("REPLAY BUFFER", "即時重播"),
    ("Video bitrate", "影片位元率"),
    ("Automatic", "自動"),
    ("Rate control", "位元率控制"),
    ("Constant bitrate (CBR)", "固定位元率 (CBR)"),
    ("Keyframe every", "關鍵影格間隔"),
    (" s", " 秒"),
    ("Audio bitrate", "音訊位元率"),
    (
        "The replay buffer keeps up to {}p at {} Mb/s. The frame keeps its shape and is never larger than the recording.",
        "即時重播最高保留 {}p、{} Mb/s。畫面比例不變，也不會大於錄影尺寸。",
    ),
    ("CAMERA", "攝影機"),
    ("{} (the camera's closest)", "{} (取攝影機最接近的尺寸)"),
    ("Adjust the picture in the main window, under Camera Adjustments.", "畫面調整在主視窗的「攝影機調整」。"),
    ("Restore Defaults", "恢復預設值"),
    // Menus
    ("Start Recording", "開始錄影"),
    ("Stop Recording", "停止錄影"),
    ("Show OpenWhy Window", "顯示 OpenWhy 視窗"),
    ("Reveal Last Recording", "在 Finder 顯示上次錄影"),
    ("Open Recordings Folder", "打開錄影資料夾"),
    ("Global hotkey: ⇧⌘R", "全域快速鍵：⇧⌘R"),
    ("Global hotkey ⇧⌘R unavailable", "全域快速鍵 ⇧⌘R 無法使用"),
    ("Quit OpenWhy", "結束 OpenWhy"),
    ("Hide Others", "隱藏其他"),
    ("About OpenWhy", "關於 OpenWhy"),
    ("Hide OpenWhy", "隱藏 OpenWhy"),
    ("Show All", "顯示全部"),
    ("Minimize", "縮到最小"),
    ("Close", "關閉"),
    // Banners, notices and notifications
    (
        "{}: OpenWhy needs permission for {}. Click Request Permissions, then allow OpenWhy when macOS asks or in System Settings > Privacy & Security.",
        "{}：OpenWhy 需要「{}」權限。請按「要求權限」，然後在 macOS 詢問時允許，或到「系統設定 > 隱私權與安全性」開啟。",
    ),
    (", ", "、"),
    ("Screen & System Audio Recording", "螢幕與系統錄音"),
    ("Preview unavailable", "無法預覽"),
    ("Could not start recording", "無法開始錄影"),
    ("{}: {}", "{}：{}"),
    ("The display you picked isn't connected; using display 1", "你選的螢幕沒有連接，改用螢幕 1"),
    ("another microphone", "另一個麥克風"),
    ("Using {} now", "現在使用 {}"),
    ("Your microphone was disconnected", "麥克風已中斷連接"),
    ("OpenWhy is using {} instead.", "OpenWhy 改用 {}。"),
    ("There is no other one, so the mic is silent until you connect it.", "沒有其他麥克風，重新連接前不會錄到麥克風聲音。"),
    ("{} was disconnected", "{} 已中斷連接"),
    ("The camera picture is frozen until you connect it again.", "重新連接前，攝影機畫面會停在最後一格。"),
    ("{} is back", "{} 已重新連接"),
    ("Your disk is filling up", "磁碟空間快滿了"),
    ("There is room for about {} more of recording.", "大約還能再錄 {}。"),
    ("macOS stopped the screen capture", "macOS 停止了螢幕擷取"),
    (
        "OpenWhy keeps trying to start it again. The recording shows the last picture until then.",
        "OpenWhy 會持續嘗試重新啟動，在那之前錄影會停在最後的畫面。",
    ),
    ("The screen capture is back", "螢幕擷取已恢復"),
    ("The recording carried on.", "錄影沒有中斷。"),
    ("Starting the camera…", "正在啟動攝影機…"),
    ("Could not start the camera: {}", "無法啟動攝影機：{}"),
    ("You're muted", "麥克風已靜音"),
    ("OpenWhy hears you talking, but your mic is muted in the recording.", "偵測到你在說話，但錄影中的麥克風是靜音。"),
    ("Replay: {}", "即時重播：{}"),
    ("Replay saved: {}", "已儲存重播：{}"),
    ("Replay: the writer crashed", "即時重播：寫入程式異常結束"),
    ("Recording failed: {}", "錄影失敗：{}"),
    ("Recording stopped: {}", "錄影已停止：{}"),
    ("The recording stopped", "錄影已停止"),
    ("{}.", "{}。"),
    ("Preview stopped: {}", "預覽已停止：{}"),
    // Errors that say why
    ("the disk is almost full ({} free), so OpenWhy saved the file", "磁碟快滿了 (剩 {})，OpenWhy 已先存檔"),
    ("UPDATES", "更新"),
    ("Automatic updates", "自動更新"),
    ("Install new versions in the background", "在背景安裝新版"),
    ("Version", "版本"),
    ("Update…", "更新…"),
    ("en_US", "zh_TW"),
    ("Update Now", "立即更新"),
    ("Check Now", "立即檢查"),
    ("Move OpenWhy to the Applications folder to get updates.", "請把 OpenWhy 移到「應用程式」資料夾，才能更新。"),
    ("The update installs once the replay buffer is off or OpenWhy quits.", "關閉即時重播或結束 OpenWhy 後就會安裝更新。"),
    ("Installing an update; OpenWhy reopens in a moment.", "正在安裝更新，OpenWhy 稍後會重新打開。"),
    ("Check for Updates…", "檢查更新…"),
    ("Not checked yet", "尚未檢查"),
    ("Last checked: {}", "上次檢查：{}"),
    ("{} is available", "有新版 {}"),
    ("{} is downloaded and installs when the Mac is idle or OpenWhy quits.", "{} 已下載，會在 Mac 閒置或結束 OpenWhy 時安裝。"),
    ("This build can't update itself. Get new versions from GitHub.", "這個版本無法自動更新，請到 GitHub 下載新版。"),
    ("Checked at launch and once a day, only by reading the list of versions on GitHub. Updates never interrupt a recording.",
        "開啟時和每天檢查一次，只會向 GitHub 讀取版本清單。更新不會中斷錄影。"),
    ("OpenWhy {} is available", "OpenWhy {} 可以更新了"),
    ("Click to see what's new and update.", "按一下查看更新內容並安裝。"),
    ("OpenWhy was updated to {}", "OpenWhy 已更新到 {}"),
    ("Your settings are as they were.", "你的設定都保留著。"),
    ("OpenWhy will update later", "OpenWhy 稍後更新"),
    ("The update installs once the recording is saved.", "錄影存檔後就會安裝更新。"),
    ("the recorded window was closed", "錄製中的視窗已關閉"),
    ("the display is not connected or not awake", "螢幕沒有連接或已進入睡眠"),
    ("screen sharing was stopped from the menu bar", "已從選單列停止螢幕分享"),
    ("no camera found (see `openwhy devices`)", "找不到攝影機"),
    ("no screen frames were captured, nothing written", "沒有擷取到螢幕畫面，因此沒有存檔"),
    ("not enough disk space: {} free leaves less than a minute of recording at these settings", "磁碟空間不足：剩下 {}，以目前設定錄不到一分鐘"),
    ("the replay buffer is off", "即時重播沒有開啟"),
    ("the replay buffer is still empty", "還沒有可儲存的畫面"),
    ("writer failed: {}", "寫入檔案失敗：{}"),
    ("camera {}: {}", "攝影機 {}：{}"),
    ("cannot use camera {}", "無法使用攝影機 {}"),
    ("cannot add camera output", "無法取得攝影機畫面"),
    ("camera {} failed to start", "攝影機 {} 無法啟動"),
    ("microphone not found", "找不到麥克風"),
    ("microphone: {}", "麥克風：{}"),
    ("cannot use microphone", "無法使用麥克風"),
    ("cannot add microphone output", "無法取得麥克風聲音"),
    ("could not set {}: IOKit error {}", "無法設定{}：IOKit 錯誤 {}"),
    ("could not reset {}: IOKit error {}", "無法重設{}：IOKit 錯誤 {}"),
    ("zoom", "變焦"),
    ("roll", "旋轉"),
    ("autofocus", "自動對焦"),
    ("focus", "對焦"),
    ("the camera was not found on USB", "在 USB 上找不到攝影機"),
    ("could not open the USB device", "無法開啟 USB 裝置"),
    ("could not open the USB device (IOKit error {})", "無法開啟 USB 裝置 (IOKit 錯誤 {})"),
    ("could not read the USB device (IOKit error {})", "無法讀取 USB 裝置 (IOKit 錯誤 {})"),
    // The questions that only the person can answer.
    ("Six questions only you can answer", "只有你知道的 6 題"),
    ("What you fill in here goes to Claude when you practice and in the interview.", "填了的內容，面試和練習時會送給 Claude。"),
    ("Question {} of {}", "第 {} 題，共 {} 題"),
    ("Not from what you gave: a direction only", "不是從你的資料來的，只是方向"),
    ("Add a sentence about your own situation.", "請補一句你自己的情況。"),
    ("Only you know this one. Things to think about:", "這題只有你知道，可以想想："),
    ("Write It Myself", "自己寫"),
    ("This Is True, Save It", "這是真的，存起來"),
    ("Please read what is around it, and make sure that you did this yourself.", "請看前後文，確認是你自己做過的事"),
    ("Write only what you really did.", "只寫你真的做過的事"),
    ("This sentence isn't in what you gave any more. Change it into your own words to save it.", "這句已不在你的資料裡，改成你自己的話才能存。"),
    ("More lines above: {}", "前面還有 {} 行"),
    ("It is in your texts {} times", "資料裡出現 {} 次"),
    ("See the Whole Text", "看完整原文"),
    ("Close the Whole Text", "收起完整原文"),
    ("Place {} of {}", "第 {} 處，共 {} 處"),
    ("Previous Place", "上一處"),
    ("Next Place", "下一處"),
    ("Saved as an experience card", "已存成經歷卡"),
    ("Skip", "跳過"),
    ("Previous", "上一題"),
    ("Delete This Answer", "刪除這題的回答"),
    ("Really Delete It?", "確定刪除？"),
    ("Make Choices", "產生選項"),
    ("Make New Choices", "重新產生選項"),
    ("The text you looked over and sent goes to Claude once more. It costs at most US${}.", "你看過並送出的那份內容會再送給 Claude 一次，最多花費 US${}。"),
    // Before anything goes to the cloud: see `notice`.
    ("Nothing was sent. First read the privacy notice and the terms in the Interview window, and agree to them.", "沒有送出任何資料。請先在面試視窗閱讀並同意隱私權告知與服務條款。"),
    ("Nothing was sent. This version's privacy notice and terms aren't finished, so it can't use the cloud.", "沒有送出任何資料。這個版本的隱私權告知與服務條款還沒完成，不能使用雲端功能。"),
    ("Nothing was sent. After this interview, read the privacy notice and the terms in this window, and agree to them.", "沒有送出任何資料。這場面試結束後，請在這個視窗閱讀並同意隱私權告知與服務條款。"),
    ("What you agreed to can't be updated on this Mac, so you aren't signed in. Check that the disk isn't full, and try again.", "無法更新這台 Mac 上的同意紀錄，所以沒有登入。請確認磁碟還有空間，再試一次。"),
    ("This version of the App is too old: the privacy notice and the terms have changed. Update the App and try again.", "這個版本的 App 太舊，隱私權告知與服務條款已經更新。請更新 App 再試。"),
    ("What you agreed to is still on this Mac and can't be updated, so whoever signs in next may not be asked. Check that the disk isn't full.", "你的同意紀錄還留在這台 Mac 上，無法更新，下一位登入的人可能不會被詢問。請確認磁碟還有空間。"),
    ("Before Anything Goes to the Cloud", "使用雲端功能之前"),
    ("Nothing leaves this Mac until you agree. Recording, your cards and saved interviews work without it.", "在你同意之前，任何資料都不會離開這台 Mac。不同意也能錄影、使用經歷卡和查看面試紀錄。"),
    ("These texts have changed since you last agreed. Please read them again.", "內容在你上次同意之後有更新，請重新閱讀。"),
    ("Privacy Notice", "隱私權告知"),
    ("Terms of Service", "服務條款"),
    ("I have read the privacy notice and agree to it", "我已閱讀並同意隱私權告知"),
    ("I have read the terms of service and agree to them", "我已閱讀並同意服務條款"),
    ("Agree", "同意"),
    ("Not Now", "先不要"),
    ("Your agreement can't be saved on this Mac, so nothing is sent. Try again.", "你的同意無法存在這台 Mac 上，所以不會送出任何資料。請再試一次。"),
    ("This version can't use the cloud: its privacy notice and terms aren't finished. Nothing is sent.", "這個版本不能使用雲端功能：隱私權告知與服務條款還沒完成。不會送出任何資料。"),
    ("Go On Without the Cloud", "不用雲端，繼續"),
    ("Nothing goes to the cloud: you haven't agreed yet.", "還沒同意，不會送出任何資料到雲端。"),
    ("Read and Agree…", "閱讀並同意…"),
    // A build for the service: see `interview::service`.
    ("You are signed out, so there are no suggestions. Text and cards go on. Sign in again before the next interview.", "你已登出，這場不會有 AI 建議；逐字稿和經歷卡照常。下次面試前請重新登入。"),
    ("There are no interviews left, so there are no suggestions. Text and cards go on.", "沒有剩餘場次，這場不會有 AI 建議；逐字稿和經歷卡照常。"),
    ("Today's uses are used up. There are more tomorrow. Text and cards go on.", "今天的使用次數已用完，明天可以再用；逐字稿和經歷卡照常。"),
    ("Today's limit for the AI is reached. It works again tomorrow. Text and cards go on.", "今天的 AI 用量已達上限，明天恢復；逐字稿和經歷卡照常。"),
    ("Too many questions in a short time. It goes on in a moment.", "短時間內問了太多題，稍後會自動繼續。"),
    ("This connection to the AI is over, or too many are open at once. Text and cards go on.", "和 AI 的這次連線已經結束，或同時開了太多個；逐字稿和經歷卡照常。"),
    ("That was too much to send at once. Send less and try again.", "一次送出的內容太多，請減少後再試。"),
    ("The AI didn't answer. Try again in a moment.", "AI 沒有回應，請稍後再試。"),
    ("The service isn't available right now. Try again in a moment.", "服務暫時無法使用，請稍後再試。"),
    ("The service can't be reached. Check the network and try again.", "連不上服務，請檢查網路後再試。"),
    ("The service couldn't do this. Try again later.", "服務沒辦法處理這一次，請稍後再試。"),
    ("The browser didn't come back in time. Sign in again.", "等不到瀏覽器完成登入，請再登入一次。"),
    ("Signing in was cancelled.", "已取消登入。"),
    ("Signing in didn't work. Sign in again.", "登入沒有成功，請再登入一次。"),
    ("The sign-in can't be kept in this Mac's keychain, so you aren't signed in.", "登入資料存不進這台 Mac 的鑰匙圈，所以沒有登入。"),
    ("An interview is running. End it before you delete the account.", "面試還在進行中，請先結束再刪除帳號。"),
    ("That isn't the account's email address.", "輸入的 Email 和帳號不同。"),
    ("Sign In", "登入"),
    ("Sign in with Google in your browser. Without it, the text and your cards still work.", "用瀏覽器以 Google 帳號登入。沒登入時，逐字稿和經歷卡照常可用。"),
    ("Waiting for the browser…", "等待瀏覽器完成登入…"),
    ("{} interviews left", "還有 {} 場"),
    ("An interview counts once its first suggestion appears. Practice and preparation don't count.", "第一個 AI 建議出現時才扣一場；練習和事前準備不扣場。"),
    ("No interviews left", "沒有剩餘場次"),
    ("Practice and preparation still work.", "練習和事前準備仍然可以使用。"),
    ("Sign Out", "登出"),
    ("Delete Account", "刪除帳號"),
    ("This deletes the account and its data, and can't be undone. Records of payments and invoices are kept as the law requires.", "帳號和資料會刪除，無法復原；付款與發票紀錄依法保留。"),
    ("The {} interviews you have left are lost, including those you paid for.", "剩下的 {} 場會一併作廢，包含已付款的場次。"),
    ("Your cards and saved interviews stay on this Mac. Delete them here yourself if you don't need them.", "這台 Mac 上的經歷卡和面試紀錄不會刪除；不需要時請自己刪。"),
    ("To confirm, type {}", "請輸入 {} 確認"),
    ("Delete for Good", "永久刪除"),
    ("To start, sign in above.", "請先在上方登入，才能開始。"),
    ("Sign in first, or add the cards by hand.", "請先登入，或手動新增經歷卡。"),
    ("Sign in for the full check. What is below was found on this Mac.", "登入後才能完整審查。下面是在這台 Mac 上先檢查到的。"),
    ("You are signed out on this Mac, and nothing of it is kept here. The service couldn't be told.", "這台 Mac 已登出，登入資料也已清除；但沒能通知服務。"),
    ("The account is deleted.", "帳號已刪除。"),
    ("You are signed out. Sign in to go on.", "你已登出，請登入後再繼續。"),
    ("There are no interviews left. Practice and preparation still work.", "沒有剩餘場次；練習和事前準備仍然可以使用。"),
    ("Too many questions in a short time. Try again in a moment.", "短時間內問了太多題，請稍後再試。"),
    ("The sign-in can't be read from this Mac's keychain. Allow OpenWhy to use it, then try again.", "讀不到這台 Mac 鑰匙圈裡的登入資料，請允許 OpenWhy 使用後再試。"),
    ("The account may already be deleted. Try again in a moment, or sign in again to see.", "帳號可能已經刪除，目前還無法確認。請稍後再試，或重新登入查看。"),
    ("Keep Going (Uses 1 More Interview)", "繼續建議（會再用 1 場）"),
    ("Opening another one…", "正在重新連線…"),
    ("It goes to OpenWhy's service first, then to Claude. The service doesn't keep your questions, answers or resume.", "內容會先經過 OpenWhy 的服務再送給 Claude；服務不保存題目、回答與履歷。"),
    ("Faster, understands less", "速度較快，理解力較低"),
    ("Sends your cards and this interview's job to Claude.", "會把經歷卡和這次的職缺送給 Claude。"),
    ("Sends your cards, the resume you just read and this interview's job to Claude.", "會把經歷卡、剛讀取的履歷和這次的職缺送給 Claude。"),
    ("This is the end of the text.", "全文到這裡結束。"),
    ("Look it over first: the text above goes to Claude, which makes drafts of cards from it.", "請先檢查：上面的文字會送到 Claude 整理成經歷卡草稿。"),
    ("Claude thinks of {} questions, this Mac says them aloud, and you answer.", "Claude 出 {} 題，由這台 Mac 唸出來，你用說的回答。"),
    ("Sends the whole text and your cards to Claude.", "把整場文字和你的經歷卡送到 Claude。"),
    ("It is only scored if you allow the microphone: the questions, your answers and the job go to Claude.", "允許麥克風後才會評分：題目、你的回答和職缺會送給 Claude。"),
    ("When it ends it is scored by itself: the questions, your answers and the job go to Claude.", "結束後會自動評分：題目、你的回答和職缺會送給 Claude。"),
    ("Only what you said goes to Claude, not what they said or asked. Nothing is remembered until you confirm it.", "只把你說的話送給 Claude，不送對方說的話和題目。你確認之前，什麼都不會記住。"),
    ("The text you looked over and sent goes to Claude once more.", "你看過並送出的那份內容會再送給 Claude 一次。"),
    ("If you leave now you won't see the score.", "離開就看不到分數。"),
    ("If you leave now it stops, and nothing it found is kept.", "現在離開就會停止，找到的不會保留。"),
    ("Claude is making choices…", "Claude 正在整理選項…"),
    ("Next", "下一題"),
    ("There are no new choices: {}", "沒有新的選項：{}"),
    ("It found nothing in your text that answers these questions. You can put it into a list, one thing to a line, and paste it again, or write the answers yourself.", "在你的資料裡找不到能回答這些題目的句子。可以把內容整理成條列，一行一件事，再貼一次；也可以自己寫。"),
    ("To pick from sentences of your own, use “From an AI's Memory…” below first. OpenWhy forgets what you sent when it quits: after that, import it again.", "想從自己說過的話裡挑選，請先用下方的「導入 AI 記憶…」。你送出的內容不會存檔，重開 OpenWhy 後要重新導入。"),
    ("All six are filled in", "6 題都填好了"),
    ("Open to Change", "展開修改"),
    ("There is another card with this title. What shows here is the first one under “My experience cards”.", "還有一張同標題的卡片。這裡顯示的是「我的經歷卡」裡的第一張。"),
    ("Why do you want to change jobs, or why did you leave the last one?", "你為什麼想換工作，或離開上一份工作？"),
    ("What is a real weakness of yours, and what do you do about it now?", "你真正的缺點是什麼？現在怎麼改？"),
    ("When did something fail or a decision turn out wrong, and what did you change afterwards?", "說一次失敗或做錯決定的經過。之後你改了什麼？"),
    ("When did you disagree with a colleague or your manager, and how was it decided?", "說一次你和同事或主管意見不同的經過。最後怎麼決定？"),
    ("What do you want to have reached in three to five years?", "三到五年後，你想做到什麼？"),
    ("Why you, and not someone with more experience?", "跟更有經驗的人比，為什麼是你？"),
    ("I want to take on more responsibility.", "我想承擔更大的職責。"),
    ("I want to move to another industry.", "我想換到別的產業。"),
    ("I want to learn something new.", "我想學新的東西。"),
    ("I want a way of working that suits me better.", "我想要更適合自己的工作方式。"),
    ("I want to go deeper into my field.", "我想在自己的專業上做得更深。"),
    ("I want to lead people, or more of them.", "我想帶人，或帶更多人。"),
    ("I want to be in charge of something larger.", "我想負責更大的範圍。"),
    ("I want to move into another field.", "我想轉到別的領域。"),
    ("What I know best is what this job needs.", "我最熟悉的事，正是這份工作需要的。"),
    ("What I don't know yet I am willing to learn from the start.", "還不會的部分，我願意從頭學。"),
    ("I look at the work from another side.", "我看事情的角度不一樣。"),
    ("This job is what I really want to do.", "這份工作是我真的想做的事。"),
    ("What do others often remind you of?", "別人常常提醒你什麼？"),
    ("Which kind of work takes you longer than others?", "哪一類工作，你花的時間比別人多？"),
    ("What do you do about it now?", "你現在怎麼改？"),
    ("Which decision would you make differently today?", "哪個決定，今天的你會換個做法？"),
    ("What came of it, and whom did it affect?", "後來怎麼樣，影響到誰？"),
    ("What have you done differently since?", "之後你的做法有什麼不同？"),
    ("Who saw it differently, and what was it about?", "誰的看法不同，是為了什麼事？"),
    ("What did each of you want to do?", "你們各自想怎麼做？"),
    ("How was it decided in the end, and what came of it?", "最後怎麼決定，結果怎麼樣？"),
    ("{} of the six questions only you can answer are still open. You can start anyway.", "只有你知道的 6 題，還有 {} 題沒填。不填也可以開始。"),
    ("The opening sentence isn't shown. Answer in your own words first, then go on with this.", "開頭那句沒有顯示，請先用自己的話回答，再接下面。"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_filled_in_and_unknown_ones_kept() {
        assert_eq!(fill(translate(true, "{} s · {} in memory"), &[&12, &"30 MB"]), "12 秒 · 記憶體 30 MB");
        assert_eq!(fill(translate(false, "{} s · {} in memory"), &[&12, &"30 MB"]), "12 s · 30 MB in memory");
        assert_eq!(fill("{}", &[&"a {} b"]), "a {} b", "a name with braces stays whole");
        assert_eq!(translate(true, "Logitech Webcam C925e"), "Logitech Webcam C925e");
        assert!(Language::Chinese.is_chinese() && !Language::English.is_chinese());
    }

    #[test]
    fn translations_keep_their_blanks() {
        let mut seen = std::collections::HashSet::new();
        for (en, zh) in ZH {
            assert_eq!(en.matches("{}").count(), zh.matches("{}").count(), "{en}");
            assert!(seen.insert(en), "listed twice: {en}");
        }
    }

    /// `src` without what is only there in tests, wherever that is: each
    /// item ends with its closing brace, or on its first line.
    fn code(src: &str) -> String {
        let (mut out, mut lines) = (String::new(), src.lines());
        while let Some(l) = lines.next() {
            let Some(depth) = l.find("#[cfg(test)]").filter(|n| l[..*n].trim().is_empty()) else {
                out += l;
                out.push('\n');
                continue;
            };
            let end = format!("{}}}", &l[..depth]);
            let mut item = lines.by_ref().skip_while(|l| l.trim_start().starts_with("#["));
            if item.next().is_some_and(|l| !l.ends_with([';', '}', ','])) {
                item.find(|l| l.trim_end() == end);
            }
        }
        out
    }

    /// The string literals of `src`, without comments and its tests.
    fn literals(src: &str) -> Vec<String> {
        let code = code(src);
        let mut out = vec![];
        for line in code.lines() {
            let (mut cur, mut inside, mut prev) = (String::new(), false, ' ');
            let mut chars = line.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '/' if !inside && chars.peek() == Some(&'/') => break,
                    '\\' if inside => cur.extend(chars.next()),
                    '"' if inside => {
                        out.push(std::mem::take(&mut cur));
                        inside = false;
                    }
                    '"' if prev != '\'' => inside = true,
                    c if inside => cur.push(c),
                    _ => {}
                }
                prev = c;
            }
        }
        out
    }

    /// Text added to the windows or menus must get a translation too.
    #[test]
    fn everything_in_the_windows_and_menus_is_translated() {
        // Names, units and what isn't shown.
        let same = [
            "OpenWhy", "HEVC", "H264", "Hevc", "Prores", "H.264", "ProRes 422", "ProRes 422 (.mov)", "HEVC (H.265)", "QuickTime (.mov)",
            "MPEG-4 (.mp4)", "HOME", "REC_DEBUG_PREVIEW", "RecMenuTarget", "4K", "Sonnet 5.6", "Haiku 5.5", "US$", "US${:.2}",
        ];
        let known: std::collections::HashSet<&str> = ZH.iter().map(|(en, _)| *en).collect();
        let missing: Vec<String> = [include_str!("app/ui.rs"), include_str!("app/menubar.rs"), include_str!("app/interview.rs"), include_str!("app/interview/score_view.rs"), include_str!("app/interview/facts_view.rs"), include_str!("app/interview/account_view.rs"), include_str!("app/interview/notice_view.rs")]
            .iter()
            .flat_map(|src| literals(src))
            .filter(|l| l.chars().next().is_some_and(|c| c.is_uppercase()) || l.contains(' '))
            .filter(|l| l.chars().filter(|c| c.is_alphabetic()).count() > 1)
            .filter(|l| !known.contains(l.as_str()) && !same.contains(&l.as_str()) && !l.starts_with("rec: "))
            .filter(|l| ![" Mb/s", " kb/s", " EV", "{} fps", "{k} kb/s", "{f} fps", "{} · {} fps", "{codec} · .{}", "{:.1} GB", "{:.0} MB", "{v:.0} px", "{t:.0} K", "{d:+.1} dB", "0.0 dB", "-∞ dB"].contains(&l.as_str()))
            .collect();
        assert!(missing.is_empty(), "no Chinese for {missing:#?}");
        // Keys given to t and tf elsewhere, also on the line after.
        let mut found = 0;
        for src in [
            include_str!("app/mod.rs"), include_str!("app/ui.rs"), include_str!("app/interview.rs"), include_str!("app/updater.rs"), include_str!("disk.rs"), include_str!("record.rs"),
            include_str!("capture.rs"), include_str!("screen.rs"), include_str!("card.rs"), include_str!("camera.rs"),
            include_str!("writer.rs"), include_str!("uvc.rs"), include_str!("live/mod.rs"),
        ] {
            let src = code(src);
            for call in ["t(", "tf(", "set_error("] {
                for (i, _) in src.match_indices(call) {
                    let own_name = !src[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_');
                    let Some(rest) = src[i + call.len()..].trim_start().strip_prefix('"') else { continue };
                    if own_name {
                        let key = rest.split('"').next().unwrap();
                        assert!(known.contains(key) || key == "OpenWhy", "no Chinese for {key:?}");
                        found += 1;
                    }
                }
            }
        }
        assert!(found > 100, "the scan finds the calls: {found}");
        // Keys that reach t in a variable.
        let mut keys = vec!["Screen & System Audio Recording", "Microphone", "Camera", "Native", "Preview unavailable", "Could not start recording"];
        keys.extend({
            use crate::compose::Shape::*;
            [Rounded, Circle, Square, Pill, Squircle, Rect].map(|s| s.label())
        });
        keys.extend(crate::uvc::Control::ALL.iter().map(|c| c.name()));
        // What the import says went wrong: whole sentences in quotes.
        let says: Vec<String> = literals(include_str!("interview/import.rs")).into_iter().filter(|l| l.ends_with('.') && l.contains(' ') && l.starts_with(char::is_uppercase)).collect();
        assert!(says.len() > 8, "{says:?}");
        keys.extend(crate::interview::yours::Ask::ALL.iter().map(|a| a.question()));
        keys.extend(says.iter().map(String::as_str));
        for key in keys {
            assert!(known.contains(key), "no Chinese for {key:?}");
        }
    }

    /// egui's own widgets don't translate: their text must come through t.
    #[test]
    fn no_text_goes_to_egui_untranslated() {
        let ui = [include_str!("app/mod.rs"), include_str!("app/ui.rs"), include_str!("app/widgets.rs"), include_str!("app/preview.rs"), include_str!("app/interview.rs"), include_str!("app/interview/score_view.rs"), include_str!("app/interview/facts_view.rs"), include_str!("app/interview/account_view.rs"), include_str!("app/interview/notice_view.rs")].map(code).concat();
        for call in ["ui.label(\"", ".button(\"", "Button::new(\"", "RichText::new(\"", "on_hover_text(\"", "hint_text(\""] {
            for (i, _) in ui.match_indices(call) {
                let text = ui[i + call.len()..].split('"').next().unwrap();
                let words = text.chars().filter(|c| c.is_alphabetic()).count() > 1;
                assert!(!words || ["OpenWhy", "5000K"].contains(&text), "{call}{text}: not through t");
            }
        }
    }
}
