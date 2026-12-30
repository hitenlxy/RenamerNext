# 開發計畫

| 階段 | 內容 | 驗收方式 |
|---|---|---|
| 1 | 研究公開功能與技術方案 | `REQUIREMENTS.md` |
| 2 | 規格、架構、計畫 | 本文件、`ARCHITECTURE.md` |
| 3 | Cargo workspace 與模組 | `cargo build` |
| 4 | 規則引擎 `rn-core` | 單元測試 |
| 5 | 安全驗證 `rn-safety`、執行與復原 `rn-journal` | 整合測試（衝突、循環、失敗回復、中斷復原） |
| 6 | 中繼資料、CSV、預設集 | 單元與整合測試 |
| 7 | egui 介面 `rn-app` | 介面自動化測試、實機啟動 |
| 8 | 大量檔案測試 | 10,000 筆以上 |
| 9 | Windows 11 實機驗證 | 長路徑、Unicode、唯讀、使用中、Junction |
| 10 | Release、稽核、文件 | `cargo audit`、`cargo deny`、文件齊備 |

## 測試隔離原則

- 所有會變更檔案的測試，只在專案內 `target/test-sandbox/` 下自行建立的資料夾進行。
- 實機介面測試以環境變數 `RENAMER_NEXT_DATA_DIR` 將設定與日誌導向測試沙盒。
- 不在使用者的任何真實資料夾執行測試。

## 技術方案評估

| 項目 | 選擇 | 理由 |
|---|---|---|
| GUI | egui + eframe（OpenGL/glow） | 純 Rust、單一 EXE、支援拖放與深淺色。需自行載入系統 CJK 字型 |
| 其他 GUI | Slint（授權條件較複雜）、Tauri（依賴 WebView2） | 不採用 |
| Win32 | `windows-sys` | 微軟官方，僅取用需要的 API |
| 改名 API | `MoveFileExW`（不帶任何旗標） | 目標存在即失敗，不會覆蓋，也不會跨磁碟複製 |
| 安裝版 | 本版僅提供可攜版 | 安裝版需額外工具（WiX/Inno Setup）與程式碼簽章憑證，列入後續規劃 |
