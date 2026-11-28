<div align="center">
  <img src="../assets/logo.png" alt="SlothSpace Logo" width="108" height="108" />

  <h1>SlothSpace</h1>

  <p><strong>看清空間去了哪裡，再安全地收回來。</strong></p>
  <p><em>See where your storage went, and reclaim it safely.</em></p>
  <p>基於 Tauri 2、Rust 與 React 19 打造的本機優先 Windows 儲存空間視覺化與可解釋空間治理桌面工具。</p>

  <p>
    <a href="https://github.com/TreeHey/SlothSpace/actions/workflows/ci.yml"><img src="https://github.com/TreeHey/SlothSpace/actions/workflows/ci.yml/badge.svg" alt="CI 狀態" /></a>
    <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-MIT-3ca675.svg" alt="MIT 授權條款" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2011%20x64%20(NTFS)-0078D4.svg" alt="Windows 11 x64 (NTFS)" />
    <img src="https://img.shields.io/badge/rust-1.88%2B%20%7C%20unsafe%20forbid-DEA584.svg" alt="Rust 1.88+" />
    <a href="../BASIC_RELEASE_CANDIDATE_REPORT.md"><img src="https://img.shields.io/badge/status-0.1.0%20Preview%20(%E5%94%AF%E8%AE%80%E5%88%86%E6%9E%90%E7%89%88)-58b88a.svg" alt="0.1.0 Preview" /></a>
  </p>

  <p>
    <a href="../../README.md">English</a> ·
    <a href="../../README.zh-CN.md">简体中文</a> ·
    <strong>繁體中文</strong> ·
    <a href="./README.ja.md">日本語</a> ·
    <a href="./README.ko.md">한국어</a>
  </p>

  <p>
    <a href="https://github.com/TreeHey/SlothSpace/releases"><strong>⬇ 下載 0.1.0 Preview · 免安裝可攜包 ZIP（Windows 11 x64）</strong></a>
    &nbsp;·&nbsp;
    <a href="../release/RELEASE_NOTES_0.1.0_PREVIEW.md">發佈說明</a>
    &nbsp;·&nbsp;
    <a href="../BASIC_RELEASE_CANDIDATE_REPORT.md">候選審閱報告</a>
  </p>
</div>

> [!NOTE]
> **`0.1.0 Preview` 首發說明（唯讀分析版 · 未簽章揭露）**
> 首發推薦下載已完成 **Windows 11 x64（NTFS）** 啟動與大磁碟區實測的免安裝包 `SlothSpace-0.1.0-portable-x64.zip`（NSIS 安裝包待隔離環境驗證後補齊）。預覽版尚未進行 Authenticode 程式碼簽章，執行前請透過 `SHA256SUMS.txt` 核對雜湊並查閱 `BUILD_MANIFEST.txt` 原始碼提交溯源。

<div align="center">
  <img src="../assets/demo-workflow.gif" alt="SlothSpace Windows 11 原生核心閉環演示" width="100%" />
  <p><sub><em>Windows 11 x64 原生實機閉環演示（約 18 秒）：選擇資料夾 → 空間地圖三端懸停共鳴 → 鑽取 → <code>Ctrl+K</code> 搜尋跳轉 → 檔案總管核驗定位 → 重新掃描。</em></sub></p>
</div>

<details>
  <summary><strong>展開檢視深色 / 淺色主題靜態空間地圖預覽</strong></summary>
  <br />
  <div align="center">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="../assets/hero-zh-dark.png" />
      <source media="(prefers-color-scheme: light)" srcset="../assets/hero-zh-light.png" />
      <img src="../assets/hero-zh-dark.png" alt="SlothSpace 空間地圖介面" width="100%" />
    </picture>
    <p><sub><em>Windows 11 原生 Tauri 視窗下的確定性範例空間地圖（自動適配 GitHub 深色 / 淺色主題）。</em></sub></p>
  </div>
</details>

---

## 設計理念

多數磁碟工具不是僅提供冰冷的目錄樹（只告訴你容量大小，卻無法解釋檔案歸屬與刪除後果），就是充斥焦慮行銷的「一鍵系統清理器」。

**SlothSpace** 堅持克制、可查證的本機空間透明性：

