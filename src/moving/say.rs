//! What it says, and how it looks. The words are here and not in `i18n.rs`: they
//! are whole texts that no other window uses.

use egui::{Align, Button, FontFamily, FontId, Frame, Label, Layout, Margin, RichText, ScrollArea, Ui, vec2};

use super::{Answer, Brought, Doing, Note, Places, Start, Trouble, is_aside, label};

/// What files are to the person, each once, in this order. Never a name of a file.
fn kinds(files: &[String], zh: bool) -> String {
    const ALL: [(&str, &str); 8] = [
        ("設定", "settings"),
        ("經歷卡", "experience cards"),
        ("職缺說明", "the job description"),
        ("資料檢查的結果", "the check of your material"),
        ("面試紀錄", "interview records"),
        ("你確認過的事", "facts you confirmed"),
        ("你同意過的條款", "what you agreed to"),
        ("其他檔案", "other files"),
    ];
    let kind = |f: &String| match f.as_str() {
        "settings.json" | "interview.json" | "claude.json" => 0,
        "cards.json" => 1,
        "job.json" => 2,
        "material.json" => 3,
        f if f.starts_with("interviews/") => 4,
        f if f.starts_with("facts/") => 5,
        "agreement.json" => 6,
        _ => 7,
    };
    let mut n = [0; ALL.len()];
    files.iter().for_each(|f| n[kind(f)] += 1);
    let one = |(i, (z, e)): (usize, &(&str, &str))| match (n[i], zh) {
        (0, _) => None,
        (n, true) if i == 4 || i == 7 => Some(format!("{z} {n} 個")),
        (n, false) if i == 4 || i == 7 => Some(format!("{e} ({n})")),
        (_, true) => Some(z.to_string()),
        (_, false) => Some(e.to_string()),
    };
    ALL.iter().enumerate().filter_map(one).collect::<Vec<_>>().join(if zh { "、" } else { ", " })
}

/// What came along, where the old data are, and that they are the person's to
/// delete. The first line is the title. `zh`: in Chinese, else in English.
pub fn words(b: &Brought, zh: bool) -> String {
    let mut all = vec![];
    let mut say = |if_any: bool, z: String, e: String| {
        if if_any {
            all.push(if zh { z } else { e });
        }
    };
    let k = |files: &[String]| kinds(files, zh);
    let (aside, kept): (Vec<String>, Vec<String>) = b.kept.iter().cloned().partition(|f| is_aside(f));
    let own = (
        format!("上次中斷時你剛寫的內容找回來了。因為原本的檔案後來又改過，所以另外存在 OpenWhy 的資料夾，沒有蓋掉任何東西：{} 個檔案，名稱裡有「own」。位置是 ~/Library/Application Support/OpenWhy。", aside.len()),
        format!("What you had just written when it was interrupted was found again. Its file has changed since, so it was saved as a separate file and nothing was replaced: {} in the OpenWhy folder, with \"own\" in the name: ~/Library/Application Support/OpenWhy.", aside.len()),
    );
    if b.files.is_empty() && kept.is_empty() && !aside.is_empty() {
        say(true, "找回了你寫的內容".into(), "What You Wrote Was Found Again".into());
        say(true, own.0, own.1);
        return all.join("\n");
    }
    let came = !b.files.is_empty();
    say(came,"已經把 OpenIV 的資料帶過來了".into(), "Your OpenIV Data Are Here".into());
    say(!came, "OpenIV 的資料不需要帶過來".into(), "Nothing Had to Come from OpenIV".into());
    say(came, format!("帶過來的：{}。", k(&b.files)), format!("What came along: {}.", k(&b.files)));
    say(!kept.is_empty(), format!("OpenWhy 已經有自己的，所以沒有覆蓋：{}。", k(&kept)), format!("OpenWhy already has its own, so these were not replaced: {}.", k(&kept)));
    say(!aside.is_empty(), own.0, own.1);
    say(!b.damaged.is_empty(), format!("原本就損壞、讀不出來，照原樣帶過來的：{}。", k(&b.damaged)), format!("Damaged before, so they can't be read; they came along as they are: {}.", k(&b.damaged)));
    say(!b.left.is_empty(), format!("沒有帶過來的連結或特殊檔案：{} 個。", b.left.len()), format!("Links or special files that did not come along: {}.", b.left.len()));
    // Then it may have come from there.
    let oldest = b.files == ["settings.json"];
    let (z, e) = if oldest { ("（更早的版本在旁邊的 OpenREC）", " (or in OpenREC next to it, from an even older version)") } else { ("", "") };
    say(true, format!("舊的資料還在原處，沒有刪也沒有改。位置是 ~/Library/Application Support/OpenIV{z}。"), format!("The old data are still there, untouched: ~/Library/Application Support/OpenIV{e}."));
    say(true, "從現在起兩邊各自獨立，不會同步。舊的要不要刪掉，由你決定。".into(), "From now on the two are separate and don't sync. Whether to delete the old data is up to you.".into());
    say(true, "macOS 會重新詢問螢幕、麥克風、攝影機和通知的權限，請按「允許」。".into(), "macOS will ask again for permission to use the screen, microphone, camera and notifications. Please allow it.".into());
    all.join("\n")
}

