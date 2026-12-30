# 相依套件稽核

日期：2026-12-25；2026-12-26 以 0.1.1 的 `Cargo.lock` 重跑，結果相同。工具：cargo-audit 0.23.0、cargo-deny 0.22.3、RustSec 公告庫。

## 0.4.0 變更

- 沒有新增套件或資料檔。範例推算與中文指令是本專案自己的程式，以固定樣式比對，不含語言模型，也不連線。
- 2026-12-26 以 0.4.0 的 `Cargo.lock` 重跑稽核：無漏洞，授權、來源、禁用套件檢查通過；3 項停止維護公告與先前相同（僅 Linux 相依）。
- 偏好設定多記錄最近 12 個與收藏的資料夾路徑，`recipes.json` 多記錄最近執行的 8 組規則；只存在本機資料位置。

## 0.3.0 變更

- 新增套件 `imagesize` 0.15（MIT，沒有其他相依），只讀取圖片檔頭以取得寬高。
- 2026-12-26 以 0.3.0 的 `Cargo.lock` 重跑稽核：無漏洞，授權、來源、禁用套件檢查通過；3 項停止維護公告與先前相同（僅 Linux 相依）。
- 匯入的配方檔視為不可信資料：驗證格式、版本、名稱與規則內容，只存放在本程式的資料夾。

## 0.2.0 變更

- 新增套件 `unicode-normalization` 0.1.26（MIT OR Apache-2.0，unicode-rs 維護），用於 NFC／NFKC。其相依套件已在既有清單中。
- 新增資料檔：OpenCC 簡繁字典（Apache-2.0，未修改），隨程式編譯進 EXE，不需網路。來源與授權見 `crates/rn-core/data/opencc/README.md`。
- 評估後不採用：`zhconv`（GPL-2.0-or-later，授權不符）、`ferrous-opencc`（會多帶入 30 個以上套件，且套件內沒有授權檔；只取用其內附的 OpenCC 原始字典）。
- 2026-12-26 以 0.2.0 的 `Cargo.lock` 重跑稽核：無漏洞，授權、來源、禁用套件檢查通過；3 項停止維護公告與先前相同（僅 Linux 相依）。

## 0.1.1 變更

沒有新增套件。程式多了一項唯讀的系統存取：讀取目前使用者登錄 `User Shell Folders`，用來找出桌面、下載等資料夾的位置。不寫入登錄。

## 重現方式

```powershell
cargo audit
```

```powershell
cargo deny check bans licenses sources
```

`cargo deny check advisories` 需要系統安裝 git（本機未安裝），公告檢查改由 `cargo audit` 執行。

## 結果

- **已知漏洞：無。**
- **授權：通過。** 全部為寬鬆授權；`Apache-2.0 OR GPL-2.0-only` 者採 Apache-2.0。內嵌字型為 OFL-1.1 與 Ubuntu Font License。政策見 `deny.toml`。
- **來源：通過。** 全部來自 crates.io，版本由 `Cargo.lock` 固定。
- **網路套件：無。** `deny.toml` 禁止常見 HTTP／TLS 套件。
- **重複版本（僅提示）**：`miniz_oxide`、`syn`、`windows-link`、`windows-sys`，皆由上游套件引入。

### 停止維護公告

| 套件 | 公告 | 影響 |
|---|---|---|
| `chrono` | RUSTSEC-2026-0543 | 原為直接相依。**已改用 `jiff` 1.1** |
| `zbus_names`、`zvariant`、`zvariant_derive` | RUSTSEC-2026-0370～0372 | 只在 Linux 相依路徑，列於 `Cargo.lock` 但**不會編入 Windows 版**；`cargo audit` 仍會列出 |

## 直接相依套件

版本已是 `Cargo.toml` 與最低 Rust 版本限制下的最新相容版。

| 套件 | 版本 | 授權 | 用途 |
|---|---|---|---|
| eframe／egui／egui_extras | 0.38.1 | MIT OR Apache-2.0 | 介面 |
| rfd | 0.18.0 | MIT | 原生檔案對話框 |
| windows-sys | 0.101.0 | MIT OR Apache-2.0 | Win32 API（Microsoft 維護） |
| regex | 1.13.2 | MIT OR Apache-2.0 | 搜尋取代 |
| jiff | 1.1.1 | Unlicense OR MIT | 日期時間 |
| serde／serde_json | 1.0 | MIT OR Apache-2.0 | 設定與日誌 |
| csv | 1.4.0 | Unlicense／MIT | CSV |
| kamadak-exif | 0.6.2 | BSD-2-Clause | EXIF |
| id3 | 1.17.6 | MIT | MP3 標籤 |
| imagesize | 0.15 | MIT | 圖片寬高 |
| unicode-segmentation | 1.14.0 | MIT OR Apache-2.0 | 使用者可見字元 |
| unicode-normalization | 0.1.26 | MIT OR Apache-2.0 | Unicode 正規化 |
| egui_kittest（僅測試） | 0.38.1 | MIT OR Apache-2.0 | 介面測試 |

`kamadak-exif` 與 `id3` 由小型團隊維護、更新頻率較低，目前沒有公告；兩者解析使用者檔案，建議每次發行前重跑稽核。

完整清單見 [THIRD_PARTY_LICENSES.md](../THIRD_PARTY_LICENSES.md)，授權全文見 `THIRD_PARTY_NOTICES.txt`。

## 執行檔防護

ASLR（含高熵）、DEP、Control Flow Guard、靜態連結 CRT、`asInvoker`。**未做程式碼簽章。**

`scripts\package.ps1` 會改寫 EXE 內嵌的建置路徑，避免發行檔帶出建置者的 Windows 使用者名稱；打包時若仍偵測到會直接失敗。請只發佈由此腳本產生的檔案，不要直接拿 `target\release` 以 `cargo build` 產生的版本。
