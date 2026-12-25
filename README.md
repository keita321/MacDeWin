<p align="center">
  <img src="assets/ogp-banner.png" alt="MacDeWin — Windows JIS Keyboard Feel on macOS" width="100%">
</p>

# MacDeWin

**「Mac で Win！」—— Mac に繋いだ Windows JIS キーボードを、完全に Windows と同じ操作感にする超軽量・完全無料・オープンソース（MIT）の Rust 製常駐アプリです。**

[English README](README.en.md)

Logicool G PRO / G913 / Realforce / Keychron / Razer / FILCO / Elecom など、**あらゆる Windows JIS 配列キーボード（USB / Bluetooth）** に対応しています。

---

## なぜ作ったか？（macOS標準設定の限界）

macOS 標準設定だけでも「日本語IMEの Windows風のキー操作（F6〜F10変換など）」や「`Caps Lock` での英日切替」「全アプリ一律の `Ctrl↔Cmd` 入替」まではできますが、**Windows JIS キーボードを違和感なく使うために不可欠な以下は標準機能では解決できません**：

| やりたいこと | macOS標準設定のみ | MacDeWin |
|---|---|---|
| **「半角/全角」キーで英日トグル** | 不可（Apple純正配列に存在しないため設定不可） | **対応（HUDなし・遅延ゼロ）** |
| **`無変換` / `変換` / `カタカナ` キー** | 不可（GUI設定なし・`hidutil`単発は再起動/抜差で消失） | **対応（USB/BT再接続も自動復帰）** |
| **`Ctrl+C/V`（Terminalの `Ctrl+C` 中断は維持）** | 不可（一律入替するとTerminalや`Ctrl+Tab`が壊れる） | **対応（Terminal系を自動保護）** |
| **`Ctrl+Y` やり直し / `Ctrl+←/→` 単語移動 / `Ctrl+BS` 単語削除** | 不可（Macでは `Cmd+Shift+Z` / `Option+...`） | **対応** |
| **`Alt+Tab` アプリ切替 / `Alt+F4` 終了** | 不可 | **対応** |
| **全アプリ（Chrome/Electron含む）での `Home` / `End`** | 不可（`DefaultKeyBinding.dict` は非Cocoaアプリで無効） | **対応** |
| **Finder の `F2`リネーム / `Enter`開く / `Delete`ゴミ箱** | 不可 | **対応（リネーム入力中は誤爆防止）** |

かといって既存の多機能リマッパーは常駐メモリ 60〜100MB＋複数デーモン＋ドライバ導入が必要で重いため、**外部クレート 0・`AppKit` / `Carbon` 不使用の純 Rust** で **物理メモリ約 2.6 MB・待機 CPU 0.0%・4.6 ナノ秒** の専用アプリを作りました（`install.sh` では macOS標準の「Windows風のキー操作」も自動で併用ONにします）。

---

## パフォーマンス比較（macOS Apple Silicon 実測値）

| 指標 | MacDeWin v1.0 | 一般的な高機能リマッパー (参考) |
|---|---:|---:|
| **物理メモリ (`footprint`)** | **約 2.6 MB** | 60 〜 100 MB |
| **バイナリサイズ** | **約 315 KB** | 数十 MB |
| **待機時 CPU** | **0.0%** | 0.1 〜 1% |
| **通常キー処理レイテンシ** | **4.6 ns / key**（ゼロIPC・ゼロ確保） | 数百 µs 〜 数 ms |
| **外部依存クレート** | **0** | 多数 |
| **ネットワーク通信 / テレメトリ** | **完全ゼロ（オフライン完結）** | — |
| **カーネル拡張 / DriverKit** | **不要** | 必要 |

---

## 機能・キー操作一覧

