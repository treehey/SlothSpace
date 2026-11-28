<div align="center">
  <img src="../assets/logo.png" alt="SlothSpace Logo" width="108" height="108" />

  <h1>SlothSpace</h1>

  <p><strong>ストレージの行方を可視化し、安全に取り戻す。</strong></p>
  <p><em>See where your storage went, and reclaim it safely.</em></p>
  <p>Tauri 2・Rust・React 19 で構築された、ローカルファーストな Windows 向けストレージ可視化＆説明可能な容量整理デスクトップツール。</p>

  <p>
    <a href="https://github.com/TreeHey/SlothSpace/actions/workflows/ci.yml"><img src="https://github.com/TreeHey/SlothSpace/actions/workflows/ci.yml/badge.svg" alt="CI Status" /></a>
    <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-MIT-3ca675.svg" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2011%20x64%20(NTFS)-0078D4.svg" alt="Windows 11 x64 (NTFS)" />
    <img src="https://img.shields.io/badge/rust-1.88%2B%20%7C%20unsafe%20forbid-DEA584.svg" alt="Rust 1.88+" />
    <a href="../BASIC_RELEASE_CANDIDATE_REPORT.md"><img src="https://img.shields.io/badge/status-0.1.0%20Preview%20(Read--Only)-58b88a.svg" alt="0.1.0 Preview" /></a>
  </p>

  <p>
    <a href="../../README.md">English</a> ·
    <a href="../../README.zh-CN.md">简体中文</a> ·
    <a href="./README.zh-TW.md">繁體中文</a> ·
    <strong>日本語</strong> ·
    <a href="./README.ko.md">한국어</a>
  </p>

  <p>
    <a href="https://github.com/TreeHey/SlothSpace/releases"><strong>⬇ Download 0.1.0 Preview · ポータブル ZIP（Windows 11 x64・インストール不要）</strong></a>
    &nbsp;·&nbsp;
    <a href="../release/RELEASE_NOTES_0.1.0_PREVIEW.md">リリースノート</a>
    &nbsp;·&nbsp;
    <a href="../BASIC_RELEASE_CANDIDATE_REPORT.md">候補検証レポート</a>
  </p>
</div>

> [!NOTE]
> **`0.1.0 Preview` 初回配布について（読み取り専用・未署名バイナリ）**
> 初回リリースでは **Windows 11 x64（NTFS）** で起動・境界検証済みのポータブル版 `SlothSpace-0.1.0-portable-x64.zip` を優先提供します（NSIS インストーラーは隔離環境での導入・削除検証後に提供予定）。Authenticode 署名は未適用のため、`SHA256SUMS.txt` と `BUILD_MANIFEST.txt` でハッシュとソースコミットを確認してください。

<div align="center">
  <img src="../assets/demo-workflow.gif" alt="SlothSpace Windows 11 ネイティブ実機ワークフローデモ" width="100%" />
  <p><sub><em>Windows 11 x64 ネイティブ実機デモ（約 18 秒）：フォルダー選択 → Space Map ホバー連動 → ドリルダウン → <code>Ctrl+K</code> 検索 → エクスプローラーで表示 → 再スキャン。</em></sub></p>
</div>

<details>
  <summary><strong>ダーク／ライトテーマの静止画ショーケースを表示</strong></summary>
  <br />
  <div align="center">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="../assets/hero-en-dark.png" />
      <source media="(prefers-color-scheme: light)" srcset="../assets/hero-en-light.png" />
      <img src="../assets/hero-en-dark.png" alt="SlothSpace Space Map" width="100%" />
    </picture>
    <p><sub><em>Windows 11 ネイティブ Tauri ウィンドウ上のサンプル Space Map（GitHub のダーク／ライトテーマに自動追従）。</em></sub></p>
  </div>
</details>

---

## SlothSpace の特徴

従来のディスク解析ツールは、「サイズしか分からない無機質なツリー表示」か、不安を煽って一括削除を促す「PC クリーナー」の二極に偏りがちでした。**SlothSpace** は根拠の透明性と安全性を最優先に設計されています。