/// What went wrong at the start of the app, that nothing is lost, and what they can
/// do. The first line is the title.
pub fn trouble_words(trouble: Trouble, zh: bool) -> String {
    // Only where it is possible.
    let empty = match (trouble, zh) {
        (Trouble::Another, _) => "",
        (Trouble::Link, true) => "\n如果連結是 OpenIV 那個，也可以先用空的開始，之後再到設定裡把資料帶過來。如果是 OpenWhy，就要先換回真的資料夾。",
        (Trouble::Link, false) => "\nIf OpenIV is the link, you can also start empty and bring the data over later, in Settings. If it is OpenWhy, the real folder has to be there first.",
        (Trouble::Denied, true) => "\n如果只是讀不到 OpenIV 的資料，可以先用空的開始，之後再到設定裡帶過來。",
        (Trouble::Denied, false) => "\nIf it is only OpenIV's data that can't be read, you can also start empty and bring them over later, in Settings.",
        (Trouble::Full, true) => "\n只要還有一點空間，也可以先用空的開始，之後再到設定裡把資料帶過來。",
        (Trouble::Full, false) => "\nIf there is a little space left, you can also start empty and bring the data over later, in Settings.",
        (Trouble::Disk(_), true) => "\n只要磁碟還能寫入，也可以先用空的開始，之後再到設定裡把資料帶過來。",
        (Trouble::Disk(_), false) => "\nIf the disk can still be written to, you can also start empty and bring the data over later, in Settings.",
        (_, true) => "\n你也可以先用空的開始，之後再到設定裡把資料帶過來。",
        (_, false) => "\nYou can also start empty and bring the data over later, in Settings.",
    };
    let cause = cause(trouble, zh);
    if zh {
        format!("{cause}\nOpenIV 的資料都還在原處，沒有遺失，也沒有改動。{empty}")
    } else {
        format!("{cause}\nOpenIV's data are still there: nothing is lost or changed.{empty}")
    }
}

/// The same for data that were to come later, from the settings window. `quit`:
/// [`super::must_quit`]; else nothing was changed.
pub fn later_words(trouble: Trouble, quit: bool, zh: bool) -> String {
    let cause = cause(trouble, zh);
    match (quit, zh) {
        (true, true) => format!("{cause}\n可能已經補了一部分。再試一次會接著補完，不會蓋掉你在 OpenWhy 寫的內容。OpenIV 的資料沒有改動。\n在重新打開之前，OpenWhy 不會再存任何東西，以免蓋掉剛帶過來的。你也可以現在結束，重新打開後再到設定裡接著補。"),
        (true, false) => format!("{cause}\nSome of it may have come already. Trying again adds the rest and replaces nothing you wrote in OpenWhy. OpenIV's data are unchanged.\nUntil it is opened again, OpenWhy no longer saves anything, so that nothing that came is overwritten. You can also quit now, open it again and go on in Settings."),
        (false, true) => format!("{cause}\n這次還沒有帶任何東西過來。OpenIV 和 OpenWhy 的資料都沒有改動。"),
        (false, false) => format!("{cause}\nNothing was brought over this time. The data of OpenIV and OpenWhy are unchanged."),
    }
}

