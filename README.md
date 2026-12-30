# Renamer Next

Windows 11 x64 的批次重新命名工具，以 Rust 與 egui 撰寫。離線執行，無遙測、廣告或自動更新。

功能需求參考 Flexible Renamer 的公開功能描述；本專案為全新實作，未使用原程式的程式碼、素材或介面。

## 功能

- 三種操作模式：智慧（分析建議與一鍵工具）、經典（常用規則卡）、進階（所有規則與 CSV），共用同一份清單、規則與預覽
- 中文指令：輸入「刪掉方括號及內容，從 001 開始編號」，在本機解析成可編輯的規則
- 從範例推算規則：手動改一兩個名稱，列出可能的規則供選擇
- 檔名積木：點選或拖曳日期、文字、流水號等積木組出新檔名
- 智慧流水號：依日期或自然排序、接續既有編號、填補缺號、拖曳調整順序
- 配方：七個內建配方，可收藏、編輯、複製、匯入匯出
- 檔名分析、反白文字建立規則、前後差異標示、離線簡繁轉換
- 功能搜尋、收藏與最近的資料夾、個別名稱手動編輯
- 單一畫面：左側資料夾樹、路徑列、名稱篩選、原始／新名稱並排預覽、右側常用規則、固定的改名與復原列
- 批次改名檔案與資料夾；也可拖放或用系統對話框建立自選清單；遞迴子資料夾
- 尋找取代、移除、萬用字元、正規表示式、前後綴與插入、刪除／截取、自動編號
- 大小寫與全形半形轉換、副檔名處理、名稱整理、多規則串接
- EXIF、ID3、圖片尺寸、檔案日期等代碼；CSV 對照表
- 即時預覽、衝突檢查、操作日誌、復原與中斷復原
- 繁體中文與英文；淺色、深色或跟隨系統主題；介面大小可調

安全原則：**不覆蓋、不刪除、不搬移**；有任何錯誤就不執行；每一批都能復原。

## 使用

可攜版在 `dist\`（由 `scripts\package.ps1` 產生）。解壓縮後執行 `RenamerNext.exe`。
操作說明見 [使用手冊](docs/USER_MANUAL.zh-TW.md)。

## 從原始碼建置

需要 Rust stable（MSVC x64）與 Visual Studio Build Tools（MSVC v143、Windows 11 SDK），見 [開發環境](docs/DEV_ENVIRONMENT.md)。

```powershell
cargo test --workspace
```

或以平行方式執行（較快）：

```powershell
powershell -File scripts\test.ps1
```

```powershell
cargo clippy --workspace --all-targets -- -D warnings
```

```powershell
cargo build --release -p rn-app
```

```powershell
powershell -File scripts\package.ps1
```

測試只在 `target\test-sandbox\` 內建立與改名檔案，不碰其他資料夾。

手動試用時可用環境變數 `RENAMER_NEXT_DATA_DIR` 指定獨立的設定與紀錄位置。

## 文件

| 文件 | 內容 |
|---|---|
| [使用手冊](docs/USER_MANUAL.zh-TW.md) | 操作說明（繁體中文） |
| [功能需求規格](docs/REQUIREMENTS.md) | 功能與安全需求、研究來源 |
| [架構](ARCHITECTURE.md) | 模組與安全設計 |
| [開發計畫](docs/DEVELOPMENT_PLAN.md) | 階段與技術評估 |
| [測試報告](docs/TEST_REPORT.md) | 自動化與實機驗證結果 |
| [安全稽核](docs/SECURITY_AUDIT.md) | 相依套件授權、漏洞與維護狀態 |
| [已知問題與後續規劃](docs/KNOWN_ISSUES.md) | 限制與路線圖 |
| [版本紀錄](CHANGELOG.md) | |
| [第三方套件](THIRD_PARTY_LICENSES.md) | 清單；授權全文在 `THIRD_PARTY_NOTICES.txt` |

## 授權

本專案本身的授權**尚未指定**，由專案擁有者決定。第三方套件依各自授權使用。