- **完全ローカルファースト＆ゼロテレメトリ**：アカウント不要・クラウド同期なし・外部通信ゼロ（厳格な Tauri CSP `default-src 'self'`）。スキャン結果やパス情報が外部へ送信されることは一切ありません。
- **精密な空間 UI と三方向レゾナンス操作**：低彩度ミネラル／ボタニカル配色の Bento ツリーマップ、サブディレクトリ構造のネスト表示、スプリングアニメーション、そして **ディレクトリツリー ⇄ 上部構成リボン ⇄ 空間キャンバス** の双方向ホバー連動を備えています。
- **誠実なファイルシステム表現**：論理サイズと NTFS 実割り当てサイズを区別し、同一ボリューム内のハードリンク重複加算を排除。既定でリパースポイント（ジャンクション／シンボリックリンク）を追跡せず、アクセス拒否や未完了ブランチも正直に明示します。
- **省メモリ設計（`ScanTree`）**：Rust 側のコンパクトな CSR インデックス構造と上限付きプレビュー配信により、数百万件規模のボリュームでもメモリ肥大化を抑え、高速な検索と安全なキャンセルを維持します。
- **操作前の説明と保護境界**：将来の削除・整理機能はすべて `cleanup-engine`・`Space Guard`・事前プレビュー確認・Windows ごみ箱経由に限定され、サイレントな完全削除や任意シェル実行は行いません。

---

## 現在のリリース状況とロードマップ

> [!IMPORTANT]
> **現在の公開チャネル：`0.1.0 Preview`（読み取り専用ストレージ解析版）**
> メンテナー方針（[`docs/BASIC_RELEASE_PLAN.md`](../BASIC_RELEASE_PLAN.md)）に基づき、初回の `0.1.0 Preview` ビルドは **読み取り専用（Read-Only）** に限定されています（Cargo `default = []`）。クリーンアップや実験的機能に関する 16 個の IPC コマンドはコンパイル時に除外され、SQLite データベースも生成されません。

| マイルストーン | 概要                                                                                                                              | リポジトリ実装状態                            | `0.1.0 Preview` 既定ビルド |
| :------------- | :-------------------------------------------------------------------------------------------------------------------------------- | :-------------------------------------------- | :------------------------- |
| **M0–M2**      | Win32 読み取り専用スキャン、Space Map、検索・フィルタ、エクスプローラー表示、再スキャン、ダーク／ライト対応、キーボード支援リスト | 検収済み                                      | **プレビュー既定有効**     |
| **M3**         | `Cleanup Basket` プレビュー、`Space Guard`、Windows ごみ箱連携、SQLite 監査ログ                                                   | 検収済み（`--features cleanup-basket`）       | コンパイル時無効           |
| **M4A**        | 匿名化・読み取り専用の `pnpm` / `Cargo` ワークフロー容量説明                                                                      | 実験的実装済み                                | コンパイル時無効           |
| **M4B–M4C**    | Windows アプリ所有権推定、署名検証、公式アンインストーラー連携                                                                    | 進行中（[`M4B_STATUS.md`](../M4B_STATUS.md)） | 今後のリリース             |
| **M5–M6**      | スナップショット差分比較・`Timeline`・完全版テストマトリクス                                                                      | 計画・準備中                                  | 正式版ターゲット           |

---

## クイックスタート

### 必要環境

- **OS・ファイルシステム**: **Windows 11 x64（NTFS）** で実機検証済み + Microsoft Edge WebView2 Runtime（※Windows 10 x64 および exFAT/ReFS は M6 で検証予定）
- **Node.js** `>= 20.19.0`、**pnpm** `>= 10.0.0`、**Rust** `>= 1.88` (MSVC)

```powershell
# 依存関係のインストール
pnpm.cmd install --frozen-lockfile

# Web UI プロトタイプ起動（合成サンプルデータのみ）
pnpm.cmd dev

# ネイティブ Tauri デスクトップアプリ起動（既定の読み取り専用モード）
pnpm.cmd dev:tauri

# ポータブル ZIP と NSIS インストーラーのビルド
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-portable.ps1
```

---

## ドキュメント＆ガバナンス

- **ドキュメントハブ**: [`docs/README.md`](../README.md)
- **コントリビューションガイド**: [`CONTRIBUTING.md`](../../CONTRIBUTING.md)
- **セキュリティポリシー＆脆弱性報告**: [`SECURITY.md`](../../SECURITY.md) · [`PRIVACY.md`](../../PRIVACY.md)
- **行動規範**: [`CODE_OF_CONDUCT.md`](../../CODE_OF_CONDUCT.md)
- **ライセンス**: [MIT License](../../LICENSE)