fn cause(trouble: Trouble, zh: bool) -> String {
    let (z, e) = match trouble {
        Trouble::Another => (
            "另一個 OpenWhy 也開著\n它可能正在帶資料過來，或正在存檔。請等它做完並結束它，只留下這一個，再試一次。",
            "Another OpenWhy Is Open\nIt may be bringing the data over just now, or saving something. Let it finish and quit it, so that only this one is open, then try again.",
        ),
        Trouble::Running => (
            "OpenIV 還開著\n請先結束 OpenIV，再按「再試一次」。這樣才不會漏掉它還沒存好的資料。",
            "OpenIV Is Still Open\nQuit OpenIV, then click Try Again, so that nothing it hasn't saved yet is missed.",
        ),
        Trouble::Changing => (
            "OpenIV 的資料一直在變動\n複製到一半時檔案又變了，所以沒有採用。請等一下再試一次。",
            "OpenIV's Data Keep Changing\nThe files changed while they were being copied, so the copy was not used. Wait a moment, then try again.",
        ),
        Trouble::Full => (
            "磁碟空間不夠\n放不下 OpenIV 資料的複本。請清出一些空間，再試一次。",
            "Not Enough Disk Space\nThere is no room for a copy of OpenIV's data. Free up some space, then try again.",
        ),
        Trouble::Denied => (
            "沒有權限讀取或寫入\nmacOS 不讓 OpenWhy 讀取 OpenIV 的資料，或不讓它寫入自己的資料夾。請用 Finder 到 ~/Library/Application Support/ 檢查這兩個資料夾的權限，然後再試一次。",
            "Not Allowed to Read or Write\nmacOS doesn't let OpenWhy read OpenIV's data or write to its own folder. In Finder, check the permissions of the two folders in ~/Library/Application Support, then try again.",
        ),
        Trouble::Link => (
            "資料夾是一個連結\n~/Library/Application Support/ 裡的 OpenIV 或 OpenWhy 不是真的資料夾，而是連到別處。OpenWhy 不會跟著連結走。請換回真的資料夾，再試一次。",
            "The Folder Is a Link\nOpenIV or OpenWhy in ~/Library/Application Support is not a real folder but leads somewhere else. To be safe, links are not followed. Put the real folder there, then try again.",
        ),
        Trouble::Differs => (
            "複本和原本的不一樣\n核對時發現複本和 OpenIV 的資料不同，所以沒有採用。磁碟可能有問題，請再試一次。",
            "The Copy Isn't the Same\nThe copy differed from OpenIV's data, so it was not used. The disk may have a problem. Try again.",
        ),
        Trouble::Stopped => (
            "帶資料時中途停住了\nOpenWhy 發生錯誤，這次沒有做完。請再試一次。",
            "It Stopped in the Middle\nSomething went wrong in OpenWhy, and it didn't finish. Try again.",
        ),
        Trouble::Unsaved => (
            "經歷卡或職缺說明還沒存好\n你在 OpenWhy 寫的經歷卡或職缺說明存不進去。為了不弄丟這些內容，還沒有開始帶資料。請確認磁碟還有空間、OpenWhy 的資料夾可以寫入，再試一次。",
            "Your Cards or the Job Aren't Saved\nThe experience cards or the job description you wrote in OpenWhy can't be saved. So that they aren't lost, nothing was begun. Make sure that there is space left and that OpenWhy's folder can be written to, then try again.",
        ),
        Trouble::Disk(_) | Trouble::NotYet => (
            "讀寫磁碟時出錯\nOpenIV 的資料這次帶不過來。請再試一次。",
            "The Disk Reported an Error\nOpenIV's data could not come along this time. Try again.",
        ),
    };
    let number = match (trouble, zh) {
        (Trouble::Disk(n), true) => format!("（錯誤代碼 {n}）"),
        (Trouble::Disk(n), false) => format!(" (Error {n})"),
        _ => String::new(),
    };
    format!("{}{number}", if zh { z } else { e })
}

/// Where a key of one's own is needed: that it has to be saved once more. None if
/// there is one (`saved`), or if nothing came from the old version.
pub fn key_words(at: &Places, saved: bool, zh: bool) -> Option<String> {
    if saved || !Note::read(at).is_some_and(|n| n.done) {
        return None;
    }
    Some(if zh { "存在 OpenIV 的金鑰不會帶過來，請在這裡再存一次。" } else { "The key saved in OpenIV doesn't come along. Please save it here again." }.into())
}

/// The message with its buttons, in the main window. Only shows and asks: what
/// follows from the answer is up to who calls it. It fills the window; the
/// buttons stay in sight, and the text above them scrolls.
pub fn show(ui: &mut Ui, start: &Start, zh: bool) -> Option<Answer> {
    match start {
        Start::Go => None,
        Start::Say(b) => page(ui, &words(b, zh), &[Answer::Seen], zh),
        Start::Stuck(Trouble::Another) => page(ui, &trouble_words(Trouble::Another, zh), &[Answer::Again], zh),
        Start::Stuck(t) => page(ui, &trouble_words(*t, zh), &[Answer::Again, Answer::Empty], zh),
    }
}

/// The same when old data were to come later and didn't: [`later_words`].
pub fn show_later(ui: &mut Ui, trouble: Trouble, quit: bool, zh: bool) -> Option<Answer> {
    page(ui, &later_words(trouble, quit, zh), &[Answer::Again, if quit { Answer::Quit } else { Answer::Seen }], zh)
}

