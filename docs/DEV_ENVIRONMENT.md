# 開發環境紀錄

2026-12-25 在本機安裝，經使用者同意，採最小化原則。

## 已安裝元件

| 元件 | 版本 | 位置 |
|---|---|---|
| Visual Studio Build Tools 2022 | 17.14.38010.16 | `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools` |
| 　MSVC x64/x86 建置工具（`Microsoft.VisualStudio.Component.VC.Tools.x86.x64`） | 14.44.35207 | 同上 |
| 　Windows 11 SDK（`Microsoft.VisualStudio.Component.Windows11SDK.26100`） | 10.0.26100.0 | `C:\Program Files (x86)\Windows Kits\10` |
| rustup | 1.29.3 | `%USERPROFILE%\.cargo` |
| Rust stable-x86_64-pc-windows-msvc（minimal + clippy、rustfmt） | rustc 1.101.0、cargo 1.101.0、clippy 0.1.101、rustfmt 1.12.0 | `%USERPROFILE%\.rustup` |
| cargo-audit（稽核階段安裝，`cargo install --locked`，來源 crates.io） | 0.23.0 | `%USERPROFILE%\.cargo\bin` |
| cargo-deny（同上） | 0.22.3 | `%USERPROFILE%\.cargo\bin` |

`cargo audit` 會把 RustSec 公告庫下載到 `%USERPROFILE%\.cargo\advisory-db`。

未安裝 Visual Studio IDE、Git 或其他工作負載。

## 系統變更

- 使用者 `PATH` 加入 `%USERPROFILE%\.cargo\bin`（rustup 安裝程式所做）。
- Build Tools 安裝時經 UAC 提升權限，未要求重新開機。
- 未修改 UAC、Defender、BitLocker、電源管理、驅動程式、`LongPathsEnabled` 等設定。

## 下載來源與驗證

| 安裝程式 | 來源 | 驗證 |
|---|---|---|
| `vs_BuildTools.exe` | <https://aka.ms/vs/17/release/vs_BuildTools.exe> | Authenticode 有效，簽署者 Microsoft Corporation；SHA-256 `83FD908A87523ED6430A7AB69473FF075EE55F04B69D7C6EE0CEE1B9A30AA2F0` |
| `rustup-init.exe` 1.29.3 | static.rust-lang.org | **此檔沒有數位簽章**；經使用者同意改以雜湊驗證，SHA-256 `38027d51d69a5d05493627a0634dbea52d6cd793c8f072d2373d3f4163eec7db`，與 winget 套件資訊一致 |

## 移除方式

1. Rust 與 cargo 工具：

```powershell
rustup self uninstall
```

2. Build Tools：Windows「設定 → 應用程式 → 已安裝的應用程式」中解除安裝「Visual Studio Build Tools 2022」。如出現「Visual Studio Installer」且不再需要，一併解除安裝。Windows SDK 若仍列在清單中，也從該處移除。

3. 專案建置產物在專案的 `target\` 與 `dist\`，可直接刪除資料夾。
