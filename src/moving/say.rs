//! What it says, and how it looks. The words are here and not in `i18n.rs`: they
//! are whole texts that no other window uses.

use egui::{Align, Button, FontFamily, FontId, Frame, Label, Layout, Margin, RichText, ScrollArea, Ui, vec2};

use super::{Answer, Brought, Note, Places, Start, Trouble, label};

/// What files are to the person, each once, in this order. Never a name of a file.
fn kinds(files: &[String], zh: bool) -> String {
    const ALL: [(&str, &str); 7] = [
        ("設定", "settings"),
        ("經歷卡", "experience cards"),
        ("職缺說明", "the job description"),
        ("資料檢查的結果", "the check of your material"),
        ("面試紀錄", "interview records"),
        ("你確認過的事", "facts you confirmed"),
        ("其他檔案", "other files"),
    ];
    let kind = |f: &String| match f.as_str() {
        "settings.json" | "interview.json" | "claude.json" => 0,
        "cards.json" => 1,
        "job.json" => 2,
        "material.json" => 3,
        f if f.starts_with("interviews/") => 4,
        f if f.starts_with("facts/") => 5,
        _ => 6,
    };
    let mut n = [0; ALL.len()];
    files.iter().for_each(|f| n[kind(f)] += 1);
    let one = |(i, (z, e)): (usize, &(&str, &str))| match (n[i], zh) {
        (0, _) => None,
        (n, true) if i == 4 || i == 6 => Some(format!("{z} {n} 個")),
        (n, false) if i == 4 || i == 6 => Some(format!("{e} ({n})")),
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
    let came = !b.files.is_empty();
    say(came, "已經把 OpenIV 的資料帶過來了".into(), "Your OpenIV Data Are Here".into());
    say(!came, "OpenIV 的資料不需要帶過來".into(), "Nothing Had to Come from OpenIV".into());
    say(came, format!("帶過來的：{}。", k(&b.files)), format!("What came along: {}.", k(&b.files)));
    say(!b.kept.is_empty(), format!("OpenWhy 已經有自己的，所以沒有覆蓋：{}。", k(&b.kept)), format!("OpenWhy already has its own, so these were not replaced: {}.", k(&b.kept)));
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

/// What went wrong, that nothing is lost, and what they can do. The first line is
/// the title.
pub fn trouble_words(trouble: Trouble, zh: bool) -> String {
    let (z, e) = match trouble {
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
    if zh {
        format!("{z}{number}\nOpenIV 的資料都還在原處，沒有遺失，也沒有改動。\n你也可以先用空的開始，之後再到設定裡把資料帶過來。")
    } else {
        format!("{e}{number}\nOpenIV's data are still there: nothing is lost or changed.\nYou can also start empty and bring the data over later, in Settings.")
    }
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
    // The first one is what most want.
    let (text, answers): (String, &[Answer]) = match start {
        Start::Go => return None,
        Start::Say(b) => (words(b, zh), &[Answer::Seen]),
        Start::Stuck(t) => (trouble_words(*t, zh), &[Answer::Again, Answer::Empty]),
    };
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
    answer
}

/// The app's own bold font, where there is one.
fn title(ui: &Ui) -> FontId {
    let bold = FontFamily::Name("semibold".into());
    let known = ui.ctx().fonts(|f| f.definitions().families.contains_key(&bold));
    FontId::new(18.0, if known { bold } else { FontFamily::Proportional })
}