- **100% 本機優先與零遙測**：完全離線執行，無帳號、無雲端同步、無背景數據追蹤，嚴格啟用 Tauri CSP（`default-src 'self'`）。
- **精密空間儀器質感與三端共鳴互動**：低飽和度自然礦物色板 Bento 空間地圖，支援子目錄內嵌托盤預覽、流暢彈簧縮放鑽取，以及**目錄樹 ⇄ 頂部容量構成色帶 ⇄ 空間畫布**三端即時懸停聚光聯動。
- **誠實的檔案系統語意**：區分邏輯大小與 NTFS 實體配置大小；同磁碟區硬連結僅計算一次實體空間；預設絕不跟隨重解析點（Junction / Symlink）；權限不足或未完整讀取分支皆明確標示。
- **有界記憶體索引架構**：以 Rust 緊湊 CSR 索引樹（`ScanTree`）與有界預覽批次驅動，面對數百萬項目的大型磁碟區仍維持穩定記憶體佔用與流暢取消回應。
- **先解釋，後操作**：路線圖中的所有寫入能力皆須經過 `cleanup-engine`、`Space Guard` 系統路徑保護、明確預演確認與 Windows 資源回收筒保護，絕不提供靜默永久刪除。

---

## 當前發行狀態與里程碑路線

> [!IMPORTANT]
> **當前發行通道：`0.1.0 Preview`（唯讀空間分析版）**
> 依據維護者交付計畫（[`docs/BASIC_RELEASE_PLAN.md`](../BASIC_RELEASE_PLAN.md)），首個公開預覽版嚴格限定為**唯讀空間分析範圍**（Cargo `default = []`）。預設執行檔於編譯期關閉全部 16 條清理與實驗性 IPC 命令，且不會建立 SQLite 資料庫。

| 里程碑      | 能力範圍                                                                                  | 儲存庫實作狀態                                | `0.1.0 Preview` 預設建置 |
| :---------- | :---------------------------------------------------------------------------------------- | :-------------------------------------------- | :----------------------- |
| **M0–M2**   | 原生 Win32 唯讀掃描、空間地圖、搜尋篩選、檔案總管核驗定位、重掃、深淺主題與鍵盤無障礙清單 | 已驗收                                        | **預覽版預設啟用**       |
| **M3**      | `Cleanup Basket` 預演、`Space Guard`、資源回收筒轉移與 SQLite 逐項稽核                    | 已驗收（`--features cleanup-basket`）         | 編譯期預設關閉           |
| **M4A**     | 去識別化、唯讀之 `pnpm` / `Cargo` 工作流儲存解釋                                          | 實驗性完成                                    | 編譯期預設關閉           |
| **M4B–M4C** | Windows 應用程式歸屬證據、數位簽章核驗與可信官方解除安裝                                  | 推進中（[`M4B_STATUS.md`](../M4B_STATUS.md)） | 後續版本開放             |
| **M5–M6**   | 儲存快照差異、`Timeline` 歷史回放與完整跨環境發行矩陣                                     | 規劃與準備中                                  | 正式版目標               |

---

## 快速開始

### 環境需求

- **作業系統與檔案系統**：`0.1.0 Preview` 已於 **Windows 11 x64（NTFS）** 實機驗證，需安裝 Microsoft Edge WebView2 Runtime（_Windows 10 x64 與 exFAT/ReFS 屬 M6 待驗證範圍_）
- **Node.js** `>= 20.19.0`、**pnpm** `>= 10.0.0`、**Rust** `>= 1.88`（MSVC 工具鏈）

```powershell
# 安裝依賴
pnpm.cmd install --frozen-lockfile

# 啟動純 Web 原型（僅載入合成範例資料）
pnpm.cmd dev

# 啟動原生 Tauri 桌面應用（預設唯讀分析模式）
pnpm.cmd dev:tauri

# 建置免安裝 ZIP 與 NSIS 安裝包
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-portable.ps1
```

---

## 文件導覽與社群治理

- **文件總覽中心**：[`docs/README.md`](../README.md)
- **貢獻指南**：[`CONTRIBUTING.md`](../../CONTRIBUTING.md) · [`CONTRIBUTING.zh-CN.md`](./CONTRIBUTING.zh-CN.md)
- **安全政策與漏洞回報**：[`SECURITY.md`](../../SECURITY.md) · [`PRIVACY.md`](../../PRIVACY.md)
- **行為準則**：[`CODE_OF_CONDUCT.md`](../../CODE_OF_CONDUCT.md)
- **授權條款**：[MIT License](../../LICENSE)
