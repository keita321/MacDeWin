<p align="center">
  <img src="assets/ogp-banner.png" alt="MacDeWin — Windows JIS Keyboard Feel on macOS" width="100%">
</p>

# MacDeWin

**"Windows on Mac" — An ultra-lightweight (~2.6 MB RAM, 0.0% idle CPU, zero dependencies) open-source Rust app that gives any Windows JIS keyboard a native Windows experience on macOS.**

[日本語 README](README.md)

Works with **any Windows JIS keyboard** (Logicool/Logitech, Razer, Realforce, HHKB JIS, Keychron JIS, FILCO, Elecom, Corsair, etc.) over USB or Bluetooth.

## Highlights

- **~2.6 MB physical memory footprint**, **~315 KB binary**, **0.0% idle CPU**, **4.6 ns** hot-path latency
- **Zero external crates**, **zero AppKit**, **zero Carbon.framework**, **zero network calls / telemetry**
- **Instant zero-HUD `半角/全角` (Hankaku/Zenkaku)** English ↔ Japanese toggle
- **Kernel-level HID mapping** for `無変換` → `英数` and `変換` / `カタカナ` → `かな` with automatic USB/Bluetooth hotplug recovery
- **Full Windows shortcut suite**: `Ctrl+C/V/X/Z/Y/A/S/F/W/T/...`, `Alt+Tab` (full App Switcher), `Alt+F4`, `Home`/`End`, `Ctrl+Left/Right/Backspace/Delete`, `Ctrl+Shift+Esc`, `PrintScreen`, Browser (`F5`, `Alt+Left/Right`, `Ctrl+H`, `Ctrl+Click`), and Finder (`F2`, `Enter`, `Delete`, `Ctrl+Click`)
- **Developer-safe**: automatically preserves raw `Ctrl+C/D/Z/R/A/E` in Terminal, iTerm2, Warp, Ghostty, kitty, Alacritty, WezTerm, etc. (with `Ctrl+Shift+C/V/T/W` and `Ctrl+Insert`/`Shift+Insert` copy/paste)

## Install (Free / MIT)

```bash
curl -fsSL https://raw.githubusercontent.com/keita321/MacDeWin/main/scripts/install.sh | bash
```

Or download the Universal macOS `.dmg` / `.zip` from [GitHub Releases](https://github.com/keita321/MacDeWin/releases).

## Build from Source

```bash
git clone https://github.com/keita321/MacDeWin.git
cd MacDeWin
cargo test
./scripts/build-app.sh
```

## Uninstall

```bash
curl -fsSL https://raw.githubusercontent.com/keita321/MacDeWin/main/scripts/uninstall.sh | bash
```

## License

[MIT License](LICENSE)
