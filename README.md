# OpenWhy

線上面試輔助與錄影程式（開發中），macOS 專用，介面有繁體中文與英文。

**還沒有公開下載。** 第一次發佈時，安裝檔的名稱是 OpenWhy.dmg（Apple 晶片、macOS 26 以上）；在那之前可以自己從原始碼編譯（見下方）。

![主視窗](docs/screenshot.png)

- 錄整個螢幕、單一視窗、攝影機，或螢幕加攝影機；錄影中可以切換來源，同一支影片接續錄。
- 系統聲音與麥克風可分軌，螢幕與攝影機可分開存檔，也能自動分段。
- 可隱藏指定的 App 或視窗：你看得到，但不會錄進去。
- 即時重播：只放在記憶體，按下才存檔。
- 錄影只存在你的 Mac，沒有帳號、沒有統計追蹤。

## 安裝

需要 Apple 晶片的 Mac 與 macOS 26 以上。

1. 打開 OpenWhy.dmg，把 OpenWhy 拖到旁邊的「Applications」。
2. 第一次打開時 macOS 會擋下，因為這個 App 還沒有經過 Apple 公證。請到「系統設定 > 隱私權與安全性」，按「強制打開」。
3. 依提示允許螢幕錄製、麥克風與攝影機。

不放心的話，可以自己從原始碼編譯（見下方）。

## 使用

- ⇧⌘R：開始／停止錄影
- ⇧⌘S：儲存即時重播（開啟即時重播時才有）
- 錄影預設存到 `~/Movies`，可在「設定」更改
- 命令列：`/Applications/OpenWhy.app/Contents/MacOS/openwhy --help`

## 從 OpenIV 換過來

OpenWhy 是 OpenIV 的新名稱。兩個可以同時安裝，資料各自獨立，不會同步。

- 第一次打開 OpenWhy 時，會把 `~/Library/Application Support/OpenIV` 的設定、經歷卡、職缺說明、面試紀錄與確認過的事，複製到 `~/Library/Application Support/OpenWhy`。請先結束 OpenIV。
- 舊資料不會刪也不會改；要不要刪，由你決定。
- 如果帶不過來，會說明原因。你可以再試一次，或先用空的開始，之後到「設定」裡再帶；那時只補上還沒有的檔案，不會蓋掉新的內容。
- 存在鑰匙圈裡的 Claude API 金鑰不會帶過來，請在面試視窗再存一次。
- macOS 會重新詢問螢幕、麥克風、攝影機與通知的權限。

## 更新

目前沒有自動更新，也不會連線檢查新版。

## 從原始碼編譯

需要 Rust 與 Xcode Command Line Tools：

```bash
scripts/build-app.sh
```

成品在 `dist/OpenWhy.app`。預設使用 ad-hoc 簽章，每次重新編譯後 macOS 會要求重新允許權限；用自己的簽章憑證（`REC_SIGN_IDENTITY`）就不會。

測試（需要 ffmpeg）：

```bash
cargo test --release --locked
```

## 發佈新版（維護者）

發佈用的專案建立以前，更新功能是關閉的。建立後，把 `support/Info.plist` 的 `SUFeedURL` 填成 `https://github.com/帳號/專案/releases/latest/download/appcast.xml`，更新功能、設定裡的選項與打包腳本就會一起打開；同時把上面「更新」一節改寫。

第一次發佈前，在 GitHub 專案的 Settings → Secrets and variables → Actions → Variables 加 `OPENWHY_API`，填後端的網址，例如 `https://api.example.com`；沒填就不會發佈。

1. 改 `Cargo.toml`、`Cargo.lock` 與 `support/Info.plist` 的版本號，並寫 `release-notes/版本.txt`。
2. 推上 `main`，再推標籤，例如 `v0.4.1`。

GitHub 會測試、編譯、簽章並發佈；測試沒過或版本號不符就不會發佈。若標籤已推上、發佈卻失敗，可在 Actions 手動執行 Release 並填入該標籤。

## 來源與授權

改自 [OpenREC](https://github.com/sean0407/openrec) v0.4.1；OpenREC 改自 Michael Shimeles 的 [rec-rs](https://github.com/michaelshimeles/rec-rs) v0.3.0（MIT OR Apache-2.0），著作權與授權全文見 [LICENSE-MIT](LICENSE-MIT) 與 [LICENSE-APACHE](LICENSE-APACHE)。本專案的修改採用相同授權。

和原版的主要差別：移除直播、聊天室與平台登入；加入中文介面、錄影中切換來源、Dock 錄影時間與選單，以及自己的更新來源。

更新功能使用 [Sparkle](https://sparkle-project.org)（MIT），介面字體使用 Inter（OFL）。

OpenWhy（原名 OpenIV）是個人專案，與 GTA 模組工具 OpenIV、OPENREC.tv 及 rec-rs 的作者無關，也未獲其背書。