| カテゴリ | キー操作 | macOS での動作 | 対象・補足 |
|---|---|---|---|
| **英日トグル** | `半角/全角`（または `Alt + 半角/全角`） | 日本語中→`英数` / 英語中→`かな` | 即時切替・HUD遅延なし・長押し連打防止 |
| **英数 / かな直押し** | `無変換` / `変換` / `カタカナ` | `英数` / `かな` / `かな` | カーネルHID層で動作（パスワード欄でも有効・USB抜き差し自動復帰） |
| **基本ショートカット** | `Ctrl + C / V / X / Z / A / S / F / T / W / R / L / N / P / O / 1..9 / + / - / 0 ...` | `Cmd + 同キー` | ターミナル以外（`Shift` / `Alt` 併用も維持） |
| **やり直し (Redo)** | `Ctrl + Y` | `Cmd + Shift + Z` | ターミナル以外 |
| **ターミナル保護** | Terminal / iTerm2 / Warp / Ghostty / kitty / Alacritty / WezTerm 等 | `Ctrl + C / D / Z / R / A / E` はそのまま維持 | `Ctrl + Shift + C / V / T / W` でコピペ・タブ操作 |
| **Insert コピペ** | `Ctrl + Insert` / `Shift + Insert` | `Cmd + C` / `Cmd + V` | ターミナル含む全アプリ |
| **ウィンドウ切替** | `Alt + Tab` / `Alt + Shift + Tab` | `Cmd + Tab`（長押しスイッチャー対応） | 矢印キー・`Esc`・`Q`・`H` 操作も対応 |
| **アプリ終了 / 強制終了** | `Alt + F4` / `Ctrl + Shift + Esc` | `Cmd + Q` / `Cmd + Option + Esc` | 全アプリ |
| **カーソル・単語編集** | `Home` / `End` / `Ctrl + Home/End` / `Ctrl + ←/→` / `Ctrl + BS/Del` | 行頭・行末 / 文書先頭・末尾 / 単語移動 / 単語削除 | Chrome / Electron 含む全アプリ（`Shift` 併用で範囲選択） |
| **ブラウザ** | `F5` / `Ctrl + F5` / `Alt + ←/→` / `Ctrl + H` / `Ctrl + 左クリック` | 更新 / スーパーリロード / 戻る・進む / 履歴 / 新規タブ | Chrome / Brave / Safari / Arc / Firefox / Edge 等 |
| **Finder (Explorer風)** | `F2` / `Enter` / `Delete` / `Ctrl + 左クリック` | 名前変更 / 開く / ゴミ箱 / 複数選択 | リネーム・検索入力中は誤爆防止 |
| **スクショ** | `PrintScreen` / `Shift + PrintScreen` | 範囲選択 (`Cmd+Shift+4`) / スクショバー (`Cmd+Shift+5`) | 全アプリ |

---

## インストール方法（完全無料）

### 方法 1：1コマンドで自動インストール（おすすめ）
GitHub Releases から最新版の Universal バイナリ（Apple Silicon / Intel 両対応）をダウンロードし、`/Applications/MacDeWin.app` とログイン時自動起動をセットアップします。

```bash
curl -fsSL https://raw.githubusercontent.com/keita321/MacDeWin/main/scripts/install.sh | bash
```

### 方法 2：GitHub Releases から `.dmg` / `.zip` をダウンロード
1. [Releases](https://github.com/keita321/MacDeWin/releases) から `MacDeWin-vX.X.X-macos-universal.dmg`（または `.zip`）をダウンロード
2. `MacDeWin.app` を `/Applications` へドラッグ＆ドロップ
3. 無料OSS配布（Apple公証なし）のため、初回起動前にターミナルで隔離属性を解除：
   ```bash
   xattr -dr com.apple.quarantine /Applications/MacDeWin.app
   ```
4. `MacDeWin.app` を起動し、**システム設定 → プライバシーとセキュリティ → アクセシビリティ** で `MacDeWin` を **ON** にする

### 方法 3：ソースから自分でビルド（完全検証したい方向け）
```bash
git clone https://github.com/keita321/MacDeWin.git
cd MacDeWin
./scripts/build-app.sh
```

---

## 初回設定（アクセシビリティ許可）
1. **システム設定 → プライバシーとセキュリティ → アクセシビリティ** を開く
2. **`MacDeWin`** を **ON** にする（一覧になければ `/Applications/MacDeWin.app` をドラッグ＆ドロップ）
3. 有効化後、即時動作します（初回のみ反映されない場合は一度再起動してください）

> **推奨の macOS 標準設定**（`install.sh` 実行時に日本語IMEのWindowsモードは自動適用されます）:
> - 日本語IMEの「Windows風のキー操作」を ON：`defaults write com.apple.inputmethod.Kotoeri JIMPrefWindowsModeKey -bool true`
> - （任意）`Ctrl + Space` の入力ソース切替を OFF：システム設定 → キーボードショートカット → 入力ソース

---

## プライバシーと安全性について

キーボード入力を扱うアプリだからこそ、**誰でも数分で全行レビューできる透明性**を最優先に設計しています：

- **全コード約 800 行の純 Rust**（外部クレート 0、難読化なし）
- **ネットワーク通信ゼロ**（ソケット・HTTPクライアントを一切リンクしていません）
- **キー入力の保存・ログ出力ゼロ**（`--inspect` 明示起動時のみ stderr 出力）
- **GitHub Actions 上でクリーンビルド**された Universal バイナリを SHA256 チェックサム付きで公開

---

## アンインストール方法

インストールしたアプリ・LaunchAgent・HID設定をすべて元に戻します：

```bash
curl -fsSL https://raw.githubusercontent.com/keita321/MacDeWin/main/scripts/uninstall.sh | bash
```

---

## ライセンス

[MIT License](LICENSE) — 個人・商用問わず完全無料で利用・改変・再配布できます。