/// What is going on, if it takes long. `quit`: the app quits when it is through.
pub fn doing_words(what: Doing, quit: bool, zh: bool) -> String {
    let (title, then) = match (what, zh) {
        (Doing::Empty, true) => ("正在準備 OpenWhy 的資料夾", "做完會自動繼續。"),
        (Doing::Empty, false) => ("Preparing OpenWhy's Folder", "It goes on by itself then."),
        (Doing::Start, true) => ("正在把 OpenIV 的資料帶過來", "做完會自動繼續。"),
        (Doing::Start, false) => ("Bringing Your OpenIV Data Over", "It goes on by itself then."),
        (Doing::Later, true) => ("正在把 OpenIV 的資料帶過來", "做完後，OpenWhy 會自動重新打開。"),
        (Doing::Later, false) => ("Bringing Your OpenIV Data Over", "OpenWhy opens again by itself then."),
    };
    match (quit, zh) {
        (true, true) => format!("{title}\n做完就會結束 OpenWhy，請稍等。"),
        (true, false) => format!("{title}\nOpenWhy quits as soon as this is done. One moment."),
        (false, true) if what == Doing::Empty => format!("{title}\n請稍等。{then}"),
        (false, false) if what == Doing::Empty => format!("{title}\nOne moment. {then}"),
        (false, true) => format!("{title}\n資料多的時候要等一下，請不要關掉電腦。{then}"),
        (false, false) => format!("{title}\nWith a lot of data this takes a while. Please don't shut down the Mac. {then}"),
    }
}

/// [`doing_words`] with something that moves. There is nothing to answer.
pub fn show_doing(ui: &mut Ui, what: Doing, quit: bool, zh: bool) {
    egui::Panel::bottom("moving-doing").frame(Frame::NONE.inner_margin(Margin::symmetric(20, 14))).show(ui, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(egui::Spinner::new().size(30.0)));
    });
    told(ui, &doing_words(what, quit, zh));
}

/// The part of the settings for data that may still come, and why not now.
pub struct Offer {
    pub title: &'static str,
    pub text: &'static str,
    pub button: &'static str,
    pub busy: &'static str,
}

pub fn offer(zh: bool) -> Offer {
    if zh {
        Offer {
            title: "OpenIV 的資料",
            text: "這台 Mac 上還有 OpenIV 的資料沒有帶過來。只會補上 OpenWhy 還沒有的，不會蓋掉你在這裡寫的內容，OpenIV 的也不會動到。帶過來以後，OpenWhy 會自動重新打開。",
            button: "把資料帶過來",
            busy: "現在還不行：請先停止錄影、關閉即時重播，並關閉面試視窗。面試視窗裡還有沒處理完的草稿或檢查，也要先完成或離開。",
        }
    } else {
        Offer {
            title: "DATA FROM OPENIV",
            text: "OpenIV's data on this Mac have not come along yet. Only what OpenWhy doesn't have is added: nothing you wrote here is replaced, and OpenIV's data stay as they are. Afterwards OpenWhy opens again by itself.",
            button: "Bring the Data Over",
            busy: "Not possible right now: stop recording, turn off the replay buffer and close the interview window first. If it still has unfinished drafts or a check, finish or leave them before.",
        }
    }
}

/// The first answer is what most want.
fn page(ui: &mut Ui, text: &str, answers: &[Answer], zh: bool) -> Option<Answer> {
    let mut answer = None;
    egui::Panel::bottom("moving-answers").frame(Frame::NONE.inner_margin(Margin::symmetric(20, 14))).show(ui, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for (i, a) in answers.iter().enumerate() {
                let words = RichText::new(label(*a, zh)).size(13.0);
                let button = if i == 0 { Button::new(words.color(ui.visuals().selection.stroke.color)).fill(ui.visuals().selection.bg_fill) } else { Button::new(words) };
                if ui.add(button.min_size(vec2(96.0, 30.0))).clicked() {
                    answer = Some(*a);
                }
            }
        });
    });
    told(ui, text);
    answer
}

/// A title and what is below it, in what is left of the window.
fn told(ui: &mut Ui, text: &str) {
    egui::CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
        ScrollArea::vertical().id_salt("moving").auto_shrink(false).show(ui, |ui| {
            // Lines no longer than what reads well, in the middle of a wide window.
            let (room, side) = (ui.available_width(), ((ui.available_width() - 520.0) / 2.0).max(20.0));
            // Below the window's own buttons.
            ui.add_space(52.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(room - 2.0 * side);
                    ui.spacing_mut().item_spacing.y = 10.0;
                    for (i, line) in text.lines().enumerate() {
                        let words = RichText::new(line);
                        let words = if i == 0 { words.font(title(ui)).strong() } else { words.size(13.0) };
                        ui.add(Label::new(words).wrap());
                    }
                });
            });
            ui.add_space(16.0);
        });
    });
}

/// The app's own bold font, where there is one.
fn title(ui: &Ui) -> FontId {
    let bold = FontFamily::Name("semibold".into());
    let known = ui.ctx().fonts(|f| f.definitions().families.contains_key(&bold));
    FontId::new(18.0, if known { bold } else { FontFamily::Proportional })
}
