# OpenIV

線上面試輔助程式（開發中）。目前功能與 OpenREC 0.4.1 相同，AI 面試建議尚未加入；下方下載連結在第一次發佈前無效，自動更新檢查預設關閉。

macOS 螢幕與攝影機錄影程式，介面有繁體中文與英文。

**[下載 Mac 安裝檔 OpenIV.dmg](https://github.com/sean0407/openiv/releases/latest/download/OpenIV.dmg)**（Apple 晶片、macOS 26 以上）

![主視窗](docs/screenshot.png)

- 錄整個螢幕、單一視窗、攝影機，或螢幕加攝影機；錄影中可以切換來源，同一支影片接續錄。
- 系統聲音與麥克風可分軌，螢幕與攝影機可分開存檔，也能自動分段。
- 可隱藏指定的 App 或視窗：你看得到，但不會錄進去。
- 即時重播：只放在記憶體，按下才存檔。
- 錄影只存在你的 Mac，沒有帳號、沒有統計追蹤。

## 安裝

需要 Apple 晶片的 Mac 與 macOS 26 以上。

1. 下載 [OpenIV.dmg](https://github.com/sean0407/openiv/releases/latest/download/OpenIV.dmg)，打開後把 OpenIV 拖到旁邊的「Applications」。舊版本在 [Releases](https://github.com/sean0407/openiv/releases)。
2. 第一次打開時 macOS 會擋下，因為這個 App 還沒有經過 Apple 公證。請到「系統設定 > 隱私權與安全性」，按「強制打開」。
3. 依提示允許螢幕錄製、麥克風與攝影機。

不放心的話，可以自己從原始碼編譯（見下方）。

## 使用

- ⇧⌘R：開始／停止錄影
- ⇧⌘S：儲存即時重播（開啟即時重播時才有）
- 錄影預設存到 `~/Movies`，可在「設定」更改
- 命令列：`/Applications/OpenIV.app/Contents/MacOS/openiv --help`

## 更新

OpenIV 開啟時和之後每 24 小時，會向 GitHub 讀取一次版本清單；不會送出你的資料，但 GitHub 看得到連線的 IP 位址。

- 有新版時會跳通知，由你決定要不要更新。
- 在「設定 > 更新」開啟自動更新後，會在背景下載，等 Mac 閒置 10 分鐘或結束 OpenIV 時安裝。錄影、存檔中或開著即時重播時不會安裝。
- 每個更新都有簽章，內容被改過就不會安裝。

## 從原始碼編譯

需要 Rust 與 Xcode Command Line Tools：

```bash
scripts/build-app.sh
```

成品在 `dist/OpenIV.app`。預設使用 ad-hoc 簽章，每次重新編譯後 macOS 會要求重新允許權限；用自己的簽章憑證（`REC_SIGN_IDENTITY`）就不會。

測試（需要 ffmpeg）：

```bash
cargo test --release --locked
```

## 發佈新版（維護者）

1. 改 `Cargo.toml`、`Cargo.lock` 與 `support/Info.plist` 的版本號，並寫 `release-notes/版本.txt`。
2. 推上 `main`，再推標籤，例如 `v0.4.1`。

GitHub 會測試、編譯、簽章並發佈；測試沒過或版本號不符就不會發佈。若標籤已推上、發佈卻失敗，可在 Actions 手動執行 Release 並填入該標籤。

## 來源與授權

改自 [OpenREC](https://github.com/sean0407/openrec) v0.4.1；OpenREC 改自 Michael Shimeles 的 [rec-rs](https://github.com/michaelshimeles/rec-rs) v0.3.0（MIT OR Apache-2.0），著作權與授權全文見 [LICENSE-MIT](LICENSE-MIT) 與 [LICENSE-APACHE](LICENSE-APACHE)。本專案的修改採用相同授權。

和原版的主要差別：移除直播、聊天室與平台登入；加入中文介面、錄影中切換來源、Dock 錄影時間與選單，以及自己的更新來源。

更新功能使用 [Sparkle](https://sparkle-project.org)（MIT），介面字體使用 Inter（OFL）。

OpenIV 是個人專案，與 GTA 模組工具 OpenIV、OPENREC.tv 及 rec-rs 的作者無關，也未獲其背書。
